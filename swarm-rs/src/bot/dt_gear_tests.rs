use std::path::Path;
use std::sync::Arc;

use crate::bot::combat::CombatEngine;
use crate::bot::dt_config::{KAME_MAP, TDLT2_TPL};
use crate::bot::dt_engine::WinDtEngine;
use crate::state::{ItemOption, ItemSlot, NpcState, OtherCharState, ScreenPhase, SessionState, ShopItem};
use crate::world::graph::MapGraph;
use crate::world::shared::{ItemTemplateMeta, SharedWorld};
use crate::world::xmap::Navigator;

fn make_gear_world() -> Arc<SharedWorld> {
    let w = SharedWorld::load(Path::new("."));
    if let Ok(mut m) = w.meta.write() {
        for tpl in [555i16, 556, 557, 521, 1523, 1524] {
            m.items.insert(
                tpl,
                ItemTemplateMeta {
                    id: tpl,
                    item_type: if (555..=557).contains(&tpl) { 0 } else { 27 },
                    gender: 2,
                    name: format!("Item {}", tpl),
                    str_require: 0,
                },
            );
        }
    }
    w
}

#[test]
fn taker_empty_bag_on_login_never_aborts_no_room_and_cancelled_trade_resets_for_retry() {
    let world = make_gear_world();
    let graph = MapGraph::nro_default();
    let mut nav = Navigator::default();
    let mut combat = CombatEngine::default();

    // 1) Taker just logged in with st.bag empty (before BAG_ITEMS arrives): MUST NOT emit serial|-1|!
    let mut eng_t = WinDtEngine::default();
    eng_t.config.enabled = true;
    eng_t.config.gear_take = "1|1001|Giver|-1|-1|-1|555:,556:".into();
    let mut st_t = SessionState::default();
    st_t.phase = ScreenPhase::InWorld;
    st_t.map_id = KAME_MAP;
    st_t.cx = 400;
    st_t.cy = 384;
    let mut out = Vec::new();
    let mut evs = Vec::new();
    eng_t.tick(&mut st_t, &mut combat, &world, &graph, &mut nav, 10_000, &mut out, &mut evs);
    assert!(
        !eng_t.trade.gear_done.contains("|-1|"),
        "Empty bag on initial login must NEVER falsely abort with no_room! got: {}",
        eng_t.trade.gear_done
    );

    // 2) Giver trade cancelled BEFORE confirm -> MUST reset put_done/locked so next trade puts items cleanly!
    let mut eng_g = WinDtEngine::default();
    eng_g.config.enabled = true;
    eng_g.config.gear_give = "1|2002|Taker|1|555:|400|336".into();
    let mut st_g = SessionState::default();
    st_g.phase = ScreenPhase::InWorld;
    st_g.map_id = KAME_MAP;
    st_g.zone_id = 1;
    st_g.cx = 400;
    st_g.cy = 384; // 48px Y-offset from to_y=336!
    st_g.bag = vec![Some(ItemSlot {
        template_id: 555,
        quantity: 1,
        index_ui: 0,
        options: vec![ItemOption { id: 6, param: 1000 }],
    }), None];
    st_g.others.push(OtherCharState {
        char_id: 2002, clan_id: -1, name: "Taker".into(), gender: 2, type_pk: 0, c_flag: 0,
        hp: 1000, max_hp: 1000, x: 400, y: 336, is_die: false,
    });

    // Even with 48px Y-offset, incoming trade invite from to_cid=2002 MUST be accepted immediately!
    st_g.trade.pending_invite_from = 2002;
    st_g.trade.pending_invite_ms = 10_000;
    out.clear();
    eng_g.tick(&mut st_g, &mut combat, &world, &graph, &mut nav, 10_600, &mut out, &mut evs);
    assert!(
        out.iter().any(|p| p.cmd == -86 && p.data.first() == Some(&1)),
        "Giver must accept trade invite from to_cid even when Y differs by 48px!"
    );

    // Trade #1 opens -> Giver puts item + locks -> trade cancelled before confirm!
    st_g.trade.open = true;
    st_g.trade.opened_ms = 11_000;
    out.clear();
    eng_g.tick(&mut st_g, &mut combat, &world, &graph, &mut nav, 12_000, &mut out, &mut evs);
    assert!(out.iter().any(|p| p.cmd == -86 && p.data.first() == Some(&2)), "Trade #1 must put gear item");
    out.clear();
    eng_g.tick(&mut st_g, &mut combat, &world, &graph, &mut nav, 13_000, &mut out, &mut evs);
    assert!(out.iter().any(|p| p.cmd == -86 && p.data.first() == Some(&5)), "Trade #1 must lock");

    // Partner cancels Trade #1 before confirm!
    st_g.trade.open = false;
    st_g.trade.closed_seq = 1;
    out.clear();
    eng_g.tick(&mut st_g, &mut combat, &world, &graph, &mut nav, 14_000, &mut out, &mut evs);

    // Trade #2 opens -> Giver MUST put gear item again (NOT stuck with stale gear_put_done=true!)
    st_g.trade.open = true;
    st_g.trade.opened_ms = 15_000;
    out.clear();
    eng_g.tick(&mut st_g, &mut combat, &world, &graph, &mut nav, 16_000, &mut out, &mut evs);
    assert!(
        out.iter().any(|p| p.cmd == -86 && p.data.first() == Some(&2)),
        "Trade #2 after cancelled Trade #1 MUST re-put gear item instead of deadlocking!"
    );
}

