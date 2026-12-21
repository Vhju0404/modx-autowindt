//! Map `27` (Rừng Bamboo) NPC `25` (Lính Canh) Doanh Trại entry & Main/Helper (`CampDispatch`) protocol.
//! Handles exact TeaMobi menu captions, `ModDtFix` normalization, 3 turns/day (`0/5/10` blue gems),
//! Helper `SĐ gốc >= 300` & `gem >= 5` checks, proximity wait (`110x64` for 2.5s), and `"Tham gia"` rejoin.

use crate::bot::dt_config::{
    current_dt_day_key, nav_step_to, WinDtConfig, GATE_MAP, GATE_NPC, GATE_X, GATE_Y, GEM_COST,
    MATE_DX, MATE_DY, SUB_MIN_GEM,
};
pub use crate::bot::dt_gate_helper::{
    normalize_dt_text, parse_gem_cost, parse_minutes_left, stand_y_map27,
};
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::text::fold_vi;
use crate::world::graph::MapGraph;
use crate::world::shared::SharedWorld;
use crate::world::xmap::Navigator;

#[derive(Default)]
pub struct DtGateState {
    pub runs: i32,
    pub count_day: String,
    pub day_done: bool,
    pub reward_until_ms: i64,
    pub camp_end_ms: i64,
    pub entered_camp_ms: i64,
    pub relogged: bool,
    pub sub_open_active: bool,
    pub sub_open_free_only: bool,
    pub sub_open_exhausted: bool,
    pub sub_open_reason: String,
    pub last_win_ms: i64,
    pub dt_need: String,
    pub dt_spot: String,
    pub dt_ready: bool,
    pub dt_go: bool,
    pub dt_sub_open: String,
    pub dt_open: String,
    pub warn: String,
    pub warn_hint: String,

    // Transient gate timers & counters
    pub full_retry_until_ms: i64,
    pub full_spam_count: u32,
    pub last_gate_chat: String,
    pub backoff_until_ms: i64,
    pub last_open_ms: i64,
    pub last_pick_ms: i64,
    pub last_move_ms: i64,
    pub last_zone_ms: i64,
    pub zone_tries: u8,
    pub pending_yes_ms: i64,
    pub pending_yes_cost: i32,
    pub gem_picks: u8,
    pub ok_only_tries: u8,
    pub error_tries: u8,
    pub join_tries: u8,
    pub clan_once_ms: i64,
    pub peer_opened_ms: i64,
    pub clan_wait_since_ms: i64,
    pub helper_load_since_ms: i64,
    pub helper_low_gem_since_ms: i64,
    pub helper_near_since_ms: i64,
    pub helper_entered_camp_ms: i64,
    pub helper_yes_tries: u8,
    pub helper_open_tries: u8,
    pub helper_need_exit: bool,
    pub surrender_seen: bool,
    pub ninja_stuck_signal: bool,
    pub no_pass_until_ms: i64,
    pub bag_full_signal: bool,
}

impl DtGateState {
    pub fn sync_from_config(&mut self, cfg: &WinDtConfig, now_ms: i64) {
        let today = current_dt_day_key();
        if self.count_day != today {
            if cfg.count_day == today {
                if cfg.runs_today > self.runs {
                    self.runs = cfg.runs_today;
                }
                if cfg.day_done_init {
                    self.day_done = true;
                }
                if cfg.won_until_ms > now_ms {
                    self.reward_until_ms = cfg.won_until_ms;
                }
            } else if !self.count_day.is_empty() {
                // Daily 04:00 AM rollover
                self.runs = 0;
                self.day_done = false;
                self.reward_until_ms = 0;
                self.sub_open_active = false;
                self.sub_open_exhausted = false;
                self.sub_open_reason.clear();
                self.last_win_ms = 0;
                self.warn.clear();
                self.warn_hint.clear();
            }
            self.count_day = today;
        } else if cfg.count_day == self.count_day {
            if cfg.runs_today > self.runs {
                self.runs = cfg.runs_today;
            }
            if cfg.day_done_init {
                self.day_done = true;
            }
        }
        if self.runs >= cfg.effective_max_runs() {
            self.day_done = true;
        }
    }

