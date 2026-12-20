use std::path::Path;
use std::sync::Arc;

use crate::bot::combat::CombatEngine;
use crate::bot::dt_combine::{choose_combine_menu_index, safe_tier_for_bag};
use crate::bot::dt_combat::is_wanted_camp_drop;
use crate::bot::dt_config::{
    camp_next_map, camp_prev_map, camp_stage, dt_day_key_from_unix_secs, gear_option_sig,
    BULON_TPL, CAMP_LAST, GATE_MAP, GATE_NPC, ICON_SHIELD, SK_BOMB, SK_SHIELD,
};
use crate::bot::dt_engine::WinDtEngine;
use crate::bot::dt_gate::{normalize_dt_text, parse_gem_cost, parse_minutes_left};
use crate::state::{
    ItemOption, ItemSlot, MenuState, MobState, NpcState, OtherCharState, ScreenPhase, SessionState,
};
use crate::world::graph::MapGraph;
use crate::world::shared::{ItemTemplateMeta, SharedWorld, SkillMeta};
use crate::world::xmap::Navigator;

fn make_world() -> Arc<SharedWorld> {
    let w = SharedWorld::load(Path::new("."));
    if let Ok(mut m) = w.meta.write() {
        m.option_names.insert(0, "Tấn công+#".into());
        m.option_names.insert(102, "# sao pha lê".into());
        m.items.insert(
            0,
            ItemTemplateMeta { id: 0, item_type: 0, gender: 2, name: "Áo Xayda".into(), str_require: 0 },
        );
        m.items.insert(
            20,
            ItemTemplateMeta { id: 20, item_type: 12, gender: 3, name: "Ngọc rồng 7 sao".into(), str_require: 0 },
        );
        m.items.insert(
            189,
            ItemTemplateMeta { id: 189, item_type: 9, gender: 3, name: "Vàng".into(), str_require: 0 },
        );
        m.items.insert(
            190,
            ItemTemplateMeta { id: 190, item_type: 9, gender: 3, name: "Vàng".into(), str_require: 0 },
        );
        for (sid, tpl, dx, cd) in [
            (10, 0, 60, 400),   // Đấm
            (11, 1, 200, 1000), // Kamejoko (Chưởng)
            (12, 19, 0, 30000), // Khiên năng lượng
            (13, 14, 0, 60000), // Bom Xayda
            (14, 23, 160, 15000), // Trói
        ] {
            m.skills.insert(
                sid,
                SkillMeta {
                    skill_id: sid,
                    template_id: tpl,
                    point: 1,
                    name: format!("Sk{}", tpl),
                    skill_type: 1,
                    mana_use_type: 0,
                    mana_use: 10,
                    cooldown_ms: cd,
                    dx,
                    dy: 100,
                    max_fight: 1,
                    damage: 100,
                },
            );
        }
    }
    w
}

#[test]
fn dt_day_reset_at_4am_and_camp_order_topology() {
    // 2026-12-18 03:30 UTC+7 = still 2026-12-17 DT day
    // 2026-12-18 00:00 UTC = 1797552000; 03:30 UTC+7 = 2026-12-17 20:30 UTC = 1797539400
    let before_4am = dt_day_key_from_unix_secs(1797539400, 7 * 3600);
    let after_4am = dt_day_key_from_unix_secs(1797543000, 7 * 3600); // 04:30 UTC+7
    assert_ne!(before_4am, after_4am);
    assert_eq!(camp_stage(53), 1);
    assert_eq!(camp_stage(62), 6);
    assert_eq!(camp_stage(55), 7);
    assert_eq!(camp_stage(54), 9);
    assert_eq!(camp_stage(57), 10);
    assert_eq!(camp_next_map(53), Some(58));
    assert_eq!(camp_next_map(54), Some(57));
    assert_eq!(camp_next_map(57), None);
    assert_eq!(camp_prev_map(57), Some(54));

    let g = MapGraph::nro_default();
    let route = g.find_path(53, 57, -1, &std::collections::HashMap::new(), 0).expect("route 53 -> 57 exists");
    assert_eq!(route.len(), 9);
}

