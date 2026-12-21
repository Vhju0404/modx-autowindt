//! Top-level Win Doanh Trại Orchestrator inside `swarm-rs`:
//! Priority order (mirroring `ModMain.tick`):
//! 1. `DtTradeEngine::tick_gom` (`ModGive`: Acc GOM / Sender / Home Box Stash-Unstash)
//! 2. `DtTradeEngine::tick_gear` (`ModGear`: GearPack transfer & wear)
//! 3. `DtGateState` + `DtCombatState` (`ModDoanhTrai`: Map 27 Lính Canh + Maps 53..62 + Helper)
//! 4. `DtCombineEngine` (`ModChores`: Bà Hạt Mít Dragon Ball fusion 7->1)
//! 5. Support chores (TĐLT 500p / TĐLT 1 buy, Capsule 193 buy, Home chicken eat, Trash auto-drop).

use crate::bot::combat::CombatEngine;
use crate::bot::dt_combine::DtCombineEngine;
use crate::bot::dt_combat::DtCombatState;
use crate::bot::dt_combat_sel::{find_grape_bag_slot, is_low_stamina};
use crate::bot::dt_config::{
    camp_stage, count_used_slots, encode_gear_pieces, home_map_for_gender, is_camp_map,
    nav_step_to, serialize_item_slots, WinDtConfig, WinDtTelemetry,
};
use crate::bot::dt_gate::DtGateState;
use crate::bot::dt_shop::find_usable_tdlt_slot;
use crate::bot::dt_trade::DtTradeEngine;
use crate::bot::fsm::BotEvent;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::text::fold_vi;
use crate::world::graph::MapGraph;
use crate::world::shared::SharedWorld;
use crate::world::xmap::Navigator;

#[derive(Default)]
pub struct WinDtEngine {
    pub config: WinDtConfig,
    pub gate: DtGateState,
    pub combat: DtCombatState,
    pub trade: DtTradeEngine,
    pub combine: DtCombineEngine,
    pub was_in_camp: bool,
    pub last_tdlt_use_ms: i64,
    pub last_drop_ms: i64,
    pub last_cap_buy_ms: i64,
    pub last_tdlt_buy_ms: i64,
    pub buying_cap: bool,
    pub buying_tdlt: bool,
    pub tdlt_try_santa: bool,
    pub tdlt_bought_trip: i16,
    pub buy_action_ms: i64,
    pub exit_clear_since_ms: i64,
    pub last_home_eat_ms: i64,
    pub last_home_harvest_ms: i64,
    pub home_harvest_tries: u8,
    pub home_refill_since_ms: i64,
    pub home_refill_cd_until_ms: i64,
    pub progress_map_id: u16,
    pub progress_hp_sum: i64,
    pub progress_at_ms: i64,
    pub progress_resync_sent: bool,
    pub stuck_relogs: u8,
    pub status_text: String,
    pub fsm_state: String,
    pub include_bag_once: bool,
    pub tele_counter: u32,
}

impl WinDtEngine {
    pub fn on_reconnect(&mut self) {
        self.gate.on_reconnect();
        self.combat.on_reconnect();
        self.trade.on_reconnect();
        self.combine.on_reconnect();
        self.buying_cap = false;
        self.buying_tdlt = false;
        self.tdlt_try_santa = false;
        self.tdlt_bought_trip = 0;
        self.was_in_camp = false;
        self.progress_at_ms = 0;
        self.progress_resync_sent = false;
    }

    /// Apply a live JSON patch from QLTK Hub (`cmd = "dt_config"` or `"dt_directives"`).
    pub fn apply_config(&mut self, cfg: WinDtConfig) {
        self.config = cfg;
    }

