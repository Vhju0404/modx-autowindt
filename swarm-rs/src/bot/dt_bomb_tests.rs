use std::path::Path;
use std::sync::Arc;

use crate::bot::combat::CombatEngine;
use crate::bot::dt_combat::DtCombatState;
use crate::bot::dt_combat_sel::{
    can_bomb_boss_map, is_boss_bomb_map, is_pre_boss_bomb_map, pick_ready_basic,
};
use crate::bot::dt_config::{WinDtConfig, BULON_TPL, SK_BOMB};
use crate::bot::dt_engine::WinDtEngine;
use crate::proto::codec::{Packet, Writer};
use crate::proto::rx;
use crate::state::{MobState, OtherCharState, ScreenPhase, SessionState};
use crate::world::graph::MapGraph;
use crate::world::shared::{SharedWorld, SkillMeta};
use crate::world::xmap::Navigator;

fn make_world_with_xayda_skills() -> Arc<SharedWorld> {
    let world = SharedWorld::load(Path::new("nonexistent"));
    if let Ok(mut m) = world.meta.write() {
        m.skills.insert(
            40,
            SkillMeta {
                skill_id: 40,
                template_id: 4,
                point: 7,
                name: "Đấm Galick".into(),
                skill_type: 1,
                mana_use_type: 0,
                mana_use: 10,
                cooldown_ms: 500,
                dx: 60,
                dy: 60,
                max_fight: 1,
                damage: 100,
            },
        );
        m.skills.insert(
            52,
            SkillMeta {
                skill_id: 52,
                template_id: 5,
                point: 6,
                name: "Antomic".into(),
                skill_type: 1,
                mana_use_type: 0,
                mana_use: 80,
                cooldown_ms: 1_000,
                dx: 220,
                dy: 100,
                max_fight: 1,
                damage: 180,
            },
        );
        m.skills.insert(
            98,
            SkillMeta {
                skill_id: 98,
                template_id: SK_BOMB,
                point: 1,
                name: "Tự phát nổ".into(),
                skill_type: 3,
                mana_use_type: 1,
                mana_use: 50,
                cooldown_ms: 120_000,
                dx: 200,
                dy: 200,
                max_fight: 5,
                damage: 100,
            },
        );
    }
    world
}

#[test]
fn pure_melee_never_falls_back_to_chuong_when_melee_is_on_cooldown() {
    let world = make_world_with_xayda_skills();
    let mut st = SessionState::default();
    st.gender = 2;
    st.hp = 82_000;
    st.hp_max = 82_000;
    st.mp = 15_000;
    st.mp_max = 15_000;
    st.skill_ids = vec![40, 52]; // Galick (4) + Antomic (5)

    // Galick ready -> must select Galick (4)
    assert_eq!(pick_ready_basic(&st, &world, 10_000), Some((40, 4)));

    // Galick on brief 500ms cooldown while Antomic is ready -> MUST return None (NEVER fire Antomic!)
    st.skill_last_use_ms.insert(40, 10_000);
    assert_eq!(
        pick_ready_basic(&st, &world, 10_200),
        None,
        "Must NEVER fall through to Chưởng (Antomic=5) when Galick is on brief cooldown!"
    );

    // Galick off cooldown -> selects Galick (4) again
    assert_eq!(pick_ready_basic(&st, &world, 10_650), Some((40, 4)));
}