#[test]
fn mod_dt_fix_text_normalization_and_parsers() {
    let norm = normalize_dt_text("Doanh trại Độc Nhãn đang quá đông, vui lòng thử lại!");
    assert!(norm.starts_with("Doanh trại đã đầy:"));
    assert_eq!(parse_gem_cost("vaongay5ngocxanh"), Some(5));
    assert_eq!(parse_minutes_left("thoigianconlaila27phut"), Some(27));
}

#[test]
fn helper_enforces_sd_300_and_gem_5_and_reports_running_on_thamgia() {
    let world = make_world();
    let graph = MapGraph::nro_default();
    let mut nav = Navigator::default();
    let mut combat = CombatEngine::default();
    let mut eng = WinDtEngine::default();
    eng.config.enabled = true;
    eng.config.role = "sub".into();
    eng.config.camp_go = "3|1001|MainAcc|open".into();

    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_name = "SubAcc".into();
    st.map_id = GATE_MAP;
    st.zone_id = 3;
    st.cx = 1440;
    st.cy = 336;
    st.hp = 1000;
    st.hp_max = 1000;
    st.dam_goc = 200; // < 300!
    st.luong = 10;
    st.npcs.push(NpcState { template_id: GATE_NPC, status: 0, x: 1462, y: 336 });
    st.others.push(OtherCharState {
        char_id: 1001,
        clan_id: 77,
        name: "MainAcc".into(),
        gender: 2,
        type_pk: 0,
        c_flag: 0,
        hp: 5000,
        max_hp: 5000,
        x: 1450,
        y: 336,
        is_die: false,
    });

    let mut out = Vec::new();
    let mut evs = Vec::new();
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 5_000, &mut out, &mut evs);
    assert!(eng.gate.dt_open.starts_with("fail|sức đánh gốc 200"));

    // Now bump SĐ gốc >= 300 and verify NPC 25 `"Tham gia"` triggers `"running"`
    st.dam_goc = 350;
    eng.gate.dt_open.clear();
    eng.gate.helper_near_since_ms = 1_000;
    st.menu = Some(MenuState {
        npc_id: GATE_NPC as i16,
        chat: "Lính canh".into(),
        options: vec!["Tham gia".into(), "Từ chối".into()],
        sub_options: vec![],
        is_magic_tree: false,
        use_cmd22: false,
    });
    out.clear();
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 6_000, &mut out, &mut evs);
    assert_eq!(eng.gate.dt_open, "running");
}

#[test]
fn map55_thep_uses_only_chuong_and_map54_waits_shield_before_floor4() {
    let world = make_world();
    let graph = MapGraph::nro_default();
    let mut nav = Navigator::default();
    let mut combat = CombatEngine::default();
    let mut eng = WinDtEngine::default();
    eng.config.enabled = true;
    eng.config.wait_shield_t4 = true;

    // 1. Map 55 Trung Úy Thép -> selects Chưởng (tpl=1), NEVER melee (tpl=0)
    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_name = "MainTD".into();
    st.map_id = 55;
    st.cx = 300;
    st.cy = 336;
    st.hp = 10_000;
    st.hp_max = 10_000;
    st.mp = 5_000;
    st.mp_max = 5_000;
    st.skill_ids = vec![10, 11]; // Đấm (0) + Kamejoko (1)
    st.others.push(OtherCharState {
        char_id: -55,
        clan_id: -1,
        name: "Trung Úy Thép".into(),
        gender: 0,
        type_pk: 5,
        c_flag: 0,
        hp: 200_000,
        max_hp: 200_000,
        x: 450,
        y: 336,
        is_die: false,
    });
    let mut out = Vec::new();
    let mut evs = Vec::new();
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 5_000, &mut out, &mut evs);
    assert_eq!(st.selected_skill_tpl, 1, "Must select Chưởng on Trung Úy Thép");
    assert!(out.iter().any(|p| p.cmd == -60), "Must attack boss via cmd=-60");

    // 2. Map 54 cleared, Shield 19 on cooldown -> MUST hold in Map 54, NOT navigate to Map 57!
    st.map_id = 54;
    st.others.clear();
    st.mobs.clear();
    st.skill_ids = vec![10, 12]; // Đấm + Shield (19, 30s cd)
    st.skill_last_use_ms.insert(12, 4_000);
    out.clear();
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 10_000, &mut out, &mut evs);
    assert!(nav.target_map.is_none(), "Must wait for Shield CD before entering Floor 4 (Map 57)");
    assert!(eng.status_text.contains("Khiên"));

    // 3. Shield icon 3784 active -> now allowed to navigate 54 -> 57!
    st.item_times.insert(ICON_SHIELD, (30, 10_000));
    out.clear();
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 11_000, &mut out, &mut evs);
    assert_eq!(nav.target_map, Some(CAMP_LAST));
}

