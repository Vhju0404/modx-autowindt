//! Auto-purchase helpers for Doanh Trại pre-camp chores:
//! - Capsule 193 (`Gói 10 viên Capsule`, 3 ngọc tại Cửa hàng làng Bunma/Dende/Appule)
//! - Multi-tier TĐLT (`521` = 30p/1 ngọc, `1523` = 5h/9 ngọc, `1524` = 500p/22 ngọc, or `0` = Auto highest affordable)
//!   checking Village Shop (`Cửa hàng › Đặc biệt`) first with automatic fallback to Santa (`Đảo Kame Map 5`).

use crate::bot::dt_config::{
    find_capsule_slot, nav_step_to, shop_map_for_gender, CAP_NORMAL_TPL, KAME_MAP, SANTA_NPC,
    TDLT1_TPL, TDLT2_TPL, TDLT3_TPL,
};
use crate::bot::dt_engine::WinDtEngine;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::text::fold_vi;
use crate::world::graph::MapGraph;
use crate::world::shared::SharedWorld;
use crate::world::xmap::Navigator;

/// Resolve `(template_id, min_gem_cost, label)` for the configured TĐLT tier (`0`=auto, `521`, `1523`, `1524`).
/// Returns `None` if `total_gem` (`luong + luong_khoa`) cannot afford the requested tier.
pub fn resolve_tdlt_target(tier: i16, total_gem: i32) -> Option<(i16, i32, &'static str)> {
    match tier {
        521 => (total_gem >= 1).then_some((TDLT1_TPL, 1, "TĐLT 1 (30p · 1 ngọc)")),
        1523 => (total_gem >= 9).then_some((TDLT2_TPL, 9, "TĐLT 2 (5h · 9 ngọc)")),
        1524 => (total_gem >= 22).then_some((TDLT3_TPL, 22, "TĐLT 3 (500p · 22 ngọc)")),
        _ => {
            if total_gem >= 22 {
                Some((TDLT3_TPL, 22, "TĐLT 3 (500p · 22 ngọc)"))
            } else if total_gem >= 9 {
                Some((TDLT2_TPL, 9, "TĐLT 2 (5h · 9 ngọc)"))
            } else if total_gem >= 1 {
                Some((TDLT1_TPL, 1, "TĐLT 1 (30p · 1 ngọc)"))
            } else {
                None
            }
        }
    }
}

pub fn find_usable_tdlt_slot(st: &SessionState) -> Option<(i8, i16)> {
    for (i, slot) in st.bag.iter().enumerate() {
        let Some(it) = slot else { continue };
        if matches!(it.template_id, TDLT1_TPL | TDLT2_TPL | TDLT3_TPL) && it.quantity > 0 {
            let mins = tdlt_item_minutes(it);
            if mins > 0 || it.options.is_empty() {
                return Some((i as i8, it.template_id));
            }
        }
    }
    None
}

pub fn count_tdlt_cards(st: &SessionState) -> i32 {
    st.bag
        .iter()
        .flatten()
        .filter(|it| matches!(it.template_id, TDLT1_TPL | TDLT2_TPL | TDLT3_TPL) && it.quantity > 0)
        .map(|it| it.quantity)
        .sum()
}

fn tdlt_item_minutes(it: &crate::state::ItemSlot) -> i32 {
    let mut mins = 0i32;
    for o in &it.options {
        if o.param <= 0 {
            continue;
        }
        match o.id {
            93 => mins += o.param * 1440,
            64 => mins += o.param * 60,
            9 | 72 => mins += o.param,
            _ => {}
        }
    }
    if mins == 0 {
        if let Some(first) = it.options.first() {
            if first.param > 0 {
                mins = first.param;
            }
        }
    }
    mins
}

pub fn total_tdlt_minutes(st: &SessionState) -> i32 {
    let mut mins = (st.tdlt_item_time_sec / 60).max(0);
    for it in st.bag.iter().flatten() {
        if matches!(it.template_id, TDLT1_TPL | TDLT2_TPL | TDLT3_TPL) && it.quantity > 0 {
            if it.quantity > 1 {
                let per_card = match it.template_id {
                    TDLT1_TPL => 30,
                    TDLT2_TPL => 300,
                    _ => 500,
                };
                mins += it.quantity * per_card;
            } else {
                mins += tdlt_item_minutes(it);
            }
        }
    }
    mins
}

