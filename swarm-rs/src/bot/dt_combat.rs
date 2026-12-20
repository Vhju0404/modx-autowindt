//! Doanh Trại Độc Nhãn (Maps `53 → 58 → 59 → 60 → 61 → 62 → 55 → 56 → 54 → 57`) Combat & Survival Engine.
//! - Pure Đấm (`0/2/4`) for regular mobs & non-Map-55 bosses; Chưởng (`1/3/5`) + Trói (`23`) strictly on Map 55.
//! - Xayda Bom Boss (`14`) 7-step sequence across all 5 bosses (`59/62/55/54/57`) w/ 3s settle & post-sub=8 hold.
//! - Smart healing Mode 0/1, buff items, virtual drop skip, Map 57 NPC 26 surrender, and Capsule/Bomb/Flag exit.

use std::collections::{HashMap, HashSet};

use crate::bot::combat::CombatEngine;
use crate::bot::combat_helper::{compute_effective_vertical_range, compute_flying_stand_x};
#[allow(unused_imports)]
pub use crate::bot::dt_combat_sel::{
    find_camp_boss, find_live_bulon, is_wanted_camp_drop, nearest_camp_mob,
};
use crate::bot::dt_combat_sel::{
    best_chuong_dx, can_bomb_boss_map, can_bomb_map54_locked, can_xayda_bomb, find_skill_id,
    has_any_chuong, has_skill_tpl, is_camp_mob_alive, is_flying_camp_mob, is_pre_boss_bomb_map,
    pick_bulon_target, pick_ready_basic, pick_ready_chuong, should_instant_bomb_map57,
    skill_cd_left_secs, skill_dx, skill_ready,
};
use crate::bot::dt_config::{
    camp_map_name, camp_next_map, camp_stage, home_map_for_gender, nav_step_to, WinDtConfig,
    BOSS_NPC, BULON_TPL, CAMP_LAST, FINISH_62, FINISH_BALLS, GATE_MAP, SK_MONKEY, SK_SHIELD,
    SK_TROI,
};
use crate::bot::dt_gate::DtGateState;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::{MobState, OtherCharState, SessionState};
use crate::world::graph::MapGraph;
use crate::world::shared::SharedWorld;
use crate::world::xmap::Navigator;

#[derive(Default)]
pub struct DtCombatState {
    pub last_map_id: u16,
    pub map_entered_ms: i64,
    pub last_hit_ms: i64,
    pub last_pos_ms: i64,
    pub last_move_ms: i64,
    pub last_air_move_ms: i64,
    pub last_air_x: i16,
    pub last_air_y: i16,
    pub hover_dir: i16,
    pub last_buff_ms: i64,
    pub last_bean_ms: i64,
    pub last_pet_ms: i64,
    pub last_npc26_ms: i64,
    pub npc26_opens: u8,
    pub dead_since_ms: i64,
    pub last_revive_ms: i64,
    pub no_focus_at: HashMap<i8, i64>,

    // Boss tracking
    pub last_boss_id: i32,
    pub last_boss_hp: i64,
    pub boss_hp_at_ms: i64,
    pub boss_track_x: i16,
    pub boss_track_y: i16,
    pub boss_still_ms: i64,
    pub map57_close_in: bool,
    pub map57_shield_wait_since_ms: i64,
    pub engage_step: u8,
    pub engage_at_ms: i64,

    // Trói + Chưởng combo (`62/55/54`)
    pub troi_cast_ms: i64,

    // Xayda Bomb 6-step (`59/62/55/54/57`)
    pub bomb_step: u8,
    pub bomb_map: u16,
    pub bombed_map_done: u16,
    pub max_stage_reached: usize,
    pub bombed_maps_this_run: HashSet<u16>,
    pub bomb_step_ms: i64,
    pub last_bomb_ms: i64,

    // Map 54 Ninja Áo Tím invisible damage detector
    pub map54_last_hp: i64,
    pub map54_dmg_since_ms: i64,
    pub retreat_capsule: bool,
    pub need_exit_camp: bool,
    pub capsule_used_ms: i64,
    pub exit_flag_ms: i64,

    // Healing Mode 0 / 1 + TTNL charge state machine
    pub healing_edge: bool,
    pub heal_started_ms: i64,
    pub heal_done_ms: i64,
    pub heal_back_x: i16,
    pub heal_back_y: i16,
    pub heal_x: i16,
    pub heal_y: i16,
    pub heal_home_capsule: bool,
    pub heal_last_cast_ms: i64,
    pub heal_last_hp: i64,
    pub ttnl_charging: bool,
    pub ttnl_start_ms: i64,
    pub ttnl_last_tick_ms: i64,
    pub ttnl_start_hp: i64,
    pub ttnl_start_mp: i64,