    pub fn on_reconnect(&mut self) {
        if self.runs > 0 {
            self.relogged = true;
        }
        self.last_open_ms = 0;
        self.last_pick_ms = 0;
        self.last_move_ms = 0;
        self.zone_tries = 0;
        self.pending_yes_ms = 0;
        self.helper_near_since_ms = 0;
        self.helper_load_since_ms = 0;
    }

    pub fn count_mem_string(&self) -> String {
        if self.reward_until_ms > 0 {
            format!("{}|{}|{}", self.count_day, self.runs, self.reward_until_ms)
        } else {
            format!("{}|{}", self.count_day, self.runs)
        }
    }

    pub fn next_gem_cost(&self) -> i32 {
        let idx = (self.runs + 1).clamp(0, 3) as usize;
        GEM_COST[idx]
    }

    pub fn runs_left(&self, cfg: &WinDtConfig) -> bool {
        !self.day_done && self.runs < cfg.effective_max_runs()
    }

    pub fn on_entered_camp(&mut self, cfg: &WinDtConfig, now_ms: i64) {
        self.entered_camp_ms = now_ms;
        self.surrender_seen = false;
        self.ninja_stuck_signal = false;
        self.dt_need.clear();
        self.dt_go = false;
        self.dt_sub_open.clear();
        self.sub_open_active = false;
        self.sub_open_exhausted = false;
        self.sub_open_reason.clear();
        self.gem_picks = 0;
        self.ok_only_tries = 0;
        self.join_tries = 0;
        self.full_retry_until_ms = 0;
        self.full_spam_count = 0;
        self.last_gate_chat.clear();
        self.peer_opened_ms = 0;
        if self.camp_end_ms <= now_ms {
            self.camp_end_ms = now_ms + 1_800_000; // Default 30m camp timer
        }
        if cfg.is_sub() {
            self.dt_open = "opened".into();
            self.helper_entered_camp_ms = now_ms;
            self.helper_need_exit = false;
        }
    }

    pub fn on_turn_won(&mut self, cfg: &WinDtConfig, now_ms: i64) {
        self.runs += 1;
        self.last_win_ms = now_ms;
        if self.camp_end_ms > now_ms {
            self.reward_until_ms = self.camp_end_ms + 3_000;
        } else {
            self.reward_until_ms = now_ms + 30_000;
        }
        if self.runs >= cfg.effective_max_runs() {
            self.day_done = true;
        }
        self.sub_open_active = false;
    }