#[test]
fn map54_invisible_ninja_triggers_bomb_for_xayda_or_capsule_for_others() {
    let world = make_world();
    let graph = MapGraph::nro_default();
    let mut nav = Navigator::default();
    let mut combat = CombatEngine::default();
    let mut eng = WinDtEngine::default();
    eng.config.enabled = true;
    eng.config.bomb_boss = true;

    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_name = "MainXD".into();
    st.gender = 2;
    st.map_id = 54;
    st.hp = 9000;
    st.hp_max = 10000;
    st.mp = 5000;
    st.mp_max = 5000;
    st.skill_ids = vec![10, 13]; // Đấm + Bomb 14
    st.pending_info_queue.push("Chưa hạ hết đối thủ!".into());

    let mut out = Vec::new();
    let mut evs = Vec::new();
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 5_000, &mut out, &mut evs);
    assert_eq!(eng.combat.bomb_step, 1, "Xayda bomber must initiate Bomb sequence on Map 54 ninja stuck");
    assert_eq!(eng.combat.bomb_map, 54);
    assert!(SK_BOMB == 14 && SK_SHIELD == 19 && BULON_TPL == 22);

    // Non-bomber -> sets retreat_capsule = true
    eng.config.bomb_boss = false;
    eng.combat.bomb_step = 0;
    st.pending_info_queue.push("Chưa hạ hết đối thủ!".into());
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 6_000, &mut out, &mut evs);
    assert!(eng.combat.retreat_capsule);
}

#[test]
fn bulon_prioritized_before_boss_and_drop_filters_gold_on_map55() {
    let world = make_world();
    assert!(!is_wanted_camp_drop(190, 55, false, &world));
    assert!(!is_wanted_camp_drop(189, 53, false, &world));
    assert!(is_wanted_camp_drop(190, 53, false, &world));
    assert!(is_wanted_camp_drop(20, 55, true, &world));
    assert!(!is_wanted_camp_drop(0, 55, true, &world));

    let graph = MapGraph::nro_default();
    let mut nav = Navigator::default();
    let mut combat = CombatEngine::default();
    let mut eng = WinDtEngine::default();
    eng.config.enabled = true;

    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_name = "Runner".into();
    st.map_id = 59;
    st.cx = 400;
    st.cy = 336;
    st.hp = 10_000;
    st.hp_max = 10_000;
    st.mp = 5_000;
    st.mp_max = 5_000;
    st.skill_ids = vec![10];
    st.mobs.push(MobState {
        mob_id: 3,
        template_id: BULON_TPL,
        hp: 5000,
        max_hp: 5000,
        x: 410,
        y: 336,
        x_first: 410,
        y_first: 336,
        status: 5,
        level_boss: 0,
        is_boss: false,
        is_die: false,
    });
    st.others.push(OtherCharState {
        char_id: -59,
        clan_id: -1,
        name: "Trung Úy Trắng".into(),
        gender: 0,
        type_pk: 5,
        c_flag: 0,
        hp: 100_000,
        max_hp: 100_000,
        x: 420,
        y: 336,
        is_die: false,
    });
    let mut out = Vec::new();
    let mut evs = Vec::new();
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 5_000, &mut out, &mut evs);
    assert!(out.iter().any(|p| p.cmd == 54), "Bulon must be attacked (cmd=54) before boss");
    assert!(!out.iter().any(|p| p.cmd == -60), "Must not attack boss while Bulon is alive");
}