impl WinDtEngine {
    pub(crate) fn tick_auto_buy_capsule(
        &mut self,
        st: &mut SessionState,
        world: &SharedWorld,
        graph: &MapGraph,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
        status_out: &mut String,
    ) -> bool {
        if !self.config.buy_capsule
            || find_capsule_slot(st).is_some()
            || self.gate.camp_end_ms > now_ms + 15_000
        {
            self.buying_cap = false;
            return false;
        }
        let total_gem = st.luong + st.luong_khoa;
        if total_gem < 3
            || (!self.buying_cap && self.last_cap_buy_ms > 0 && now_ms - self.last_cap_buy_ms < 120_000)
        {
            return false;
        }
        self.buying_cap = true;
        let (village, shop_npc) = shop_map_for_gender(st.gender);
        if st.map_id != village {
            *status_out = "Về làng mua Gói 10 viên Capsule (3 ngọc)...".into();
            nav_step_to(nav, village, st, graph, world, now_ms, out);
            return true;
        }
        nav.cancel();

        if st.shop_open {
            if let Some(item) = st.shop_items.iter().find(|it| {
                let n = fold_vi(&world.item_name(it.template_id)).replace(' ', "");
                it.template_id == CAP_NORMAL_TPL || (n.contains("capsule") && n.contains("10"))
            }) {
                if now_ms - self.buy_action_ms >= 900 {
                    let buy_type = if item.buy_gold > 0 { 1 } else { 0 };
                    out.push(tx::buy_item(buy_type, item.template_id, 1));
                    self.buy_action_ms = now_ms;
                    self.last_cap_buy_ms = now_ms;
                    self.buying_cap = false;
                }
                *status_out = "Đang mua Gói 10 viên Capsule...".into();
                return true;
            }
            self.last_cap_buy_ms = now_ms;
            self.buying_cap = false;
            return false;
        }

        if let Some(menu) = st.menu.clone() {
            if let Some(idx) = menu.options.iter().position(|o| {
                let f = fold_vi(o).replace(' ', "");
                f.contains("cuahang") || f.contains("dacbiet") || f.contains("mua")
            }) {
                if now_ms - self.buy_action_ms >= 600 {
                    out.push(crate::bot::dt_config::reply_menu(&menu, idx as i8));
                    st.menu = None;
                    self.buy_action_ms = now_ms;
                }
                return true;
            }
            st.menu = None;
        }

        if let Some(npc) = st.npcs.iter().find(|n| n.template_id as i16 == shop_npc).cloned() {
            if (st.cx - npc.x).abs() > 45 || (st.cy - npc.y).abs() > 55 {
                crate::world::xmap::move_toward(
                    st,
                    npc.x,
                    npc.y,
                    96,
                    false,
                    now_ms,
                    &mut self.combat.last_move_ms,
                    out,
                );
            } else if self.buy_action_ms == 0 || now_ms - self.buy_action_ms >= 1_200 {
                out.push(tx::open_menu(shop_npc));
                st.last_opened_npc_id = shop_npc;
                self.buy_action_ms = now_ms;
            }
            *status_out = "Mở cửa hàng làng mua Capsule...".into();
            return true;
        }
        self.buying_cap = false;
        false
    }