    // Bulon + Camp mob ghost skip (`ModTrain.probe`: 8 hits / 6s -> resync -> 30s campGhost)
    pub bulon_id: u8,
    pub bulon_hp: i64,
    pub bulon_since_ms: i64,
    pub ghost_mobs: HashMap<u8, i64>,
    pub camp_moved_mobs: HashSet<u8>,
    pub probe_mob_id: Option<u8>,
    pub probe_mob_hp: i64,
    pub probe_since_ms: i64,
    pub probe_hits: u8,
    pub ghost_mark_a_ms: i64,
    pub ghost_mark_b_ms: i64,
    pub real_hit_ms: i64,
    pub probe_pause_until_ms: i64,

    // Virtual ground drop blacklist (`3` failed pick attempts or unreachable pit/4s chase)
    pub pick_tries: HashMap<i16, u8>,
    pub virtual_drops: HashSet<i16>,
    pub pick_chase_id: i16,
    pub pick_chase_since_ms: i64,
    pub last_pick_ms: i64,
    pub last_clear_ms: i64,

    // Item buff circuit breaker
    pub item_buff_fails: u8,
    pub item_buffs_disabled: bool,

    // Finish mode 2 (`FINISH_BALLS` reverse scan `57 -> 53`)
    pub back_picking: bool,
    pub back_start_ms: i64,
    pub back_map_at_ms: i64,
    pub surrender_at_ms: i64,
}

impl DtCombatState {
    pub fn on_map_changed(&mut self, map_id: u16, now_ms: i64) {
        self.last_map_id = map_id;
        self.map_entered_ms = now_ms;
        self.max_stage_reached = self.max_stage_reached.max(camp_stage(map_id));
        self.last_boss_id = 0;
        self.last_boss_hp = -1;
        self.boss_hp_at_ms = now_ms;
        self.boss_still_ms = 0;
        self.map57_close_in = false;
        self.map57_shield_wait_since_ms = if map_id == CAMP_LAST { now_ms } else { 0 };
        self.engage_step = 0;
        self.troi_cast_ms = 0;
        self.bomb_step = 0;
        self.map54_dmg_since_ms = 0;
        self.map54_last_hp = -1;
        self.healing_edge = false;
        self.ttnl_charging = false;
        self.last_air_move_ms = 0;
        self.last_air_x = i16::MIN;
        self.last_air_y = i16::MIN;
        self.bulon_id = 0;
        self.bulon_hp = -1;
        self.ghost_mobs.clear();
        self.camp_moved_mobs.clear();
        self.probe_mob_id = None;
        self.probe_hits = 0;
        self.pick_tries.clear();
        self.virtual_drops.clear();
        self.pick_chase_id = 0;
        self.pick_chase_since_ms = 0;
        self.npc26_opens = 0;
        if self.back_picking {
            self.back_map_at_ms = now_ms;
        }
    }

    pub fn on_reconnect(&mut self) {
        self.bomb_step = 0;
        self.healing_edge = false;
        self.ttnl_charging = false;
        self.last_air_move_ms = 0;
        self.last_air_x = i16::MIN;
        self.last_air_y = i16::MIN;
        self.engage_step = 0;
        self.dead_since_ms = 0;
        self.probe_mob_id = None;
        self.probe_hits = 0;
    }