#[test]
fn combine_multiplier_and_anti_overflow_and_gear_signature() {
    let world = make_world();
    let opts = vec![
        "Nhập 1 lần (x1)".into(),
        "Nhập 10 lần (x10)".into(),
        "Nhập 100 lần (x100)".into(),
        "Từ chối".into(),
    ];
    // 80 balls -> max affordable is x10 (70 <= 80, 700 > 80)
    assert_eq!(choose_combine_menu_index(&opts, true, 80), Some(1));
    // 700 balls -> max affordable is x100
    assert_eq!(choose_combine_menu_index(&opts, true, 700), Some(2));

    // Overflow guard: 7* has 700 (would produce 100 6*), 6* already has 950 -> 950+100 > 999 -> must fuse 6* first!
    let bag = [0, 0, 0, 0, 0, 950, 700];
    assert_eq!(safe_tier_for_bag(&bag, 7, &[7, 6, 5, 4, 3, 2]), Some(6));

    // Gear signature determinism
    let it = ItemSlot {
        template_id: 0,
        quantity: 1,
        index_ui: 0,
        options: vec![
            ItemOption { id: 102, param: 3 },
            ItemOption { id: 0, param: 500 },
        ],
    };
    let s1 = gear_option_sig(&it, &world);
    let mut it2 = it.clone();
    it2.options.reverse();
    let s2 = gear_option_sig(&it2, &world);
    assert_eq!(s1, s2, "Option signature must be order-independent");
    assert!(!s1.is_empty());
}

#[test]
fn camp_combat_uses_bounded_walk_without_tdlt_and_skips_ghost_mob_after_resync() {
    let world = make_world();
    let graph = MapGraph::nro_default();
    let mut nav = Navigator::default();
    let mut combat = CombatEngine::default();
    let mut eng = WinDtEngine::default();
    eng.config.enabled = true;

    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_name = "MainXD".into();
    st.gender = 2;
    st.map_id = 53;
    st.cx = 120;
    st.cy = 384;
    st.hp = 140_000;
    st.hp_max = 140_000;
    st.mp = 18_000;
    st.mp_max = 18_000;
    st.can_auto_play = false; // NO TĐLT!
    st.skill_ids = vec![10];
    st.mobs.push(MobState {
        mob_id: 6,
        template_id: 34,
        hp: 1,
        max_hp: 8914,
        x: 1332,
        y: 384,
        x_first: 1332,
        y_first: 384,
        status: 5,
        level_boss: 0,
        is_boss: false,
        is_die: false,
    });

    // 1. Without TĐLT, first tick MUST step <= 96px (NEVER teleport 1188px to x=1308!)
    let mut out = Vec::new();
    let mut evs = Vec::new();
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 1_000, &mut out, &mut evs);
    assert!(st.cx <= 216, "Must step <= 96px without TĐLT, got cx={}", st.cx);
    assert!(out.iter().any(|p| p.cmd == -7), "Must emit bounded char_move");
    assert!(!out.iter().any(|p| p.cmd == 54), "Must NOT attack from 1100px away");

    // 2. Place right next to stuck 1-HP ghost mob and fire 0-damage hits across 14s ->
    //    Stage 1 resync at ~6s, Stage 2 marks 30s campGhost at ~13s so bot advances to Map 58!
    st.cx = 1310;
    st.cy = 384;
    let mut t = 2_000i64;
    for _ in 0..35 {
        out.clear();
        eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, t, &mut out, &mut evs);
        t += 500;
        if eng.combat.ghost_mobs.contains_key(&6) {
            break;
        }
    }
    assert!(eng.combat.ghost_mobs.contains_key(&6), "Must mark stuck 1-HP camp mob as 30s campGhost after resync");
    out.clear();
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, t, &mut out, &mut evs);
    assert_eq!(nav.target_map, Some(58), "After marking only remaining ghost mob, must advance 53 -> 58");
}