    /// Drive one Win Doanh Trại FSM tick.
    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        st: &mut SessionState,
        combat_eng: &mut CombatEngine,
        world: &SharedWorld,
        graph: &MapGraph,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
        events: &mut Vec<BotEvent>,
    ) {
        // 0. Pause WinDT combat cleanly whenever TeaMobi sends an anti-bot captcha (`cmd=-85`)
        if st.captcha.is_some() {
            self.combat.stop_ttnl(st, now_ms, out);
            self.progress_at_ms = now_ms;
            self.fsm_state = "CAPTCHA".into();
            self.status_text = "Đang chờ QLTK giải Captcha...".into();
            return;
        }

        // 1. Detect camp enter / leave transitions BEFORE draining server notices
        //    so notices arriving on the first tick in camp (e.g. Map 54 ninja/surrender) are never cleared!
        let in_camp = is_camp_map(st.map_id);
        if in_camp && !self.was_in_camp {
            self.was_in_camp = true;
            self.gate.on_entered_camp(&self.config, now_ms);
            self.combat.need_exit_camp = false;
            self.combat.retreat_capsule = false;
            self.combat.heal_home_capsule = false;
            self.combat.surrender_at_ms = 0;
            self.combat.back_picking = false;
        } else if !in_camp && self.was_in_camp {
            self.was_in_camp = false;
            self.combat.need_exit_camp = false;
            self.combat.retreat_capsule = false;
            self.combat.heal_home_capsule = false;
            self.combat.back_picking = false;
            if st.c_flag != 0 {
                out.push(tx::get_flag(1, 0));
            }
        }

        // 2. Drain server notices into gate state (ModDtFix + camp/surrender/ninja signals)
        let dialogs: Vec<String> = st.pending_dialog_queue.drain(..).collect();
        let infos: Vec<String> = st.pending_info_queue.drain(..).collect();
        for text in dialogs.into_iter().chain(infos.into_iter()) {
            self.gate.handle_server_text(&text, st, &self.config, now_ms);
        }
        if let Some((_, pop)) = st.popup_text.as_ref() {
            let pop_clone = pop.clone();
            self.gate.handle_server_text(&pop_clone, st, &self.config, now_ms);
        }

        // Handle Home Map survival (walk to chicken thigh, harvest Magic Tree, withdraw box bean, refill stamina)
        if !in_camp && !st.trade.open && !self.config.is_gom() {
            let mut home_status = String::new();
            if self.tick_home_refill(st, world, graph, nav, now_ms, out, &mut home_status) {
                self.fsm_state = "HOME".into();
                self.status_text = home_status;
                return;
            }
        } else {
            self.home_refill_since_ms = 0;
            self.home_harvest_tries = 0;
        }

        // Periodic TĐLT auto-use every 30s (paused during Trade or active Xayda Bomb!)
        if self.config.use_tdlt
            && !st.can_auto_play
            && !st.trade.open
            && self.combat.bomb_step == 0
            && (self.last_tdlt_use_ms == 0 || now_ms - self.last_tdlt_use_ms >= 30_000)
        {
            if let Some((slot_idx, _)) = find_usable_tdlt_slot(st) {
                out.push(tx::use_item(0, 1, slot_idx, -1));
                self.last_tdlt_use_ms = now_ms;
            }
        }

        // Periodic trash auto-drop (paused during Trade, Acc GOM, or active Xayda Bomb charge!)
        if !self.config.is_gom()
            && !st.trade.open
            && self.combat.bomb_step == 0
            && !self.config.drop_trash_ids.is_empty()
            && now_ms - self.last_drop_ms >= 3_500
        {
            if let Some(slot_idx) = find_trash_bag_slot(st, &self.config.drop_trash_ids) {
                out.push(tx::use_item(2, 1, slot_idx, -1)); // Drop item (`cmd=-43` type=2)
                self.last_drop_ms = now_ms;
            }
            if let Some((act, wh, idx, _)) = st.pending_item_confirm.take() {
                if act == 2 {
                    out.push(tx::use_item(2, wh, idx, -1));
                }
            }
        }

        let mut status = String::new();

        // Priority 1: `ModGive` (Gom-Phát / Acc GOM / Box Stash-Unstash)
        if self.trade.tick_gom(st, &self.config, world, graph, nav, now_ms, out, &mut status) {
            self.fsm_state = "GOM".into();
            self.status_text = status;
            return;
        }

        // Priority 2: `ModGear` (Equipment Set Transfer)
        if self.trade.tick_gear(st, &self.config, world, graph, nav, now_ms, out, &mut status) {
            self.fsm_state = "GEAR".into();
            self.status_text = status;
            return;
        }

        // Priority 3: Helper (`role == "sub"`)
        if self.config.is_sub() {
            if in_camp && self.gate.helper_need_exit {
                self.combat.tick_inside_camp(
                    st, &self.config, &mut self.gate, combat_eng, world, graph, nav, now_ms, out, &mut status,
                );
            } else {
                self.gate.tick_helper(st, &self.config, world, graph, nav, now_ms, out, &mut status);
            }
            self.fsm_state = "SUB".into();
            self.status_text = status;
            return;
        }

        // Priority 4: Doanh Trại Combat (when inside Maps 53..62)
        if in_camp {
            self.combat.tick_inside_camp(
                st, &self.config, &mut self.gate, combat_eng, world, graph, nav, now_ms, out, &mut status,
            );
            self.tick_camp_progress_watchdog(st, now_ms, out, events, &mut status);
            self.fsm_state = format!("DT#{}", camp_stage(st.map_id));
            self.status_text = status;
            return;
        } else {
            self.progress_at_ms = 0;
            self.progress_resync_sent = false;
            self.combat.bombed_map_done = 0;
            if self.gate.camp_end_ms == 0 || now_ms > self.gate.camp_end_ms + 30_000 {
                self.combat.max_stage_reached = 0;
                self.combat.bombed_maps_this_run.clear();
            }
        }

        // Priority 5: Pre-camp Auto-Buy Capsule (193) & TĐLT (skipped if restarted purely to hand off gear!)
        self.gate.sync_from_config(&self.config, now_ms);
        if self.config.gear_give_only {
            self.fsm_state = "GEAR".into();
            self.status_text = "Đang giữ acc trực tuyến để giao gói trang bị...".into();
            self.exit_clear_since_ms = 0;
            return;
        }
        if self.gate.runs_left(&self.config) {
            if self.tick_auto_buy_capsule(st, world, graph, nav, now_ms, out, &mut status) {
                self.fsm_state = "BUY_CAP".into();
                self.status_text = status;
                return;
            }
            if self.tick_auto_buy_tdlt(st, world, graph, nav, now_ms, out, &mut status) {
                self.fsm_state = "BUY_TDLT".into();
                self.status_text = status;
                return;
            }
        }

        // Priority 6: Doanh Trại Gate (Map 27 Lính Canh) when runs left today
        if self.gate.runs_left(&self.config) {
            self.gate.tick_main_outside(st, &self.config, world, graph, nav, now_ms, out, &mut status);
            self.fsm_state = "GATE".into();
            self.status_text = status;
            self.exit_clear_since_ms = 0;
            return;
        }

        // Priority 7: Bà Hạt Mít Dragon Ball Combine (`ModChores` after camp runs complete)
        if self.combine.tick(st, &self.config, world, graph, nav, now_ms, out) {
            self.fsm_state = "EP_NR".into();
            self.status_text = self.combine.status.clone();
            self.exit_clear_since_ms = 0;
            return;
        }

        // Priority 8: Post-camp clean self-exit (deferred while `gear_hold` or `trade` busy)
        let done_msg = if self.gate.runs == 0 && !self.gate.warn.is_empty() {
            format!("Dừng: {}", self.gate.warn)
        } else {
            format!("Xong Doanh Trại hôm nay ({}/{})", self.gate.runs, self.config.effective_max_runs())
        };
        if self.config.exit_after_done
            && !self.config.gear_hold
            && !self.config.gear_give_only
            && !self.trade.is_busy(&self.config)
        {
            if self.exit_clear_since_ms == 0 {
                self.exit_clear_since_ms = now_ms;
            }
            if now_ms - self.exit_clear_since_ms >= 5_000 {
                self.fsm_state = "DONE".into();
                self.status_text = done_msg;
                events.push(BotEvent::MilestoneDone(self.status_text.clone()));
                events.push(BotEvent::RequestExit);
                return;
            }
        } else {
            self.exit_clear_since_ms = 0;
        }

        self.fsm_state = "DONE".into();
        self.status_text = done_msg;
    }

    /// In-camp 0-progress watchdog (mirrors `ModDoanhTrai.progressAt` / `stuckRelogs`):
    /// - Stage 1 (45s with alive mobs/boss & zero HP change): resync map (`finish_load_map`),
    ///   reset `selected_skill_tpl = -1`, clear ghost blacklist & probe pause.
    /// - Stage 2 (90s still zero HP change): trigger clean `BotEvent::StuckRestart` relog (`< 4` tries)
    ///   so a server-side attack desync never wastes the entire 30-minute camp timer!
    fn tick_camp_progress_watchdog(
        &mut self,
        st: &mut SessionState,
        now_ms: i64,
        out: &mut Vec<Packet>,
        events: &mut Vec<BotEvent>,
        status_out: &mut String,
    ) {
        if st.is_die
            || st.hp <= 0
            || self.combat.need_exit_camp
            || self.combat.retreat_capsule
            || self.combat.heal_home_capsule
            || self.combat.back_picking
            || self.combat.bomb_step > 0
            || status_out.contains("Chờ Khiên")
            || status_out.contains("Chờ hồi Bom")
        {
            self.progress_at_ms = now_ms;
            self.progress_resync_sent = false;
            return;
        }
        let mob_hp: i64 = st
            .mobs
            .iter()
            .filter(|m| !m.is_die && m.hp > 0 && m.status != 0 && m.status != 1)
            .map(|m| m.hp)
            .sum();
        let boss_hp: i64 = st
            .others
            .iter()
            .filter(|c| c.char_id < 0 && c.type_pk == 5 && !c.is_die && c.hp > 0)
            .map(|c| c.hp)
            .sum();
        let hp_sum = mob_hp.saturating_add(boss_hp);
        if self.progress_at_ms == 0
            || st.map_id != self.progress_map_id
            || hp_sum != self.progress_hp_sum
            || hp_sum == 0
        {
            self.progress_map_id = st.map_id;
            self.progress_hp_sum = hp_sum;
            self.progress_at_ms = now_ms;
            self.progress_resync_sent = false;
            return;
        }
        let stalled_ms = now_ms - self.progress_at_ms;
        if stalled_ms >= 45_000 && !self.progress_resync_sent {
            self.progress_resync_sent = true;
            st.selected_skill_tpl = -1;
            self.combat.ghost_mobs.clear();
            self.combat.camp_moved_mobs.clear();
            self.combat.probe_pause_until_ms = 0;
            out.push(tx::finish_load_map());
            *status_out = "Không mất máu quái 45s -> đồng bộ lại map & chiêu...".into();
        } else if stalled_ms >= 90_000 {
            self.progress_at_ms = now_ms;
            self.progress_resync_sent = false;
            if self.stuck_relogs < 4 {
                self.stuck_relogs = self.stuck_relogs.saturating_add(1);
                let msg = format!(
                    "Doanh trại: 90s không đánh mất máu (Map {}) -> relog khôi phục ({}/4)",
                    st.map_id, self.stuck_relogs
                );
                *status_out = msg.clone();
                events.push(BotEvent::StuckRestart(msg));
            } else {
                self.stuck_relogs = 0;
                self.combat.need_exit_camp = true;
            }
        }
    }

    fn tick_home_refill(
        &mut self,
        st: &mut SessionState,
        world: &SharedWorld,
        graph: &MapGraph,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
        status_out: &mut String,
    ) -> bool {
        let home_map = home_map_for_gender(st.gender);
        if st.map_id == home_map {
            if now_ms < self.home_refill_cd_until_ms { return false; }
            let need_eat = st.hp_percent() < 90 || st.mp_percent() < 90 || is_low_stamina(st, 85, 80);
            let chicken = st
                .items
                .iter()
                .find(|it| matches!(it.template_id, 73 | 74 | 75))
                .cloned();
            let want_harvest = st.magic_tree.present
                && st.magic_tree.curr_peas > 0
                && (st.free_bag_slots() > 0 || st.has_bean_in_bag())
                && self.home_harvest_tries < 3;
            let box_pea = if !st.has_bean_in_bag() && st.free_bag_slots() > 0 {
                st.box_items
                    .iter()
                    .flatten()
                    .find(|it| world.item_type(it.template_id) == 6 && it.quantity > 0)
                    .map(|it| it.index_ui)
            } else {
                None
            };
            if !need_eat && !want_harvest && box_pea.is_none() {
                self.home_refill_since_ms = 0;
                return false;
            }
            if self.home_refill_since_ms == 0 {
                self.home_refill_since_ms = now_ms;
            }
            if now_ms - self.home_refill_since_ms > 12_000 {
                self.home_refill_since_ms = 0;
                self.home_refill_cd_until_ms = now_ms + 30_000;
                return false;
            }
            nav.cancel();
            if need_eat {
                if let Some(ch) = chicken {
                    if (st.cx - ch.x).abs() > 48 || (st.cy - ch.y).abs() > 48 {
                        crate::world::xmap::move_toward(
                            st,
                            ch.x,
                            ch.y,
                            96,
                            false,
                            now_ms,
                            &mut self.combat.last_move_ms,
                            out,
                        );
                    } else if now_ms - self.last_home_eat_ms >= 900 {
                        out.push(tx::pick_item(ch.item_map_id));
                        self.last_home_eat_ms = now_ms;
                    }
                    *status_out = "Đang ăn Đùi gà ở nhà hồi HP/KI/Thể lực...".into();
                    return true;
                }
            }
            if want_harvest {
                if let Some(menu) = st.menu.clone() {
                    if menu.is_magic_tree {
                        if let Some(idx) = menu.options.iter().position(|o| {
                            let f = fold_vi(o).replace(' ', "");
                            f.contains("thuhoach") && !f.contains("ngoc")
                        }) {
                            out.push(crate::bot::dt_config::reply_menu(&menu, idx as i8));
                            st.menu = None;
                            self.home_harvest_tries = self.home_harvest_tries.saturating_add(1);
                            self.last_home_harvest_ms = now_ms;
                            *status_out = "Thu hoạch Đậu thần ở nhà...".into();
                            return true;
                        }
                        st.menu = None;
                        self.home_harvest_tries = 3;
                    }
                } else if now_ms - self.last_home_harvest_ms >= 1_500 {
                    out.push(tx::magic_tree(1));
                    self.last_home_harvest_ms = now_ms;
                    *status_out = "Mở Cây đậu thần thu hoạch đậu...".into();
                    return true;
                }
                *status_out = "Chờ thu hoạch Đậu thần ở nhà...".into();
                return true;
            }
            if let Some(b_idx) = box_pea {
                if now_ms - self.last_home_eat_ms >= 1_200 {
                    out.push(tx::get_item(0, b_idx));
                    self.last_home_eat_ms = now_ms;
                }
                *status_out = "Rút Đậu thần từ rương nhà...".into();
                return true;
            }
            if need_eat && now_ms - self.last_home_eat_ms >= 1_500 {
                if st.hp_percent() < 90 || st.mp_percent() < 90 {
                    if let Some(bean) = st.find_bean_template_id(world) {
                        out.push(tx::use_item(0, 1, -1, bean));
                        self.last_home_eat_ms = now_ms;
                        *status_out = "Ăn Đậu thần hồi phục ở nhà...".into();
                        return true;
                    }
                }
                if let Some(slot) = find_grape_bag_slot(st, world) {
                    out.push(tx::use_item(0, 1, slot, -1));
                    self.last_home_eat_ms = now_ms;
                    *status_out = "Ăn Nho hồi thể lực ở nhà...".into();
                    return true;
                }
                if let Some(bean) = st.find_bean_template_id(world) {
                    out.push(tx::use_item(0, 1, -1, bean));
                    self.last_home_eat_ms = now_ms;
                    *status_out = "Ăn Đậu thần hồi phục ở nhà...".into();
                    return true;
                }
            }
            return false;
        }

        // Outside home & outside camp: ensure Main never enters Doanh Trại with critically low stamina!
        self.home_harvest_tries = 0;
        self.home_refill_since_ms = 0;
        if self.config.is_sub() || self.buying_cap || self.buying_tdlt || !self.gate.runs_left(&self.config) {
            return false;
        }
        if is_low_stamina(st, 35, 50) {
            if now_ms - self.last_home_eat_ms >= 2_500 {
                if let Some(slot) = find_grape_bag_slot(st, world) {
                    out.push(tx::use_item(0, 1, slot, -1));
                    self.last_home_eat_ms = now_ms;
                    return false;
                }
                if let Some(bean) = st.find_bean_template_id(world) {
                    out.push(tx::use_item(0, 1, -1, bean));
                    self.last_home_eat_ms = now_ms;
                    return false;
                }
            }
            if now_ms >= self.home_refill_cd_until_ms
                && find_grape_bag_slot(st, world).is_none()
                && st.find_bean_template_id(world).is_none()
            {
                *status_out = "Thể lực yếu -> về nhà ăn Đùi gà & thu Đậu thần...".into();
                nav_step_to(nav, home_map, st, graph, world, now_ms, out);
                return true;
            }
        }
        false
    }

    pub fn build_telemetry(&self, st: &SessionState, world: &SharedWorld, include_items: bool) -> WinDtTelemetry {
        let (balls_bag, balls_box) = st.dragon_ball_counts();
        WinDtTelemetry {
            char_id: st.char_id,
            runs: self.gate.runs,
            max_runs: self.config.effective_max_runs(),
            day_done: self.gate.day_done,
            stage: camp_stage(st.map_id) as i32,
            dt_count_mem: self.gate.count_mem_string(),
            dt_need: self.gate.dt_need.clone(),
            dt_spot: self.gate.dt_spot.clone(),
            dt_ready: self.gate.dt_ready,
            dt_go: self.gate.dt_go,
            dt_sub_open: self.gate.dt_sub_open.clone(),
            dt_open: self.gate.dt_open.clone(),
            warn: self.gate.warn.clone(),
            warn_hint: self.gate.warn_hint.clone(),
            balls_bag,
            balls_box,
            bag_used: count_used_slots(&st.bag),
            bag_max: st.bag.len(),
            box_used: count_used_slots(&st.box_items),
            box_max: st.box_items.len(),
            gear_body: encode_gear_pieces(&st.body, world),
            gear_bag: encode_gear_pieces(&st.bag, world),
            gear_st: self.trade.gear_st.clone(),
            gear_spot: self.trade.gear_spot.clone(),
            gear_done: self.trade.gear_done.clone(),
            giv_r: self.trade.giv_r.clone(),
            giv_s: self.trade.giv_s.clone(),
            giv_done: self.trade.giv_done.clone(),
            giv_stash: self.trade.giv_stash.clone(),
            giv_unstash: self.trade.giv_unstash.clone(),
            ep_active: self.combine.active,
            body_items: if include_items { serialize_item_slots(&st.body, world) } else { Vec::new() },
            bag_items: if include_items { serialize_item_slots(&st.bag, world) } else { Vec::new() },
            box_items: if include_items { serialize_item_slots(&st.box_items, world) } else { Vec::new() },
        }
    }
}

fn find_trash_bag_slot(st: &SessionState, drop_ids: &[i16]) -> Option<i8> {
    for (i, slot) in st.bag.iter().enumerate() {
        let Some(it) = slot else { continue };
        if !drop_ids.contains(&it.template_id) {
            continue;
        }
        // Protect items with stars (opt 102/107) or SKH options (>= 127)
        let protected = it.options.iter().any(|o| o.id == 102 || o.id == 107 || (127..=144).contains(&o.id));
        if !protected {
            return Some(i as i8);
        }
    }
    None
}