    /// Drive one combat tick inside Doanh Trại (`53..=62`).
    #[allow(clippy::too_many_arguments)]
    pub fn tick_inside_camp(
        &mut self,
        st: &mut SessionState,
        cfg: &WinDtConfig,
        gate: &mut DtGateState,
        combat: &mut CombatEngine,
        world: &SharedWorld,
        graph: &MapGraph,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
        status_out: &mut String,
    ) {
        if st.map_id != self.last_map_id {
            self.on_map_changed(st.map_id, now_ms);
            st.selected_skill_tpl = -1;
        }

        // Sync camp timer from `cmd=65`
        if let Some(secs) = st.camp_timer_left_secs(now_ms) {
            gate.camp_end_ms = now_ms + (secs as i64) * 1000;
        }

        // 1. Death handling (`dt.dead.wait` default 5s -> cmd -15 home or cmd -16 gem revive)
        if st.is_die || st.hp <= 0 {
            st.selected_skill_tpl = -1;
            self.bombed_map_done = 0; // real 120s CD in skill_last_use_ms governs next Bomb after revive!
            self.bomb_step = 0;
            if self.dead_since_ms == 0 {
                self.dead_since_ms = now_ms;
            }
            let wait_ms = (cfg.dead_wait_secs.clamp(1, 60) as i64) * 1000;
            if now_ms - self.dead_since_ms >= wait_ms && now_ms - self.last_revive_ms >= 10_000 {
                if cfg.revive_gem && st.luong >= 1 {
                    out.push(tx::revive_gem());
                    *status_out = "Hồi sinh tại chỗ bằng ngọc...".into();
                } else {
                    out.push(tx::return_town_from_dead());
                    *status_out = "Chết trong trại -> về nhà hồi sức...".into();
                }
                self.last_revive_ms = now_ms;
            } else {
                *status_out = "Đang chờ hồi sinh...".into();
            }
            return;
        }
        self.dead_since_ms = 0;

        // 2. Exit camp via Capsule / Bomb / Suicide flag when finished or retreating
        if self.need_exit_camp || self.retreat_capsule || self.heal_home_capsule || gate.helper_need_exit {
            let dest = if self.heal_home_capsule {
                home_map_for_gender(st.gender)
            } else {
                GATE_MAP
            };
            self.tick_exit_camp(st, world, dest, now_ms, out, status_out);
            return;
        }

        // 2b. Xayda Bom Boss 6-step sequence (`62 / 54 / 57`) — runs BEFORE pet/bean/buff so NOTHING interrupts charging!
        if self.bomb_step == 0
            && !self.back_picking
            && should_instant_bomb_map57(st, cfg, self.bombed_map_done, gate.surrender_seen, self.map_entered_ms, world, now_ms)
        {
            self.start_bomb(CAMP_LAST, now_ms);
        }
        if self.bomb_step > 0 {
            self.tick_bomb_sequence(st, world, now_ms, out, status_out);
            return;
        }
        if !self.back_picking && self.tick_map57_bomb_stage(st, cfg, gate.surrender_seen, world, now_ms, out, status_out) {
            return;
        }

        // 3. Pet recall home (`cmd=-108 (3)`) every 5s
        if now_ms - self.last_pet_ms >= 5_000 {
            out.push(tx::pet_status(3));
            self.last_pet_ms = now_ms;
        }

        // 4. Stamina (`Nho`/`Đậu`) & HP/MP safety every 2.5-3s
        if self.tick_stamina_and_bean(st, world, now_ms, out, status_out) {
            return;
        }

        // 5. Buff items (`Cuồng nộ`, `Bổ huyết`, `Giáp Xên` + advanced IDs) every 2s
        if !self.back_picking && cfg.use_buff_items && !self.item_buffs_disabled && now_ms - self.last_buff_ms >= 2_000 {
            self.tick_buff_items(st, cfg, world, now_ms, out);
            self.last_buff_ms = now_ms;
        }

        // 6. Reverse Dragon Ball scan (`FINISH_BALLS = 2`: `57 -> 53`)
        if self.back_picking {
            self.tick_back_pick(st, cfg, gate, world, graph, nav, now_ms, out, status_out);
            return;
        }

        let stage = camp_stage(st.map_id);
        let boss = find_camp_boss(st);
        let bulon = pick_bulon_target(st, boss.is_some(), &self.ghost_mobs, world, now_ms);

        // 8. Smart healing (`dt.heal`)
        if cfg.heal_enabled && self.tick_smart_heal(st, cfg, boss.as_ref(), world, now_ms, out, status_out) {
            return;
        }
        // Never remain stuck in TTNL charge state once smart healing finishes
        let pre_boss_charge = is_pre_boss_bomb_map(st.map_id)
            && boss.is_none()
            && cfg.bomb_boss
            && st.gender == 2;
        if self.ttnl_charging && !pre_boss_charge {
            self.stop_ttnl(st, now_ms, out);
        }

        // 8b. Defensive Khiên Năng Lượng during mob waves when HP drops below shield_hp_pct
        if has_skill_tpl(st, world, SK_SHIELD)
            && !st.has_energy_shield(now_ms)
            && st.hp_percent() < cfg.shield_hp_pct.clamp(10, 90)
            && skill_ready(st, world, SK_SHIELD, now_ms)
        {
            self.cast_no_focus(st, world, SK_SHIELD, 9, now_ms, out);
        }

        // 9. Virtual drop periodic clear (10s) + ground drop pickup (skip during boss on Map 54/55 unless 0 stamina)
        let allow_loot_now =
            boss.is_none() || !matches!(st.map_id, 54 | 55) || (st.max_stamina > 0 && st.stamina <= 5);
        if allow_loot_now && self.tick_camp_pickup(st, cfg, gate, world, now_ms, out, status_out) {
            return;
        }

        // 9b. Map 59: trigger 1-shot Xayda Bomb right alongside Trung Úy Trắng + 2 Bulons BEFORE punching Bulons!
        if self.try_map59_early_bomb(st, cfg, boss.is_some(), world, now_ms, status_out) {
            return;
        }

        // 10. Bulon (`#22`) priority BEFORE boss (2-phase weaken both -> finish together + 6s ghost skip)
        if let Some((b_mob, weakening)) = bulon {
            self.track_bulon_ghost(&b_mob, st, world, now_ms);
            self.attack_single_mob(st, &b_mob, weakening, combat, world, now_ms, out);
            *status_out = if weakening {
                format!(
                    "Cấu máu cặp Bulon (HP {}) — tầng {}/10 ({})",
                    b_mob.hp,
                    stage,
                    camp_map_name(st.map_id)
                )
            } else {
                format!(
                    "Kết liễu Bulon (HP {}) — tầng {}/10 ({})",
                    b_mob.hp,
                    stage,
                    camp_map_name(st.map_id)
                )
            };
            return;
        }

        // 11. Boss combat (`Trung Úy Trắng 59`, `Xanh Lơ 62`, `Thép 55`, `Ninja Áo Tím 54`, `Robot 57`)
        if let Some(boss_c) = boss {
            self.tick_boss_combat(st, cfg, &boss_c, world, now_ms, out, status_out);
            return;
        }

        // 12. Remaining regular camp mobs
        if let Some(mob) = nearest_camp_mob(st, &self.ghost_mobs, world, now_ms) {
            self.attack_single_mob(st, &mob, false, combat, world, now_ms, out);
            *status_out = format!(
                "Dọn quái — tầng {}/10 ({})",
                stage,
                camp_map_name(st.map_id)
            );
            return;
        }

        // 13. Map 54 Ninja Áo Tím invisible clone detector (`boss == None && mobs == 0` while taking damage >= 2.5s)
        if st.map_id == 54 {
            if self.map54_last_hp > 0 && st.hp < self.map54_last_hp {
                if self.map54_dmg_since_ms == 0 {
                    self.map54_dmg_since_ms = now_ms;
                }
            } else if self.map54_dmg_since_ms > 0 && now_ms - self.map54_dmg_since_ms > 4_000 {
                self.map54_dmg_since_ms = 0;
            }
            self.map54_last_hp = st.hp;

            if gate.ninja_stuck_signal
                || (self.map54_dmg_since_ms > 0 && now_ms - self.map54_dmg_since_ms >= 2_500)
            {
                gate.ninja_stuck_signal = false;
                self.map54_dmg_since_ms = 0;
                if can_xayda_bomb(st, cfg, world, now_ms) && self.bombed_map_done != 54 {
                    self.start_bomb(54, now_ms);
                    *status_out = "Map 54 Ninja phân thân -> kích hoạt Bom Boss!".into();
                } else {
                    self.retreat_capsule = true;
                    *status_out = "Map 54 Ninja tàng hình -> bay Capsule về rồi vào lại!".into();
                }
                return;
            }
        }

        // 14. Finish mode 1 (`FINISH_62`): stop immediately after clearing Map 62 (Trung Úy Xanh Lơ)
        if st.map_id == 62 && cfg.finish_mode == FINISH_62 {
            gate.on_turn_won(cfg, now_ms);
            self.bombed_map_done = 0;
            self.max_stage_reached = 0;
            self.bombed_maps_this_run.clear();
            self.need_exit_camp = true;
            *status_out = "Xong Trung Úy Xanh Lơ (Map 62) -> kết thúc lượt!".into();
            return;
        }

        // 15. Map 57 (Tầng 4 — LAST): talk to NPC 26 (Độc Nhãn) until `"Ta chịu thua"`!
        if st.map_id == CAMP_LAST {
            if gate.surrender_seen || self.npc26_opens >= 12 {
                if self.surrender_at_ms == 0 {
                    self.surrender_at_ms = now_ms;
                }
                if now_ms - self.surrender_at_ms < 4_000 {
                    *status_out = "Độc Nhãn chịu thua — chờ nhặt nốt vật phẩm...".into();
                    return;
                }
                if cfg.finish_mode == FINISH_BALLS {
                    self.back_picking = true;
                    self.back_start_ms = now_ms;
                    self.back_map_at_ms = now_ms;
                    *status_out = "Quay lại các tầng dò nhặt Ngọc Rồng...".into();
                } else {
                    gate.on_turn_won(cfg, now_ms);
                    self.bombed_map_done = 0;
                    self.max_stage_reached = 0;
                    self.bombed_maps_this_run.clear();
                    self.need_exit_camp = true;
                    *status_out = format!(
                        "WIN Doanh Trại lượt {}/{}! Rời trại...",
                        gate.runs,
                        cfg.effective_max_runs()
                    );
                }
                return;
            }
            if let Some(npc) = st.npcs.iter().find(|n| n.template_id == BOSS_NPC).cloned() {
                if (st.cx - npc.x).abs() > 45 || (st.cy - npc.y).abs() > 45 {
                    self.move_camp_to(st, npc.x, npc.y, false, false, now_ms, out);
                } else if self.last_npc26_ms == 0 || now_ms - self.last_npc26_ms >= 1_400 {
                    if let Some(menu) = st.menu.clone() {
                        out.push(crate::bot::dt_config::reply_menu(&menu, 0));
                        st.menu = None;
                    } else {
                        out.push(tx::open_menu(BOSS_NPC as i16));
                        st.last_opened_npc_id = BOSS_NPC as i16;
                        self.npc26_opens += 1;
                    }
                    self.last_npc26_ms = now_ms;
                }
                *status_out = "Gặp Độc Nhãn (NPC 26) nhận thắng...".into();
                return;
            } else if now_ms - self.map_entered_ms > 60_000 {
                gate.surrender_seen = true;
            }
            return;
        }

        // 16. Pre-Boss Xayda Bomb CD + HP/KI top-up (`58/61/62/56/54`) & Pre-Floor-4 Shield Gates!
        if self.tick_pre_boss_bomb_gate(st, cfg, world, now_ms, out, status_out) {
            return;
        }
        if st.map_id == 54 && cfg.wait_shield_t4 && has_skill_tpl(st, world, SK_SHIELD) {
            if !st.has_energy_shield(now_ms) && !skill_ready(st, world, SK_SHIELD, now_ms) {
                let cd_left = skill_cd_left_secs(st, world, SK_SHIELD, now_ms);
                *status_out = format!("Chờ Khiên Năng Lượng hồi ({}s) trước khi vào Tầng 4...", cd_left);
                return;
            }
        }

        // 17. Respect 15s wait after server `"Chưa thể đến khu vực"`
        if now_ms < gate.no_pass_until_ms {
            let left = (gate.no_pass_until_ms - now_ms) / 1000;
            *status_out = format!("Chờ qua tầng kế ({}s)...", left);
            return;
        }

        // 18. Advance to next room in `CAMP_ORDER`
        if let Some(next_map) = camp_next_map(st.map_id) {
            *status_out = format!(
                "Hết quái -> qua tầng {}/10 ({})",
                camp_stage(next_map),
                camp_map_name(next_map)
            );
            nav_step_to(nav, next_map, st, graph, world, now_ms, out);
        }
    }

