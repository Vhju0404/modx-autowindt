//! `ModGear` Equipment Set Rotation (`cmd = -86` Trade + `cmd = -40` Equip/Unequip)
//! implemented on `DtTradeEngine`.

use crate::bot::dt_config::{gear_option_sig, nav_step_to, WinDtConfig, KAME_MAP};
use crate::bot::dt_trade::DtTradeEngine;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::world::graph::MapGraph;
use crate::world::shared::SharedWorld;
use crate::world::xmap::Navigator;

#[derive(Clone, Debug)]
struct GearWant {
    tpl: i16,
    sig: String,
}

impl DtTradeEngine {
    /// Priority 2: `ModGear` (luân chuyển sét đồ giữa các Acc Chính). Returns `true` if it owns this tick.
    #[allow(clippy::too_many_arguments)]
    pub fn tick_gear(
        &mut self,
        st: &mut SessionState,
        cfg: &WinDtConfig,
        world: &SharedWorld,
        graph: &MapGraph,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
        status_out: &mut String,
    ) -> bool {
        if cfg.gear_give.is_empty() && cfg.gear_take.is_empty() {
            if !cfg.gear_wear.is_empty() && now_ms - self.gear_wear_last_ms >= 1_800 {
                let wants = parse_gear_wants(&cfg.gear_wear);
                if let Some(bag_idx) = find_matching_bag_gear(st, world, &wants) {
                    out.push(tx::get_item(4, bag_idx)); // Bag -> Body equip
                    self.gear_wear_last_ms = now_ms;
                }
            }
            self.gear_st.clear();
            self.gear_spot.clear();
            return false;
        }

        if !cfg.gear_give.is_empty() {
            return self.tick_gear_giver(st, cfg, world, graph, nav, now_ms, out, status_out);
        }

        if !cfg.gear_take.is_empty() {
            return self.tick_gear_taker(st, cfg, world, graph, nav, now_ms, out, status_out);
        }

        false
    }

