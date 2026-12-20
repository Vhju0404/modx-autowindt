//! Pure target, skill-readiness, safe-heal-spot, and drop selectors for Doanh Trại combat.

use std::collections::HashMap;

use crate::bot::combat_helper::is_fly_mob_type;
use crate::bot::dt_config::{WinDtConfig, BULON_TPL, CAMP_LAST, NO_GOLD_IDS, PICK_EXTRA_IDS, SK_BOMB};
use crate::state::{MobState, OtherCharState, SessionState};
use crate::text::fold_vi;
use crate::world::shared::SharedWorld;

pub const MELEE_TPLS: [i8; 3] = [0, 2, 4]; // Đấm Dragon, Đấm Demon, Đấm Galick (pure melee, zero Chưởng!)
pub const CHUONG_TPLS: [i8; 3] = [1, 3, 5]; // Kamejoko, Masenko, Antomic (strictly Map 55 Trung Úy Thép!)
pub const BASIC_TPLS: [i8; 8] = [0, 2, 4, 1, 3, 5, 9, 17];
pub const GRAPE_TPLS: [i16; 2] = [211, 212]; // Nho tím, Nho xanh (restores stamina)

pub fn is_low_stamina(st: &SessionState, pct_limit: i64, abs_limit: i16) -> bool {
    st.max_stamina > 0
        && (st.stamina <= abs_limit || (st.stamina as i64) * 100 / (st.max_stamina as i64) < pct_limit)
}

pub fn find_grape_bag_slot(st: &SessionState, world: &SharedWorld) -> Option<i8> {
    for (i, slot) in st.bag.iter().enumerate() {
        let Some(it) = slot else { continue };
        if it.quantity <= 0 {
            continue;
        }
        if GRAPE_TPLS.contains(&it.template_id)
            || fold_vi(&world.item_name(it.template_id)).starts_with("nho")
        {
            return Some(i as i8);
        }
    }
    None
}

pub fn count_grapes_in_bag(st: &SessionState, world: &SharedWorld) -> i32 {
    st.bag
        .iter()
        .flatten()
        .filter(|it| {
            it.quantity > 0
                && (GRAPE_TPLS.contains(&it.template_id)
                    || fold_vi(&world.item_name(it.template_id)).starts_with("nho"))
        })
        .map(|it| it.quantity)
        .sum()
}

/// True if a camp mob is a flying type (e.g. Không tặc tpl=31) or hovering `> 48px` above map floor.
pub fn is_flying_camp_mob(st: &SessionState, mob: &MobState, world: &SharedWorld) -> bool {
    if is_fly_mob_type(world.mob_type(mob.template_id)) {
        return true;
    }
    let floor_y = st
        .map_grid
        .as_ref()
        .map(|g| g.find_floor_y(&st.tile_types, mob.x, mob.y))
        .unwrap_or(mob.y);
    mob.y < floor_y - 48
}

/// Choose farthest floor coordinate from ALL alive camp mobs and boss (`ModDoanhTrai.healSpot`).
pub fn pick_safe_heal_spot(
    st: &SessionState,
    boss: Option<&OtherCharState>,
    ghosts: &HashMap<u8, i64>,
    world: &SharedWorld,
    now_ms: i64,
) -> (i16, i16) {
    let pxw = st.map_grid.as_ref().map(|g| g.pxw()).unwrap_or(1400);
    let left_x: i16 = 36;
    let right_x: i16 = (pxw - 36).max(36);
    // Indoor camp tower maps (54..=57) have solid ceiling tiles at y=24..72; scan below ceiling so we never climb onto roof!
    let scan_y: i16 = if matches!(st.map_id, 54..=57) { 144 } else { 24 };
    let mut best_x = left_x;
    let mut best_y = st
        .map_grid
        .as_ref()
        .map(|g| g.find_floor_y(&st.tile_types, left_x, scan_y))
        .unwrap_or(st.cy);
    let mut best_score = i64::MIN;
    let mut any_threat = false;

    let mut x = left_x;
    loop {
        let y = st
            .map_grid
            .as_ref()
            .map(|g| g.find_floor_y(&st.tile_types, x, scan_y))
            .unwrap_or(st.cy);
        let mut min_sq = i64::MAX;
        if let Some(b) = boss {
            if b.hp > 0 && !b.is_die {
                let dx = (b.x - x) as i64;
                let dy = (b.y - y) as i64;
                min_sq = min_sq.min(dx * dx + dy * dy);
            }
        }
        for m in &st.mobs {
            if !is_camp_mob_alive(m, ghosts, world, now_ms) {
                continue;
            }
            let dx = (m.x - x) as i64;
            let dy = (m.y - y) as i64;
            min_sq = min_sq.min(dx * dx + dy * dy);
        }
        let dist = if min_sq == i64::MAX {
            100_000i64
        } else {
            any_threat = true;
            (min_sq as f64).sqrt() as i64
        };
        let edge_bonus = if x == left_x || x == right_x { 120 } else { 0 };
        let score = dist + edge_bonus;
        if score > best_score {
            best_score = score;
            best_x = x;
            best_y = y;
        }
        if x >= right_x {
            break;
        }
        x = (x + 120).min(right_x);
    }

    if !any_threat {
        let sx = if st.cx > pxw / 2 { left_x } else { right_x };
        let sy = st
            .map_grid
            .as_ref()
            .map(|g| g.find_floor_y(&st.tile_types, sx, 24))
            .unwrap_or(st.cy);
        return (sx, sy);
    }
    (best_x, best_y)
}