    fn tick_boss_combat(
        &mut self,
        st: &mut SessionState,
        cfg: &WinDtConfig,
        boss: &OtherCharState,
        world: &SharedWorld,
        now_ms: i64,
        out: &mut Vec<Packet>,
        status_out: &mut String,
    ) {
        let same_boss = boss.char_id == self.last_boss_id;
        if !same_boss || (boss.x - self.boss_track_x).abs() > 24 || (boss.y - self.boss_track_y).abs() > 24 || self.boss_still_ms == 0 {
            self.boss_track_x = boss.x;
            self.boss_track_y = boss.y;
            self.boss_still_ms = now_ms;
        }
        if !same_boss || boss.hp != self.last_boss_hp {
            self.last_boss_id = boss.char_id;
            self.last_boss_hp = boss.hp;
            self.boss_hp_at_ms = now_ms;
        }
        let map_id = st.map_id;
        let shield_on = st.has_energy_shield(now_ms);
        let has_shield = has_skill_tpl(st, world, SK_SHIELD);

        // A. Xayda Bom Boss trigger on Maps 62 (Xanh Lơ), 54 (Ninja Áo Tím locked/clones) & 57 (Robot Vệ Sĩ)
        let trigger_bomb = can_bomb_boss_map(st, cfg, map_id, world, now_ms)
            || can_bomb_map54_locked(st, cfg, boss, self.boss_still_ms, world, now_ms);
        if trigger_bomb
            && self.bombed_map_done != map_id
            && (self.last_bomb_ms == 0 || now_ms - self.last_bomb_ms > 10_000)
        {
            self.start_bomb(map_id, now_ms);
            *status_out = format!("Bom Boss Xayda tại {}!", camp_map_name(map_id));
            return;
        }

        // B. Map 57 opening Shield wait (up to 90s)
        if map_id == CAMP_LAST && cfg.wait_shield_t4 && has_shield && !shield_on {
            if skill_ready(st, world, SK_SHIELD, now_ms) {
                self.cast_no_focus(st, world, SK_SHIELD, 9, now_ms, out);
                *status_out = "Bật Khiên Năng Lượng tại Tầng 4...".into();
                return;
            }
            if self.map57_shield_wait_since_ms > 0 && now_ms - self.map57_shield_wait_since_ms < 90_000 {
                self.kite_away_from(st, boss, now_ms, out);
                *status_out = "Tầng 4: né Boss chờ Khiên hồi...".into();
                return;
            }
        }

        // C. Engage sequence (Shield `19` -> Biến Khỉ `13`) + Maintain Shield
        let want_shield_now = has_shield
            && !shield_on
            && (map_id == CAMP_LAST
                || self.engage_step == 0
                || st.hp_percent() < cfg.shield_hp_pct.clamp(10, 90));
        if want_shield_now && skill_ready(st, world, SK_SHIELD, now_ms) {
            self.cast_no_focus(st, world, SK_SHIELD, 9, now_ms, out);
            self.engage_step = 1;
            self.engage_at_ms = now_ms;
            *status_out = "Bật Khiên Năng Lượng...".into();
            return;
        }
        if self.engage_step < 2 && has_skill_tpl(st, world, SK_MONKEY) && skill_ready(st, world, SK_MONKEY, now_ms) {
            self.cast_no_focus(st, world, SK_MONKEY, 6, now_ms, out);
            self.engage_step = 2;
            self.engage_at_ms = now_ms;
            *status_out = "Biến Khỉ...".into();
            return;
        }
        self.engage_step = 3;

        // D. Trói (`23`) + hold 1s + break + Chưởng combo STRICTLY on Map 55 (Trung Úy Thép)
        if map_id == 55 && !shield_on && has_skill_tpl(st, world, SK_TROI) {
            if self.troi_cast_ms > 0 {
                let held = now_ms - self.troi_cast_ms;
                if held < 1_000 {
                    *status_out = format!("Giữ Trói {}...", boss.name);
                    return;
                }
                // Break Trói via slight position nudge and fire Chưởng
                self.troi_cast_ms = 0;
                st.cx = st.cx.saturating_add(3);
                out.push(tx::char_move(false, st.cx, Some(st.cy)));
            } else if skill_ready(st, world, SK_TROI, now_ms)
                && pick_ready_chuong(st, world, now_ms).is_some()
            {
                let range = skill_dx(st, world, SK_TROI).clamp(60, 200);
                let b_floor = st
                    .map_grid
                    .as_ref()
                    .map(|g| g.find_floor_y(&st.tile_types, boss.x, boss.y))
                    .unwrap_or(boss.y);
                let boss_air = boss.y < b_floor - 48;
                if (st.cx - boss.x).abs() > range || (st.cy - boss.y).abs() > 70 {
                    let stand = (range - 48).max(24);
                    let tx_x = if st.cx < boss.x { boss.x - stand } else { boss.x + stand };
                    self.move_camp_to(st, tx_x, boss.y, boss_air, boss_air, now_ms, out);
                    *status_out = format!("Áp sát Trói Boss {}...", boss.name);
                    return;
                }
                if let Some(sk) = find_skill_id(st, world, SK_TROI) {
                    out.push(tx::select_skill(SK_TROI as i16));
                    st.selected_skill_tpl = SK_TROI as i16;
                    let dir = if boss.x >= st.cx { 1 } else { -1 };
                    out.push(tx::attack_char(boss.char_id, dir));
                    st.skill_last_use_ms.insert(sk, now_ms);
                    self.last_hit_ms = now_ms;
                    self.troi_cast_ms = now_ms;
                    *status_out = format!("Trói Boss {} -> chuẩn bị Chưởng!", boss.name);
                    return;
                }
            }
        }

        // E. Positioning: Map 55 Trung Úy Thép ranged Chưởng kiting vs Map 57 snipe `(1476, 312)` vs normal
        let boss_floor = st
            .map_grid
            .as_ref()
            .map(|g| g.find_floor_y(&st.tile_types, boss.x, boss.y))
            .unwrap_or(boss.y);
        let boss_air = boss.y < boss_floor - 48;
        if map_id == 55 && has_any_chuong(st, world) {
            let chuong_dx = best_chuong_dx(st, world);
            // Must leave >= 48px margin inside chuong_dx so move_camp_to tol (36px) never deadlocks out of range!
            let dist = (chuong_dx - 48).clamp(60, 172);
            let dx_cur = (st.cx - boss.x).abs();
            let dy_cur = (st.cy - boss.y).abs();
            if dx_cur < (dist * 2 / 3) || dx_cur > (chuong_dx - 12).max(dist + 12) || dy_cur > 80 {
                let pxw = st.map_grid.as_ref().map(|g| g.pxw()).unwrap_or(1400);
                let mut desired_x = if st.cx < boss.x { boss.x - dist } else { boss.x + dist };
                if desired_x < 40 {
                    desired_x = (boss.x + dist).min(pxw - 40);
                } else if desired_x > pxw - 40 {
                    desired_x = (boss.x - dist).max(40);
                }
                self.move_camp_to(st, desired_x, boss.y, boss_air, false, now_ms, out);
            }
        } else if map_id == CAMP_LAST && !self.map57_close_in {
            if now_ms - self.boss_hp_at_ms >= 15_000 {
                self.map57_close_in = true;
            } else if (st.cx - 1476).abs() > 30 || (st.cy - 312).abs() > 30 {
                self.move_camp_to(st, 1476, 312, false, false, now_ms, out);
            }
        } else {
            let desired_dist = if map_id == 55 { 110 } else { 24 };
            if (st.cx - boss.x).abs() > desired_dist + 24 || (st.cy - boss.y).abs() > 70 {
                let tx_x = if st.cx < boss.x { boss.x - desired_dist } else { boss.x + desired_dist };
                self.move_camp_to(st, tx_x, boss.y, boss_air, boss_air, now_ms, out);
            }
        }

        // F. Choose Boss Skill: Map 55 (Trung Úy Thép) = Chưởng ONLY; all other bosses = Đấm (`basic`) ONLY!
        let chosen = if map_id == 55 && has_any_chuong(st, world) {
            pick_ready_chuong(st, world, now_ms)
        } else {
            pick_ready_basic(st, world, now_ms)
        };

        if let Some((sk_id, tpl_id)) = chosen {
            let sniping_57 = map_id == CAMP_LAST && !self.map57_close_in;
            let range_x = skill_dx(st, world, tpl_id).clamp(60, 240);
            if !sniping_57 && ((st.cx - boss.x).abs() > range_x || (st.cy - boss.y).abs() > 90) {
                *status_out = format!("Di chuyển áp sát {}...", boss.name);
                return;
            }
            if self.last_hit_ms == 0 || now_ms - self.last_hit_ms >= 420 {
                if st.selected_skill_tpl != tpl_id as i16 {
                    out.push(tx::select_skill(tpl_id as i16));
                    st.selected_skill_tpl = tpl_id as i16;
                }
                let dir = if boss.x >= st.cx { 1 } else { -1 };
                out.push(tx::attack_char(boss.char_id, dir));
                st.skill_last_use_ms.insert(sk_id, now_ms);
                st.total_hits += 1;
                self.last_hit_ms = now_ms;
            }
            *status_out = format!(
                "Đánh {} (HP {}) — tầng {}/10",
                boss.name,
                boss.hp,
                camp_stage(map_id)
            );
        } else {
            *status_out = format!("Đánh {} — chờ hồi chiêu / KI", boss.name);
        }
    }