    /// Normalize & react to TeaMobi server notices (`pending_info_queue` / `pending_dialog_queue` / `popup_text`).
    pub fn handle_server_text(
        &mut self,
        raw: &str,
        st: &SessionState,
        cfg: &WinDtConfig,
        now_ms: i64,
    ) {
        let normalized = normalize_dt_text(raw);
        let f = fold_vi(&normalized).replace(' ', "");
        if f.is_empty() {
            return;
        }

        // 1. Doanh trại đã đầy / quá đông -> continuous rapid spam-click until slot opens (NEVER give up!)
        if f.contains("doanhtraidaday") {
            self.full_retry_until_ms = now_ms + 120_000;
            self.full_spam_count = self.full_spam_count.saturating_add(1);
            self.gem_picks = 0;
            self.ok_only_tries = 0;
            self.error_tries = 0;
            self.helper_yes_tries = 0;
            self.backoff_until_ms = 0;
            return;
        }

        // 2. Surrender / Camp Destroyed -> Turn WON! (Check BEFORE parse_minutes_left because notice contains `"5 phút"`!)
        if f.contains("tachiuthua")
            || f.contains("isurrender")
            || f.contains("traidocnhandabitieudiet")
        {
            self.surrender_seen = true;
            return;
        }

        // 3. Remaining camp timer `"thời gian còn lại là X phút"`
        if let Some(mins) = parse_minutes_left(&f) {
            self.camp_end_ms = now_ms + (mins as i64) * 60_000;
            return;
        }

        // 4. Cannot pass to next map yet
        if f.contains("chuathedenkhuvuc") {
            self.no_pass_until_ms = now_ms + 15_000;
            return;
        }

        // 5. Map 54 Ninja Áo Tím invisible/clones still alive
        if st.map_id == 54 && (f.contains("chuahahetdoi") || f.contains("defeatallopp")) {
            self.ninja_stuck_signal = true;
            return;
        }

        // 6. Bag full notice
        if f.contains("hanhtrang") && (f.contains("day") || f.contains("khongdu") || f.contains("chotrong")) {
            self.bag_full_signal = true;
            return;
        }

        // 7. Generic error at NPC 25
        if f.contains("coloixayra") && st.map_id == GATE_MAP {
            self.error_tries += 1;
            if self.error_tries >= 3 {
                self.backoff_until_ms = now_ms + 60_000;
                self.error_tries = 0;
            }
            return;
        }

        // 8. Need clan mate standing beside NPC 25
        if (f.contains("thanhvien") || f.contains("dongdoi") || f.contains("cungbang") || f.contains("banghoi"))
            && (f.contains("dungcanh") || f.contains("dunggan") || f.contains("obencanh") || f.contains("gannhau") || f.contains("canhben"))
        {
            if !cfg.is_sub() {
                self.dt_need = "comp".into();
            }
            return;
        }

        // 9. Joined camp today / relogged / <48h in clan -> handover to Helper if enabled & not exhausted
        if f.contains("homnaybandathamgia")
            || f.contains("joinedacamptoday")
            || f.contains("davao1lan")
            || f.contains("khongthevaoduocnua")
        {
            self.clan_once_ms = now_ms;
            if !cfg.is_sub() {
                self.trigger_sub_open_or_done(cfg, "Hôm nay đã tham gia doanh trại".into());
            } else {
                self.dt_open = "fail|Acc phụ hôm nay đã tham gia doanh trại".into();
            }
            return;
        }

        if f.contains("gianhapbanghoi") && (f.contains("2ngay") || f.contains("48gio")) {
            if !cfg.is_sub() {
                self.trigger_sub_open_or_done(cfg, "Chưa đủ 2 ngày vào bang (48 giờ)".into());
                if self.day_done {
                    self.warn_hint = "Bật Acc phụ mở trại để acc phụ đủ 2 ngày mở hộ".into();
                }
            } else {
                self.dt_open = "fail|Acc phụ vào bang chưa đủ 2 ngày (48 giờ)".into();
            }
            return;
        }

        if f.contains("khongdu") && f.contains("ngoc") && st.map_id == GATE_MAP {
            if cfg.is_sub() {
                self.dt_open = format!("nogem|{}|{}", st.luong, self.next_gem_cost().max(SUB_MIN_GEM));
            } else {
                self.trigger_sub_open_or_done(
                    cfg,
                    format!("Không đủ ngọc xanh (còn {})", st.luong),
                );
            }
        }
    }