    #[allow(clippy::too_many_arguments)]
    fn tick_gear_giver(
        &mut self,
        st: &mut SessionState,
        cfg: &WinDtConfig,
        world: &SharedWorld,
        graph: &MapGraph,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
        status_out: &mut String,
    ) -> bool {
        let parts: Vec<&str> = cfg.gear_give.split('|').collect();
        let serial = parts.first().and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
        let to_cid = parts.get(1).and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
        let to_zone = parts.get(3).and_then(|s| s.parse::<i8>().ok()).unwrap_or(-1);
        let wants = parse_gear_wants(parts.get(4).copied().unwrap_or(""));
        let to_x = parts.get(5).and_then(|s| s.parse::<i16>().ok()).unwrap_or(400);
        let to_y = parts.get(6).and_then(|s| s.parse::<i16>().ok()).unwrap_or(336);
        if serial <= 0 || wants.is_empty() {
            return false;
        }
        if self.gear_serial != serial {
            self.gear_serial = serial;
            self.gear_step = 2;
            self.gear_step_ms = now_ms;
            self.gear_put_done = false;
            self.gear_locked = false;
            self.gear_confirmed = false;
            self.gear_zone_tries = 0;
            self.gear_trade_closed_seq = st.trade.closed_seq;
        }

        let worn_slot = find_matching_body_gear(st, world, &wants);
        if let Some(body_idx) = worn_slot {
            if st.free_bag_slots() == 0 {
                self.gear_done = format!("{}|-1|Không đủ chỗ để tháo đồ", serial);
                *status_out = "Không đủ chỗ hành trang để tháo gói đồ".into();
                return true;
            }
            if now_ms - self.gear_last_ms >= 1_200 {
                out.push(tx::get_item(5, body_idx)); // Body -> Bag
                self.gear_last_ms = now_ms;
            }
            self.gear_st = format!("{}|g|2|Tháo gói đồ", serial);
            *status_out = "Đang tháo gói đồ để chuyền...".into();
            return true;
        }

        if st.map_id != KAME_MAP {
            self.gear_st = format!("{}|g|3|Tới Đảo Kame", serial);
            *status_out = "Tới Đảo Kame chuyền gói đồ...".into();
            nav_step_to(nav, KAME_MAP, st, graph, world, now_ms, out);
            return true;
        }
        nav.cancel();

        if to_zone >= 0 && st.zone_id != to_zone {
            if now_ms - self.gear_last_ms >= 2_500 && self.gear_zone_tries < 6 {
                out.push(tx::request_change_zone(to_zone));
                self.gear_last_ms = now_ms;
                self.gear_zone_tries += 1;
            }
            self.gear_st = format!("{}|g|3|Đổi khu {}", serial, to_zone);
            *status_out = format!("Chuyển khu {} gặp người nhận gói đồ...", to_zone);
            return true;
        }

        let (tx_x, tx_y) = st
            .others
            .iter()
            .find(|c| c.char_id == to_cid)
            .map(|c| (c.x, c.y))
            .unwrap_or((to_x, to_y));
        if (st.cx - tx_x).abs() > 30 || (st.cy - tx_y).abs() > 30 {
            crate::world::xmap::move_toward(st, tx_x, tx_y, 96, false, now_ms, &mut self.gear_last_ms, out);
            self.gear_st = format!("{}|g|6|Lại gần người nhận", serial);
            return true;
        }

        if st.trade.open {
            self.gear_st = format!("{}|g|5|Đang giao dịch gói đồ", serial);
            if !self.gear_put_done
                && now_ms - st.trade.opened_ms >= 800
                && now_ms - self.gear_last_ms >= 350
            {
                for slot_idx in collect_matching_bag_slots(st, world, &wants) {
                    out.push(tx::trade_put_item(slot_idx, 1));
                }
                self.gear_put_done = true;
                self.gear_last_ms = now_ms;
            } else if self.gear_put_done && !self.gear_locked && now_ms - self.gear_last_ms >= 900 {
                out.push(tx::trade_lock());
                self.gear_locked = true;
                self.gear_last_ms = now_ms;
            } else if self.gear_locked
                && st.trade.friend_locked
                && !self.gear_confirmed
                && now_ms - self.gear_last_ms >= 500
            {
                if st.trade.friend_money == 0 && st.trade.friend_items.is_empty() {
                    out.push(tx::trade_confirm());
                    self.gear_confirmed = true;
                } else {
                    out.push(tx::trade_cancel());
                }
                self.gear_last_ms = now_ms;
            }
            *status_out = "Đang chuyền gói trang bị...".into();
            return true;
        }

        if self.gear_confirmed && st.trade.closed_seq != self.gear_trade_closed_seq {
            if collect_matching_bag_slots(st, world, &wants).is_empty() {
                self.gear_done = format!("{}|1|Chuyền gói đồ xong", serial);
                *status_out = "Đã chuyền gói trang bị xong".into();
                return true;
            }
            self.gear_put_done = false;
            self.gear_locked = false;
            self.gear_confirmed = false;
        }

        if to_cid > 0
            && st.trade.pending_invite_from == to_cid
            && now_ms - st.trade.pending_invite_ms <= 6_000
            && now_ms - self.gear_last_ms >= 500
        {
            out.push(tx::trade_accept(to_cid));
            st.trade.pending_invite_from = 0;
            self.gear_last_ms = now_ms;
            return true;
        }

        self.gear_st = format!("{}|g|4|Chờ lời mời giao dịch", serial);
        *status_out = "Chờ acc kế tiếp mời giao dịch gói đồ...".into();
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn tick_gear_taker(
        &mut self,
        st: &mut SessionState,
        cfg: &WinDtConfig,
        world: &SharedWorld,
        graph: &MapGraph,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
        status_out: &mut String,
    ) -> bool {
        let parts: Vec<&str> = cfg.gear_take.split('|').collect();
        let serial = parts.first().and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
        let from_cid = parts.get(1).and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
        let wants = parse_gear_wants(parts.get(6).copied().unwrap_or(""));
        if serial <= 0 || wants.is_empty() {
            return false;
        }
        if self.gear_serial != serial {
            self.gear_serial = serial;
            self.gear_step = 11;
            self.gear_step_ms = now_ms;
            self.gear_locked = false;
            self.gear_confirmed = false;
            self.gear_invites = 0;
            self.gear_trade_closed_seq = st.trade.closed_seq;
        }

        if self.gear_step == 15 {
            if let Some(bag_idx) = find_matching_bag_gear(st, world, &wants) {
                if now_ms - self.gear_last_ms >= 1_200 {
                    out.push(tx::get_item(4, bag_idx)); // Bag -> Body equip
                    self.gear_last_ms = now_ms;
                }
                self.gear_st = format!("{}|t|15|Đang mặc gói đồ", serial);
                *status_out = "Đang mặc gói trang bị vừa nhận...".into();
                return true;
            }
            self.gear_done = format!("{}|1|Nhận & mặc gói đồ xong", serial);
            self.gear_spot.clear();
            *status_out = "Đã nhận và mặc xong gói trang bị".into();
            return true;
        }

        if st.free_bag_slots() < wants.len() {
            self.gear_done = format!("{}|-1|Không đủ chỗ để nhận đồ", serial);
            *status_out = "Không đủ ô trống hành trang để nhận gói đồ".into();
            return true;
        }

        if st.map_id != KAME_MAP {
            self.gear_st = format!("{}|t|11|Tới Đảo Kame nhận đồ", serial);
            *status_out = "Tới Đảo Kame nhận gói đồ...".into();
            nav_step_to(nav, KAME_MAP, st, graph, world, now_ms, out);
            return true;
        }
        nav.cancel();

        self.gear_spot = format!("{}|5|{}|{}|{}", serial, st.zone_id, st.cx, st.cy);

        if st.trade.open {
            self.gear_st = format!("{}|t|14|Đang nhận gói đồ", serial);
            if st.trade.friend_locked && !self.gear_locked && now_ms - self.gear_last_ms >= 450 {
                let valid = st.trade.friend_money == 0
                    && !st.trade.friend_items.is_empty()
                    && st.trade.friend_items.len() <= wants.len()
                    && st
                        .trade
                        .friend_items
                        .iter()
                        .all(|it| wants.iter().any(|w| w.tpl == it.template_id));
                if valid {
                    out.push(tx::trade_lock());
                    self.gear_locked = true;
                } else {
                    out.push(tx::trade_cancel());
                }
                self.gear_last_ms = now_ms;
            } else if self.gear_locked && !self.gear_confirmed && now_ms - self.gear_last_ms >= 550
            {
                out.push(tx::trade_confirm());
                self.gear_confirmed = true;
                self.gear_last_ms = now_ms;
            }
            *status_out = "Đang nhận gói trang bị...".into();
            return true;
        }

        if self.gear_confirmed && st.trade.closed_seq != self.gear_trade_closed_seq {
            if !collect_matching_bag_slots(st, world, &wants).is_empty() {
                self.gear_step = 15;
                self.gear_step_ms = now_ms;
                return true;
            }
            self.gear_locked = false;
            self.gear_confirmed = false;
        }

        if let Some(giver) = st.others.iter().find(|c| c.char_id == from_cid) {
            if (st.cx - giver.x).abs() <= 60 && (st.cy - giver.y).abs() <= 60 {
                if self.gear_invites < 6 && now_ms - self.gear_last_ms >= 5_000 {
                    out.push(tx::trade_invite(from_cid));
                    self.gear_invites += 1;
                    self.gear_last_ms = now_ms;
                }
                self.gear_st = format!("{}|t|13|Mời giao dịch gói đồ", serial);
                *status_out = "Đã mời giao dịch nhận gói đồ...".into();
                return true;
            }
        }

        self.gear_st = format!("{}|t|16|Chờ acc cầm đồ tới", serial);
        *status_out = format!("Chờ acc cầm đồ tới Đảo Kame K{}...", st.zone_id);
        true
    }
}

fn parse_gear_wants(raw: &str) -> Vec<GearWant> {
    raw.split(',')
        .filter_map(|p| {
            let mut it = p.trim().split(':');
            let tpl = it.next()?.trim().parse::<i16>().ok()?;
            let sig = it.next().unwrap_or("").trim().to_string();
            Some(GearWant { tpl, sig })
        })
        .collect()
}

fn find_matching_body_gear(
    st: &SessionState,
    world: &SharedWorld,
    wants: &[GearWant],
) -> Option<i8> {
    for w in wants {
        for (i, slot) in st.body.iter().enumerate() {
            if let Some(it) = slot {
                if it.template_id == w.tpl
                    && (w.sig.is_empty() || gear_option_sig(it, world) == w.sig)
                {
                    return Some(i as i8);
                }
            }
        }
    }
    for w in wants {
        for (i, slot) in st.body.iter().enumerate() {
            if let Some(it) = slot {
                if it.template_id == w.tpl {
                    return Some(i as i8);
                }
            }
        }
    }
    None
}

fn find_matching_bag_gear(
    st: &SessionState,
    world: &SharedWorld,
    wants: &[GearWant],
) -> Option<i8> {
    collect_matching_bag_slots(st, world, wants).into_iter().next()
}

fn collect_matching_bag_slots(
    st: &SessionState,
    world: &SharedWorld,
    wants: &[GearWant],
) -> Vec<i8> {
    let mut picked = Vec::new();
    for w in wants {
        let exact = st.bag.iter().enumerate().find_map(|(i, s)| {
            let it = s.as_ref()?;
            if picked.contains(&(i as i8)) {
                return None;
            }
            if it.template_id == w.tpl
                && (w.sig.is_empty() || gear_option_sig(it, world) == w.sig)
            {
                Some(i as i8)
            } else {
                None
            }
        });
        let found = exact.or_else(|| {
            st.bag.iter().enumerate().find_map(|(i, s)| {
                let it = s.as_ref()?;
                if picked.contains(&(i as i8)) {
                    return None;
                }
                if it.template_id == w.tpl {
                    Some(i as i8)
                } else {
                    None
                }
            })
        });
        if let Some(idx) = found {
            picked.push(idx);
        }
    }
    picked
}
