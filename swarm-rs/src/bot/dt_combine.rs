//! Bà Hạt Mít (`NPC 21`, village map `42/43/44`) Auto-Combine Dragon Balls (`7 -> 1` higher star)
//! via NRO `cmd = -81` + NPC confirm menu (`xN` largest valid batch multiplier).

use crate::bot::dt_config::{nav_step_to, village_map_for_gender, WinDtConfig, HAT_MIT_NPC};
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::text::fold_vi;
use crate::world::graph::MapGraph;
use crate::world::shared::SharedWorld;
use crate::world::xmap::Navigator;

#[derive(Default)]
pub struct DtCombineEngine {
    pub active: bool,
    pub status: String,
    pub target_star: i32,
    pub step: u8, // 0=idle/travel, 1=open npc, 2=put slot, 3=confirm menu, 4=wait result
    pub step_at_ms: i64,
    pub last_action_ms: i64,
    pub last_result_seq: u64,
    pub fail_count: u8,
}

impl DtCombineEngine {
    pub fn on_reconnect(&mut self) {
        self.active = false;
        self.step = 0;
        self.step_at_ms = 0;
        self.last_action_ms = 0;
        self.fail_count = 0;
    }

    /// Pick highest star tier (`7 -> 2`) that should be combined, safely preventing `> 999` stack overflow
    /// in `(star - 1)` by recursively fusing `(star - 1)` first when needed.
    pub fn pick_target_star(&self, st: &SessionState, cfg: &WinDtConfig) -> Option<i32> {
        let (bag, _) = st.dragon_ball_counts();
        let forced = cfg.ep_force_now;
        let min_req = if forced { 7 } else { cfg.ep_min.max(7) };

        // 1. Forced stack-overflow / GOM-full guard even when `ep_enabled` is false
        if !cfg.ep_enabled && !forced {
            for star in (2..=7).rev() {
                let qty = bag[(star - 1) as usize];
                if qty < 7 {
                    continue;
                }
                let tpl = (14 + star - 1) as i16;
                let gom_full = cfg.give_full.contains(&tpl);
                if qty >= 999 || (gom_full && qty >= min_req) {
                    if let Some(safe) = safe_tier_for_bag(&bag, star, &[2, 3, 4, 5, 6, 7]) {
                        return Some(safe);
                    }
                }
            }
            return None;
        }

        // 2. Configured tiers (highest star number 7 -> 2 first)
        for star in (2..=7).rev() {
            if !cfg.ep_tiers.contains(&star) {
                continue;
            }
            let qty = bag[(star - 1) as usize];
            if qty >= min_req {
                if let Some(safe) = safe_tier_for_bag(&bag, star, &cfg.ep_tiers) {
                    return Some(safe);
                }
            }
        }
        None
    }

    #[allow(dead_code)]
    pub fn wants_work(&self, st: &SessionState, cfg: &WinDtConfig) -> bool {
        self.pick_target_star(st, cfg).is_some()
    }