pub fn is_camp_mob_alive(
    m: &MobState,
    ghosts: &HashMap<u8, i64>,
    world: &SharedWorld,
    now_ms: i64,
) -> bool {
    if m.is_die || m.hp <= 0 || m.status == 0 || m.status == 1 || m.is_boss {
        return false;
    }
    if ghosts.get(&m.mob_id).map(|&exp| now_ms < exp).unwrap_or(false) {
        return false;
    }
    !fold_vi(&world.mob_name(m.template_id)).contains("quaimoi")
}

pub fn find_camp_boss(st: &SessionState) -> Option<OtherCharState> {
    st.others
        .iter()
        .filter(|c| {
            c.char_id < 0
                && c.type_pk == 5
                && c.hp > 0
                && !c.is_die
                && !fold_vi(&c.name).contains("broly")
        })
        .min_by_key(|c| {
            let dist = (c.x - st.cx).abs() + (c.y - st.cy).abs();
            // On Map 54 (Ninja Áo Tím + 50k HP clones), focus lowest-HP target first so real boss dies fast!
            (if st.map_id == 54 { c.hp } else { 0 }, dist)
        })
        .cloned()
}

/// Two-phase Bulon (`#22`) selector for Map 59 (`Trung úy Trắng` immunity mechanic):
/// - When boss is alive and `>= 2` Bulons are alive:
///   - Phase 1 (Weaken / Cấu máu): while ANY Bulon has `hp > 35% max_hp`, target the highest-HP Bulon
///     so both Bulons are chipped down to ~1 hit from death BEFORE either respawn timer starts!
///   - Phase 2 (Finish / Kết liễu cùng lúc): once ALL alive Bulons are `<= 35% max_hp` (or only 1 left),
///     finish the nearest Bulon immediately so both die back-to-back within ~1s, giving max boss DPS window!
pub fn pick_bulon_target(
    st: &SessionState,
    has_boss: bool,
    ghosts: &HashMap<u8, i64>,
    world: &SharedWorld,
    now_ms: i64,
) -> Option<(MobState, bool)> {
    let live: Vec<&MobState> = st
        .mobs
        .iter()
        .filter(|m| m.template_id == BULON_TPL && is_camp_mob_alive(m, ghosts, world, now_ms))
        .collect();
    if live.is_empty() {
        return None;
    }
    if has_boss && live.len() >= 2 {
        let needs_weaken = |m: &&MobState| {
            let low = ((m.max_hp * 35) / 100).max(1);
            m.hp > low
        };
        if live.iter().any(needs_weaken) {
            // Stay on the nearest Bulon still > 35% HP to avoid ping-pong walking between Bulon A & B!
            let pick = live
                .iter()
                .filter(|m| needs_weaken(m))
                .min_by_key(|m| (m.x - st.cx).abs() + (m.y - st.cy).abs())
                .copied()?;
            return Some((pick.clone(), true));
        }
    }
    let nearest = live
        .into_iter()
        .min_by_key(|m| (m.x - st.cx).abs() + (m.y - st.cy).abs())?;
    Some((nearest.clone(), false))
}

#[allow(dead_code)]
pub fn find_live_bulon(
    st: &SessionState,
    ghosts: &HashMap<u8, i64>,
    world: &SharedWorld,
    now_ms: i64,
) -> Option<MobState> {
    pick_bulon_target(st, false, ghosts, world, now_ms).map(|(m, _)| m)
}