#[test]
fn pre_bomb_settles_3s_after_last_attack_and_holds_silent_after_sub8_until_death() {
    let world = make_world_with_xayda_skills();
    let graph = MapGraph::nro_default();
    let mut nav = Navigator::default();
    let mut combat = CombatEngine::default();
    let mut eng = WinDtEngine::default();
    eng.config.enabled = true;
    eng.config.bomb_boss = true;

    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_id = 888;
    st.gender = 2;
    st.map_id = 55; // Trung Úy Thép — also enabled for 1-shot Bomb!
    st.cx = 900;
    st.cy = 384;
    st.hp = 82_000;
    st.hp_max = 82_000;
    st.mp = 15_000;
    st.mp_max = 15_000;
    st.skill_ids = vec![40, 52, 98];
    st.others.push(OtherCharState {
        char_id: -55,
        clan_id: -1,
        name: "Trung úy Thép".into(),
        gender: 0,
        type_pk: 5,
        c_flag: 0,
        hp: 20_000,
        max_hp: 20_000,
        x: 910,
        y: 384,
        is_die: false,
    });

    // Simulate an attack packet sent 500ms earlier at t=10_000
    eng.combat.last_hit_ms = 10_000;
    let mut out = Vec::new();
    let mut evs = Vec::new();

    // Ticks from 10_500..12_900 (< 3s since last_hit_ms=10_000): MUST hold still, send ZERO attacks & ZERO sub=7!
    for t in [10_500, 10_700, 11_000, 11_800, 12_500, 12_900] {
        out.clear();
        eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, t, &mut out, &mut evs);
        assert!(
            !out.iter().any(|p| p.cmd == 54 || p.cmd == -60),
            "Must send ZERO attack packets while waiting pre-bomb settle at t={}",
            t
        );
        assert!(
            !out.iter().any(|p| p.cmd == -45 && p.data == vec![7]),
            "Must hold sub=7 until >= 3.0s after last_hit_ms (failed at t={})",
            t
        );
    }

    // At t=13_000..13_200 (>= 3s since last_hit_ms=10_000): MUST cleanly fire sub=7!
    let mut sent_sub7 = false;
    for t in [13_000, 13_100, 13_200] {
        out.clear();
        eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, t, &mut out, &mut evs);
        if out.iter().any(|p| p.cmd == -45 && p.data == vec![7]) {
            sent_sub7 = true;
            break;
        }
    }
    assert!(sent_sub7, "Must transmit sub=7 cleanly once 3.0s attack settle finishes");
    assert_eq!(eng.combat.bomb_step, 6);

    // Server ACKs cmd=-45 sub=7 with dur=2_500ms at t=13_300 -> end=15_800
    let mut w = Writer::with_capacity(10);
    w.write_i8(7);
    w.write_i32(888);
    w.write_i16(98);
    w.write_i16(2_500);
    let _ = rx::handle_packet(&Packet { cmd: -45, data: w.into_bytes() }, &mut st, &world, 13_300);

    // Detonate at t=16_000 -> MUST send sub=8 AND enter bomb_step = 7 (silent hold)!
    out.clear();
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 16_000, &mut out, &mut evs);
    assert!(out.iter().any(|p| p.cmd == -45 && p.data == vec![8]), "Must send sub=8 detonate");
    assert_eq!(eng.combat.bomb_step, 7, "Must enter bomb_step = 7 post-sub=8 silent hold!");

    // On subsequent ticks BEFORE server sends hp=0 (16_100..20_500): ZERO select_skill, ZERO attack_char, ZERO move!
    for t in [16_100, 16_250, 17_000, 18_500, 20_500] {
        out.clear();
        eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, t, &mut out, &mut evs);
        assert!(
            out.is_empty(),
            "Post-sub=8 hold (bomb_step=7) must emit ZERO packets at t={}, got {:?}",
            t,
            out.iter().map(|p| p.cmd).collect::<Vec<_>>()
        );
    }

    // Server sends caster death (hp=0) -> cleanly exits bomb_step = 7 into death wait!
    st.hp = 0;
    st.is_die = true;
    out.clear();
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 20_600, &mut out, &mut evs);
    assert_eq!(eng.combat.bomb_step, 0, "Caster death must cleanly clear post-sub=8 hold");
}

