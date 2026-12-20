//! Xayda Self-Destruct (`SK_BOMB = 14`) 7-step boss-nuke state machine (`Maps 59 / 62 / 55 / 54 / 57`).
//! - Pre-selects `SK_BOMB` cleanly 1 tick before `skill_not_focus(7)` so server always ACKs `cmd=-45 sub=7`.
//! - Enforces `3.0s` attack-silence settle (`now_ms - last_hit_ms >= 3_000`) BEFORE `sub=7` (0ms delay on
//!   fresh boss rooms!) and a post-`sub=8` silent hold (`bomb_step = 7`) until caster dies (`hp=0`) or `5s`,
//!   eliminating attack/skill-switch races that caused 0-damage Bombs on TeaMobi servers.
//! - On Map `57` (Tầng 4 — Robot Vệ Sĩ): pre-stages at `(220,312)` and arms the exact tick Robots drop.
//! - Verifies real server ACK `st.bomb_charge_end_ms > 0` within `1.2s`; if rejected, aborts cleanly
//!   WITHOUT sending blind `sub=8`, WITHOUT setting `bombed_map_done`, and WITHOUT faking cooldown.

use crate::bot::dt_combat::DtCombatState;
use crate::bot::dt_combat_sel::{
    can_bomb_boss_map, can_xayda_bomb, find_camp_boss, find_skill_id, floor4_bomb_wait_secs,
    has_any_map57_robot_entity, has_skill_tpl, is_boss_bomb_map, is_camp_mob_alive,
    is_pre_boss_bomb_map, nearest_non_bulon_mob, pick_safe_heal_spot, skill_cd_left_secs,
    skill_dx, skill_mana_cost, skill_mp_ok, skill_ready,
};
use crate::bot::dt_config::{
    camp_map_name, camp_next_map, camp_stage, WinDtConfig, BULON_TPL, CAMP_LAST, SK_BOMB,
    SK_SHIELD, SK_TTNL,
};
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::{OtherCharState, SessionState};
use crate::world::shared::SharedWorld;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum InMapBombWait {
    ProceedBoss,
    ClearMobsFirst,
    HandledWait,
}

/// SSOT: true when Xayda already has Khiên active OR can cast `SK_SHIELD` at the Boss without
/// starving `SK_BOMB` (`50% KI`): `lv2..lv7` (`<=48% KI`) always leave `>=52% KI`, while `lv1`
/// (`51% KI`) requires a Bean or ready `SK_TTNL` to refill `>=50% KI` under Shield.
pub(crate) fn can_cast_bomb_shield(st: &SessionState, world: &SharedWorld, now_ms: i64) -> bool {
    if st.has_energy_shield(now_ms) {
        return true;
    }
    if !skill_ready(st, world, SK_SHIELD, now_ms) {
        return false;
    }
    let shield_mp = skill_mana_cost(st, world, SK_SHIELD);
    let bomb_mp = skill_mana_cost(st, world, SK_BOMB);
    let leaves_bomb_mp = st.mp.saturating_sub(shield_mp) >= bomb_mp;
    let can_refill_ki = st.find_bean_template_id(world).is_some()
        || (has_skill_tpl(st, world, SK_TTNL) && skill_ready(st, world, SK_TTNL, now_ms));
    leaves_bomb_mp || can_refill_ki
}