    fn attack_single_mob(
        &mut self,
        st: &mut SessionState,
        mob: &MobState,
        _prefer_melee: bool,
        combat: &mut CombatEngine,
        world: &SharedWorld,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) {
        // Regular camp mobs use pure Đấm (`basic`) ONLY — saves KI & faster DPS; Chưởng is reserved strictly for Map 55!
        let Some((sk_id, tpl_id)) = pick_ready_basic(st, world, now_ms) else {
            return;
        };
        let is_fly = is_flying_camp_mob(st, mob, world);
        let dx = skill_dx(st, world, tpl_id).clamp(48, 220);
        let eff_dy = compute_effective_vertical_range(70, is_fly);
        if (st.cx - mob.x).abs() > dx || (st.cy - mob.y).abs() > eff_dy {
            let pxw = st.map_grid.as_ref().map(|g| g.pxw()).unwrap_or(1600);
            let melee_x = if st.cx < mob.x { mob.x - 12 } else { mob.x + 12 };
            let tx_x = if is_fly { compute_flying_stand_x(st.cx, mob.x, pxw, false) } else { melee_x };
            self.move_camp_to(st, tx_x, mob.y, is_fly, is_fly, now_ms, out);
            return;
        }
        self.tick_hover_keep(st, now_ms, out);
        if self.last_hit_ms == 0 || now_ms - self.last_hit_ms >= 420 {
            if st.selected_skill_tpl != tpl_id as i16 {
                out.push(tx::select_skill(tpl_id as i16));
                st.selected_skill_tpl = tpl_id as i16;
            }
            let dir = if mob.x >= st.cx { 1 } else { -1 };
            out.push(tx::attack_mob(mob.mob_id, dir));
            st.skill_last_use_ms.insert(sk_id, now_ms);
            st.total_hits += 1;
            combat.locked_mob_id = Some(mob.mob_id);
            self.last_hit_ms = now_ms;
            self.probe_camp_mob(st, mob, tpl_id, is_fly, now_ms, out);
        }
    }