#[test]
fn taker_retries_trade_invite_past_six_attempts() {
    let world = make_gear_world();
    let graph = MapGraph::nro_default();
    let mut nav = Navigator::default();
    let mut combat = CombatEngine::default();
    let mut eng = WinDtEngine::default();
    eng.config.enabled = true;
    eng.config.gear_take = "1|1001|Giver|-1|-1|-1|555:".into();
    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.map_id = KAME_MAP;
    st.cx = 400;
    st.cy = 336;
    st.bag = vec![None; 10];
    st.others.push(OtherCharState {
        char_id: 1001, clan_id: -1, name: "Giver".into(), gender: 2, type_pk: 0, c_flag: 0,
        hp: 1000, max_hp: 1000, x: 420, y: 336, is_die: false,
    });
    let mut invites = 0;
    let mut evs = Vec::new();
    for step in 0..25 {
        let mut out = Vec::new();
        eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 10_000 + step * 5_500, &mut out, &mut evs);
        if out.iter().any(|p| p.cmd == -86 && p.data.first() == Some(&0)) {
            invites += 1;
        }
    }
    assert!(invites >= 8, "Taker must keep retrying invites past 6 attempts (survived 30s CD), got {}", invites);
}

#[test]
fn tdlt_ruby_only_never_spends_green_gems_and_buys_affordable_ruby_tier() {
    let world = make_gear_world();
    let graph = MapGraph::nro_default();
    let mut nav = Navigator::default();
    let mut combat = CombatEngine::default();

    // 1) 495 Ngọc xanh + 0 Hồng ngọc with tdlt_ruby_only=true -> MUST NOT go buy TĐLT!
    let mut eng = WinDtEngine::default();
    eng.config.enabled = true;
    eng.config.use_tdlt = true;
    eng.config.tdlt_tier = 0;
    eng.config.tdlt_ruby_only = true;
    eng.config.buy_capsule = false;
    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.gender = 2;
    st.map_id = 14; // Appule village
    st.cx = 200;
    st.cy = 336;
    st.luong = 495;
    st.luong_khoa = 0;
    st.bag = vec![None; 10];
    let mut out = Vec::new();
    let mut evs = Vec::new();
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 10_000, &mut out, &mut evs);
    assert_ne!(eng.fsm_state, "BUY_TDLT", "With 0 Hồng ngọc & tdlt_ruby_only=true, must NEVER buy TĐLT using Ngọc xanh!");

    // 2) 495 Ngọc xanh + 9 Hồng ngọc -> MUST buy TĐLT 2 (1523, 9 Hồng ngọc) and NOT TĐLT 3 (1524, 22)!
    st.luong_khoa = 9;
    st.shop_open = true;
    st.npcs.push(NpcState { template_id: 9, x: 200, y: 336, status: 1 });
    st.bag[0] = Some(ItemSlot {
        template_id: 521, quantity: 1, index_ui: 0, options: vec![ItemOption { id: 9, param: 0 }],
    });
    st.shop_items = vec![
        ShopItem { template_id: 521, buy_coin: 0, buy_gold: 1, power_require: 0, options: vec![] },
        ShopItem { template_id: 1523, buy_coin: 0, buy_gold: 9, power_require: 0, options: vec![] },
        ShopItem { template_id: 1524, buy_coin: 0, buy_gold: 22, power_require: 0, options: vec![] },
    ];
    out.clear();
    eng.tick(&mut st, &mut combat, &world, &graph, &mut nav, 12_000, &mut out, &mut evs);
    let bought_id = out.iter().find(|p| p.cmd == 6 && p.data.len() >= 3).map(|p| i16::from_be_bytes([p.data[1], p.data[2]]));
    assert_eq!(bought_id, Some(TDLT2_TPL), "With 9 Hồng ngọc & 495 Ngọc xanh, must buy TĐLT 2 (1523), never 1524!");
}