impl DtCombatState {
    /// Pre-boss-room Bomb CD & HP/KI top-up gate across all 5 boss approaches (`58->59`, `61->62`, `62->55`, `56->54`, `54->57`).
    /// Guarantees Xayda crosses every boss door with Bomb ready and `HP >= 85% / KI >= 90%` for a guaranteed one-shot!
    pub(crate) fn tick_pre_boss_bomb_gate(
        &mut self,
        st: &mut SessionState,
        cfg: &WinDtConfig,
        world: &SharedWorld,
        now_ms: i64,
        out: &mut Vec<Packet>,
        status_out: &mut String,
    ) -> bool {
        let Some(next_map) = camp_next_map(st.map_id) else {
            return false;
        };
        // Skip pre-boss Bomb CD wait ONLY if we ALREADY progressed PAST next_map (`stage < max_stage_reached`)
        // OR we ALREADY successfully bombed next_map this run (`bombed_maps_this_run.contains(&next_map)`)!
        if camp_stage(next_map) < self.max_stage_reached || self.bombed_maps_this_run.contains(&next_map) {
            if self.ttnl_charging {
                self.stop_ttnl(st, now_ms, out);
            }
            return false;
        }
        let next_name = camp_map_name(next_map);
        let floor_y = st
            .map_grid
            .as_ref()
            .map(|g| g.find_floor_y(&st.tile_types, st.cx, st.cy))
            .unwrap_or(st.cy);
        let airborne = st.cy < floor_y - 12;
        if let Some(cd_left) = floor4_bomb_wait_secs(st, cfg, world, now_ms) {
            if self.ttnl_charging && st.hp_percent() >= 95 && st.mp_percent() >= 95 {
                self.stop_ttnl(st, now_ms, out);
            } else if st.hp_percent() < 85 || st.mp_percent() < 90 {
                if airborne {
                    self.move_camp_to(st, st.cx, floor_y, false, false, now_ms, out);
                } else {
                    self.tick_ttnl_charge(st, world, now_ms, out);
                }
            }
            *status_out = format!("Chờ hồi Bom ({}s) trước khi vào {}...", cd_left, next_name);
            return true;
        }
        if is_pre_boss_bomb_map(st.map_id)
            && can_xayda_bomb(st, cfg, world, now_ms)
            && (st.hp_percent() < 85 || st.mp_percent() < 90)
        {
            if airborne {
                self.move_camp_to(st, st.cx, floor_y, false, false, now_ms, out);
            } else {
                self.tick_ttnl_charge(st, world, now_ms, out);
            }
            *status_out = format!(
                "Nạp đầy HP {}% / KI {}% trước khi vào Bom {}...",
                st.hp_percent(),
                st.mp_percent(),
                next_name
            );
            return true;
        }
        if self.ttnl_charging {
            self.stop_ttnl(st, now_ms, out);
        }
        false
    }

    /// Direct Xayda Self-Destruct (`SK_BOMB = 14`) wire cast:
    /// - `sub = 7`: arm / start charging bomb (server replies `cmd=-45 sub=7` with `short charge_ms`)
    /// - `sub = 8`: fallback detonate if server does not auto-detonate on timer.
    pub(crate) fn cast_bomb_sub(
        &mut self,
        st: &mut SessionState,
        world: &SharedWorld,
        sub: i8,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) {
        if let Some(sk_id) = find_skill_id(st, world, SK_BOMB) {
            if st.selected_skill_tpl != SK_BOMB as i16 {
                out.push(tx::select_skill(SK_BOMB as i16));
                st.selected_skill_tpl = SK_BOMB as i16;
            }
            out.push(tx::skill_not_focus(sub));
            if sub == 8 {
                st.skill_last_use_ms.insert(sk_id, now_ms);
            }
        }
    }

    pub(crate) fn start_bomb(&mut self, map_id: u16, now_ms: i64) {
        self.bomb_step = 1;
        self.bomb_map = map_id;
        self.bomb_step_ms = now_ms;
    }

    /// Map 59 (`Tường thành 3` — Trung Úy Trắng + 2 Bulons): start Bomb BEFORE punching Bulons so
    /// Xayda runs straight into the center of Trung Úy Trắng + both Bulons with 0 prior attacks!
    pub(crate) fn try_map59_early_bomb(
        &mut self,
        st: &SessionState,
        cfg: &WinDtConfig,
        has_boss: bool,
        world: &SharedWorld,
        now_ms: i64,
        status_out: &mut String,
    ) -> bool {
        if st.map_id != 59
            || !has_boss
            || self.bombed_map_done == 59
            || !can_bomb_boss_map(st, cfg, 59, world, now_ms)
            || (self.last_bomb_ms != 0 && now_ms - self.last_bomb_ms <= 10_000)
        {
            return false;
        }
        self.start_bomb(59, now_ms);
        *status_out = "Bom Boss Xayda tại Tường thành 3 (Trung Úy Trắng + 2 Bulon)!".into();
        true
    }