    /// Tick for Main (`ROLE_RUN`) when outside camp (`!is_camp_map(st.map_id)`).
    pub fn tick_main_outside(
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
        self.sync_from_config(cfg, now_ms);
        if let Some(secs) = st.camp_timer_left_secs(now_ms) {
            self.camp_end_ms = now_ms + (secs as i64) * 1000;
            if self.runs > 0 {
                self.reward_until_ms = self.camp_end_ms + 3_000;
            }
        }

        if !self.runs_left(cfg) {
            self.dt_need.clear();
            self.dt_go = false;
            self.dt_sub_open.clear();
            *status_out = format!("Xong Doanh Trại hôm nay ({}/{})", self.runs, cfg.effective_max_runs());
            return;
        }

        if cfg.gear_wait {
            self.dt_need.clear();
            self.dt_go = false;
            *status_out = if cfg.gear_wait_msg.is_empty() {
                "Chờ nhận gói trang bị...".into()
            } else {
                cfg.gear_wait_msg.clone()
            };
            return;
        }

        // Check clan membership (must have clan with >= 3 members)
        if st.clan_id <= 0 || (st.clan_curr_member > 0 && st.clan_curr_member < 3) {
            if self.clan_wait_since_ms == 0 {
                self.clan_wait_since_ms = now_ms;
            }
            if now_ms - self.clan_wait_since_ms > 20_000 {
                self.warn = if st.clan_id <= 0 {
                    "Acc chưa vào Bang hội".into()
                } else {
                    format!("Bang chỉ có {} thành viên (cần >= 3)", st.clan_curr_member)
                };
                self.warn_hint = "Cần vào bang đủ >= 3 thành viên rồi chạy lại".into();
                self.dt_need.clear();
                self.dt_go = false;
                self.dt_sub_open.clear();
                self.day_done = true;
                *status_out = self.warn.clone();
                return;
            }
            *status_out = "Kiểm tra Bang hội (>= 3 thành viên)...".into();
            return;
        }
        self.clan_wait_since_ms = 0;

        // Pre-launch offline helper ONLY when opening a new camp (NOT when rejoining an already-live camp!)
        let camp_live = self.camp_end_ms > now_ms + 15_000;
        self.dt_go = !camp_live;
        if camp_live {
            self.dt_need.clear();
        }

        if st.map_id != GATE_MAP {
            self.dt_spot.clear();
            *status_out = "Di chuyển tới Rừng Bamboo (Map 27)...".into();
            nav_step_to(nav, GATE_MAP, st, graph, world, now_ms, out);
            return;
        }
        nav.cancel();
        self.dt_spot = format!("27|{}", st.zone_id);

        // Optional preferred zone at Map 27
        if cfg.zone27 >= 0 && st.zone_id != cfg.zone27 && self.zone_tries < 3 {
            if now_ms - self.last_zone_ms >= 2_500 {
                out.push(tx::request_change_zone(cfg.zone27));
                self.last_zone_ms = now_ms;
                self.zone_tries += 1;
            }
            *status_out = format!("Chuyển khu {} tại Map 27...", cfg.zone27);
            return;
        }

        // Walk near NPC 25 (Lính Canh) at (1462, 336)
        let (nx, ny) = st
            .npcs
            .iter()
            .find(|n| n.template_id == GATE_NPC)
            .map(|n| (n.x, n.y))
            .unwrap_or((GATE_X, GATE_Y));
        let target_x = (nx - 24).max(40);
        let target_y = stand_y_map27(st, target_x, ny);

        if (st.cx - target_x).abs() > 55 || (st.cy - target_y).abs() > 55 {
            if now_ms - self.last_move_ms >= 380 {
                let dx = (target_x - st.cx).clamp(-180, 180);
                st.cx += dx;
                st.cy = stand_y_map27(st, st.cx, target_y);
                out.push(tx::char_move(false, st.cx, Some(st.cy)));
                self.last_move_ms = now_ms;
            }
            *status_out = "Đi tới Lính Canh (Map 27)...".into();
            return;
        }

        // Wait for previous won camp to close before starting next turn
        if now_ms < self.reward_until_ms {
            let left = (self.reward_until_ms - now_ms) / 1000;
            self.dt_need.clear();
            *status_out = format!("Chờ trại cũ đóng ({}s) để mở lượt {}...", left, self.runs + 1);
            return;
        }

        if now_ms < self.backoff_until_ms {
            let left = (self.backoff_until_ms - now_ms) / 1000;
            *status_out = format!("Tạm nghỉ lỗi Lính Canh ({}s)...", left);
            return;
        }

        // Evaluate whether Helper should open (`sub_open_mode`) — skipped when rejoining an already-live camp!
        if self.sub_open_active && !camp_live {
            self.dt_sub_open = if self.sub_open_free_only { "f".into() } else { "1".into() };
            self.dt_need = "comp".into();
            let peer_code = cfg.camp_peer_st.split('|').next().unwrap_or("");
            if peer_code == "opened" || peer_code == "running" {
                if self.peer_opened_ms == 0 {
                    self.peer_opened_ms = now_ms;
                }
                if now_ms - self.peer_opened_ms < 6_000 {
                    *status_out = "Acc phụ đã mở trại — chờ kéo vào (6s)...".into();
                    return;
                }
                // After 6s not pulled -> click "Tham gia" on NPC 25
                self.tick_join_via_npc25(st, now_ms, out, status_out);
                return;
            } else if peer_code == "fail" || peer_code == "nogem" || cfg.camp_peer == "0" {
                // Helper failed / out of gems / no usable helper -> mark exhausted so we NEVER ping-pong!
                self.sub_open_active = false;
                self.dt_sub_open.clear();
                self.sub_open_exhausted = true;
                if !self.sub_open_reason.is_empty() {
                    let why_peer = if peer_code == "nogem" {
                        "Acc phụ hết ngọc xanh".to_string()
                    } else if peer_code == "fail" {
                        cfg.camp_peer_st.split('|').nth(1).unwrap_or("Acc phụ lỗi").to_string()
                    } else {
                        "không có Acc phụ đủ điều kiện mở".to_string()
                    };
                    self.day_done = true;
                    self.dt_need.clear();
                    self.dt_go = false;
                    self.warn = format!("{} & {}", self.sub_open_reason, why_peer);
                    *status_out = format!("Dừng hôm nay: {}", self.warn);
                    return;
                }
            } else {
                *status_out = "Đứng cạnh Lính Canh chờ Acc phụ mở trại...".into();
                return;
            }
        } else {
            self.dt_sub_open.clear();
        }

        // Check same-clan mate standing beside NPC 25 (`MATE_DX=120, MATE_DY=100`)
        let peer_cid = cfg
            .camp_peer
            .split('|')
            .next()
            .and_then(|s| s.parse::<i32>().ok())
            .unwrap_or(0);
        let mate_here = st.others.iter().any(|c| {
            !c.is_die
                && c.char_id > 0
                && (c.clan_id == st.clan_id || (peer_cid > 0 && c.char_id == peer_cid))
                && (c.x - nx).abs() <= MATE_DX
                && (c.y - ny).abs() <= MATE_DY
        });

        if !camp_live && !mate_here {
            self.dt_need = "comp".into();
            // Still allow checking NPC 25 if a clan camp might already be running (`Tham gia`)
            if !cfg.camp_peer.is_empty() && cfg.camp_peer != "0" {
                *status_out = format!("Chờ đồng đội cùng bang tới cạnh Lính Canh (K{})...", st.zone_id);
                return;
            }
        }

        // Handle NPC 25 open/confirm menu for self-open
        self.tick_talk_gate_main(st, cfg, mate_here, now_ms, out, status_out);
    }

