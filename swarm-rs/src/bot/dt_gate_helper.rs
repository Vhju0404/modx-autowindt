//! Helper (`ROLE_COMP` / `role == "sub"`) gate coordination & `ModDtFix` text/coord helpers.

use crate::bot::dt_config::{
    is_camp_map, nav_step_to, WinDtConfig, GATE_MAP, GATE_NPC, GATE_X, GATE_Y, OPEN_DX, OPEN_DY,
    SUB_MIN_GEM, SUB_MIN_SDG,
};
use crate::bot::dt_gate::DtGateState;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::text::fold_vi;
use crate::world::graph::MapGraph;
use crate::world::shared::SharedWorld;
use crate::world::xmap::Navigator;

impl DtGateState {
    /// Tick for Helper (`ROLE_COMP` / `role == "sub"`) — stands beside Main at Map 27 NPC 25,
    /// and opens Doanh Trại when `cfg.camp_go` ends with `|open` or `|openfree`.
    #[allow(clippy::too_many_arguments)]
    pub fn tick_helper(
        &mut self,
        st: &mut SessionState,
        cfg: &WinDtConfig,
        world: &SharedWorld,
        graph: &MapGraph,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
        status_out: &mut String,
    ) {
        if is_camp_map(st.map_id) {
            if self.helper_entered_camp_ms == 0 {
                self.helper_entered_camp_ms = now_ms;
            }
            self.dt_open = "opened".into();
            let elapsed = now_ms - self.helper_entered_camp_ms;
            let main_cid = cfg
                .camp_go
                .split('|')
                .nth(1)
                .and_then(|s| s.parse::<i32>().ok())
                .unwrap_or(0);
            let main_inside = main_cid > 0 && st.others.iter().any(|c| c.char_id == main_cid);
            if main_inside || elapsed >= 15_000 {
                self.helper_need_exit = true;
                *status_out = "Acc phụ đã mở trại xong -> quay về Map 27".into();
            } else {
                *status_out = "Acc phụ đã mở trại — chờ Acc chính vào...".into();
            }
            return;
        }
        self.helper_entered_camp_ms = 0;
        self.helper_need_exit = false;

        let parts: Vec<&str> = cfg.camp_go.split('|').collect();
        let target_zone = parts.first().and_then(|s| s.parse::<i8>().ok()).unwrap_or(-1);
        let main_cid = parts.get(1).and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
        let open_mode = parts.get(3).copied().unwrap_or("");
        let want_open = open_mode == "open" || open_mode == "openfree";
        let open_free_only = open_mode == "openfree";

        if st.map_id != GATE_MAP {
            self.dt_spot.clear();
            self.dt_ready = false;
            *status_out = "Acc phụ tới Rừng Bamboo (Map 27)...".into();
            nav_step_to(nav, GATE_MAP, st, graph, world, now_ms, out);
            return;
        }
        nav.cancel();
        self.dt_spot = format!("27|{}", st.zone_id);

        if target_zone >= 0 && st.zone_id != target_zone {
            self.dt_ready = false;
            if now_ms - self.last_zone_ms >= 2_500 {
                out.push(tx::request_change_zone(target_zone));
                self.last_zone_ms = now_ms;
            }
            *status_out = format!("Acc phụ chuyển khu {} gặp Acc chính...", target_zone);
            return;
        }

        let (nx, ny) = st
            .npcs
            .iter()
            .find(|n| n.template_id == GATE_NPC)
            .map(|n| (n.x, n.y))
            .unwrap_or((GATE_X, GATE_Y));
        let main_pos = st
            .others
            .iter()
            .find(|c| main_cid > 0 && c.char_id == main_cid && !c.is_die)
            .map(|c| (c.x, c.y));
        let (tx_x, tx_y) = main_pos
            .map(|(mx, my)| ((mx - 16).max(40), stand_y_map27(st, mx - 16, my)))
            .unwrap_or(((nx - 28).max(40), stand_y_map27(st, nx - 28, ny)));

        if (st.cx - tx_x).abs() > 36 || (st.cy - tx_y).abs() > 36 {
            if now_ms - self.last_move_ms >= 380 {
                let dx = (tx_x - st.cx).clamp(-180, 180);
                st.cx += dx;
                st.cy = stand_y_map27(st, st.cx, tx_y);
                out.push(tx::char_move(false, st.cx, Some(st.cy)));
                self.last_move_ms = now_ms;
            }
            self.dt_ready = false;
            *status_out = "Acc phụ đi sát cạnh Acc chính tại Lính Canh...".into();
            return;
        }
        self.dt_ready = true;

        if !want_open {
            self.helper_near_since_ms = 0;
            *status_out = format!("Acc phụ đứng kẹp tại Map 27 K{}", st.zone_id);
            return;
        }

        if st.dam_goc <= 0 {
            if self.helper_load_since_ms == 0 {
                self.helper_load_since_ms = now_ms;
            }
            if now_ms - self.helper_load_since_ms > 20_000 {
                self.dt_open = "fail|20 giây chưa đọc được sức đánh gốc / ngọc".into();
            }
            *status_out = "Acc phụ chờ tải chỉ số nhân vật...".into();
            return;
        }
        if st.dam_goc < SUB_MIN_SDG {
            self.dt_open = format!("fail|sức đánh gốc {} (cần từ {})", st.dam_goc, SUB_MIN_SDG);
            self.warn = format!("Acc phụ SĐ gốc {} < {}", st.dam_goc, SUB_MIN_SDG);
            *status_out = self.warn.clone();
            return;
        }
        if !open_free_only && st.luong < SUB_MIN_GEM {
            if self.helper_low_gem_since_ms == 0 {
                self.helper_low_gem_since_ms = now_ms;
            }
            if now_ms - self.helper_low_gem_since_ms >= 3_000 {
                self.dt_open = format!("nogem|{}|{}", st.luong, SUB_MIN_GEM);
                self.warn = format!("Acc phụ hết ngọc xanh (còn {})", st.luong);
                *status_out = self.warn.clone();
            }
            return;
        }
        self.helper_low_gem_since_ms = 0;

        let main_near = main_pos
            .map(|(mx, my)| (st.cx - mx).abs() <= OPEN_DX && (st.cy - my).abs() <= OPEN_DY)
            .unwrap_or(false);
        if !main_near {
            self.helper_near_since_ms = 0;
            *status_out = "Acc phụ chờ Acc chính đứng sát cạnh...".into();
            return;
        }
        if self.helper_near_since_ms == 0 {
            self.helper_near_since_ms = now_ms;
        }
        if now_ms - self.helper_near_since_ms < 2_500 {
            *status_out = "Acc phụ chuẩn bị mở trại (đợi 2.5s)...".into();
            return;
        }

        let crowded = now_ms < self.full_retry_until_ms;
        if let Some(menu) = st.menu.clone() {
            let pick_delay = if crowded { 180 } else { 380 };
            if now_ms - self.last_pick_ms < pick_delay {
                *status_out = if crowded {
                    format!("Acc phụ: Doanh trại đông — spam bấm mở (#{})...", self.full_spam_count)
                } else {
                    "Acc phụ gọi Lính Canh mở trại...".into()
                };
                return;
            }
            if !menu.chat.is_empty() || !menu.options.is_empty() {
                st.last_dialog = Some(format!("{} [{}]", menu.chat.trim(), menu.options.join(" | ")));
                if !menu.chat.is_empty() {
                    self.handle_server_text(&menu.chat, st, cfg, now_ms);
                }
            }
            let crowded = now_ms < self.full_retry_until_ms;
            let opts: Vec<String> = menu
                .options
                .iter()
                .map(|o| fold_vi(o).replace(' ', ""))
                .collect();

            if let Some(idx) = opts.iter().position(|f| f.contains("dongy") && !f.contains("khong"))
            {
                if crowded || self.helper_yes_tries < 3 {
                    out.push(crate::bot::dt_config::reply_menu(&menu, idx as i8));
                    st.menu = None;
                    self.last_pick_ms = now_ms;
                    if !crowded {
                        self.helper_yes_tries += 1;
                    }
                    *status_out = if crowded {
                        format!("Acc phụ: Doanh trại đông — spam xác nhận (#{})...", self.full_spam_count)
                    } else {
                        "Acc phụ xác nhận mở trại...".into()
                    };
                } else {
                    self.dt_open = "fail|Bấm Đồng ý 3 lần không vào được trại".into();
                    st.menu = None;
                }
                return;
            }
            if let Some(idx) = opts.iter().position(|f| {
                f.contains("mienphi")
                    || f.contains("free")
                    || ((f == "vao" || f.starts_with("vaodoanhtrai") || f.starts_with("vao(") || f.contains("phuban"))
                        && !f.contains("ngoc")
                        && !f.contains("gems")
                        && !f.contains("huongdan")
                        && !f.contains("tuchoi"))
            }) {
                out.push(crate::bot::dt_config::reply_menu(&menu, idx as i8));
                st.menu = None;
                self.last_pick_ms = now_ms;
                self.helper_open_tries += 1;
                *status_out = "Acc phụ mở trại miễn phí...".into();
                return;
            }
            if opts
                .iter()
                .any(|f| (f.contains("thamgia") || f.contains("join")) && !f.contains("ngoc"))
            {
                self.dt_open = "running".into();
                st.menu = None;
                *status_out = "Trại bang đang mở -> báo Acc chính Tham gia".into();
                return;
            }
            if let Some(idx) = opts.iter().position(|f| {
                (f.contains("ngoc") || f.contains("gems"))
                    && !f.contains("ngocrong")
                    && !f.contains("hong")
            }) {
                let cost = parse_gem_cost(&opts[idx]).unwrap_or(SUB_MIN_GEM);
                if open_free_only {
                    self.dt_open =
                        "fail|Acc chính chỉ đi lượt miễn phí, Lính Canh đòi ngọc".into();
                    st.menu = None;
                    return;
                }
                if st.luong < cost {
                    self.dt_open = format!("nogem|{}|{}", st.luong, cost);
                    st.menu = None;
                    return;
                }
                out.push(crate::bot::dt_config::reply_menu(&menu, idx as i8));
                st.menu = None;
                self.last_pick_ms = now_ms;
                self.helper_open_tries += 1;
                *status_out = format!("Acc phụ mở trại ({} ngọc xanh)...", cost);
                return;
            }
            let is_ok_btn = |s: &str| s == "ok" || s == "dong";
            if (opts.len() == 1 && is_ok_btn(&opts[0])) || (crowded && !opts.is_empty() && is_ok_btn(&opts[0])) {
                out.push(crate::bot::dt_config::reply_menu(&menu, 0));
                st.menu = None;
                self.last_pick_ms = now_ms;
                if crowded {
                    self.last_open_ms = 0;
                    *status_out = format!("Acc phụ: Doanh trại đông — spam mở trại (#{})...", self.full_spam_count);
                    return;
                }
            }
            st.menu = None;
        }

        let cadence = if crowded { 450 } else { 2_200 };
        if now_ms - self.last_open_ms >= cadence {
            out.push(tx::open_menu(GATE_NPC as i16));
            st.last_opened_npc_id = GATE_NPC as i16;
            self.last_open_ms = now_ms;
        }
        *status_out = if crowded {
            format!("Acc phụ: Doanh trại đông — spam bấm tranh slot (#{})...", self.full_spam_count)
        } else {
            "Acc phụ gọi Lính Canh mở trại...".into()
        };
    }
}