    /// In-map Bomb cooldown coordinator for Boss rooms (`59 / 62 / 55 / 54`):
    /// - If `SK_BOMB` is cooling down and regular non-Bulon mobs remain (e.g. Map `62` Trung Úy Xanh Lơ):
    ///   clear regular mobs FIRST while Bomb cools down (zero wasted time!).
    /// - Once regular mobs are cleared (or on Map `54` Ninja Áo Tím with 0 mobs): wait safely at farthest
    ///   floor edge from Boss until Bomb is off CD -> teleport straight to Boss -> Khiên -> 1-shot Bomb!
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn tick_in_map_boss_bomb_wait(
        &mut self,
        st: &mut SessionState,
        cfg: &WinDtConfig,
        boss: &OtherCharState,
        world: &SharedWorld,
        now_ms: i64,
        out: &mut Vec<Packet>,
        status_out: &mut String,
    ) -> InMapBombWait {
        if !matches!(st.map_id, 59 | 62 | 55 | 54)
            || !cfg.bomb_boss
            || st.gender != 2
            || self.bombed_map_done == st.map_id
            || !has_skill_tpl(st, world, SK_BOMB)
            || can_xayda_bomb(st, cfg, world, now_ms)
        {
            return InMapBombWait::ProceedBoss;
        }
        let cd_left = skill_cd_left_secs(st, world, SK_BOMB, now_ms);
        if cd_left <= 0 {
            return InMapBombWait::ProceedBoss;
        }
        let reserve = if st.map_id == 54 { 180 } else { 120 };
        if let Some(camp_left) = st.camp_timer_left_secs(now_ms) {
            if camp_left <= cd_left + reserve {
                return InMapBombWait::ProceedBoss;
            }
        }
        // On Map 62 / 59 / 55, clear regular non-Bulon mobs FIRST while Bomb cools down!
        if nearest_non_bulon_mob(st, &self.ghost_mobs, world, now_ms).is_some() {
            return InMapBombWait::ClearMobsFirst;
        }
        // Without TĐLT on Map 54 when Ninja is already within melee range, fight normally rather than walking into Ninja
        if st.map_id == 54 && !st.can_auto_play && (st.cx - boss.x).abs() <= 220 {
            return InMapBombWait::ProceedBoss;
        }
        let (safe_x, safe_y) = pick_safe_heal_spot(st, Some(boss), &self.ghost_mobs, world, now_ms);
        let too_close_to_boss = (st.cx - boss.x).abs() < 260;
        if too_close_to_boss || (st.cx - safe_x).abs() > 64 || (st.cy - safe_y).abs() > 64 {
            self.stop_ttnl(st, now_ms, out);
            self.move_camp_to(st, safe_x, safe_y, false, false, now_ms, out);
        } else if st.hp_percent() < 85 || st.mp_percent() < 90 {
            let floor_y = st
                .map_grid
                .as_ref()
                .map(|g| g.find_floor_y(&st.tile_types, st.cx, st.cy))
                .unwrap_or(st.cy);
            if st.cy < floor_y - 12 {
                self.move_camp_to(st, st.cx, floor_y, false, false, now_ms, out);
            } else {
                self.tick_ttnl_charge(st, world, now_ms, out);
            }
        } else if self.ttnl_charging {
            self.stop_ttnl(st, now_ms, out);
        }
        *status_out = format!("Chờ hồi Bom ({}s) để 1-hit {}...", cd_left, boss.name);
        InMapBombWait::HandledWait
    }

    /// Map 57 (`CAMP_LAST`) pre-drop staging: on first visit BEFORE Robots drop into `st.others`,
    /// hold at `(220, 312)` (or `(300, 312)` with Khiên ready!) with `SK_BOMB` pre-selected — do NOT
    /// burn Khiên early before Robots appear; Step 4 activates Khiên right as Robots drop!
    pub(crate) fn tick_map57_bomb_stage(
        &mut self,
        st: &mut SessionState,
        cfg: &WinDtConfig,
        surrender_seen: bool,
        world: &SharedWorld,
        now_ms: i64,
        out: &mut Vec<Packet>,
        status_out: &mut String,
    ) -> bool {
        if st.map_id != CAMP_LAST || surrender_seen {
            return false;
        }
        if has_any_map57_robot_entity(st) {
            if !can_xayda_bomb(st, cfg, world, now_ms) {
                self.bombed_maps_this_run.remove(&CAMP_LAST);
            }
            return false;
        }
        if self.bombed_maps_this_run.contains(&CAMP_LAST)
            || !can_xayda_bomb(st, cfg, world, now_ms)
            || now_ms - self.map_entered_ms >= 12_000
        {
            return false;
        }
        if find_skill_id(st, world, SK_BOMB).is_some() && st.selected_skill_tpl != SK_BOMB as i16 {
            out.push(tx::select_skill(SK_BOMB as i16));
            st.selected_skill_tpl = SK_BOMB as i16;
        }
        let stage_x: i16 = if can_cast_bomb_shield(st, world, now_ms) {
            300
        } else {
            220
        };
        if (st.cx - stage_x).abs() > 32 || (st.cy - 312).abs() > 36 {
            self.move_camp_to(st, stage_x, 312, false, true, now_ms, out);
        }
        *status_out = format!("Tầng 4: đón sẵn tại ({},312) — chờ Robot rơi để Bom 1 phát!", stage_x);
        true
    }