#[test]
fn all_five_dt_bosses_enable_bomb_and_map59_centers_between_boss_and_bulons() {
    let world = make_world_with_xayda_skills();
    let graph = MapGraph::nro_default();
    let mut nav = Navigator::default();
    let mut combat = CombatEngine::default();
    let mut eng = WinDtEngine::default();
    eng.config.enabled = true;
    eng.config.bomb_boss = true;

    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.gender = 2;
    st.hp = 82_000;
    st.hp_max = 82_000;
    st.mp = 15_000;
    st.mp_max = 15_000;
    st.skill_ids = vec![40, 52, 98];

    for m in [59u16, 62, 55, 54, 57] {
        assert!(is_boss_bomb_map(m), "Boss map {} must be in is_boss_bomb_map", m);
        assert!(can_bomb_boss_map(&st, &eng.config, m, &world, 10_000), "Boss map {} must allow Bomb", m);
    }
    for pre in [58u16, 61, 62, 56, 54] {
        assert!(is_pre_boss_bomb_map(pre), "Pre-boss map {} must wait for Bomb CD", pre);
    }

    // Map 59 with Trung Úy Trắng + 2 alive Bulons: MUST trigger Bomb BEFORE punching Bulons (0 prior hits!)
    st.map_id = 59;
    st.cx = 860;
    st.cy = 384;
    st.can_auto_play = true;
    st.mobs.push(MobState {
        mob_id: 1, template_id: BULON_TPL, hp: 5_000, max_hp: 5_000,
        x: 780, y: 384, x_first: 780, y_first: 384, status: 5, level_boss: 0, is_boss: false, is_die: false,
    });
    st.mobs.push(MobState {
        mob_id: 2, template_id: BULON_TPL, hp: 5_000, max_hp: 5_000,
        x: 940, y: 384, x_first: 940, y_first: 384, status: 5, level_boss: 0, is_boss: false, is_die: false,
    });
    st.others.push(OtherCharState {
        char_id: -131, clan_id: -1, name: "Trung úy Trắng".into(), gender: 0, type_pk: 5, c_flag: 0,
        hp: 20_000, max_hp: 20_000, x: 860, y: 354, is_die: false,
    });

    let mut out = Vec::new();
    let mut evs = Vec::new();
    for t in [20_000, 20_100, 20_200, 20_300, 20_400, 20_500] {
        out.clear();
        eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, t, &mut out, &mut evs);
        assert!(
            !out.iter().any(|p| p.cmd == 54),
            "Map 59 with Bomb ready must NOT punch Bulons before bombing!"
        );
        if out.iter().any(|p| p.cmd == -45 && p.data == vec![7]) {
            break;
        }
    }
    assert_eq!(eng.combat.bomb_step, 6, "Map 59 must arm Bomb directly alongside Bulons + Trung úy Trắng");
    // Verify post-sub=8 hold timeout fallback (if server somehow didn't kill caster in 5s, cleanly recovers)
    let mut cs = DtCombatState::default();
    cs.bomb_map = 59;
    cs.bomb_step = 7;
    cs.bomb_step_ms = 50_000;
    let mut status = String::new();
    out.clear();
    cs.tick_bomb_sequence(&mut st, &world, 55_100, &mut out, &mut status);
    assert_eq!(cs.bomb_step, 0, "Post-sub=8 hold must recover cleanly after 5s timeout");
    let _ = WinDtConfig::default();
}

#[test]
fn unreachable_drop_under_platform_blacklists_immediately_and_pre_boss_ttnl_lands_on_floor_first() {
    let world = make_world_with_xayda_skills();
    if let Ok(mut m) = world.meta.write() {
        m.skills.insert(
            70,
            SkillMeta {
                skill_id: 70, template_id: 8, point: 7, name: "TTNL".into(), skill_type: 3,
                mana_use_type: 0, mana_use: 0, cooldown_ms: 15_000, dx: 0, dy: 0, max_fight: 1, damage: 0,
            },
        );
    }
    // 1) Map 58: platform floor at y=264 (tile row 11) with drop stuck underneath at (1633, 408)
    let tmw = 70u16;
    let tmh = 20u16;
    let grid = Arc::new(crate::world::shared::MapGrid { tmw, tmh, maps: vec![0; (tmw * tmh) as usize] });
    let mut types = vec![0i32; (tmw * tmh) as usize];
    for x in 0..tmw as usize {
        types[11 * tmw as usize + x] = crate::world::shared::T_TOP; // floor y = 11*24 = 264
    }
    let mut st = SessionState::default();
    st.map_id = 58;
    st.gender = 2;
    st.cx = 1633;
    st.cy = 264;
    st.hp = 82_000;
    st.hp_max = 82_000;
    st.mp = 15_000;
    st.mp_max = 15_000;
    st.can_auto_play = true;
    st.map_grid = Some(grid.clone());
    st.tile_types = types.clone();
    st.items.push(crate::state::ItemMapState {
        item_map_id: 13, template_id: 17, player_id: -1, x: 1633, y: 408,
    });
    let mut cs = DtCombatState::default();
    let mut gate = crate::bot::dt_gate::DtGateState::default();
    let cfg = WinDtConfig::default();
    let mut out = Vec::new();
    let mut status = String::new();
    let picked = cs.tick_camp_pickup(&mut st, &cfg, &mut gate, &world, 10_000, &mut out, &mut status);
    assert!(!picked, "Unreachable drop below platform (y=408 vs floor y=264) must NOT stall pickup!");
    assert!(cs.virtual_drops.contains(&13), "Unreachable drop #13 must be blacklisted in virtual_drops!");

    // 2) Map 61: hovering mid-air at y=120 above floor y=264 -> pre-boss TTNL gate must land on floor FIRST!
    st.map_id = 61;
    st.cx = 1184;
    st.cy = 120;
    st.hp = 50_000;
    st.skill_ids = vec![70, 98];
    let mut cfg2 = WinDtConfig::default();
    cfg2.bomb_boss = true;
    out.clear();
    assert!(cs.tick_pre_boss_bomb_gate(&mut st, &cfg2, &world, 20_000, &mut out, &mut status));
    assert!(!cs.ttnl_charging, "Must land on floor BEFORE sending TTNL sub=1 while hovering mid-air!");
    assert!(st.cy > 120, "Must descend toward floor y=264 before charging TTNL");
}

