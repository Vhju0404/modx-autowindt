//! Server-authoritative NRO Trade (`cmd = -86`) & Home Box Stash/Unstash (`cmd = -40`)
//! powering BOTH **GearPlan** (luân chuyển sét đồ giữa Acc Chính) and **GomPlan** (gom Ngọc Rồng về Acc GOM).

use std::collections::HashMap;

use crate::bot::dt_config::{home_map_for_gender, nav_step_to, WinDtConfig, BOX_NPC, KAME_MAP};
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::world::graph::MapGraph;
use crate::world::shared::SharedWorld;
use crate::world::xmap::Navigator;

#[derive(Default)]
pub struct DtTradeEngine {
    // GearPlan state (`dt_gear.rs`)
    pub gear_st: String,
    pub gear_spot: String,
    pub gear_done: String,
    pub(crate) gear_serial: i32,
    pub(crate) gear_step: u8,
    pub(crate) gear_step_ms: i64,
    pub(crate) gear_last_ms: i64,
    pub(crate) gear_put_done: bool,
    pub(crate) gear_locked: bool,
    pub(crate) gear_confirmed: bool,
    pub(crate) gear_trade_closed_seq: u64,
    pub(crate) gear_last_trade_opened_ms: i64,
    pub(crate) gear_no_room_since_ms: i64,
    pub(crate) gear_equip_tries: u8,
    pub(crate) gear_invites: u8,
    pub(crate) gear_zone_tries: u8,
    pub(crate) gear_wear_last_ms: i64,

    // GomPlan state
    pub giv_r: String,
    pub giv_s: String,
    pub giv_done: String,
    pub giv_stash: String,
    pub giv_unstash: String,
    gom_serial: i32,
    gom_put_done: bool,
    gom_locked: bool,
    gom_confirmed: bool,
    gom_trade_closed_seq: u64,
    gom_last_trade_opened_ms: i64,
    gom_last_ms: i64,
    gom_invites: u8,
    gom_zone_tries: u8,
    gom_stash_serial: i32,
    gom_unstash_serial: i32,
    gom_box_opened_ms: i64,
    gom_danger_switch_ms: i64,
}

impl DtTradeEngine {
    pub fn on_reconnect(&mut self) {
        self.gear_step = 0;
        self.gear_put_done = false;
        self.gear_locked = false;
        self.gear_confirmed = false;
        self.gear_last_trade_opened_ms = 0;
        self.gear_no_room_since_ms = 0;
        self.gear_equip_tries = 0;
        self.gear_invites = 0;
        self.gear_zone_tries = 0;
        self.gom_put_done = false;
        self.gom_locked = false;
        self.gom_confirmed = false;
        self.gom_last_trade_opened_ms = 0;
        self.gom_invites = 0;
        self.gom_zone_tries = 0;
        self.gom_box_opened_ms = 0;
    }

    pub fn is_busy(&self, cfg: &WinDtConfig) -> bool {
        !cfg.gear_give.is_empty()
            || !cfg.gear_take.is_empty()
            || !cfg.give_take.is_empty()
            || !cfg.give_allow.is_empty()
            || !cfg.give_stash.is_empty()
            || !cfg.give_unstash.is_empty()
            || cfg.is_gom()
    }

