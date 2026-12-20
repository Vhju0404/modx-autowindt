use std::path::Path;
use std::sync::Arc;

use crate::bot::combat::CombatEngine;
use crate::bot::dt_combat_sel::{
    can_bomb_boss_map, can_xayda_bomb, floor4_bomb_wait_secs, pick_safe_heal_spot,
    should_instant_bomb_map57,
};
use crate::bot::dt_engine::WinDtEngine;
use crate::proto::codec::{Packet, Writer};
use crate::proto::rx;
use crate::state::{OtherCharState, ScreenPhase, SessionState};
use crate::world::graph::MapGraph;
use crate::world::shared::{SharedWorld, SkillMeta};
use crate::world::xmap::Navigator;

#[test]
fn xayda_bomb_arms_with_sub7_waits_server_timer_and_detonates_with_sub8() {
    let world = Arc::new(SharedWorld::load(Path::new(".")));
    if let Ok(mut m) = world.meta.write() {
        m.skills.insert(
            140,
            SkillMeta {
                skill_id: 140,
                template_id: 14,
                point: 1,
                name: "Tự phát nổ".into(),
                skill_type: 3,
                mana_use_type: 2,
                mana_use: 1,
                cooldown_ms: 60_000,
                dx: 0,
                dy: 0,
                max_fight: 1,
                damage: 100,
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
    st.char_id = 777;
    st.gender = 2;
    st.map_id = 62;
    st.cx = 900;
    st.cy = 384;
    st.hp = 136_640;
    st.hp_max = 136_640;
    st.mp = 12_020;
    st.mp_max = 12_020;
    st.skill_ids = vec![140];
    st.others.push(OtherCharState {
        char_id: -62,
        clan_id: -1,
        name: "Trung úy Xanh Lơ".into(),
        gender: 0,
        type_pk: 5,
        c_flag: 0,
        hp: 35_000,
        max_hp: 35_000,
        x: 920,
        y: 384,
        is_die: false,
    });

    let mut out = Vec::new();
    let mut evs = Vec::new();
    for t in [1_000, 1_100, 1_200, 1_300, 1_400, 1_500] {
        out.clear();
        eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, t, &mut out, &mut evs);
        if out.iter().any(|p| p.cmd == -45 && p.data == vec![7]) {
            break;
        }
    }
    assert!(out.iter().any(|p| p.cmd == -45 && p.data == vec![7]), "Step 5 must send cmd=-45 sub=7 (arm)");
    assert_eq!(eng.combat.bomb_step, 6);

    let mut w = Writer::with_capacity(10);
    w.write_i8(7);
    w.write_i32(777);
    w.write_i16(140);
    w.write_i16(2_500);
    let pkt = Packet { cmd: -45, data: w.into_bytes() };
    let _ = rx::handle_packet(&pkt, &mut st, &world, 1_600);
    assert_eq!(st.bomb_charge_end_ms, 4_100);

    out.clear();
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 3_500, &mut out, &mut evs);
    assert!(!out.iter().any(|p| p.cmd == -45 && p.data == vec![8]), "Must wait full server bm charge timer");

    out.clear();
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 4_200, &mut out, &mut evs);
    assert!(out.iter().any(|p| p.cmd == -45 && p.data == vec![8]), "Step 6 must send cmd=-45 sub=8 (detonate)");
    assert_eq!(eng.combat.bomb_step, 7, "Step 6 must enter Step 7 post-sub=8 silent hold");
    assert_eq!(eng.combat.bombed_map_done, 62);
    assert!(!can_xayda_bomb(&st, &eng.config, &world, 5_000), "Must respect SK_BOMB cooldown after detonation");
}