    /// Drive one tick of Bà Hạt Mít Dragon Ball fusion. Returns `true` while actively fusing.
    pub fn tick(
        &mut self,
        st: &mut SessionState,
        cfg: &WinDtConfig,
        world: &SharedWorld,
        graph: &MapGraph,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> bool {
        let Some(star) = self.pick_target_star(st, cfg) else {
            self.active = false;
            self.step = 0;
            self.status.clear();
            return false;
        };

        self.active = true;
        self.target_star = star;
        let target_map = village_map_for_gender(st.gender);

        if st.map_id != target_map {
            self.step = 0;
            self.status = format!("Tới Bà Hạt Mít ép NR {}★→{}★", star, star - 1);
            nav_step_to(nav, target_map, st, graph, world, now_ms, out);
            return true;
        }
        nav.cancel();

        // Approach NPC 21 (Bà Hạt Mít)
        let npc = st
            .npcs
            .iter()
            .find(|n| n.template_id == HAT_MIT_NPC)
            .cloned();
        let Some(npc) = npc else {
            self.status = "Tìm NPC Bà Hạt Mít...".into();
            return true;
        };
        if (st.cx - npc.x).abs() > 45 || (st.cy - npc.y).abs() > 45 {
            crate::world::xmap::move_toward(st, npc.x, npc.y, 96, false, now_ms, &mut self.last_action_ms, out);
            self.status = format!("Tới gần Bà Hạt Mít ép {}★", star);
            return true;
        }

        let tpl_id = (14 + star - 1) as i16;
        let bag_slot = st
            .bag
            .iter()
            .enumerate()
            .find_map(|(i, s)| s.as_ref().filter(|it| it.template_id == tpl_id && it.quantity >= 7).map(|it| (i as i8, it.quantity)));
        let Some((slot_idx, bag_qty)) = bag_slot else {
            self.step = 0;
            return true;
        };

        // Handle pending confirmation menu when panel is already open (step 3)
        if let Some(menu) = st.menu.clone() {
            if let Some(idx) = choose_combine_menu_index(&menu.options, st.combine.panel_open, bag_qty) {
                if now_ms - self.last_action_ms >= 450 {
                    out.push(crate::bot::dt_config::reply_menu(&menu, idx as i8));
                    st.menu = None;
                    self.last_action_ms = now_ms;
                    if st.combine.panel_open {
                        self.step = 4;
                        self.step_at_ms = now_ms;
                        self.last_result_seq = st.combine.result_seq;
                        self.status = format!("Đang ép NR {}★→{}★...", star, star - 1);
                    } else {
                        self.step = 2;
                        self.step_at_ms = now_ms;
                    }
                }
                return true;
            } else if now_ms - self.last_action_ms >= 900 {
                // Close unrelated menu
                st.menu = None;
            }
        }

        // Wait for combine result (-81 sub >= 2) up to 7s
        if self.step == 4 {
            if st.combine.result_seq != self.last_result_seq {
                self.step = 2;
                self.step_at_ms = now_ms;
                self.fail_count = 0;
                self.status = format!("Ép NR {}★→{}★ xong", star, star - 1);
                return true;
            }
            if now_ms - self.step_at_ms >= 7_000 {
                self.step = 2;
                self.step_at_ms = now_ms;
            }
            return true;
        }

        // If combine panel is open, send bag slot via cmd=-81
        if st.combine.panel_open {
            if now_ms - self.last_action_ms >= 650 {
                out.push(tx::combine_send(&[slot_idx]));
                self.last_action_ms = now_ms;
                self.step = 3;
                self.step_at_ms = now_ms;
                self.status = format!("Đặt NR {}★ (x{}) vào Bà Hạt Mít", star, bag_qty);
            }
            return true;
        }

        // Otherwise open NPC 21 menu
        if now_ms - self.last_action_ms >= 900 {
            out.push(tx::open_menu(HAT_MIT_NPC as i16));
            st.last_opened_npc_id = HAT_MIT_NPC as i16;
            self.last_action_ms = now_ms;
            self.step = 1;
            self.step_at_ms = now_ms;
            self.status = format!("Mở Bà Hạt Mít ép NR {}★", star);
        }
        true
    }
}

/// Prevent `bag[star - 2] + qty / 7 > 999` by recursively fusing `(star - 1)` first when allowed.
pub fn safe_tier_for_bag(bag: &[i32; 7], star: i32, allowed_tiers: &[i32]) -> Option<i32> {
    if !(2..=7).contains(&star) {
        return None;
    }
    let cur = bag[(star - 1) as usize];
    if cur < 7 {
        return None;
    }
    let next_qty = bag[(star - 2) as usize];
    if next_qty + (cur / 7) <= 999 {
        return Some(star);
    }
    if star > 2 && allowed_tiers.contains(&(star - 1)) && next_qty >= 7 {
        if let Some(deeper) = safe_tier_for_bag(bag, star - 1, allowed_tiers) {
            return Some(deeper);
        }
    }
    if next_qty < 999 {
        Some(star)
    } else {
        None
    }
}

/// Choose NPC 21 menu option:
/// - Before panel open: `"nhapngocrong"` / `"ghepngocrong"` / `"epngocrong"` / `"nangcapngocrong"` / `"ngocrong"`
/// - After panel open: largest batch multiplier `xN` where `7 * N <= bag_qty`, else `"nhap"` / `"dongy"`.
pub fn choose_combine_menu_index(options: &[String], panel_open: bool, bag_qty: i32) -> Option<usize> {
    if !panel_open {
        let keys = [
            "nhapngocrong",
            "ghepngocrong",
            "epngocrong",
            "nangcapngocrong",
            "ngocrong",
        ];
        for key in keys {
            if let Some(pos) = options.iter().position(|opt| {
                let f = fold_vi(opt).replace(' ', "");
                f.contains(key) && !f.contains("dong") && !f.contains("tuchoi")
            }) {
                return Some(pos);
            }
        }
        return None;
    }

    // Panel open -> pick largest `xN` multiplier affordable by `bag_qty` (7 * N <= bag_qty)
    let mut best_mult: Option<(i32, usize)> = None;
    let mut fallback_confirm: Option<usize> = None;
    for (idx, opt) in options.iter().enumerate() {
        let f = fold_vi(opt).replace(' ', "");
        if f.contains("tuchoi") || f == "dong" || f == "khong" {
            continue;
        }
        if let Some(mult) = parse_batch_multiplier(&f) {
            if mult >= 1 && mult <= 1000 && mult * 7 <= bag_qty {
                if best_mult.map(|(m, _)| mult > m).unwrap_or(true) {
                    best_mult = Some((mult, idx));
                }
            }
        } else if fallback_confirm.is_none()
            && (f.contains("nhap") || f.contains("ghep") || f.contains("dongy") || f.contains("nangcap"))
        {
            fallback_confirm = Some(idx);
        }
    }
    best_mult.map(|(_, i)| i).or(fallback_confirm)
}

fn parse_batch_multiplier(folded: &str) -> Option<i32> {
    let bytes = folded.as_bytes();
    for i in 0..bytes.len() {
        if bytes[i] == b'x' && i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit() {
            let mut j = i + 1;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if let Ok(n) = folded[i + 1..j].parse::<i32>() {
                return Some(n);
            }
        }
    }
    None
}