    /// Priority 1: `ModGive` (Gom-Phát & Home Box Stash/Unstash). Returns `true` if it owns this tick.
    pub fn tick_gom(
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
        if !cfg.gom_recv_enabled && !cfg.gom_send_enabled && !cfg.is_gom() {
            self.giv_r.clear();
            self.giv_s.clear();
            return false;
        }

        // 1A. Home Box Unstash (Acc GOM taking Dragon Balls from box for Bà Hạt Mít fusion)
        if !cfg.give_unstash.is_empty() {
            let (serial, reqs) = parse_serial_qty_map(&cfg.give_unstash);
            if serial > 0 && self.gom_unstash_serial != serial {
                return self.tick_box_transfer(
                    st, world, graph, nav, now_ms, out, status_out, serial, &reqs, false,
                );
            }
        }

        // 1B. Home Box Stash (Acc GOM storing full bag of Dragon Balls into box)
        if !cfg.give_stash.is_empty() {
            let serial = cfg.give_stash.trim().parse::<i32>().unwrap_or(0);
            if serial > 0 && self.gom_stash_serial != serial {
                let mut reqs = HashMap::new();
                for tpl in 14..=20 {
                    reqs.insert(tpl, 999);
                }
                return self.tick_box_transfer(
                    st, world, graph, nav, now_ms, out, status_out, serial, &reqs, true,
                );
            }
        }

        // 1C. Acc GOM Receiver on Đảo Kame (Map 5)
        if cfg.gom_recv_enabled || cfg.is_gom() {
            return self.tick_gom_receiver(st, cfg, graph, world, nav, now_ms, out, status_out);
        }

        // 1D. Main Sender yielding only when it actually has goods meeting threshold or active allow
        if cfg.gom_send_enabled && !cfg.give_to.is_empty() {
            let has_active_allow = !cfg.give_allow.is_empty();
            let has_goods = has_sendable_dragon_balls(st, cfg);
            if has_active_allow || has_goods {
                return self.tick_gom_sender(st, cfg, graph, world, nav, now_ms, out, status_out);
            }
        }

        self.giv_s.clear();
        false
    }

    fn tick_box_transfer(
        &mut self,
        st: &mut SessionState,
        world: &SharedWorld,
        graph: &MapGraph,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
        status_out: &mut String,
        serial: i32,
        reqs: &HashMap<i16, i32>,
        is_stash: bool,
    ) -> bool {
        let home = home_map_for_gender(st.gender);
        if st.map_id != home {
            *status_out = if is_stash {
                "GOM về nhà cất Ngọc Rồng vào rương".into()
            } else {
                "GOM về nhà lấy Ngọc Rồng từ rương".into()
            };
            nav_step_to(nav, home, st, graph, world, now_ms, out);
            return true;
        }
        nav.cancel();

        if let Some(npc) = st.npcs.iter().find(|n| n.template_id == BOX_NPC).cloned() {
            if (st.cx - npc.x).abs() > 45 || (st.cy - npc.y).abs() > 45 {
                crate::world::xmap::move_toward(st, npc.x, npc.y, 96, false, now_ms, &mut self.gom_last_ms, out);
                return true;
            }
            if self.gom_box_opened_ms == 0 || now_ms - self.gom_box_opened_ms > 15_000 {
                out.push(tx::open_menu(BOX_NPC as i16));
                st.last_opened_npc_id = BOX_NPC as i16;
                self.gom_box_opened_ms = now_ms;
                self.gom_last_ms = now_ms;
                return true;
            }
        }

        if now_ms - self.gom_last_ms < 650 {
            return true;
        }

        if is_stash {
            // Bag -> Box (`cmd=-40`, type=1)
            let next_slot = st.bag.iter().enumerate().find_map(|(i, s)| {
                let it = s.as_ref()?;
                if reqs.contains_key(&it.template_id) && it.quantity > 0 && st.box_qty(it.template_id) < 999 {
                    Some(i as i8)
                } else {
                    None
                }
            });
            if let Some(idx) = next_slot {
                out.push(tx::get_item(1, idx));
                self.gom_last_ms = now_ms;
                *status_out = "Đang cất Ngọc Rồng vào rương...".into();
                return true;
            }
            self.gom_stash_serial = serial;
            self.giv_stash = format!("{}|xong", serial);
            self.gom_box_opened_ms = 0;
            *status_out = "Đã cất Ngọc Rồng xong".into();
            return true;
        } else {
            // Box -> Bag (`cmd=-40`, type=0)
            let next_slot = st.box_items.iter().enumerate().find_map(|(i, s)| {
                let it = s.as_ref()?;
                let want = reqs.get(&it.template_id).copied().unwrap_or(0);
                if want > 0 && it.quantity > 0 && st.bag_qty(it.template_id) < 999 && st.free_bag_slots() > 0 {
                    Some(i as i8)
                } else {
                    None
                }
            });
            if let Some(idx) = next_slot {
                out.push(tx::get_item(0, idx));
                self.gom_last_ms = now_ms;
                *status_out = "Đang lấy Ngọc Rồng từ rương...".into();
                return true;
            }
            self.gom_unstash_serial = serial;
            self.giv_unstash = format!("{}|xong", serial);
            self.gom_box_opened_ms = 0;
            *status_out = "Đã lấy Ngọc Rồng từ rương xong".into();
            return true;
        }
    }