#[test]
fn chuong_stand_margin_never_deadlocks_inside_move_camp_tolerance() {
    let world = Arc::new(SharedWorld::load(Path::new(".")));
    if let Ok(mut m) = world.meta.write() {
        m.skills.insert(
            52,
            SkillMeta {
                skill_id: 52,
                template_id: 5,
                point: 2,
                name: "Chiêu Antomic".into(),
                skill_type: 1,
                mana_use_type: 0,
                mana_use: 30,
                cooldown_ms: 1000,
                dx: 160,
                dy: 100,
                max_fight: 1,
                damage: 140,
            },
        );
    }
    let graph = MapGraph::nro_default();
    let mut nav = Navigator::default();
    let mut combat = CombatEngine::default();
    let mut eng = WinDtEngine::default();
    eng.config.enabled = true;

    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.gender = 2;
    st.map_id = 62;
    st.cx = 1404;
    st.cy = 384;
    st.hp = 136_640;
    st.hp_max = 136_640;
    st.mp = 12_020;
    st.mp_max = 12_020;
    st.can_auto_play = false;
    st.skill_ids = vec![52];
    st.mobs.push(crate::state::MobState {
        mob_id: 19,
        template_id: 36,
        hp: 6148,
        max_hp: 6148,
        x: 1572,
        y: 384,
        x_first: 1572,
        y_first: 384,
        status: 5,
        level_boss: 0,
        is_boss: false,
        is_die: false,
    });

    let mut out = Vec::new();
    let mut evs = Vec::new();
    let mut attacked = false;
    for step in 0..8 {
        out.clear();
        eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 1_000 + step * 250, &mut out, &mut evs);
        if out.iter().any(|p| p.cmd == 54) {
            attacked = true;
            break;
        }
    }
    assert!(st.cx > 1412, "Must step closer than x=1404 toward mob at x=1572, stuck at cx={}", st.cx);
    assert!(attacked, "Must attack mob at 168px with dx=160 Antomic without tolerance deadlock");
}

#[test]
fn safe_heal_spot_scans_from_sky_never_underground_and_stamina_recovery_eats_grape_or_capsules_home() {
    let world = Arc::new(SharedWorld::load(Path::new(".")));
    let graph = MapGraph::nro_default();
    let mut nav = Navigator::default();
    let mut combat = CombatEngine::default();
    let mut eng = WinDtEngine::default();
    eng.config.enabled = true;

    let tmw = 40u16;
    let tmh = 20u16;
    let grid = Arc::new(crate::world::shared::MapGrid {
        tmw,
        tmh,
        maps: vec![0; (tmw * tmh) as usize],
    });
    let mut types = vec![0i32; (tmw * tmh) as usize];
    for x in 0..10usize {
        types[12 * tmw as usize + x] = crate::world::shared::T_TOP;
        for y in 13..20usize {
            types[y * tmw as usize + x] = crate::world::pathfind::T_SOLIDGROUND;
        }
    }
    for x in 10..tmw as usize {
        types[16 * tmw as usize + x] = crate::world::shared::T_TOP;
    }
    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.gender = 2;
    st.map_id = 60;
    st.map_grid = Some(grid);
    st.tile_types = types;
    st.cx = 700;
    st.cy = 384;
    st.hp = 140_000;
    st.hp_max = 140_000;
    st.mp = 14_000;
    st.mp_max = 14_000;
    st.mobs.push(crate::state::MobState {
        mob_id: 1,
        template_id: 35,
        hp: 5000,
        max_hp: 5000,
        x: 820,
        y: 384,
        x_first: 820,
        y_first: 384,
        status: 5,
        level_boss: 0,
        is_boss: false,
        is_die: false,
    });
    let (hx, hy) = pick_safe_heal_spot(&st, None, &std::collections::HashMap::new(), &world, 1_000);
    assert!(hx < 240 && hy == 288, "Must pick left surface (x<240, y=288), not underground y=384: got ({hx},{hy})");

    st.stamina = 10;
    st.max_stamina = 500;
    st.bag = vec![Some(crate::state::ItemSlot {
        template_id: 212,
        quantity: 3,
        index_ui: 0,
        options: Vec::new(),
    })];
    let mut out = Vec::new();
    let mut evs = Vec::new();
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 5_000, &mut out, &mut evs);
    assert!(
        out.iter().any(|p| p.cmd == -43 && p.data.first() == Some(&0) && p.data.get(2) == Some(&0)),
        "Low stamina must eat Nho xanh from bag slot 0"
    );

    st.stamina = 0;
    st.bag = vec![
        Some(crate::state::ItemSlot {
            template_id: 193,
            quantity: 5,
            index_ui: 0,
            options: Vec::new(),
        }),
        None,
    ];
    out.clear();
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 9_000, &mut out, &mut evs);
    assert!(eng.combat.heal_home_capsule, "Zero stamina with no grape/bean must Capsule home to refill");

    st.map_id = 23;
    st.stamina = 100;
    st.magic_tree.present = true;
    st.magic_tree.curr_peas = 5;
    out.clear();
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 12_000, &mut out, &mut evs);
    assert!(
        out.iter().any(|p| p.cmd == -34 && p.data == vec![1]),
        "At Home Map with ripe Magic Tree must send cmd=-34 act=1 to harvest beans"
    );
}