pub fn nearest_camp_mob(
    st: &SessionState,
    ghosts: &HashMap<u8, i64>,
    world: &SharedWorld,
    now_ms: i64,
) -> Option<MobState> {
    st.mobs
        .iter()
        .filter(|m| is_camp_mob_alive(m, ghosts, world, now_ms))
        .min_by_key(|m| (m.x - st.cx).abs() + (m.y - st.cy).abs())
        .cloned()
}

pub fn nearest_non_bulon_mob(
    st: &SessionState,
    ghosts: &HashMap<u8, i64>,
    world: &SharedWorld,
    now_ms: i64,
) -> Option<MobState> {
    st.mobs
        .iter()
        .filter(|m| m.template_id != BULON_TPL && is_camp_mob_alive(m, ghosts, world, now_ms))
        .min_by_key(|m| (m.x - st.cx).abs() + (m.y - st.cy).abs())
        .cloned()
}

pub fn is_wanted_camp_drop(
    tpl_id: i16,
    map_id: u16,
    balls_only: bool,
    world: &SharedWorld,
) -> bool {
    let itype = world.item_type(tpl_id);
    if (14..=20).contains(&tpl_id) || itype == 12 {
        return true;
    }
    if balls_only && map_id != CAMP_LAST {
        return false;
    }
    if (0..=4).contains(&itype) || PICK_EXTRA_IDS.contains(&tpl_id) {
        return true;
    }
    if itype == 9 && map_id != 55 && !NO_GOLD_IDS.contains(&tpl_id) {
        return true;
    }
    false
}

pub(crate) fn find_skill_id(st: &SessionState, world: &SharedWorld, tpl_id: i8) -> Option<i16> {
    let meta = world.meta.read().ok()?;
    st.skill_ids
        .iter()
        .copied()
        .find(|sid| meta.skills.get(sid).map(|m| m.template_id == tpl_id).unwrap_or(false))
}

pub(crate) fn has_skill_tpl(st: &SessionState, world: &SharedWorld, tpl_id: i8) -> bool {
    find_skill_id(st, world, tpl_id).is_some()
}

pub(crate) fn skill_dx(st: &SessionState, world: &SharedWorld, tpl_id: i8) -> i16 {
    let Ok(meta) = world.meta.read() else { return 120 };
    st.skill_ids
        .iter()
        .find_map(|sid| meta.skills.get(sid).filter(|m| m.template_id == tpl_id).map(|m| m.dx))
        .unwrap_or(120)
}

pub(crate) fn skill_cd_left_secs(
    st: &SessionState,
    world: &SharedWorld,
    tpl_id: i8,
    now_ms: i64,
) -> i32 {
    let Ok(meta) = world.meta.read() else { return 0 };
    let Some(sid) = st
        .skill_ids
        .iter()
        .copied()
        .find(|s| meta.skills.get(s).map(|m| m.template_id == tpl_id).unwrap_or(false))
    else {
        return 0;
    };
    let cd = meta.skills.get(&sid).map(|m| m.cooldown_ms as i64).unwrap_or(1000);
    let last = st.skill_last_use_ms.get(&sid).copied().unwrap_or(0);
    let left_ms = (last + cd - now_ms).max(0);
    ((left_ms + 999) / 1000) as i32
}

pub(crate) fn skill_mana_cost(st: &SessionState, world: &SharedWorld, tpl_id: i8) -> i64 {
    let Ok(meta) = world.meta.read() else { return 0 };
    let Some(sid) = st
        .skill_ids
        .iter()
        .copied()
        .find(|s| meta.skills.get(s).map(|m| m.template_id == tpl_id).unwrap_or(false))
    else {
        return 0;
    };
    let Some(sk) = meta.skills.get(&sid) else { return 0 };
    match sk.mana_use_type {
        2 => 1,
        1 => (st.mp_max * sk.mana_use as i64) / 100,
        _ => sk.mana_use as i64,
    }
}

pub(crate) fn skill_mp_ok(st: &SessionState, world: &SharedWorld, tpl_id: i8) -> bool {
    st.mp >= skill_mana_cost(st, world, tpl_id)
}

/// True ONLY when a living Boss is present in the current room (or on Map 57 before surrender).
/// Never waste Khiên Năng Lượng (`SK_SHIELD = 19`) on non-boss maps or mob waves after Boss is dead!
pub(crate) fn can_use_camp_shield(st: &SessionState, has_live_boss: bool, surrender_seen: bool) -> bool {
    has_live_boss || (st.map_id == CAMP_LAST && !surrender_seen)
}