    fn tick_gom_receiver(
        &mut self,
        st: &mut SessionState,
        cfg: &WinDtConfig,
        graph: &MapGraph,
        world: &SharedWorld,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
        status_out: &mut String,
    ) -> bool {
        if st.map_id != KAME_MAP {
            self.giv_r = format!("1|0|{}|{}|{}", st.zone_id, st.cx, st.cy);
            *status_out = "Acc GOM đang tới Đảo Kame...".into();
            nav_step_to(nav, KAME_MAP, st, graph, world, now_ms, out);
            return true;
        }
        nav.cancel();

        // Boss/PK danger safety on Map 5 (`300x200` dodge + switch least-crowded zone)
        let danger = st.others.iter().any(|c| {
            c.char_id < 0
                && matches!(c.type_pk, 3 | 5)
                && !c.is_die
                && (c.x - st.cx).abs() <= 300
                && (c.y - st.cy).abs() <= 200
        });
        if danger && !st.trade.open && now_ms - self.gom_danger_switch_ms >= 5_000 {
            if let Some(z) = st
                .zones
                .iter()
                .filter(|z| z.zone_id != st.zone_id && z.num_players < z.max_players)
                .min_by_key(|z| z.num_players)
            {
                out.push(tx::request_change_zone(z.zone_id));
                self.gom_danger_switch_ms = now_ms;
                *status_out = format!("GOM né Boss -> chuyển khu {}", z.zone_id);
                return true;
            }
            out.push(tx::open_ui_zone());
            self.gom_danger_switch_ms = now_ms;
        }

        // Active trade directive: `serial|senderCid|senderName|id:qty,...`
        if !cfg.give_take.is_empty() {
            let parts: Vec<&str> = cfg.give_take.split('|').collect();
            let serial = parts.first().and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
            let sender_cid = parts.get(1).and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
            let allow_map = parse_qty_map(parts.get(3).copied().unwrap_or(""));
            if serial > 0 && sender_cid > 0 {
                if self.gom_serial != serial {
                    self.gom_serial = serial;
                    self.gom_locked = false;
                    self.gom_confirmed = false;
                    self.gom_invites = 0;
                    self.gom_trade_closed_seq = st.trade.closed_seq;
                }
                self.giv_r = format!("4|0|{}|{}|{}", st.zone_id, st.cx, st.cy);
                if st.trade.open {
                    if st.trade.opened_ms != self.gom_last_trade_opened_ms {
                        self.gom_last_trade_opened_ms = st.trade.opened_ms;
                        self.gom_locked = false;
                        self.gom_confirmed = false;
                    }
                    if now_ms - st.trade.opened_ms >= 25_000 && now_ms - self.gom_last_ms >= 1_000 {
                        out.push(tx::trade_cancel());
                        self.gom_last_ms = now_ms;
                        return true;
                    }
                    if st.trade.friend_locked && !self.gom_locked && now_ms - self.gom_last_ms >= 450 {
                        let valid = st.trade.friend_money == 0
                            && !st.trade.friend_items.is_empty()
                            && st.trade.friend_items.iter().all(|it| {
                                let max_q = allow_map.get(&it.template_id).copied().unwrap_or(0);
                                max_q > 0 && it.quantity <= max_q && st.bag_qty(it.template_id) + it.quantity <= 999
                            });
                        if valid {
                            out.push(tx::trade_lock());
                            self.gom_locked = true;
                        } else {
                            out.push(tx::trade_cancel());
                        }
                        self.gom_last_ms = now_ms;
                    } else if self.gom_locked && !self.gom_confirmed && now_ms - self.gom_last_ms >= 550 {
                        out.push(tx::trade_confirm());
                        self.gom_confirmed = true;
                        self.gom_last_ms = now_ms;
                    }
                    *status_out = format!("GOM đang giao dịch nhận NR (serial #{})", serial);
                    return true;
                }
                if st.trade.closed_seq != self.gom_trade_closed_seq {
                    self.gom_trade_closed_seq = st.trade.closed_seq;
                    let was_confirmed = self.gom_confirmed;
                    self.gom_confirmed = false;
                    self.gom_locked = false;
                    if was_confirmed {
                        self.giv_done = format!("{}|1|nhận xong", serial);
                        *status_out = "GOM đã nhận Ngọc Rồng xong".into();
                        return true;
                    }
                }
                // Invite sender if present in zone (never permanently stop retrying after 6 attempts!)
                if let Some(peer) = st.others.iter().find(|c| c.char_id == sender_cid).cloned() {
                    let invite_cd = if self.gom_invites > 0 && self.gom_invites % 3 == 0 {
                        10_000
                    } else {
                        4_500
                    };
                    if (st.cx - peer.x).abs() > 60 || (st.cy - peer.y).abs() > 60 {
                        crate::world::xmap::move_toward(st, peer.x, peer.y, 96, false, now_ms, &mut self.gom_last_ms, out);
                    } else if self.gom_last_ms == 0 || now_ms - self.gom_last_ms >= invite_cd {
                        out.push(tx::trade_invite(sender_cid));
                        self.gom_invites = self.gom_invites.wrapping_add(1);
                        self.gom_last_ms = now_ms;
                    }
                    *status_out = format!("GOM mời giao dịch {}...", peer.name);
                } else {
                    *status_out = "GOM chờ acc gửi tới Đảo Kame...".into();
                }
                return true;
            }
        }

        self.giv_r = format!("2|1|{}|{}|{}", st.zone_id, st.cx, st.cy);
        *status_out = format!("Acc GOM trực tại Đảo Kame K{}", st.zone_id);
        true
    }