#[test]
fn shield_never_casts_on_non_boss_maps_or_dead_boss_rooms() {
    use crate::bot::dt_config::SK_SHIELD;

    let world = make_world_with_xayda_skills();
    if let Ok(mut m) = world.meta.write() {
        m.skills.insert(
            122,
            SkillMeta {
                skill_id: 122, template_id: SK_SHIELD, point: 2, name: "Khiên năng lượng".into(),
                skill_type: 3, mana_use_type: 1, mana_use: 48, cooldown_ms: 80_000,
                dx: 0, dy: 0, max_fight: 1, damage: 0,
            },
        );
    }
    let graph = MapGraph::nro_default();
    let mut nav = Navigator::default();
    let mut combat = CombatEngine::default();
    let mut eng = WinDtEngine::default();
    eng.config.enabled = true;
    eng.config.shield_hp_pct = 65;

    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.gender = 2;
    st.hp = 35_000; // 42% < shield_hp_pct(65%)
    st.hp_max = 82_000;
    st.mp = 15_000;
    st.mp_max = 15_000;
    st.skill_ids = vec![40, 122];

    // 1) Non-boss map (Map 58) with regular mob: MUST NOT cast SK_SHIELD (sub=9)!
    st.map_id = 58;
    st.cx = 400;
    st.cy = 336;
    st.mobs.push(MobState {
        mob_id: 1, template_id: 35, hp: 3_000, max_hp: 3_000,
        x: 410, y: 336, x_first: 410, y_first: 336, status: 5, level_boss: 0, is_boss: false, is_die: false,
    });
    let mut out = Vec::new();
    let mut evs = Vec::new();
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 10_000, &mut out, &mut evs);
    assert!(
        !out.iter().any(|p| p.cmd == -45 && p.data == vec![9]),
        "Must NEVER waste Khiên Năng Lượng on non-boss Map 58!"
    );

    // 2) Boss map (Map 62) AFTER boss is dead (others empty) with low HP (15%) entering smart heal: MUST NOT cast SK_SHIELD!
    st.map_id = 62;
    st.hp = 12_000;
    out.clear();
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 11_000, &mut out, &mut evs);
    out.clear();
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 11_500, &mut out, &mut evs);
    assert!(
        !out.iter().any(|p| p.cmd == -45 && p.data == vec![9]),
        "Must NEVER waste Khiên Năng Lượng during smart heal when no live Boss is present!"
    );
}