    /// 2-stage zero-damage detector mirroring `ModTrain.probe` + `ModDoanhTrai.campGhost`:
    /// Stage 1 (`>=8` hits & `>=6s` with 0 HP drop): resync position right onto `(mob.x, mob.y)` + re-select skill.
    /// Stage 2 (still `>=8` hits & `>=6s` after resync): mark 30s campGhost (with 60s server-lag circuit breaker).
    fn probe_camp_mob(
        &mut self,
        st: &mut SessionState,
        mob: &MobState,
        tpl_id: i8,
        is_fly: bool,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) {
        if now_ms < self.probe_pause_until_ms || st.hp <= 0 || (st.max_stamina > 0 && st.stamina <= 5) {
            return;
        }
        if self.probe_mob_id != Some(mob.mob_id) || mob.hp < self.probe_mob_hp {
            if self.probe_mob_id == Some(mob.mob_id) && mob.hp < self.probe_mob_hp {
                self.real_hit_ms = now_ms;
                self.camp_moved_mobs.remove(&mob.mob_id);
            }
            self.probe_mob_id = Some(mob.mob_id);
            self.probe_mob_hp = mob.hp;
            self.probe_since_ms = now_ms;
            self.probe_hits = 1;
            return;
        }
        if mob.hp > self.probe_mob_hp {
            self.probe_mob_hp = mob.hp;
        }
        self.probe_hits = self.probe_hits.saturating_add(1);
        if self.probe_hits < 8 || now_ms - self.probe_since_ms < 6_000 {
            return;
        }
        // Stage 1: first time stuck on this mob -> resync exact position + re-select skill
        if self.camp_moved_mobs.insert(mob.mob_id) {
            out.push(tx::select_skill(tpl_id as i16));
            st.selected_skill_tpl = tpl_id as i16;
            let pxw = st.map_grid.as_ref().map(|g| g.pxw()).unwrap_or(1600);
            let rx = if is_fly { compute_flying_stand_x(st.cx, mob.x, pxw, true) } else { mob.x };
            self.move_camp_to(st, rx, mob.y, is_fly, true, now_ms, out);
            self.probe_since_ms = now_ms;
            self.probe_hits = 0;
            return;
        }
        // Stage 2: already resynced, still 0 HP drop -> lag guard or 30s campGhost!
        self.probe_mob_id = None;
        self.probe_hits = 0;
        if self.ghost_mark_a_ms > 0
            && now_ms - self.ghost_mark_a_ms < 60_000
            && now_ms - self.ghost_mark_b_ms < 60_000
            && self.real_hit_ms < self.ghost_mark_a_ms
        {
            self.ghost_mobs.clear();
            self.camp_moved_mobs.clear();
            self.probe_pause_until_ms = now_ms + 120_000;
            return;
        }
        self.ghost_mark_a_ms = self.ghost_mark_b_ms;
        self.ghost_mark_b_ms = now_ms;
        self.ghost_mobs.insert(mob.mob_id, now_ms + 30_000);
        self.camp_moved_mobs.remove(&mob.mob_id);
    }

    fn track_bulon_ghost(
        &mut self,
        mob: &MobState,
        st: &SessionState,
        world: &SharedWorld,
        now_ms: i64,
    ) {
        if mob.mob_id != self.bulon_id || mob.hp != self.bulon_hp {
            self.bulon_id = mob.mob_id;
            self.bulon_hp = mob.hp;
            self.bulon_since_ms = now_ms;
            return;
        }
        if now_ms - self.bulon_since_ms >= 6_000 {
            let has_other_bulon = st.mobs.iter().any(|m| {
                m.template_id == BULON_TPL
                    && m.mob_id != mob.mob_id
                    && is_camp_mob_alive(m, &self.ghost_mobs, world, now_ms)
            });
            if has_other_bulon {
                self.ghost_mobs.insert(mob.mob_id, now_ms + 30_000);
            }
        }
    }
}