    fn tick_gom_sender(
        &mut self,
        st: &mut SessionState,
        cfg: &WinDtConfig,
        graph: &MapGraph,
        world: &SharedWorld,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
        status_out: &mut String,
    ) -> bool {
        // Parse `give_to`: `recvCid|recvName|zone|x|y`
        let parts: Vec<&str> = cfg.give_to.split('|').collect();
        let recv_cid = parts.first().and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
        let recv_zone = parts.get(2).and_then(|s| s.parse::<i8>().ok()).unwrap_or(-1);
        let recv_x = parts.get(3).and_then(|s| s.parse::<i16>().ok()).unwrap_or(400);
        let recv_y = parts.get(4).and_then(|s| s.parse::<i16>().ok()).unwrap_or(336);

        if st.map_id != KAME_MAP {
            self.giv_s = format!("11|0|{}|0", st.zone_id);
            *status_out = "Tới Đảo Kame giao Ngọc Rồng cho Acc GOM...".into();
            nav_step_to(nav, KAME_MAP, st, graph, world, now_ms, out);
            return true;
        }
        nav.cancel();

        if recv_zone >= 0 && st.zone_id != recv_zone {
            if now_ms - self.gom_last_ms >= 2_500 && self.gom_zone_tries < 6 {
                out.push(tx::request_change_zone(recv_zone));
                self.gom_last_ms = now_ms;
                self.gom_zone_tries += 1;
            }
            self.giv_s = format!("12|0|{}|0", st.zone_id);
            *status_out = format!("Chuyển khu {} gặp Acc GOM...", recv_zone);
            return true;
        }
        self.gom_zone_tries = 0;

        if (st.cx - recv_x).abs() > 45 || (st.cy - recv_y).abs() > 45 {
            crate::world::xmap::move_toward(st, recv_x, recv_y, 96, false, now_ms, &mut self.gom_last_ms, out);
            self.giv_s = format!("12|0|{}|0", st.zone_id);
            return true;
        }

        let (allow_serial, allow_map) = parse_serial_qty_map(&cfg.give_allow);
        if allow_serial > 0 && self.gom_serial != allow_serial {
            self.gom_serial = allow_serial;
            self.gom_put_done = false;
            self.gom_locked = false;
            self.gom_confirmed = false;
        }

        if st.trade.open {
            if st.trade.opened_ms != self.gom_last_trade_opened_ms {
                self.gom_last_trade_opened_ms = st.trade.opened_ms;
                self.gom_put_done = false;
                self.gom_locked = false;
                self.gom_confirmed = false;
            }
            if now_ms - st.trade.opened_ms >= 25_000 && now_ms - self.gom_last_ms >= 1_000 {
                out.push(tx::trade_cancel());
                self.gom_last_ms = now_ms;
                return true;
            }
            self.giv_s = format!("14|0|{}|0", st.zone_id);
            if !self.gom_put_done && now_ms - st.trade.opened_ms >= 750 && now_ms - self.gom_last_ms >= 350 {
                let mut sent_stacks = 0usize;
                for (i, slot) in st.bag.iter().enumerate() {
                    if sent_stacks >= 12 {
                        break;
                    }
                    let Some(it) = slot else { continue };
                    let want = allow_map.get(&it.template_id).copied().unwrap_or(0);
                    if want > 0 && it.quantity > 0 {
                        let put_q = it.quantity.min(want);
                        out.push(tx::trade_put_item(i as i8, put_q));
                        sent_stacks += 1;
                    }
                }
                self.gom_put_done = true;
                self.gom_last_ms = now_ms;
            } else if self.gom_put_done && !self.gom_locked && now_ms - self.gom_last_ms >= 850 {
                out.push(tx::trade_lock());
                self.gom_locked = true;
                self.gom_last_ms = now_ms;
            } else if self.gom_locked && st.trade.friend_locked && !self.gom_confirmed && now_ms - self.gom_last_ms >= 500 {
                out.push(tx::trade_confirm());
                self.gom_confirmed = true;
                self.gom_last_ms = now_ms;
            }
            *status_out = "Đang giao Ngọc Rồng cho Acc GOM...".into();
            return true;
        }

        // Accept trade invite from expected Acc GOM when allowed
        if allow_serial > 0
            && st.trade.pending_invite_from == recv_cid
            && recv_cid > 0
            && now_ms - st.trade.pending_invite_ms <= 6_000
            && now_ms - self.gom_last_ms >= 500
        {
            out.push(tx::trade_accept(recv_cid));
            st.trade.pending_invite_from = 0;
            self.gom_last_ms = now_ms;
            return true;
        }

        self.giv_s = format!("13|1|{}|0", st.zone_id);
        *status_out = "Chờ Acc GOM mời giao dịch...".into();
        true
    }
}

fn parse_qty_map(raw: &str) -> HashMap<i16, i32> {
    let mut m = HashMap::new();
    for part in raw.split(',') {
        let mut it = part.trim().split(':');
        if let (Some(k), Some(v)) = (it.next(), it.next()) {
            if let (Ok(id), Ok(q)) = (k.trim().parse::<i16>(), v.trim().parse::<i32>()) {
                if q > 0 {
                    m.insert(id, q);
                }
            }
        }
    }
    m
}

fn parse_serial_qty_map(raw: &str) -> (i32, HashMap<i16, i32>) {
    let mut it = raw.splitn(2, '|');
    let serial = it.next().and_then(|s| s.trim().parse::<i32>().ok()).unwrap_or(0);
    let map = parse_qty_map(it.next().unwrap_or(""));
    (serial, map)
}

fn has_sendable_dragon_balls(st: &SessionState, cfg: &WinDtConfig) -> bool {
    for &(tpl, min_q) in &cfg.gom_send_thresholds {
        if cfg.give_full.contains(&tpl) {
            continue;
        }
        if st.bag_qty(tpl) >= min_q.max(1) {
            return true;
        }
    }
    false
}