#[test]
fn ttnl_smart_heal_picks_edge_away_from_mobs_sends_1_2_3_and_live_camp_rejoin_skips_sub_and_shop() {
    let world = make_world();
    if let Ok(mut m) = world.meta.write() {
        m.skills.insert(
            15,
            SkillMeta {
                skill_id: 15,
                template_id: 8, // TTNL
                point: 1,
                name: "TTNL".into(),
                skill_type: 3,
                mana_use_type: 1,
                mana_use: 10,
                cooldown_ms: 5000,
                dx: 0,
                dy: 0,
                max_fight: 1,
                damage: 10,
            },
        );
    }
    let graph = MapGraph::nro_default();
    let mut nav = Navigator::default();
    let mut combat = CombatEngine::default();
    let mut eng = WinDtEngine::default();
    eng.config.enabled = true;
    eng.config.heal_enabled = true;
    eng.config.buy_capsule = true;
    eng.config.camp_peer = "2002|SubAcc".into();

    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_name = "MainXD".into();
    st.gender = 2;
    st.clan_id = 77;
    st.clan_curr_member = 5;
    st.map_id = 53;
    st.cx = 300;
    st.cy = 384;
    st.hp = 20_000;
    st.hp_max = 100_000; // 20% HP -> trigger heal
    st.mp = 5_000;
    st.mp_max = 10_000;
    st.can_auto_play = true; // blink to edge immediately for TTNL protocol test
    st.skill_ids = vec![10, 15];
    st.mobs.push(MobState {
        mob_id: 0,
        template_id: 34,
        hp: 8000,
        max_hp: 8914,
        x: 320,
        y: 384,
        x_first: 320,
        y_first: 384,
        status: 5,
        level_boss: 0,
        is_boss: false,
        is_die: false,
    });

    let mut out = Vec::new();
    let mut evs = Vec::new();
    // Tick 1: chooses far right edge (away from mob at x=320)
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 5_000, &mut out, &mut evs);
    assert!(eng.combat.healing_edge);
    assert!(eng.combat.heal_x > 900, "Must pick right edge away from mob at x=320, got {}", eng.combat.heal_x);

    // Tick 2: starts TTNL -> sends cmd=-45 sub=1
    out.clear();
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 5_500, &mut out, &mut evs);
    assert!(out.iter().any(|p| p.cmd == -45 && p.data == vec![1]), "Must send TTNL start (sub=1)");
    assert!(eng.combat.ttnl_charging && st.is_charge);

    // Tick 3 (+1.1s): sends TTNL keep-alive -> cmd=-45 sub=2
    st.hp = 55_000;
    out.clear();
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 6_600, &mut out, &mut evs);
    assert!(out.iter().any(|p| p.cmd == -45 && p.data == vec![2]), "Must send TTNL tick (sub=2)");

    // Tick 4: healed to 96% HP -> sends TTNL stop -> cmd=-45 sub=3
    st.hp = 96_000;
    st.mp = 9_000;
    out.clear();
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 7_200, &mut out, &mut evs);
    assert!(out.iter().any(|p| p.cmd == -45 && p.data == vec![3]), "Must send TTNL stop (sub=3)");
    assert!(!eng.combat.healing_edge && !eng.combat.ttnl_charging);

    // Live camp rejoin test: died and returned to map 23 with camp_end_ms still active ->
    // MUST NOT buy capsule AND MUST NOT set dt_go=true (don't wake sub!)
    st.map_id = 23;
    st.luong_khoa = 18;
    eng.gate.camp_end_ms = 600_000;
    out.clear();
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 10_000, &mut out, &mut evs);
    assert_eq!(eng.fsm_state, "GATE", "Must rejoin live camp directly without BUY_CAP detour");
    assert!(!eng.gate.dt_go, "Must NOT wake sub when rejoining an already-live camp");

    // Fresh start (no open camp, now_ms=1000, last_cap_buy_ms=0, 0 capsules, >=3 ruby) -> MUST buy capsule immediately!
    eng.gate.camp_end_ms = 0;
    out.clear();
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 1_000, &mut out, &mut evs);
    assert_eq!(eng.fsm_state, "BUY_CAP", "Must buy Capsule immediately at t=1s when last_cap_buy_ms==0");
}