#[test]
fn camp_captcha_pauses_combat_and_zero_damage_watchdog_resyncs_then_relogs() {
    let world = Arc::new(SharedWorld::load(Path::new(".")));
    let graph = MapGraph::nro_default();
    let mut nav = Navigator::default();
    let mut combat = CombatEngine::default();
    let mut eng = WinDtEngine::default();
    eng.config.enabled = true;

    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.gender = 2;
    st.map_id = 62;
    st.cx = 468;
    st.cy = 384;
    st.hp = 140_000;
    st.hp_max = 140_000;
    st.mp = 14_000;
    st.mp_max = 14_000;
    st.mobs.push(crate::state::MobState {
        mob_id: 2,
        template_id: 35,
        hp: 6249,
        max_hp: 6249,
        x: 468,
        y: 384,
        x_first: 468,
        y_first: 384,
        status: 5,
        level_boss: 0,
        is_boss: false,
        is_die: false,
    });

    st.captcha = Some(crate::state::CaptchaState {
        png_bytes: vec![1, 2, 3],
        challenge: "abc".into(),
        seq: 1,
    });
    let mut out = Vec::new();
    let mut evs = Vec::new();
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 1_000, &mut out, &mut evs);
    assert_eq!(eng.fsm_state, "CAPTCHA");
    assert!(!out.iter().any(|p| p.cmd == 54));

    st.captcha = None;
    st.selected_skill_tpl = 5;
    out.clear();
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 2_000, &mut out, &mut evs);
    out.clear();
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 48_000, &mut out, &mut evs);
    assert!(out.iter().any(|p| p.cmd == -39), "45s 0-damage stall must send finish_load_map (-39)");
    assert_eq!(st.selected_skill_tpl, -1, "45s 0-damage stall must reset selected_skill_tpl");

    out.clear();
    evs.clear();
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 93_000, &mut out, &mut evs);
    assert!(
        evs.iter().any(|e| matches!(e, crate::bot::fsm::BotEvent::StuckRestart(_))),
        "90s 0-damage stall must emit BotEvent::StuckRestart"
    );
}

#[test]
fn floor4_waits_for_bomb_cd_on_map54_and_arms_immediately_on_map57_entry() {
    let world = Arc::new(SharedWorld::load(Path::new(".")));
    if let Ok(mut m) = world.meta.write() {
        m.skills.insert(
            140,
            SkillMeta {
                skill_id: 140,
                template_id: 14,
                point: 1,
                name: "Tự phát nổ".into(),
                skill_type: 3,
                mana_use_type: 0,
                mana_use: 0,
                cooldown_ms: 300_000,
                dx: 0,
                dy: 0,
                max_fight: 1,
                damage: 100,
            },
        );
    }
    let mut cfg = crate::bot::dt_config::WinDtConfig::default();
    cfg.enabled = true;
    cfg.bomb_boss = true;
    let mut st = SessionState::default();
    st.gender = 2;
    st.map_id = 54;
    st.skill_ids = vec![140];
    st.skill_last_use_ms.insert(140, 10_000);
    assert!(floor4_bomb_wait_secs(&st, &cfg, &world, 100_000).is_some(), "Must wait on Map 54 while Bomb is on CD");
    assert!(floor4_bomb_wait_secs(&st, &cfg, &world, 320_000).is_none(), "Must proceed once Bomb is off CD");
    // Save Bomb for Floor 4 when < cooldown + 210s remains in camp on Map 54
    st.text_timers.insert(
        1,
        crate::state::TextTimerEntry {
            id: 1,
            text: "Doanh trại độc nhãn".into(),
            secs: 400,
            updated_ms: 320_000,
        },
    );
    assert!(!can_bomb_boss_map(&st, &cfg, 54, &world, 320_000), "Must save Bomb for Floor 4 when < CD+210s left");
    assert!(can_bomb_boss_map(&st, &cfg, 57, &world, 320_000), "Must ALWAYS allow Bomb on Floor 4 (Map 57)");
    st.map_id = 57;
    assert!(
        !should_instant_bomb_map57(&st, &cfg, 54, false, 320_000, &world, 320_500),
        "Must NOT blow up empty air on Map 57 before Robot Ve Si entities appear!"
    );
    st.others.push(OtherCharState {
        char_id: -134, clan_id: 0, name: "Rôbốt Vệ Sĩ 00".into(), gender: 2,
        type_pk: 0, c_flag: 0, x: 300, y: 312, hp: 46_284, max_hp: 46_284, is_die: false,
    });
    assert!(
        should_instant_bomb_map57(&st, &cfg, 54, false, 320_000, &world, 320_500),
        "Must arm Bomb the exact tick Robot Ve Si drops into st.others (even type_pk=0)!"
    );
    assert!(
        !should_instant_bomb_map57(&st, &cfg, 57, false, 320_000, &world, 320_500),
        "Must NOT double-bomb Map 57 after bombed_map_done == 57"
    );
}