pub(crate) fn skill_ready(st: &SessionState, world: &SharedWorld, tpl_id: i8, now_ms: i64) -> bool {
    let Ok(meta) = world.meta.read() else { return false };
    let Some(sid) = st
        .skill_ids
        .iter()
        .copied()
        .find(|s| meta.skills.get(s).map(|m| m.template_id == tpl_id).unwrap_or(false))
    else {
        return false;
    };
    let Some(sk) = meta.skills.get(&sid) else { return false };
    let last = st.skill_last_use_ms.get(&sid).copied().unwrap_or(0);
    // Exact `ModAuto.ready(Skill, long)` server jitter margin: `coolDown + 85ms`!
    let cd_ok = last == 0 || now_ms - last >= (sk.cooldown_ms as i64 + 85).max(400);
    let need_mp = match sk.mana_use_type {
        2 => 1,
        1 => (st.mp_max * sk.mana_use as i64) / 100,
        _ => sk.mana_use as i64,
    };
    let mp_ok = st.mp >= need_mp;
    cd_ok && mp_ok
}

pub(crate) fn has_any_chuong(st: &SessionState, world: &SharedWorld) -> bool {
    CHUONG_TPLS.iter().any(|&t| has_skill_tpl(st, world, t))
}

pub(crate) fn best_chuong_dx(st: &SessionState, world: &SharedWorld) -> i16 {
    CHUONG_TPLS
        .iter()
        .filter(|&&t| has_skill_tpl(st, world, t))
        .map(|&t| skill_dx(st, world, t))
        .max()
        .unwrap_or(180)
}

pub(crate) fn pick_ready_chuong(
    st: &SessionState,
    world: &SharedWorld,
    now_ms: i64,
) -> Option<(i16, i8)> {
    for &t in &CHUONG_TPLS {
        if skill_ready(st, world, t, now_ms) {
            if let Some(sid) = find_skill_id(st, world, t) {
                return Some((sid, t));
            }
        }
    }
    None
}

/// Pure Đấm (`0/2/4` Dragon/Demon/Galick) selector for all regular mobs & non-Map-55 bosses.
/// NEVER falls through to Chưởng (`1/3/5`) when the character owns ANY melee skill (even while melee is
/// briefly on cooldown!), saving KI and reserving Chưởng strictly for Map 55 (`Trung Úy Thép`).
pub(crate) fn pick_ready_basic(
    st: &SessionState,
    world: &SharedWorld,
    now_ms: i64,
) -> Option<(i16, i8)> {
    let has_melee = MELEE_TPLS.iter().any(|&t| has_skill_tpl(st, world, t));
    let pool: &[i8] = if has_melee { &MELEE_TPLS } else { &BASIC_TPLS };
    for &t in pool {
        if skill_ready(st, world, t, now_ms) {
            if let Some(sid) = find_skill_id(st, world, t) {
                return Some((sid, t));
            }
        }
    }
    None
}

pub(crate) fn can_xayda_bomb(
    st: &SessionState,
    cfg: &WinDtConfig,
    world: &SharedWorld,
    now_ms: i64,
) -> bool {
    cfg.bomb_boss && st.gender == 2 && skill_ready(st, world, SK_BOMB, now_ms)
}

/// All 5 Doanh Trại bosses (`59` Trung úy Trắng, `62` Trung úy Xanh Lơ, `55` Trung úy Thép,
/// `54` Ninja Áo Tím, `57` 4× Rôbốt Vệ Sĩ) support 1-shot Xayda Self-Destruct (`SK_BOMB = 14`)
/// with clean 3s pre-bomb attack settle and post-`sub=8` silent hold (`bomb_step = 7`).
pub(crate) fn is_boss_bomb_map(map_id: u16) -> bool {
    matches!(map_id, 59 | 62 | 55 | 54 | 57)
}

pub(crate) fn is_pre_boss_bomb_map(map_id: u16) -> bool {
    matches!(map_id, 58 | 61 | 62 | 56 | 54)
}

pub(crate) fn can_bomb_boss_map(
    st: &SessionState,
    cfg: &WinDtConfig,
    map_id: u16,
    world: &SharedWorld,
    now_ms: i64,
) -> bool {
    if !is_boss_bomb_map(map_id) || !can_xayda_bomb(st, cfg, world, now_ms) {
        return false;
    }
    if map_id == 54 {
        let cd_secs = find_skill_id(st, world, SK_BOMB)
            .and_then(|sid| world.meta.read().ok()?.skills.get(&sid).map(|m| (m.cooldown_ms as i32) / 1000))
            .unwrap_or(120);
        if let Some(camp_left) = st.camp_timer_left_secs(now_ms) {
            if camp_left < cd_secs + 110 {
                return false;
            }
        }
    }
    true
}