#[test]
fn camp_combat_climbs_to_flying_mob_khong_tac_instead_of_snapping_to_floor() {
    use crate::world::shared::MapGrid;
    let world = make_world();
    let graph = MapGraph::nro_default();
    let mut nav = Navigator::default();
    let mut combat = CombatEngine::default();
    let mut eng = WinDtEngine::default();
    eng.config.enabled = true;

    // Map 58 grid: 60x20 tiles (1440x480px), solid floor at row 16 (y=384)
    let tmw = 60u16;
    let tmh = 20u16;
    let mut maps = vec![0u8; (tmw as usize) * (tmh as usize)];
    let mut tile_types = vec![0i32; (tmw as usize) * (tmh as usize)];
    for x in 0..tmw as usize {
        maps[16 * (tmw as usize) + x] = 1;
        tile_types[16 * (tmw as usize) + x] = 2; // T_TOP floor at y=384
    }

    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_name = "MainXD".into();
    st.gender = 2;
    st.map_id = 58;
    st.cx = 376;
    st.cy = 384; // standing on floor below Không tặc
    st.hp = 140_000;
    st.hp_max = 140_000;
    st.mp = 18_000;
    st.mp_max = 18_000;
    st.can_auto_play = false;
    st.map_grid = Some(Arc::new(MapGrid { tmw, tmh, maps }));
    st.tile_types = tile_types;
    st.skill_ids = vec![10]; // melee punch
    st.mobs.push(MobState {
        mob_id: 7,
        template_id: 31, // Không tặc flying at y=192
        hp: 3000,
        max_hp: 3000,
        x: 396,
        y: 192,
        x_first: 396,
        y_first: 192,
        status: 5,
        level_boss: 0,
        is_boss: false,
        is_die: false,
    });

    let mut out = Vec::new();
    let mut evs = Vec::new();
    let mut attacked = false;
    let mut t = 1_000i64;
    for _ in 0..20 {
        out.clear();
        eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, t, &mut out, &mut evs);
        if out.iter().any(|p| p.cmd == 54) {
            attacked = true;
            break;
        }
        t += 250;
    }
    assert!(st.cy < 220, "Must climb up to Không tặc y=192 instead of snapping to floor 384, got cy={}", st.cy);
    assert!(attacked, "Must attack flying Không tặc once climbed within <=18px vertical range");
}