    pub(crate) fn tick_bomb_sequence(
        &mut self,
        st: &mut SessionState,
        world: &SharedWorld,
        now_ms: i64,
        out: &mut Vec<Packet>,
        status_out: &mut String,
    ) {
        if st.map_id != self.bomb_map || !is_boss_bomb_map(st.map_id) || now_ms - self.bomb_step_ms > 30_000 {
            self.bomb_step = 0;
            return;
        }
        let shield_available = can_cast_bomb_shield(st, world, now_ms);
        let min_hp = if shield_available { 65 } else { 80 };
        let boss_hp = find_camp_boss(st).map(|b| b.hp).unwrap_or(0);
        let hp_enough = st.hp_percent() >= min_hp || (boss_hp > 0 && st.hp >= boss_hp.saturating_mul(13) / 10);
        let mp_enough = skill_mp_ok(st, world, SK_BOMB);
        match self.bomb_step {
            1 => {
                // Pre-select SK_BOMB FIRST (NEVER burn Khiên at entrance door before teleporting to Boss!).
                if find_skill_id(st, world, SK_BOMB).is_some()
                    && st.selected_skill_tpl != SK_BOMB as i16
                {
                    out.push(tx::select_skill(SK_BOMB as i16));
                    st.selected_skill_tpl = SK_BOMB as i16;
                }
                self.bomb_step = 2;
                self.bomb_step_ms = now_ms;
                *status_out = "Bom Boss: chuẩn bị dịch chuyển thẳng tới Boss...".into();
            }
            2 => {
                if hp_enough && mp_enough {
                    self.bomb_step = 4;
                    self.bomb_step_ms = now_ms;
                    *status_out = "Bom Boss: dịch chuyển thẳng tới tâm Boss...".into();
                    return;
                }
                if !self.ttnl_charging && has_skill_tpl(st, world, SK_TTNL) && skill_ready(st, world, SK_TTNL, now_ms) {
                    self.tick_ttnl_charge(st, world, now_ms, out);
                    self.bomb_step = 3;
                    self.bomb_step_ms = now_ms;
                    *status_out = format!("Bom Boss: nạp HP {}% / KI {}%...", st.hp_percent(), st.mp_percent());
                    return;
                }
                if boss_hp > 0 && st.hp >= boss_hp && mp_enough {
                    self.bomb_step = 4;
                    self.bomb_step_ms = now_ms;
                    *status_out = "Bom Boss: máu đủ diệt Boss -> áp sát nổ ngay!".into();
                } else {
                    self.bomb_step = 0;
                    *status_out = "Bom Boss: TTNL đang hồi & máu/KI yếu -> lui hồi phục trước!".into();
                }
            }
            3 => {
                if (hp_enough && mp_enough) || now_ms - self.bomb_step_ms >= 15_000 {
                    self.stop_ttnl(st, now_ms, out);
                    if find_skill_id(st, world, SK_BOMB).is_some() && st.selected_skill_tpl != SK_BOMB as i16 {
                        out.push(tx::select_skill(SK_BOMB as i16));
                        st.selected_skill_tpl = SK_BOMB as i16;
                    }
                    self.bomb_step = 4;
                    self.bomb_step_ms = now_ms + 450; // 450ms settle after TTNL stop so server clears isCharge!
                } else if self.ttnl_charging {
                    self.tick_ttnl_charge(st, world, now_ms, out);
                } else {
                    self.bomb_step = 0;
                    *status_out = "Bom Boss: TTNL bị ngắt -> lui hồi máu an toàn!".into();
                    return;
                }
                *status_out = format!("Bom Boss: nạp HP {}% / KI {}%...", st.hp_percent(), st.mp_percent());
            }
            4 => {
                if now_ms < self.bomb_step_ms {
                    *status_out = "Bom Boss: chuẩn bị gồng Tự Phát Nổ...".into();
                    return;
                }
                // 4a. Teleport / step straight onto Boss / blast center FIRST!
                if st.map_id == CAMP_LAST {
                    let robots: Vec<(i16, i16)> = st
                        .others
                        .iter()
                        .filter(|c| {
                            c.char_id < 0
                                && !c.is_die
                                && c.hp > 0
                                && !c.name.to_ascii_lowercase().contains("broly")
                        })
                        .map(|c| (c.x, c.y))
                        .collect();
                    let (cx_avg, cy_avg) = if robots.is_empty() {
                        (300i16, 312i16)
                    } else {
                        let sx: i32 = robots.iter().map(|p| p.0 as i32).sum();
                        let sy: i32 = robots.iter().map(|p| p.1 as i32).sum();
                        ((sx / robots.len() as i32) as i16, (sy / robots.len() as i32) as i16)
                    };
                    let desired_x = if shield_available {
                        cx_avg
                    } else {
                        (cx_avg - 84).clamp(160, 1400)
                    };
                    let b_floor = st
                        .map_grid
                        .as_ref()
                        .map(|g| g.find_floor_y(&st.tile_types, desired_x, cy_avg))
                        .unwrap_or(312);
                    if ((st.cx - desired_x).abs() > 40 || (st.cy - b_floor).abs() > 48)
                        && now_ms - self.bomb_step_ms < 800
                    {
                        self.move_camp_to(st, desired_x, b_floor, false, true, now_ms, out);
                        *status_out = format!("Bom Tầng 4: dịch chuyển vào tâm ({},{})...", desired_x, b_floor);
                        return;
                    }
                } else if let Some(boss) = find_camp_boss(st) {
                    let target_x = if st.map_id == 59 {
                        let mut sum_x = boss.x as i32;
                        let mut cnt = 1i32;
                        for m in &st.mobs {
                            if m.template_id == BULON_TPL
                                && is_camp_mob_alive(m, &self.ghost_mobs, world, now_ms)
                                && (m.x - boss.x).abs() <= 280
                            {
                                sum_x += m.x as i32;
                                cnt += 1;
                            }
                        }
                        ((sum_x / cnt) as i16).clamp(boss.x.saturating_sub(120), boss.x.saturating_add(120))
                    } else {
                        boss.x
                    };
                    let b_floor = st
                        .map_grid
                        .as_ref()
                        .map(|g| g.find_floor_y(&st.tile_types, target_x, boss.y))
                        .unwrap_or(boss.y);
                    if (st.cx - target_x).abs() > 28 || (st.cy - b_floor).abs() > 48 {
                        self.move_camp_to(st, target_x, b_floor, false, true, now_ms, out);
                        if now_ms - self.bomb_step_ms < 4_000 {
                            *status_out = format!("Bom Boss: dịch chuyển thẳng tới {}...", boss.name);
                            return;
                        }
                    }
                }
                // 4b. NOW standing right on Boss: activate Khiên Năng Lượng (`SK_SHIELD = 19`) if ready & KI-safe!
                if !st.has_energy_shield(now_ms) && can_cast_bomb_shield(st, world, now_ms) {
                    self.cast_no_focus(st, world, SK_SHIELD, 9, now_ms, out);
                    self.bomb_step_ms = now_ms + 300; // 300ms settle so server registers Shield before SK_BOMB!
                    *status_out = "Bom Boss: bật Khiên tại tâm Boss -> chuẩn bị nổ...".into();
                    return;
                }
                // 4c. Post-Khiên lv1 KI recovery (if 51% Shield dropped KI to 49% < 50% Bomb requirement)
                if !skill_mp_ok(st, world, SK_BOMB) {
                    if let Some(bean_tpl) = st.find_bean_template_id(world) {
                        if now_ms - self.last_bean_ms >= 2_500 {
                            out.push(tx::use_item(0, 1, -1, bean_tpl));
                            self.last_bean_ms = now_ms;
                            self.bomb_step_ms = now_ms + 250;
                            *status_out = "Bom Boss: ăn Đậu nạp KI dưới Khiên rồi nổ...".into();
                            return;
                        }
                    }
                    if has_skill_tpl(st, world, SK_TTNL) && skill_ready(st, world, SK_TTNL, now_ms) {
                        self.tick_ttnl_charge(st, world, now_ms, out);
                        self.bomb_step = 3;
                        self.bomb_step_ms = now_ms;
                        *status_out = "Bom Boss: nạp nhanh KI dưới Khiên rồi nổ...".into();
                        return;
                    }
                }
                // Ensure SK_BOMB is cleanly selected right before sub=7
                if find_skill_id(st, world, SK_BOMB).is_some()
                    && st.selected_skill_tpl != SK_BOMB as i16
                {
                    out.push(tx::select_skill(SK_BOMB as i16));
                    st.selected_skill_tpl = SK_BOMB as i16;
                }
                // 4d. Pre-bomb attack-silence settle (3.0s since last attack_mob/attack_char; 0ms on fresh room!)
                const PRE_BOMB_ATTACK_SETTLE_MS: i64 = 3_000;
                if self.last_hit_ms > 0 && now_ms - self.last_hit_ms < PRE_BOMB_ATTACK_SETTLE_MS {
                    let left_ms = (self.last_hit_ms + PRE_BOMB_ATTACK_SETTLE_MS - now_ms).max(0);
                    *status_out = format!(
                        "Bom Boss: dừng đánh chờ sạch nhịp ({:.1}s) rồi nổ...",
                        left_ms as f64 / 1000.0
                    );
                    return;
                }
                self.bomb_step = 5;
                self.bomb_step_ms = now_ms;
                *status_out = "Bom Boss: bắt đầu gồng Tự Phát Nổ...".into();
            }
            5 => {
                st.bomb_charge_end_ms = 0;
                self.cast_bomb_sub(st, world, 7, now_ms, out);
                self.bomb_step = 6;
                self.bomb_step_ms = now_ms;
                *status_out = "Đang gồng Tự Phát Nổ (chờ server xác nhận)...".into();
            }
            6 => {
                if st.bomb_charge_end_ms == 0 {
                    if now_ms - self.bomb_step_ms >= 1_200 {
                        // Server rejected sub=7 (e.g. CD/KI/lag): abort cleanly WITHOUT fake cooldown or bombed_map_done!
                        st.selected_skill_tpl = -1;
                        self.bomb_step = 0;
                        self.last_bomb_ms = now_ms;
                        *status_out = "Bom chưa nhận gồng -> thử lại ngay...".into();
                    }
                    return;
                }
                // Record real cooldown + bombed_map_done IMMEDIATELY upon real server ACK (cmd=-45 sub=7)!
                // TeaMobi server auto-detonates after dur_ms and kills caster (hp=0) before sub=8 ever runs,
                // so recording CD here guarantees pre-boss gates always wait the real cooldown!
                if self.bombed_map_done != st.map_id || now_ms - self.last_bomb_ms > 10_000 {
                    if let Some(sk_id) = find_skill_id(st, world, SK_BOMB) {
                        st.skill_last_use_ms.insert(sk_id, now_ms);
                    }
                    self.bombed_map_done = st.map_id;
                    self.bombed_maps_this_run.insert(st.map_id);
                    self.last_bomb_ms = now_ms;
                }
                let deadline = st.bomb_charge_end_ms + 80;
                if now_ms < deadline {
                    let left_ms = (deadline - now_ms).max(0);
                    *status_out = format!("Đang gồng Bom Boss ({:.1}s)...", left_ms as f64 / 1000.0);
                    return;
                }
                // Smart blast-radius detonation: fire immediately once ANY boss is inside blast_r, or at +2.4s max!
                let blast_r = skill_dx(st, world, SK_BOMB).max(180);
                let any_boss_in_range = st.others.iter().any(|c| {
                    c.char_id < 0
                        && !c.is_die
                        && c.hp > 0
                        && (st.cx - c.x).abs() <= blast_r - 15
                        && (st.cy - c.y).abs() <= blast_r - 15
                });
                let hold_expired = now_ms >= deadline + 2_400;
                if any_boss_in_range || hold_expired {
                    self.cast_bomb_sub(st, world, 8, now_ms, out);
                    st.bomb_charge_end_ms = 0;
                    // Enter Step 7 (post-sub=8 silent hold): ZERO skill switches / attacks until server confirms death!
                    self.bomb_step = 7;
                    self.bomb_step_ms = now_ms;
                    self.bombed_map_done = st.map_id;
                    self.bombed_maps_this_run.insert(st.map_id);
                    self.last_bomb_ms = now_ms;
                    *status_out = "BÙM! Đã kích nổ Tự Phát Nổ — giữ nguyên chờ sát thương...".into();
                } else {
                    *status_out = "Bom đã gồng xong — canh Boss vào tầm nổ...".into();
                }
            }
            7 => {
                // Post-sub=8 silent hold (mirrors ModDoanhTrai.bombHoldTick): zero packets until hp==0/is_die or 5s!
                if now_ms - self.bomb_step_ms >= 5_000 {
                    st.selected_skill_tpl = -1;
                    self.bomb_step = 0;
                    *status_out = "Hết chờ nổ 5s -> tiếp tục đánh Boss...".into();
                } else {
                    *status_out = "BÙM! Đang giữ yên cho nổ hết sát thương...".into();
                }
            }
            _ => {
                self.bomb_step = 0;
            }
        }
    }
}