/// Zero-whiff Map 54 (`Ninja Áo Tím`) 1-shot Bomb check:
/// Fires when Ninja stops patrolling (`<=24px` drift for `>=900ms` within `<=60px` melee lock) OR splits
/// into `>=2` clones clustered together, while preserving Bomb for Floor 4 if `<240s` remain on single boss.
pub(crate) fn can_bomb_map54_locked(
    st: &SessionState,
    cfg: &WinDtConfig,
    boss: &OtherCharState,
    boss_still_ms: i64,
    world: &SharedWorld,
    now_ms: i64,
) -> bool {
    if st.map_id != 54 || !can_xayda_bomb(st, cfg, world, now_ms) {
        return false;
    }
    let clones = st
        .others
        .iter()
        .filter(|c| {
            c.char_id < 0
                && !c.is_die
                && c.hp > 0
                && c.type_pk == 5
                && !c.name.to_ascii_lowercase().contains("broly")
        })
        .count();
    if clones >= 2 {
        return true;
    }
    if let Some(camp_left) = st.camp_timer_left_secs(now_ms) {
        if camp_left < 180 {
            return false;
        }
    }
    (st.cx - boss.x).abs() <= 60
        && (st.cy - boss.y).abs() <= 48
        && boss_still_ms > 0
        && now_ms - boss_still_ms >= 900
}

/// True on ANY pre-boss room (`58->59`, `61->62`, `62->55`, `56->54`, `54->57`) when Xayda has Bomb
/// enabled & learned, but `SK_BOMB` is still cooling down. Never stalls past camp expiry!
pub(crate) fn floor4_bomb_wait_secs(
    st: &SessionState,
    cfg: &WinDtConfig,
    world: &SharedWorld,
    now_ms: i64,
) -> Option<i32> {
    if !is_pre_boss_bomb_map(st.map_id) || !cfg.bomb_boss || st.gender != 2 || !has_skill_tpl(st, world, SK_BOMB) {
        return None;
    }
    if skill_ready(st, world, SK_BOMB, now_ms) {
        return None;
    }
    let cd_left = skill_cd_left_secs(st, world, SK_BOMB, now_ms).max(1);
    let min_reserve = if st.map_id == 54 { 90 } else { 120 };
    if let Some(camp_left) = st.camp_timer_left_secs(now_ms) {
        if camp_left <= cd_left + min_reserve {
            return None;
        }
    }
    Some(cd_left)
}

/// True when ANY Map 57 Robot entity is already in `st.others` (INCLUDING `type_pk == 0` right as
/// they drop from the sky before turning hostile `type_pk == 5`), so Xayda triggers `sub=7` on the
/// exact drop tick — NEVER exploding 2s too early into empty air and NEVER waiting to get punched!
pub(crate) fn has_any_map57_robot_entity(st: &SessionState) -> bool {
    st.others.iter().any(|c| {
        c.char_id < 0
            && !c.is_die
            && c.hp > 0
            && !c.name.to_ascii_lowercase().contains("broly")
    })
}

/// True on Map 57 (`CAMP_LAST`) the instant ANY Robot entity appears in `st.others` (even `type_pk == 0`)
/// so Xayda starts charging `sub=7` immediately and detonates right as all 4 Robots turn `type_pk == 5`!
pub(crate) fn should_instant_bomb_map57(
    st: &SessionState,
    cfg: &WinDtConfig,
    bombed_map_done: u16,
    surrender_seen: bool,
    _map_entered_ms: i64,
    world: &SharedWorld,
    now_ms: i64,
) -> bool {
    st.map_id == CAMP_LAST
        && bombed_map_done != CAMP_LAST
        && !surrender_seen
        && can_xayda_bomb(st, cfg, world, now_ms)
        && has_any_map57_robot_entity(st)
}

pub(crate) fn find_bag_item_by_folded_name(
    st: &SessionState,
    world: &SharedWorld,
    needle: &str,
) -> Option<(i8, i16)> {
    for (i, slot) in st.bag.iter().enumerate() {
        let Some(it) = slot else { continue };
        if it.quantity <= 0 {
            continue;
        }
        let f = fold_vi(&world.item_name(it.template_id)).replace(' ', "");
        if f.contains(needle) {
            return Some((i as i8, it.template_id));
        }
    }
    None
}