#[test]
fn bulon_two_phase_weakens_both_before_finishing_for_trung_uy_trang() {
    use crate::bot::dt_combat_sel::pick_bulon_target;
    let world = make_world();
    let ghosts = std::collections::HashMap::new();
    let mut st = SessionState::default();
    st.cx = 800;
    st.cy = 384;
    st.mobs.push(MobState {
        mob_id: 13,
        template_id: BULON_TPL,
        hp: 9264,
        max_hp: 9264,
        x: 804,
        y: 384,
        x_first: 804,
        y_first: 384,
        status: 5,
        level_boss: 0,
        is_boss: false,
        is_die: false,
    });
    st.mobs.push(MobState {
        mob_id: 14,
        template_id: BULON_TPL,
        hp: 9264,
        max_hp: 9264,
        x: 924,
        y: 384,
        x_first: 924,
        y_first: 384,
        status: 5,
        level_boss: 0,
        is_boss: false,
        is_die: false,
    });

    // Phase 1a: both at 100% HP -> picks nearest (id=13), stays on 13 at 6000 HP (no ping-pong!)
    let (m1, weak1) = pick_bulon_target(&st, true, &ghosts, &world, 1000).unwrap();
    assert_eq!(m1.mob_id, 13);
    assert!(weak1);
    st.mobs[0].hp = 6000;
    let (m1b, weak1b) = pick_bulon_target(&st, true, &ghosts, &world, 1500).unwrap();
    assert_eq!(m1b.mob_id, 13, "Must finish chipping nearest Bulon 13 to <=35% without ping-ponging");
    assert!(weak1b);

    // Phase 1b: Bulon 13 chipped down to 2500/9264 (<=35%) -> MUST switch to Bulon 14 (9264) BEFORE killing 13!
    st.mobs[0].hp = 2500;
    let (m2, weak2) = pick_bulon_target(&st, true, &ghosts, &world, 2000).unwrap();
    assert_eq!(m2.mob_id, 14, "Must switch to full-HP Bulon 14 while Bulon 13 stays alive at 2500 HP");
    assert!(weak2);

    // Phase 2: both Bulon 13 (2500) and Bulon 14 (2400) <= 35% -> weakening=false, finish nearest (13) then 14!
    st.mobs[1].hp = 2400;
    let (m3, weak3) = pick_bulon_target(&st, true, &ghosts, &world, 3000).unwrap();
    assert_eq!(m3.mob_id, 13);
    assert!(!weak3, "Once both Bulons are <=35%, must enter simultaneous finish phase");
}

#[test]
fn mob_combat_uses_pure_melee_and_only_heals_below_20_pct() {
    let world = make_world();
    let graph = MapGraph::nro_default();
    let mut nav = Navigator::default();
    let mut combat = CombatEngine::default();
    let mut eng = WinDtEngine::default();
    eng.config.enabled = true;
    eng.config.heal_enabled = true;

    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_name = "MainXD".into();
    st.gender = 2;
    st.map_id = 61;
    st.cx = 400;
    st.cy = 384;
    st.hp = 45_000;
    st.hp_max = 136_640; // ~32.9% HP (> 20%) -> MUST fight mobs, NOT retreat to TTNL!
    st.mp = 12_000;
    st.mp_max = 12_020;
    st.can_auto_play = false;
    st.skill_ids = vec![10, 11]; // 10=melee(tpl=0), 11=Chuong(tpl=1, dx=200)
    st.mobs.push(MobState {
        mob_id: 2,
        template_id: 35,
        hp: 5819,
        max_hp: 5819,
        x: 430, // inside melee range: must use pure Đấm (tpl=0), NEVER Chuong (tpl=1) on mobs!
        y: 384,
        x_first: 430,
        y_first: 384,
        status: 5,
        level_boss: 0,
        is_boss: false,
        is_die: false,
    });

    let mut out = Vec::new();
    let mut evs = Vec::new();
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 5_000, &mut out, &mut evs);
    assert!(!eng.combat.healing_edge, "At 33% HP (>20%) vs regular mobs, must NOT retreat to TTNL");
    assert_eq!(st.selected_skill_tpl, 0, "Regular mobs must use pure Đấm (tpl=0), NEVER Chuong (reserved for Map 55)!");
    assert!(out.iter().any(|p| p.cmd == 54), "Must attack mob with melee");
}