#[test]
fn boss_bomb_teleports_to_boss_first_then_casts_shield_and_bombs_cleanly() {
    use crate::bot::dt_config::SK_SHIELD;

    let world = make_world_with_xayda_skills();
    if let Ok(mut m) = world.meta.write() {
        m.skills.insert(
            122,
            SkillMeta {
                skill_id: 122, template_id: SK_SHIELD, point: 2, name: "Khiên năng lượng".into(),
                skill_type: 3, mana_use_type: 1, mana_use: 48, cooldown_ms: 80_000,
                dx: 0, dy: 0, max_fight: 1, damage: 0,
            },
        );
    }
    let graph = MapGraph::nro_default();
    let mut nav = Navigator::default();
    let mut combat = CombatEngine::default();
    let mut eng = WinDtEngine::default();
    eng.config.enabled = true;
    eng.config.bomb_boss = true;

    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_id = 900;
    st.gender = 2;
    st.map_id = 62;
    st.cx = 100; // Standing at entrance door, far from boss at x=1200!
    st.cy = 384;
    st.hp = 82_000;
    st.hp_max = 82_000;
    st.mp = 15_000;
    st.mp_max = 15_000;
    st.can_auto_play = true;
    st.skill_ids = vec![40, 98, 122];
    st.others.push(OtherCharState {
        char_id: -62, clan_id: -1, name: "Trung úy Xanh Lơ".into(), gender: 0, type_pk: 5, c_flag: 0,
        hp: 25_000, max_hp: 25_000, x: 1200, y: 384, is_die: false,
    });

    let mut out = Vec::new();
    let mut evs = Vec::new();
    let mut shield_x = -1i16;
    let mut sub7_sent = false;
    for step in 0..12 {
        let t = 20_000 + step * 200;
        out.clear();
        eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, t, &mut out, &mut evs);
        if out.iter().any(|p| p.cmd == -45 && p.data == vec![9]) {
            shield_x = st.cx;
            // Simulate TeaMobi server consuming 48% KI (leaving 52% >= 50% Bomb cost) + activating shield icon!
            st.mp = 7_800;
            st.item_times.insert(crate::bot::dt_config::ICON_SHIELD, (15, t));
        }
        if out.iter().any(|p| p.cmd == -45 && p.data == vec![7]) {
            sub7_sent = true;
            break;
        }
    }
    assert!(
        (shield_x - 1200).abs() <= 28,
        "Must teleport straight to Boss (x=1200) BEFORE casting Khiên, but cast Khiên at x={}",
        shield_x
    );
    assert!(sub7_sent, "Must immediately send sub=7 after Khiên lv2 leaves 52% KI (>= 50% Bomb cost)!");

    // Khiên lv1 (51% KI cost) with NO TTNL & NO Bean: must skip Khiên so KI stays >= 50% and Bomb NEVER fails!
    if let Ok(mut m) = world.meta.write() {
        m.skills.insert(
            121,
            SkillMeta {
                skill_id: 121, template_id: SK_SHIELD, point: 1, name: "Khiên năng lượng".into(),
                skill_type: 3, mana_use_type: 1, mana_use: 51, cooldown_ms: 75_000,
                dx: 0, dy: 0, max_fight: 1, damage: 0,
            },
        );
    }
    let mut eng2 = WinDtEngine::default();
    eng2.config.enabled = true;
    eng2.config.bomb_boss = true;
    let mut st2 = SessionState::default();
    st2.phase = ScreenPhase::InWorld;
    st2.gender = 2;
    st2.map_id = 55;
    st2.cx = 884;
    st2.cy = 312;
    st2.hp = 82_000;
    st2.hp_max = 82_000;
    st2.mp = 15_000;
    st2.mp_max = 15_000;
    st2.skill_ids = vec![40, 98, 121]; // Khiên lv1 (51% KI) + Bomb (50% KI), NO TTNL & NO Bean!
    st2.others.push(OtherCharState {
        char_id: -55, clan_id: -1, name: "Trung úy Thép".into(), gender: 0, type_pk: 5, c_flag: 0,
        hp: 21_000, max_hp: 21_000, x: 884, y: 312, is_die: false,
    });
    let mut lv1_sub7 = false;
    for step in 0..8 {
        out.clear();
        eng2.tick(&mut st2, &mut combat, &world, &graph, &mut nav, 50_000 + step * 150, &mut out, &mut evs);
        assert!(
            !out.iter().any(|p| p.cmd == -45 && p.data == vec![9]),
            "Khiên lv1 (51% KI) with no TTNL/Bean must NOT cast Khiên and drop KI to 49% (< 50% Bomb)!"
        );
        if out.iter().any(|p| p.cmd == -45 && p.data == vec![7]) {
            lv1_sub7 = true;
            break;
        }
    }
    assert!(lv1_sub7, "Must fire Bomb cleanly without stalling when Khiên lv1 cannot leave >=50% KI");
}

