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
            self.gear_last_trade_opened_ms = 0;
            self.gear_no_room_since_ms = 0;
            self.gear_zone_tries = 0;
            self.gear_trade_closed_seq = st.trade.closed_seq;
        }

        // Wait until BAG_ITEMS synced from server before evaluating bag slots or trade state!
        if st.bag.is_empty() && !st.trade.open {
            self.gear_st = format!("{}|g|1|Chờ đồng bộ hành trang", serial);
            *status_out = "Chờ đồng bộ hành trang trước khi tháo gói đồ...".into();
            return true;
        }

        // Handle active trade window FIRST (never blocked by walk/Y-offset!)
        if st.trade.open {
            if st.trade.opened_ms != self.gear_last_trade_opened_ms {
                self.gear_last_trade_opened_ms = st.trade.opened_ms;
                self.gear_put_done = false;
                self.gear_locked = false;
                self.gear_confirmed = false;
            }
            if now_ms - st.trade.opened_ms >= 20_000 && now_ms - self.gear_last_ms >= 1_000 {
                out.push(tx::trade_cancel());
                self.gear_last_ms = now_ms;
                *status_out = "Giao dịch treo >20s -> hủy để mời lại...".into();
                return true;
            }
            self.gear_st = format!("{}|g|5|Đang giao dịch gói đồ", serial);
            if !self.gear_put_done
                && now_ms - st.trade.opened_ms >= 450
                && now_ms - self.gear_last_ms >= 300
            {
                let slots = collect_matching_bag_slots(st, world, &wants);
                for slot_idx in slots {
                    let qty = st
                        .bag
                        .get(slot_idx as usize)
                        .and_then(|s| s.as_ref())
                        .map(|it| it.quantity.max(1))
                        .unwrap_or(1);
                    out.push(tx::trade_put_item(slot_idx, qty));
                }
                self.gear_put_done = true;
                self.gear_last_ms = now_ms;
            } else if self.gear_put_done && !self.gear_locked && now_ms - self.gear_last_ms >= 600 {
                out.push(tx::trade_lock());
                self.gear_locked = true;
                self.gear_last_ms = now_ms;
            } else if self.gear_locked
                && st.trade.friend_locked
                && !self.gear_confirmed
                && now_ms - self.gear_last_ms >= 400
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

        // Always reset trade flags on ANY trade close (including partner cancel before confirm!)
        if st.trade.closed_seq != self.gear_trade_closed_seq {
            self.gear_trade_closed_seq = st.trade.closed_seq;
            self.gear_put_done = false;
            self.gear_locked = false;
            self.gear_confirmed = false;
            if find_matching_body_gear(st, world, &wants).is_none()
                && collect_matching_bag_slots(st, world, &wants).is_empty()
            {
                self.gear_done = format!("{}|1|Chuyền gói đồ xong", serial);
                *status_out = "Đã chuyền gói trang bị xong".into();
                return true;
            }
        }

        let worn_slot = find_matching_body_gear(st, world, &wants);
        if let Some(body_idx) = worn_slot {
            if st.free_bag_slots() == 0 {
                if self.gear_no_room_since_ms == 0 {
                    self.gear_no_room_since_ms = now_ms;
                }
                if now_ms - self.gear_no_room_since_ms >= 4_000 {
                    self.gear_done = format!("{}|-1|Không đủ chỗ để tháo đồ", serial);
                    *status_out = "Không đủ chỗ hành trang để tháo gói đồ".into();
                } else {
                    *status_out = "Chờ trống ô hành trang để tháo gói đồ...".into();
                }
                return true;
            }
            self.gear_no_room_since_ms = 0;
            if now_ms - self.gear_last_ms >= 700 {
                out.push(tx::get_item(5, body_idx)); // Body -> Bag
                self.gear_last_ms = now_ms;
            }
            self.gear_st = format!("{}|g|2|Tháo gói đồ", serial);
            *status_out = "Đang tháo gói đồ để chuyền...".into();
            return true;
        }
        self.gear_no_room_since_ms = 0;

        if st.map_id != KAME_MAP {
            self.gear_st = format!("{}|g|3|Tới Đảo Kame", serial);
            *status_out = "Tới Đảo Kame chuyền gói đồ...".into();
            nav_step_to(nav, KAME_MAP, st, graph, world, now_ms, out);
            return true;
        }
        nav.cancel();

        // Accept incoming trade invite from recipient IMMEDIATELY once gear is in bag (never blocked by Y-offset!)
        if to_cid > 0
            && st.trade.pending_invite_from == to_cid
            && now_ms - st.trade.pending_invite_ms <= 8_000
            && now_ms - self.gear_last_ms >= 350
        {
            out.push(tx::trade_accept(to_cid));
            st.trade.pending_invite_from = 0;
            self.gear_last_ms = now_ms;
            self.gear_st = format!("{}|g|5|Chấp nhận giao dịch", serial);
            *status_out = "Chấp nhận lời mời giao dịch gói đồ...".into();
            return true;
        }

        if to_zone >= 0 && st.zone_id != to_zone {
            // TeaMobi zone-change cooldown is 10s; retry every 4s without permanent 6-try cap!
            if now_ms - self.gear_last_ms >= 4_000 {
                out.push(tx::request_change_zone(to_zone));
                self.gear_last_ms = now_ms;
                self.gear_zone_tries = self.gear_zone_tries.wrapping_add(1);
            }
            self.gear_st = format!("{}|g|3|Đổi khu {}", serial, to_zone);
            *status_out = format!("Chuyển khu {} gặp người nhận gói đồ...", to_zone);
            return true;
        }

        let (tx_x, raw_y) = st
            .others
            .iter()
            .find(|c| c.char_id == to_cid)
            .map(|c| (c.x, c.y))
            .unwrap_or((to_x, to_y));
        let tx_y = st
            .map_grid
            .as_ref()
            .map(|g| g.find_floor_y(&st.tile_types, tx_x, raw_y))
            .unwrap_or(raw_y);
        if (st.cx - tx_x).abs() > 48 || (st.cy - tx_y).abs() > 64 {
            crate::world::xmap::move_toward(st, tx_x, tx_y, 96, false, now_ms, &mut self.gear_last_ms, out);
            self.gear_st = format!("{}|g|6|Lại gần người nhận", serial);
            *status_out = "Lại gần acc kế tiếp để chuyền gói đồ...".into();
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
            self.gear_last_trade_opened_ms = 0;
            self.gear_no_room_since_ms = 0;
            self.gear_equip_tries = 0;
            self.gear_invites = 0;
            self.gear_trade_closed_seq = st.trade.closed_seq;
        }

        if self.gear_step == 15 {
            let max_tries = (wants.len() as u8).saturating_mul(2).saturating_add(4);
            if self.gear_equip_tries < max_tries {
                if let Some(bag_idx) = find_matching_bag_gear(st, world, &wants) {
                    if now_ms - self.gear_last_ms >= 650 {
                        out.push(tx::get_item(4, bag_idx)); // Bag -> Body equip
                        self.gear_equip_tries = self.gear_equip_tries.saturating_add(1);
                        self.gear_last_ms = now_ms;
                    }
                    self.gear_st = format!("{}|t|15|Đang mặc gói đồ", serial);
                    *status_out = "Đang mặc gói trang bị vừa nhận...".into();
                    return true;
                }
            }
            self.gear_done = format!("{}|1|Nhận & mặc gói đồ xong", serial);
            self.gear_spot.clear();
            *status_out = "Đã nhận và mặc xong gói trang bị".into();
            return true;
        }

        // CRITICAL: Never abort `no_room` before server sends BAG_ITEMS (`st.bag.is_empty()` on initial login)!
        if st.bag.is_empty() && !st.trade.open {
            self.gear_st = format!("{}|t|10|Chờ đồng bộ hành trang", serial);
            *status_out = "Chờ đồng bộ hành trang để nhận gói đồ...".into();
            return true;
        }
        if !st.trade.open && st.free_bag_slots() < wants.len() {
            if self.gear_no_room_since_ms == 0 {
                self.gear_no_room_since_ms = now_ms;
            }
            if now_ms - self.gear_no_room_since_ms >= 4_000 {
                self.gear_done = format!("{}|-1|Không đủ chỗ để nhận đồ", serial);
                *status_out = "Không đủ ô trống hành trang để nhận gói đồ".into();
            } else {
                *status_out = "Đang kiểm tra ô trống hành trang nhận gói đồ...".into();
            }
            return true;
        }
        self.gear_no_room_since_ms = 0;

        if st.map_id != KAME_MAP {
            self.gear_st = format!("{}|t|11|Tới Đảo Kame nhận đồ", serial);
            *status_out = "Tới Đảo Kame nhận gói đồ...".into();
            nav_step_to(nav, KAME_MAP, st, graph, world, now_ms, out);
            return true;
        }
        nav.cancel();

        self.gear_spot = format!("{}|5|{}|{}|{}", serial, st.zone_id, st.cx, st.cy);

        if st.trade.open {
            if st.trade.opened_ms != self.gear_last_trade_opened_ms {
                self.gear_last_trade_opened_ms = st.trade.opened_ms;
                self.gear_locked = false;
                self.gear_confirmed = false;
            }
            if now_ms - st.trade.opened_ms >= 20_000 && now_ms - self.gear_last_ms >= 1_000 {
                out.push(tx::trade_cancel());
                self.gear_last_ms = now_ms;
                *status_out = "Giao dịch treo >20s -> hủy để mời lại...".into();
                return true;
            }
            self.gear_st = format!("{}|t|14|Đang nhận gói đồ", serial);
            if st.trade.friend_locked && !self.gear_locked && now_ms - self.gear_last_ms >= 350 {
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
            } else if self.gear_locked && !self.gear_confirmed && now_ms - self.gear_last_ms >= 400
            {
                out.push(tx::trade_confirm());
                self.gear_confirmed = true;
                self.gear_last_ms = now_ms;
            }
            *status_out = "Đang nhận gói trang bị...".into();
            return true;
        }

        if st.trade.closed_seq != self.gear_trade_closed_seq {
            self.gear_trade_closed_seq = st.trade.closed_seq;
            let was_confirmed = self.gear_confirmed;
            self.gear_locked = false;
            self.gear_confirmed = false;
            if was_confirmed && !collect_matching_bag_slots(st, world, &wants).is_empty() {
                self.gear_step = 15;
                self.gear_step_ms = now_ms;
                self.gear_equip_tries = 0;
                return true;
            }
        }

        if from_cid > 0 {
            if let Some(giver) = st.others.iter().find(|c| c.char_id == from_cid).cloned() {
                if (st.cx - giver.x).abs() > 64 || (st.cy - giver.y).abs() > 64 {
                    let gy = st
                        .map_grid
                        .as_ref()
                        .map(|g| g.find_floor_y(&st.tile_types, giver.x, giver.y))
                        .unwrap_or(giver.y);
                    crate::world::xmap::move_toward(st, giver.x, gy, 96, false, now_ms, &mut self.gear_last_ms, out);
                    self.gear_st = format!("{}|t|12|Lại gần acc cầm đồ", serial);
                    *status_out = "Lại gần acc cầm đồ để mời giao dịch...".into();
                    return true;
                }
                // Never permanently cap invites at 6 (TeaMobi trade CD is ~30s after previous trade)!
                let invite_cd = if self.gear_invites > 0 && self.gear_invites % 3 == 0 {
                    10_000
                } else {
                    4_500
                };
                if self.gear_last_ms == 0 || now_ms - self.gear_last_ms >= invite_cd {
                    out.push(tx::trade_invite(from_cid));
                    self.gear_invites = self.gear_invites.wrapping_add(1);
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