#[test]
fn chuong_mob_targeting_steps_off_higher_platform_instead_of_deadlocking() {
    use crate::world::shared::MapGrid;
    let world = make_world();
    let graph = MapGraph::nro_default();
    let mut nav = Navigator::default();
    let mut combat = CombatEngine::default();
    let mut eng = WinDtEngine::default();
    eng.config.enabled = true;

    // Multi-tier map (like Map 61): x < 840 has ledge floor at row 11 (y=264), x >= 840 has lower floor at row 16 (y=384)
    let tmw = 60u16;
    let tmh = 20u16;
    let mut maps = vec![0u8; (tmw as usize) * (tmh as usize)];
    let mut tile_types = vec![0i32; (tmw as usize) * (tmh as usize)];
    for x in 0..35usize {
        maps[11 * (tmw as usize) + x] = 1;
        tile_types[11 * (tmw as usize) + x] = 2; // ledge y=264 at x < 840
    }
    for x in 35..tmw as usize {
        maps[16 * (tmw as usize) + x] = 1;
        tile_types[16 * (tmw as usize) + x] = 2; // lower floor y=384 at x >= 840
    }

    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_name = "MainXD".into();
    st.gender = 2;
    st.map_id = 61;
    st.cx = 788;
    st.cy = 264; // standing on upper ledge
    st.hp = 132_000;
    st.hp_max = 136_640;
    st.mp = 12_000;
    st.mp_max = 12_020;
    st.can_auto_play = false;
    st.map_grid = Some(Arc::new(MapGrid { tmw, tmh, maps }));
    st.tile_types = tile_types;
    st.skill_ids = vec![10, 11]; // melee + Chuong(dx=200)
    st.mobs.push(MobState {
        mob_id: 1,
        template_id: 36,
        hp: 2287,
        max_hp: 6039,
        x: 924,
        y: 384, // lower floor: mob.x - 176 = 748 sits on upper ledge y=264!
        x_first: 924,
        y_first: 384,
        status: 5,
        level_boss: 0,
        is_boss: false,
        is_die: false,
    });

    let mut out = Vec::new();
    let mut evs = Vec::new();
    let mut attacked = false;
    let mut t = 1_000i64;
    for _ in 0..12 {
        out.clear();
        eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, t, &mut out, &mut evs);
        if out.iter().any(|p| p.cmd == 54) {
            attacked = true;
            break;
        }
        t += 200;
    }
    assert!(st.cx > 820, "Must step off upper ledge toward mob at x=924, stuck at cx={}", st.cx);
    assert!(attacked, "Must attack lower-floor mob instead of deadlocking at (788, 264)");
}

#[test]
fn under_3_member_clan_warns_marks_day_done_and_releases_slot() {
    let world = make_world();
    let graph = MapGraph::nro_default();
    let mut nav = Navigator::default();
    let mut combat = CombatEngine::default();
    let mut eng = WinDtEngine::default();
    eng.config.enabled = true;
    eng.config.exit_after_done = true;

    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.map_id = 14;
    st.clan_id = 99;
    st.clan_curr_member = 2; // reproduces Cặp Mới 6 (vitbaukeke: 2/10 members)
    let mut out = Vec::new();
    let mut evs = Vec::new();
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 1_000, &mut out, &mut evs);
    assert!(!eng.gate.day_done, "Must wait 20s before stopping for slow clan sync");
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 22_000, &mut out, &mut evs);
    assert!(eng.gate.day_done, "Must mark day_done after 20s when clan has < 3 members");
    assert!(eng.gate.warn.contains("2 thành viên"));
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 22_500, &mut out, &mut evs);
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 28_000, &mut out, &mut evs);
    assert!(
        evs.iter().any(|e| matches!(e, crate::bot::fsm::BotEvent::RequestExit)),
        "Must emit RequestExit to release batch thread slot cleanly!"
    );
}