#[test]
fn bomb_sequence_skips_ttnl_at_80_pct_ki_and_requires_real_server_ack_before_detonate() {
    use crate::bot::dt_combat::DtCombatState;
    use crate::world::shared::SkillMeta;

    let world = SharedWorld::load(Path::new("."));
    {
        let mut meta = world.meta.write().unwrap();
        // Exact TeaMobi SkillTemplate 14 (Tự phát nổ lv1): manaUseType=1, manaUse=50%, cd=120_000ms
        meta.skills.insert(
            98,
            SkillMeta {
                skill_id: 98,
                template_id: 14,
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

    let mut st = SessionState::default();
    st.gender = 2;
    st.map_id = 57;
    st.hp = 120_000;
    st.hp_max = 130_000;
    st.mp = 16_000; // 80% KI after crossing door from Map 54 -> Map 57 (>= 60% threshold!)
    st.mp_max = 20_000;
    st.skill_ids = vec![98];

    let mut combat = DtCombatState::default();
    let mut out = Vec::new();
    let mut status = String::new();

    // Arm on Map 57 door entry BEFORE Robot Ve Si spawns:
    // Step 1 pre-selects SK_BOMB -> Step 2 skips TTNL at 80% KI -> Step 4 takes 1 fast step from door (120,312) to Robot center (300,312) -> Step 5 -> Step 6!
    st.cx = 120;
    st.cy = 312;
    combat.start_bomb(57, 10_000);
    combat.tick_bomb_sequence(&mut st, &world, 10_100, &mut out, &mut status);
    assert!(!status.is_empty(), "Step 1 must populate live status");
    combat.tick_bomb_sequence(&mut st, &world, 10_200, &mut out, &mut status);
    assert_eq!(combat.bomb_step, 4, "Map 57 door entry at 80% KI must skip TTNL and go to Step 4");
    combat.tick_bomb_sequence(&mut st, &world, 10_300, &mut out, &mut status);
    assert!(st.cx > 120, "Step 4 must step from door toward Robot spawn center (300,312)");
    // Once at Map 57 safe blast stand (216,312) without Khiên, Step 4 advances immediately to Step 5 -> Step 6!
    st.cx = 216;
    st.cy = 312;
    combat.tick_bomb_sequence(&mut st, &world, 10_400, &mut out, &mut status);
    assert_eq!(combat.bomb_step, 5);
    combat.tick_bomb_sequence(&mut st, &world, 10_500, &mut out, &mut status);
    assert_eq!(combat.bomb_step, 6);
    assert!(
        out.iter().any(|p| p.cmd == -45 && p.data == vec![7]),
        "Step 5 must transmit skill_not_focus(7)"
    );
    out.clear();

    // Case A: Server NEVER ACKed sub=7 (bomb_charge_end_ms stays 0) -> abort cleanly at +1.2s!
    combat.tick_bomb_sequence(&mut st, &world, 11_800, &mut out, &mut status);
    assert_eq!(combat.bomb_step, 0, "Must abort cleanly when server rejects sub=7");
    assert_eq!(combat.bombed_map_done, 0, "Must NOT mark bombed_map_done on un-ACKed bomb");
    assert!(
        !st.skill_last_use_ms.contains_key(&98),
        "Must NOT poison skill_last_use_ms with fake cooldown on un-ACKed bomb"
    );
    assert!(
        !out.iter().any(|p| p.cmd == -45 && p.data == vec![8]),
        "Must NEVER send blind sub=8 without server ACK"
    );

    // Case B: Retry -> Server ACKs cmd=-45 sub=7 -> IMMEDIATELY records real cooldown (so server auto-detonate never loses CD!),
    // holds armed while Robot is outside blast_r, and detonates fallback exact tick Robot enters!
    st.cx = 216;
    st.cy = 312;
    combat.start_bomb(57, 25_000);
    for t in [25_100, 25_200, 25_300, 25_400] {
        combat.tick_bomb_sequence(&mut st, &world, t, &mut out, &mut status);
    }
    assert_eq!(combat.bomb_step, 6);
    out.clear();
    st.bomb_charge_end_ms = 27_800; // Server cmd=-45 sub=7 ACK!
    // Even BEFORE deadline (at 26_000), real server ACK must immediately record skill_last_use_ms & bombed_map_done!
    combat.tick_bomb_sequence(&mut st, &world, 26_000, &mut out, &mut status);
    assert!(
        st.skill_last_use_ms.contains_key(&98),
        "Real server sub=7 ACK must immediately record SK_BOMB cooldown before server auto-detonates!"
    );
    assert_eq!(combat.bombed_map_done, 57);
    // At 28_000 (past deadline 27_880), Robot hasn't entered blast range yet -> holds armed!
    combat.tick_bomb_sequence(&mut st, &world, 28_000, &mut out, &mut status);
    assert!(out.is_empty(), "Must hold armed briefly until Robot Ve Si enters blast radius");
    // Robot Ve Si spawns right at (300,312) (< blast_r 200px) -> IMMEDIATE fallback BOOM!
    st.others.push(OtherCharState {
        char_id: -101,
        clan_id: 0,
        name: "Rôbốt Vệ Sĩ 00".into(),
        gender: 2,
        type_pk: 0,
        c_flag: 0,
        x: 310,
        y: 312,
        hp: 25_620,
        max_hp: 25_620,
        is_die: false,
    });
    combat.tick_bomb_sequence(&mut st, &world, 28_200, &mut out, &mut status);
    assert!(
        out.iter().any(|p| p.cmd == -45 && p.data == vec![8]),
        "Must detonate IMMEDIATELY with skill_not_focus(8) once Robot enters blast radius"
    );
    assert_eq!(combat.bombed_map_done, 57);
    assert!(st.skill_last_use_ms.contains_key(&98));
}

#[test]
fn tdlt_tier_resolver_and_crowded_gate_spam_behave_accurately() {
    use crate::bot::dt_gate::DtGateState;
    use crate::bot::dt_gate_helper::normalize_dt_text;
    use crate::bot::dt_shop::resolve_tdlt_target;

    // Auto tier (0) picks highest affordable: 22 -> 1524, 18 -> 1523, 3 -> 521, 0 -> None
    assert_eq!(resolve_tdlt_target(0, 25).map(|x| x.0), Some(1524));
    assert_eq!(resolve_tdlt_target(0, 18).map(|x| x.0), Some(1523));
    assert_eq!(resolve_tdlt_target(0, 3).map(|x| x.0), Some(521));
    assert_eq!(resolve_tdlt_target(0, 0), None);
    // Explicit tiers respect exact costs
    assert_eq!(resolve_tdlt_target(521, 1).map(|x| x.0), Some(521));
    assert_eq!(resolve_tdlt_target(1523, 8), None);
    assert_eq!(resolve_tdlt_target(1523, 9).map(|x| x.0), Some(1523));
    assert_eq!(resolve_tdlt_target(1524, 21), None);

    // Crowded camp notice normalizes & triggers endless rapid spam (never gives up!)
    let norm = normalize_dt_text("Doanh trại độc nhãn hiện đang quá đông, vui lòng thử lại sau");
    assert!(norm.contains("Doanh trại đã đầy"));
    let mut gate = DtGateState::default();
    gate.gem_picks = 3;
    gate.ok_only_tries = 5;
    gate.backoff_until_ms = 999_999;
    let st = SessionState::default();
    let cfg = crate::bot::dt_config::WinDtConfig::default();
    gate.handle_server_text(&norm, &st, &cfg, 50_000);
    assert!(gate.full_retry_until_ms > 50_000);
    assert_eq!(gate.gem_picks, 0);
    assert_eq!(gate.ok_only_tries, 0);
    assert_eq!(gate.backoff_until_ms, 0);
    assert!(!gate.day_done);

    // Server victory notice `"Trại Độc Nhãn đã bị tiêu diệt..."` immediately triggers surrender_seen!
    gate.handle_server_text(
        "Trại Độc Nhãn đã bị tiêu diệt, bạn có 5 phút để tìm kiếm viên ngọc 4 sao trước khi phi thuyền đến đón",
        &st,
        &cfg,
        60_000,
    );
    assert!(gate.surrender_seen, "Must recognize camp destroyed victory banner as surrender_seen");
}

#[test]
fn gate_stops_cleanly_when_both_main_and_sub_lack_gems_or_camp_has_zero_minutes_left() {
    use crate::bot::dt_config::{WinDtConfig, GATE_MAP, GATE_NPC, GATE_X, GATE_Y};
    use crate::bot::dt_gate::DtGateState;
    use crate::state::{MenuState, NpcState};
    use crate::world::graph::MapGraph;
    use crate::world::xmap::Navigator;

    let world = SharedWorld::load(Path::new("."));
    let graph = MapGraph::nro_default();
    let mut nav = Navigator::default();

    // Case 1: Main (0 gems) hands off to Sub -> Sub fails with nogem|0|5 -> Main stops cleanly (no Map 27 ping-pong!)
    let mut cfg = WinDtConfig::default();
    cfg.enabled = true;
    cfg.use_gems = true;
    cfg.sub_open_fallback = true;
    let mut st = SessionState::default();
    st.map_id = GATE_MAP;
    st.clan_id = 42;
    st.clan_curr_member = 5;
    st.luong = 0;
    st.cx = GATE_X - 24;
    st.cy = GATE_Y;
    st.npcs.push(NpcState { template_id: GATE_NPC, status: 1, x: GATE_X, y: GATE_Y });
    let mut gate = DtGateState::default();
    gate.handle_server_text("Không đủ ngọc để mở doanh trại", &st, &cfg, 10_000);
    assert!(gate.sub_open_active && !gate.day_done);
    cfg.camp_peer = "0".into();
    cfg.camp_peer_st = "nogem|0|5".into();
    let mut out = Vec::new();
    let mut status = String::new();
    gate.tick_main_outside(&mut st, &cfg, &world, &graph, &mut nav, 11_000, &mut out, &mut status);
    assert!(gate.sub_open_exhausted, "Must mark sub_open_exhausted on nogem");
    assert!(gate.day_done, "Must stop day_done when BOTH Main & Sub lack blue gems");
    assert!(gate.dt_need.is_empty() && !gate.dt_go);

    // Case 2: Main already won Turn 1 (runs=1, 0 gems, sub_open_fallback=false) sees `"Thời gian còn lại là 0." [Tham gia | Không]`
    // Must NEVER click Tham gia (index 0) and must stop cleanly!
    let mut cfg2 = WinDtConfig::default();
    cfg2.enabled = true;
    cfg2.use_gems = true;
    cfg2.sub_open_fallback = false;
    let mut gate2 = DtGateState::default();
    gate2.runs = 1;
    st.menu = Some(MenuState {
        npc_id: GATE_NPC as i16,
        chat: "Bang hội của ngươi đang đánh trại độc nhãn Thời gian còn lại là 0. Ngươi có muốn tham gia không?".into(),
        options: vec!["Tham gia".into(), "Không".into(), "Hướng dẫn thêm".into()],
        sub_options: Vec::new(),
        is_magic_tree: false,
        use_cmd22: false,
    });
    out.clear();
    gate2.tick_main_outside(&mut st, &cfg2, &world, &graph, &mut nav, 20_000, &mut out, &mut status);
    assert!(gate2.day_done, "Must stop cleanly when won Turn 1 & 0-min camp dialog appears with 0 gems");
    assert!(
        !out.iter().any(|p| p.cmd == 32 && p.data.last() == Some(&0)),
        "Must NEVER select Tham gia (index 0) on a 0-minute expired camp!"
    );
}

#[test]
fn bomb_targets_only_proven_oneshot_boss_maps_and_skips_rejoin_waits() {
    use crate::bot::dt_combat::DtCombatState;
    use crate::bot::dt_combat_sel::{can_bomb_boss_map, floor4_bomb_wait_secs};
    use crate::bot::dt_config::WinDtConfig;
    use crate::world::shared::SkillMeta;

    let world = SharedWorld::load(Path::new("."));
    {
        let mut meta = world.meta.write().unwrap();
        meta.skills.insert(
            98,
            SkillMeta {
                skill_id: 98,
                template_id: 14,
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
    let mut cfg = WinDtConfig::default();
    cfg.enabled = true;
    cfg.bomb_boss = true;
    let mut st = SessionState::default();
    st.gender = 2;
    st.hp = 120_000;
    st.hp_max = 130_000;
    st.mp = 18_000;
    st.mp_max = 20_000;
    st.skill_ids = vec![98];

    // All 5 DT boss maps (59 Trắng, 62 Xanh Lơ, 55 Thép, 54 Ninja, 57 Rôbốt) auto-bomb on sight;
    // Pre-boss maps (58, 61, 62, 56, 54) wait for Bomb CD before entering unexplored boss rooms!
    for boss_map in [59u16, 62, 55, 54, 57] {
        assert!(
            can_bomb_boss_map(&st, &cfg, boss_map, &world, 50_000),
            "Boss map {} must auto-bomb on sight",
            boss_map
        );
    }
    for non_boss_map in [53u16, 58, 60, 61, 56] {
        assert!(
            !can_bomb_boss_map(&st, &cfg, non_boss_map, &world, 50_000),
            "Non-boss map {} must NOT trigger Boss Bomb",
            non_boss_map
        );
    }
    st.skill_last_use_ms.insert(98, 50_000);
    for pre_map in [58u16, 61, 62, 56, 54] {
        st.map_id = pre_map;
        assert!(
            floor4_bomb_wait_secs(&st, &cfg, &world, 80_000).is_some(),
            "Pre-boss map {} must wait for Bomb CD",
            pre_map
        );
    }

    let mut combat = DtCombatState::default();
    let mut out = Vec::new();
    let mut status = String::new();
    // After bombing Map 62 (stage 6), walking back through Map 61 must NOT wait for Bomb CD!
    combat.max_stage_reached = 6;
    combat.bombed_maps_this_run.insert(62);
    st.map_id = 61;
    assert!(
        !combat.tick_pre_boss_bomb_gate(&mut st, &cfg, &world, 80_000, &mut out, &mut status),
        "Must NOT wait on Map 61 when max_stage_reached == 6 (rejoining after Bomb)"
    );
    // Still MUST wait on Map 54 before entering unexplored Map 57 (stage 10 > 6)!
    st.map_id = 54;
    assert!(
        combat.tick_pre_boss_bomb_gate(&mut st, &cfg, &world, 80_000, &mut out, &mut status),
        "Must wait on Map 54 for Bomb CD before entering unexplored Map 57 (stage 10)"
    );

    // Smart HP check on Map 62: with 52,924 HP (39%) >= 1.3x Boss HP (37,000 -> wait 52,924 >= 48,100!) and TTNL on CD,
    // must immediately proceed to Step 4 (NOT freeze in Step 3 getting beaten to death!)
    st.map_id = 62;
    st.hp = 52_924;
    st.hp_max = 134_970;
    st.others.push(OtherCharState {
        char_id: -62,
        clan_id: 0,
        name: "Trung úy Xanh Lơ".into(),
        gender: 2,
        type_pk: 5,
        c_flag: 0,
        x: 828,
        y: 384,
        hp: 37_000,
        max_hp: 37_000,
        is_die: false,
    });
    combat.start_bomb(62, 300_000);
    combat.tick_bomb_sequence(&mut st, &world, 300_100, &mut out, &mut status);
    combat.tick_bomb_sequence(&mut st, &world, 300_200, &mut out, &mut status);
    assert_eq!(combat.bomb_step, 4, "Must skip TTNL and proceed straight to Step 4 when HP >= 1.3x Boss HP!");
}

#[test]
fn map54_ttnl_returns_true_and_map57_steps_to_robot_center() {
    use crate::bot::dt_combat::DtCombatState;
    use crate::bot::dt_config::{WinDtConfig, SK_BOMB, SK_TTNL};
    use crate::world::shared::SkillMeta;

    let world = SharedWorld::load(std::path::Path::new("nonexistent"));
    {
        let mut meta = world.meta.write().unwrap();
        meta.skills.insert(70, SkillMeta {
            skill_id: 70, template_id: SK_TTNL, point: 7, name: "TTNL".into(), skill_type: 3,
            mana_use_type: 0, mana_use: 0, cooldown_ms: 15_000, dx: 0, dy: 0, max_fight: 1, damage: 0,
        });
        meta.skills.insert(98, SkillMeta {
            skill_id: 98, template_id: SK_BOMB, point: 1, name: "Tự phát nổ".into(), skill_type: 3,
            mana_use_type: 1, mana_use: 50, cooldown_ms: 120_000, dx: 200, dy: 200, max_fight: 5, damage: 100,
        });
    }
    let mut cfg = WinDtConfig::default();
    cfg.bomb_boss = true;

    // 1) Map 54: tick_smart_heal starts TTNL at <= 55% HP and MUST return `true` while charging
    let mut st = SessionState::default();
    st.map_id = 54;
    st.gender = 2;
    st.hp = 50_000;
    st.hp_max = 130_000;
    st.mp = 15_000;
    st.mp_max = 20_000;
    st.skill_ids = vec![70, 98];
    let mut combat = DtCombatState::default();
    let mut out = Vec::new();
    let mut status = String::new();
    assert!(combat.tick_smart_heal(&mut st, &cfg, None, &world, 10_000, &mut out, &mut status) && combat.ttnl_charging);
    assert!(combat.tick_smart_heal(&mut st, &cfg, None, &world, 12_000, &mut out, &mut status) && combat.ttnl_charging);
    st.hp = 120_000;
    assert!(!combat.tick_smart_heal(&mut st, &cfg, None, &world, 13_000, &mut out, &mut status) && !combat.ttnl_charging);
    // 1b) Map 54 direct 1-shot Bomb: walking Ninja (still<900ms) -> false; locked melee (>=900ms, <=60px) -> true!
    let ninja = OtherCharState { char_id: -123, clan_id: 0, name: "Ninja Áo Tím".into(), gender: 2, type_pk: 5, c_flag: 0, x: 1340, y: 312, hp: 38_940, max_hp: 38_940, is_die: false };
    st.cx = 1316; st.cy = 312;
    assert!(!crate::bot::dt_combat_sel::can_bomb_map54_locked(&st, &cfg, &ninja, 13_000, &world, 13_500));
    assert!(crate::bot::dt_combat_sel::can_bomb_map54_locked(&st, &cfg, &ninja, 13_000, &world, 14_000));

    // 2) Map 57 staging BEFORE Robot drops: holds at (220,312) with SK_BOMB pre-selected!
    st.map_id = 57;
    st.cx = 120;
    st.cy = 312;
    st.can_auto_play = true;
    combat.map_entered_ms = 50_000;
    assert!(combat.tick_map57_bomb_stage(&mut st, &cfg, false, &world, 50_050, &mut out, &mut status));
    assert_eq!((st.cx, st.cy), (220, 312));
    // Once Robot drops at (300,312), Step 4 without Khiên stays at (216,312) (inside 200px blast, out of 0px fists) -> Step 5!
    st.others.push(OtherCharState {
        char_id: -134, clan_id: 0, name: "Rôbốt Vệ Sĩ 00".into(), gender: 2,
        type_pk: 0, c_flag: 0, x: 300, y: 312, hp: 46_284, max_hp: 46_284, is_die: false,
    });
    combat.start_bomb(57, 50_100);
    combat.tick_bomb_sequence(&mut st, &world, 50_150, &mut out, &mut status);
    combat.tick_bomb_sequence(&mut st, &world, 50_200, &mut out, &mut status);
    combat.tick_bomb_sequence(&mut st, &world, 50_250, &mut out, &mut status);
    assert_eq!(combat.bomb_step, 5);
}