#[test]
fn map62_and_map54_wait_for_bomb_cd_and_clear_mobs_first_on_map62() {
    let world = make_world_with_xayda_skills();
    let graph = MapGraph::nro_default();
    let mut nav = Navigator::default();
    let mut combat = CombatEngine::default();
    let mut eng = WinDtEngine::default();
    eng.config.enabled = true;
    eng.config.bomb_boss = true;

    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.gender = 2;
    st.map_id = 62;
    st.cx = 400;
    st.cy = 384;
    st.hp = 82_000;
    st.hp_max = 82_000;
    st.mp = 15_000;
    st.mp_max = 15_000;
    st.can_auto_play = true;
    st.skill_ids = vec![40, 98];
    // Bomb just used 70s ago -> 50s CD still remaining!
    st.skill_last_use_ms.insert(98, 10_000);
    st.others.push(OtherCharState {
        char_id: -62, clan_id: -1, name: "Trung úy Xanh Lơ".into(), gender: 0, type_pk: 5, c_flag: 0,
        hp: 25_000, max_hp: 25_000, x: 1200, y: 384, is_die: false,
    });
    st.mobs.push(MobState {
        mob_id: 5, template_id: 35, hp: 3_000, max_hp: 3_000,
        x: 410, y: 384, x_first: 410, y_first: 384, status: 5, level_boss: 0, is_boss: false, is_die: false,
    });

    // 1) Map 62 while Bomb is on CD and regular mobs exist (even at 50% HP < shield_hp_pct=65%):
    // MUST clear mobs FIRST (cmd=54), NOT punch boss (cmd=-60) AND NOT burn Khiên (cmd=-45 sub=9)!
    eng.config.shield_hp_pct = 65;
    st.hp = 45_000;
    st.skill_ids = vec![40, 98, 134];
    let mut out = Vec::new();
    let mut evs = Vec::new();
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 80_000, &mut out, &mut evs);
    assert!(out.iter().any(|p| p.cmd == 54), "Map 62 on Bomb CD must clear regular mobs first!");
    assert!(!out.iter().any(|p| p.cmd == -60), "Map 62 on Bomb CD must NOT punch Trung úy Xanh Lơ!");
    assert!(!out.iter().any(|p| p.cmd == -45 && p.data.first() == Some(&9)), "Must NOT burn Khiên while clearing Map 62 mobs on Bomb CD!");

    // 1b) Map 62 with Bomb READY at entrance door (x=400 vs boss x=1200) and HP < shield_hp_pct:
    // MUST NOT burn Khiên at the door before teleporting onto Boss!
    st.skill_last_use_ms.clear();
    st.mobs.clear();
    out.clear();
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 82_000, &mut out, &mut evs);
    assert!(
        !out.iter().any(|p| p.cmd == -45 && p.data.first() == Some(&9)),
        "Must NOT burn Khiên at Map 62 entrance door before teleporting onto Boss!"
    );
    assert_eq!(eng.combat.bomb_step, 1, "Must enter Bomb sequence instead of burning defensive Khiên at entrance!");
    eng.combat.bomb_step = 0;
    st.skill_last_use_ms.insert(98, 10_000);
    st.hp = 82_000;

    // 2) Map 62 once regular mobs are cleared while Bomb still on CD: MUST wait safely for Bomb CD!
    st.mobs.clear();
    out.clear();
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 85_000, &mut out, &mut evs);
    assert!(
        eng.status_text.contains("Chờ hồi Bom"),
        "Map 62 with 0 mobs & Bomb on CD must wait safely for Bomb, got: {}",
        eng.status_text
    );
    assert!(!out.iter().any(|p| p.cmd == -60), "Must NOT punch boss while waiting for Bomb CD on Map 62!");

    // 3) Map 54 (Ninja Áo Tím) while Bomb is on CD: MUST wait safely at far edge ("Chờ hồi Bom") without punching!
    st.map_id = 54;
    st.cx = 1200;
    st.cy = 312;
    st.others = vec![OtherCharState {
        char_id: -54, clan_id: -1, name: "Ninja Áo Tím".into(), gender: 0, type_pk: 5, c_flag: 0,
        hp: 22_000, max_hp: 22_000, x: 1180, y: 312, is_die: false,
    }];
    out.clear();
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 90_000, &mut out, &mut evs);
    assert!(
        eng.status_text.contains("Chờ hồi Bom"),
        "Map 54 on Bomb CD must wait safely at opposite edge for Bomb, got: {}",
        eng.status_text
    );
    assert!(!out.iter().any(|p| p.cmd == -60), "Must NOT punch Ninja while waiting for Bomb CD!");
    assert!(st.cx < 400, "Must blink to safe opposite edge away from Ninja at x=1180, got cx={}", st.cx);

    // 4) Frontier bug check: reaching Map 62 (max_stage=6) WITHOUT bombing 62 must STILL wait at Map 61!
    let mut cs = DtCombatState::default();
    cs.max_stage_reached = 6; // entered 62, but 62 is NOT in bombed_maps_this_run!
    st.map_id = 61;
    st.others.clear();
    let mut status = String::new();
    out.clear();
    assert!(
        cs.tick_pre_boss_bomb_gate(&mut st, &eng.config, &world, 95_000, &mut out, &mut status),
        "Must STILL wait at Map 61 when Map 62 has NOT been bombed yet!"
    );
}