    fn tick_join_via_npc25(
        &mut self,
        st: &mut SessionState,
        now_ms: i64,
        out: &mut Vec<Packet>,
        status_out: &mut String,
    ) {
        if let Some(menu) = st.menu.clone() {
            if let Some(idx) = menu.options.iter().position(|o| {
                let f = fold_vi(o).replace(' ', "");
                (f.contains("thamgia") || f.contains("join")) && !f.contains("ngoc")
            }) {
                if now_ms - self.last_pick_ms >= 500 {
                    out.push(crate::bot::dt_config::reply_menu(&menu, idx as i8));
                    st.menu = None;
                    self.last_pick_ms = now_ms;
                    self.join_tries += 1;
                    *status_out = "Chọn Tham gia trại acc phụ vừa mở...".into();
                }
                return;
            }
            st.menu = None;
        }
        if now_ms - self.last_open_ms >= 1_600 {
            out.push(tx::open_menu(GATE_NPC as i16));
            st.last_opened_npc_id = GATE_NPC as i16;
            self.last_open_ms = now_ms;
            *status_out = "Mở Lính Canh chọn Tham gia...".into();
        }
    }

    fn tick_talk_gate_main(
        &mut self,
        st: &mut SessionState,
        cfg: &WinDtConfig,
        mate_here: bool,
        now_ms: i64,
        out: &mut Vec<Packet>,
        status_out: &mut String,
    ) {
        let crowded = now_ms < self.full_retry_until_ms;
        if let Some(menu) = st.menu.clone() {
            let pick_delay = if crowded { 180 } else { 380 };
            if now_ms - self.last_pick_ms < pick_delay {
                *status_out = self.gate_wait_status(crowded);
                return;
            }
            if !menu.chat.is_empty() || !menu.options.is_empty() {
                let summary = format!("{} [{}]", menu.chat.trim(), menu.options.join(" | "));
                st.last_dialog = Some(summary);
                if !menu.chat.is_empty() {
                    self.last_gate_chat = menu.chat.trim().chars().take(90).collect();
                    self.handle_server_text(&menu.chat, st, cfg, now_ms);
                }
            }
            let crowded = now_ms < self.full_retry_until_ms;
            let opts: Vec<String> = menu
                .options
                .iter()
                .map(|o| fold_vi(o).replace(' ', ""))
                .collect();

            // 1. Confirm "Đồng ý" dialog after selecting open/gem option
            if now_ms - self.pending_yes_ms <= 15_000 {
                if let Some(idx) = opts.iter().position(|f| f.contains("dongy") && !f.contains("khong")) {
                    let cost = parse_gem_cost(&fold_vi(&menu.chat).replace(' ', ""))
                        .unwrap_or(self.pending_yes_cost);
                    if cost == 0 || (cfg.use_gems && st.luong >= cost) {
                        out.push(crate::bot::dt_config::reply_menu(&menu, idx as i8));
                        st.menu = None;
                        self.last_pick_ms = now_ms;
                        self.pending_yes_ms = 0;
                        *status_out = if crowded {
                            format!("Doanh trại đông — spam xác nhận vào (#{})...", self.full_spam_count)
                        } else {
                            format!("Xác nhận mở Doanh Trại lượt {}...", self.runs + 1)
                        };
                        return;
                    } else {
                        st.menu = None;
                        self.pending_yes_ms = 0;
                        self.handle_low_gems(st, cfg, cost);
                        *status_out = self.gate_wait_status(crowded);
                        return;
                    }
                }
            }

            // 2. "Tham gia" (clan camp already open) — NEVER loop into a 0-minute expired or just-won camp!
            if let Some(idx) = opts.iter().position(|f| {
                (f.contains("thamgia") || f.contains("join")) && !f.contains("ngoc") && !f.contains("gems")
            }) {
                let f_chat = fold_vi(&menu.chat).replace(' ', "");
                let zero_left = f_chat.contains("thoigianconlaila0")
                    || f_chat.contains("conlaila0.")
                    || f_chat.contains("conlaila0phut");
                let own_won_closing = self.runs > 0
                    && self.last_win_ms > 0
                    && now_ms - self.last_win_ms < 360_000
                    && parse_minutes_left(&f_chat).map(|m| m <= 5).unwrap_or(false);
                if zero_left || own_won_closing {
                    if let Some(no_idx) = opts.iter().position(|f| f == "khong" || f == "dong" || f == "ok") {
                        out.push(crate::bot::dt_config::reply_menu(&menu, no_idx as i8));
                    }
                    st.menu = None;
                    self.last_pick_ms = now_ms;
                    let cost = self.next_gem_cost();
                    if self.runs > 0
                        && (!cfg.use_gems
                            || (st.luong < cost && (!cfg.sub_open_fallback || self.sub_open_exhausted)))
                    {
                        self.day_done = true;
                        self.dt_need.clear();
                        self.dt_go = false;
                        self.warn = format!(
                            "Đã thắng {} lượt & không đủ {} ngọc xanh mở lượt kế (còn {})",
                            self.runs, cost, st.luong
                        );
                        *status_out = format!("Dừng hôm nay: {}", self.warn);
                    } else {
                        self.reward_until_ms = now_ms + 12_000;
                        *status_out = "Trại cũ còn 0 phút — chờ trại đóng hẳn (12s)...".into();
                    }
                    return;
                }
                out.push(crate::bot::dt_config::reply_menu(&menu, idx as i8));
                st.menu = None;
                self.last_pick_ms = now_ms;
                *status_out = "Tham gia Doanh Trại đang mở...".into();
                return;
            }

            // 3. Free turn ("Vào (miễn phí)" / "Vào doanh trại" / "Vào (phụ bản)")
            if let Some(idx) = opts.iter().position(|f| {
                f.contains("mienphi")
                    || f.contains("free")
                    || ((f == "vao" || f.starts_with("vaodoanhtrai") || f.starts_with("vao(") || f.contains("phuban"))
                        && !f.contains("ngoc")
                        && !f.contains("gems")
                        && !f.contains("huongdan")
                        && !f.contains("tuchoi"))
            }) {
                if mate_here {
                    out.push(crate::bot::dt_config::reply_menu(&menu, idx as i8));
                    st.menu = None;
                    self.last_pick_ms = now_ms;
                    self.pending_yes_ms = now_ms;
                    self.pending_yes_cost = 0;
                    *status_out = if crowded {
                        format!("Doanh trại đông — spam bấm Vào (#{})...", self.full_spam_count)
                    } else {
                        "Chọn Vào Doanh Trại (miễn phí)...".into()
                    };
                } else {
                    self.camp_end_ms = 0; // Camp is no longer live -> need companion!
                    self.dt_go = true;
                    self.dt_need = "comp".into();
                    st.menu = None;
                    *status_out = "Chờ Acc phụ tới đứng cạnh Lính Canh...".into();
                }
                return;
            }

            // 4. Paid blue-gem turn (Turn 2 = 5 gems, Turn 3 = 10 gems; NEVER hồng ngọc)
            if let Some(idx) = opts.iter().position(|f| {
                (f.contains("ngoc") || f.contains("gems"))
                    && !f.contains("ngocrong")
                    && !f.contains("hong")
                    && !f.contains("thamgia")
            }) {
                let cost = parse_gem_cost(&opts[idx]).unwrap_or_else(|| self.next_gem_cost());
                if !cfg.use_gems || self.runs >= cfg.effective_max_runs() {
                    self.day_done = true;
                    st.menu = None;
                    *status_out = "Đã xong lượt miễn phí hôm nay".into();
                    return;
                }
                if st.luong < cost {
                    st.menu = None;
                    self.handle_low_gems(st, cfg, cost);
                    *status_out = self.gate_wait_status(crowded);
                    return;
                }
                if mate_here && (crowded || self.gem_picks < 3) {
                    out.push(crate::bot::dt_config::reply_menu(&menu, idx as i8));
                    st.menu = None;
                    self.last_pick_ms = now_ms;
                    self.pending_yes_ms = now_ms;
                    self.pending_yes_cost = cost;
                    if !crowded {
                        self.gem_picks += 1;
                    }
                    *status_out = format!("Mở Doanh Trại lượt {} ({} ngọc)...", self.runs + 1, cost);
                } else {
                    self.camp_end_ms = 0; // Camp is no longer live -> need companion!
                    self.dt_go = true;
                    self.dt_need = "comp".into();
                    st.menu = None;
                    *status_out = "Chờ Acc phụ tới đứng cạnh Lính Canh...".into();
                }
                return;
            }

            // 5. Close / OK-only menu (including 2-button crowded dialog `[OK | Hướng dẫn thêm]`)
            let is_ok_btn = |s: &str| s == "ok" || s == "dong";
            if (opts.len() == 1 && is_ok_btn(&opts[0])) || (crowded && !opts.is_empty() && is_ok_btn(&opts[0])) {
                out.push(crate::bot::dt_config::reply_menu(&menu, 0));
                st.menu = None;
                self.last_pick_ms = now_ms;
                if crowded {
                    // Crowded camp: dismiss OK and IMMEDIATELY re-open NPC 25 to spam slot!
                    self.last_open_ms = 0;
                    *status_out = format!("Doanh trại đông — spam bấm tranh slot (#{})...", self.full_spam_count);
                    return;
                }
                self.ok_only_tries += 1;
                if self.ok_only_tries >= 3 && cfg.sub_open_fallback && now_ms - self.clan_once_ms < 20_000 {
                    self.sub_open_active = true;
                    self.sub_open_free_only = cfg.effective_max_runs() <= 1;
                    self.dt_need = "comp".into();
                } else {
                    self.dt_need = "comp".into();
                }
                *status_out = self.gate_wait_status(false);
                return;
            }

            st.menu = None;
        }

        let cadence = if crowded { 450 } else { 1_800 };
        if now_ms - self.last_open_ms >= cadence {
            out.push(tx::open_menu(GATE_NPC as i16));
            st.last_opened_npc_id = GATE_NPC as i16;
            self.last_open_ms = now_ms;
        }
        *status_out = self.gate_wait_status(crowded);
    }