    pub(crate) fn tick_auto_buy_tdlt(
        &mut self,
        st: &mut SessionState,
        world: &SharedWorld,
        graph: &MapGraph,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
        status_out: &mut String,
    ) -> bool {
        if !self.config.use_tdlt || self.gate.camp_end_ms > now_ms + 15_000 {
            self.buying_tdlt = false;
            self.tdlt_bought_trip = 0;
            return false;
        }
        let mins = total_tdlt_minutes(st);
        // TeaMobi `buy_item(1, ...)` deducts Hồng ngọc (`luong_khoa`) first, then Ngọc xanh (`luong`).
        // When `tdlt_ruby_only` is enabled, strictly cap budget to `st.luong_khoa` so Ngọc xanh is NEVER spent!
        let budget = if self.config.tdlt_ruby_only {
            st.luong_khoa.max(0)
        } else {
            st.luong.max(0).saturating_add(st.luong_khoa.max(0))
        };
        let target_qty = self.config.tdlt_qty.clamp(1, 20);
        let Some((target_tpl, min_cost, label)) = resolve_tdlt_target(self.config.tdlt_tier, budget) else {
            self.buying_tdlt = false;
            self.tdlt_bought_trip = 0;
            return false;
        };
        if (!self.buying_tdlt && mins > 5)
            || (self.buying_tdlt && self.tdlt_bought_trip >= target_qty)
            || (!self.buying_tdlt && self.last_tdlt_buy_ms > 0 && now_ms - self.last_tdlt_buy_ms < 60_000)
        {
            self.buying_tdlt = false;
            self.tdlt_bought_trip = 0;
            return false;
        }
        if !self.buying_tdlt {
            self.buying_tdlt = true;
            self.tdlt_bought_trip = 0;
            self.tdlt_try_santa = false;
        }

        // Village shop (`Bunma M0 / Dende M7 / Appule M14`) first; fallback to Santa (`Map 5`) if not listed in village!
        let (village_map, village_npc) = shop_map_for_gender(st.gender);
        let (shop_map, shop_npc, shop_label) = if self.tdlt_try_santa {
            (KAME_MAP, SANTA_NPC as i16, "Santa (Đảo Kame)")
        } else {
            (village_map, village_npc, "Cửa hàng làng")
        };

        if st.map_id != shop_map {
            st.shop_open = false;
            *status_out = format!("Tới {} mua {}...", shop_label, label);
            nav_step_to(nav, shop_map, st, graph, world, now_ms, out);
            return true;
        }
        nav.cancel();

        if let Some(ci) = st.client_input.take() {
            if !ci.fields.is_empty() {
                out.push(tx::send_client_input(&["1"]));
                self.buy_action_ms = now_ms;
                return true;
            }
        }

        if st.shop_open {
            if now_ms - self.buy_action_ms >= 900 {
                // TeaMobi requires owning at least 1 TĐLT card before buying TĐLT 2/3 in some versions -> buy 521 first if affordable
                let has_any_tdlt = count_tdlt_cards(st) > 0;
                if !has_any_tdlt && target_tpl != TDLT1_TPL && budget >= min_cost + 1 {
                    if let Some(t1) = st.shop_items.iter().find(|it| it.template_id == TDLT1_TPL) {
                        let t1_cost = if t1.buy_gold > 0 { t1.buy_gold } else { 1 };
                        if budget >= t1_cost {
                            let bt = if t1.buy_gold > 0 { 1 } else { 0 };
                            out.push(tx::buy_item(bt, t1.template_id, 1));
                            self.buy_action_ms = now_ms;
                            *status_out = format!("Mua TĐLT 1 mở khóa {}...", label);
                            return true;
                        }
                    }
                }
                if let Some(it) = st.shop_items.iter().find(|it| it.template_id == target_tpl) {
                    let cost = if it.buy_gold > 0 { it.buy_gold } else { min_cost };
                    if budget < cost {
                        self.last_tdlt_buy_ms = now_ms;
                        self.buying_tdlt = false;
                        self.tdlt_bought_trip = 0;
                        return false;
                    }
                    let bt = if it.buy_gold > 0 { 1 } else { 0 };
                    out.push(tx::buy_item(bt, it.template_id, 1));
                    self.buy_action_ms = now_ms;
                    self.tdlt_bought_trip = self.tdlt_bought_trip.saturating_add(1);
                    if self.tdlt_bought_trip >= target_qty {
                        self.last_tdlt_buy_ms = now_ms;
                        self.buying_tdlt = false;
                        self.tdlt_bought_trip = 0;
                        *status_out = format!("Đã mua xong {}x {} tại {}!", target_qty, label, shop_label);
                    } else {
                        *status_out = format!(
                            "Đang mua {} ({}/{}) tại {}...",
                            label, self.tdlt_bought_trip, target_qty, shop_label
                        );
                    }
                    return true;
                }
                // Not found in village shop -> try Santa (Đảo Kame Map 5) once!
                if !self.tdlt_try_santa && st.power >= 300_000 {
                    st.shop_open = false;
                    self.tdlt_try_santa = true;
                    self.buy_action_ms = now_ms;
                    *status_out = format!("Cửa hàng làng không thấy {} -> chuyển qua Santa (Đảo Kame)...", label);
                    return true;
                }
                self.last_tdlt_buy_ms = now_ms;
                self.buying_tdlt = false;
                self.tdlt_bought_trip = 0;
                return false;
            }
            *status_out = format!("Đang mua {} tại {}...", label, shop_label);
            return true;
        }

        if let Some(menu) = st.menu.clone() {
            if let Some(idx) = menu.options.iter().position(|o| {
                let f = fold_vi(o).replace(' ', "");
                f.contains("cuahang") || f.contains("shop") || f.contains("dacbiet")
            }) {
                if now_ms - self.buy_action_ms >= 500 {
                    out.push(crate::bot::dt_config::reply_menu(&menu, idx as i8));
                    st.menu = None;
                    self.buy_action_ms = now_ms;
                }
                *status_out = format!("Mở shop {} mua {}...", shop_label, label);
                return true;
            }
            st.menu = None;
        }

        if let Some(npc) = st.npcs.iter().find(|n| n.template_id as i16 == shop_npc).cloned() {
            if (st.cx - npc.x).abs() > 45 || (st.cy - npc.y).abs() > 55 {
                crate::world::xmap::move_toward(
                    st,
                    npc.x,
                    npc.y,
                    96,
                    false,
                    now_ms,
                    &mut self.combat.last_move_ms,
                    out,
                );
            } else if self.buy_action_ms == 0 || now_ms - self.buy_action_ms >= 1_200 {
                out.push(tx::open_menu(shop_npc));
                st.last_opened_npc_id = shop_npc;
                self.buy_action_ms = now_ms;
            }
            *status_out = format!("Gặp {} mua {}...", shop_label, label);
            return true;
        }
        if !self.tdlt_try_santa && st.power >= 300_000 {
            self.tdlt_try_santa = true;
            return true;
        }
        self.buying_tdlt = false;
        self.tdlt_bought_trip = 0;
        false
    }
}