/// Mirror `ModDtFix.normalizeText`: turns crowded/full camp notices into `"Doanh trại đã đầy: ..."`.
pub fn normalize_dt_text(raw: &str) -> String {
    let f = fold_vi(raw).replace(' ', "");
    let is_crowded = f.contains("quadong")
        || f.contains("quatai")
        || f.contains("hientaidangday")
        || f.contains("hientaidaday")
        || f.contains("doanhtraidangday")
        || ((f.contains("dadu") || f.contains("toida") || f.contains("gioihan"))
            && (f.contains("doanhtrai") || f.contains("docnhan") || f.contains("banghoi") || f.contains("khu")))
        || ((f.contains("quaylaisau") || f.contains("thulaikhi") || f.contains("vuilongthulai"))
            && (f.contains("doanhtrai") || f.contains("docnhan") || f.contains("day") || f.contains("dong")));
    if is_crowded && !f.contains("doanhtraidaday") {
        format!("Doanh trại đã đầy: {}", raw)
    } else {
        raw.to_string()
    }
}

/// Mirror `ModDtFix.standY`: on Map 27, adjusts `y - 3` and snaps to floor if within 48px.
pub fn stand_y_map27(st: &SessionState, x: i16, y: i16) -> i16 {
    if st.map_id != GATE_MAP {
        return y;
    }
    let y2 = y.saturating_sub(3);
    if let Some(grid) = st.map_grid.as_ref() {
        let floor = grid.find_floor_y(&st.tile_types, x, y2);
        if (floor - y2).abs() <= 48 {
            return floor;
        }
    }
    y2
}

pub fn parse_gem_cost(folded_no_space: &str) -> Option<i32> {
    let bytes = folded_no_space.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if let Ok(v) = folded_no_space[start..i].parse::<i32>() {
                if (1..=100).contains(&v) {
                    return Some(v);
                }
            }
        } else {
            i += 1;
        }
    }
    None
}

pub fn parse_minutes_left(folded_no_space: &str) -> Option<i32> {
    if !folded_no_space.contains("phut") {
        return None;
    }
    let pos = folded_no_space.find("phut")?;
    let before = &folded_no_space[..pos];
    let digits: String = before
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    digits.parse::<i32>().ok().filter(|&m| (1..=120).contains(&m))
}