    fn gate_wait_status(&self, crowded: bool) -> String {
        if crowded {
            format!("Doanh trại đông — đang spam bấm tranh slot (#{})...", self.full_spam_count)
        } else if !self.last_gate_chat.is_empty() {
            format!("Lính Canh: {}", self.last_gate_chat)
        } else {
            format!("Nói chuyện Lính Canh mở lượt {}...", self.runs + 1)
        }
    }

    fn trigger_sub_open_or_done(&mut self, cfg: &WinDtConfig, reason: String) {
        if cfg.sub_open_fallback && !self.sub_open_exhausted && self.runs_left(cfg) {
            self.sub_open_active = true;
            self.sub_open_free_only = cfg.effective_max_runs() <= 1;
            self.sub_open_reason = reason;
            self.dt_need = "comp".into();
        } else {
            self.day_done = true;
            self.dt_need.clear();
            self.dt_go = false;
            self.dt_sub_open.clear();
            self.warn = reason;
        }
    }

    fn handle_low_gems(&mut self, st: &SessionState, cfg: &WinDtConfig, cost: i32) {
        self.trigger_sub_open_or_done(
            cfg,
            format!("Không đủ ngọc xanh mở Doanh Trại (cần {} ngọc, còn {})", cost, st.luong),
        );
    }
}
