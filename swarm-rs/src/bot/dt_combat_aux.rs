//! Auxiliary Doanh Trại Combat Systems:
//! - Smart healing (Mode 0 safe-edge TTNL / Trị Thương, Mode 1 Capsule home eat chicken)
//! - Item buffs (Cuồng Nộ / Bổ Huyết / Giáp Xên + custom IDs)
//! - Ground drop pickup + virtual drop blacklist (`3` tries / `10s` clear) + Finish Mode 2 reverse scan
//! - Camp exit (`Capsule -91`, Xayda Bomb `14`, Black Flag suicide)
//! - Target & skill readiness selectors.

use crate::bot::combat_helper::{
    compute_combat_stand_y, compute_flying_stand_x, instant_blink_to, is_tdlt_blink_paused,
    should_hover_keep_nudge, AIR_GLIDE_STEP_PX, HOVER_KEEP_PX,
};
use crate::bot::dt_combat::DtCombatState;
use crate::bot::dt_combat_sel::{
    can_use_camp_shield, count_grapes_in_bag, find_bag_item_by_folded_name, find_grape_bag_slot,
    find_skill_id, has_skill_tpl, is_camp_mob_alive, is_low_stamina, is_wanted_camp_drop,
    pick_ready_basic, pick_safe_heal_spot, skill_ready, GRAPE_TPLS,
};
use crate::bot::dt_config::{
    camp_prev_map, camp_stage, find_capsule_slot, nav_step_to, WinDtConfig, BULON_TPL, GATE_MAP,
    SK_BOMB, SK_HEAL, SK_SHIELD, SK_TTNL,
};
use crate::bot::dt_gate::DtGateState;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::{MobState, OtherCharState, SessionState};
use crate::text::fold_vi;
use crate::world::graph::MapGraph;
use crate::world::shared::SharedWorld;
use crate::world::xmap::{move_toward, Navigator};

impl DtCombatState {
    pub(crate) fn tick_smart_heal(
        &mut self,
        st: &mut SessionState,
        cfg: &WinDtConfig,
        boss: Option<&OtherCharState>,
        world: &SharedWorld,
        now_ms: i64,
        out: &mut Vec<Packet>,
        status_out: &mut String,
    ) -> bool {
        let hp_pct = st.hp_percent();
        let mp_pct = st.mp_percent();
        let has_heal_sk = has_skill_tpl(st, world, SK_HEAL) || has_skill_tpl(st, world, SK_TTNL);

        // Map 54 (`directCamp`): heal in place at <= 55% HP, never flee edge;
        // MUST return `true` while TTNL is actively charging so `dt_combat` never cancels TTNL on the same tick!
        if st.map_id == 54 {
            if self.ttnl_charging {
                if (hp_pct >= 85 && mp_pct >= 60)
                    || (self.ttnl_start_ms > 0 && now_ms - self.ttnl_start_ms >= 8_000)
                {
                    self.stop_ttnl(st, now_ms, out);
                    return false;
                }
                self.tick_ttnl_charge(st, world, now_ms, out);
                *status_out = format!("Map 54: nạp TTNL tại chỗ ({}% HP, {}% KI)...", hp_pct, mp_pct);
                return true;
            }
            if hp_pct <= 55 && (self.heal_last_cast_ms == 0 || now_ms - self.heal_last_cast_ms >= 1_200) {
                if st.gender == 1 && has_skill_tpl(st, world, SK_HEAL) && skill_ready(st, world, SK_HEAL, now_ms) {
                    if let Some(sk_id) = find_skill_id(st, world, SK_HEAL) {
                        out.push(tx::select_skill(SK_HEAL as i16));
                        st.selected_skill_tpl = SK_HEAL as i16;
                        out.push(tx::self_heal_char(st.char_id));
                        st.skill_last_use_ms.insert(sk_id, now_ms);
                        self.heal_last_cast_ms = now_ms;
                    }
                } else if has_skill_tpl(st, world, SK_TTNL) && skill_ready(st, world, SK_TTNL, now_ms) {
                    self.tick_ttnl_charge(st, world, now_ms, out);
                    self.heal_last_cast_ms = now_ms;
                    if self.ttnl_charging {
                        *status_out = format!("Map 54: nạp TTNL tại chỗ ({}% HP, {}% KI)...", hp_pct, mp_pct);
                        return true;
                    }
                }
            }
            return false;
        }

        if self.healing_edge {
            let heal_sk_ready = (st.gender == 1 && skill_ready(st, world, SK_HEAL, now_ms))
                || skill_ready(st, world, SK_TTNL, now_ms);
            let max_dur = if self.ttnl_charging || heal_sk_ready {
                45_000
            } else if has_heal_sk {
                14_000
            } else {
                12_000
            };
            let target_hp = if self.ttnl_charging { 95 } else { 80 };
            // Never sit idle in a corner waiting for TTNL CD when HP is already >= 45% (e.g. interrupted TTNL)!
            let interrupted_ok = !self.ttnl_charging && !heal_sk_ready && hp_pct >= 45 && mp_pct >= 35;
            if (hp_pct >= target_hp && mp_pct >= 50)
                || interrupted_ok
                || now_ms - self.heal_started_ms >= max_dur
            {
                self.stop_ttnl(st, now_ms, out);
                self.healing_edge = false;
                self.heal_done_ms = now_ms;
                return false;
            }
            // Cast Khiên Năng Lượng ONLY when a live Boss is present (never waste Shield on non-boss maps!)
            if !self.ttnl_charging
                && can_use_camp_shield(st, boss.is_some(), false)
                && has_skill_tpl(st, world, SK_SHIELD)
                && !st.has_energy_shield(now_ms)
                && skill_ready(st, world, SK_SHIELD, now_ms)
            {
                self.cast_no_focus(st, world, SK_SHIELD, 9, now_ms, out);
            }
            // Step smoothly (or blink with TĐLT) to chosen safe spot BEFORE charging TTNL!
            if (st.cx - self.heal_x).abs() > 48 || (st.cy - self.heal_y).abs() > 60 {
                self.stop_ttnl(st, now_ms, out);
                self.move_camp_to(st, self.heal_x, self.heal_y, false, false, now_ms, out);
                self.heal_last_hp = st.hp;
                *status_out = format!("Máu yếu ({}%) -> chạy về góc hồi phục...", hp_pct);
                return true;
            }
            // If a mob/boss walks over and hits us AT the heal corner: fight back if >=35% HP, else flee opposite edge!
            if self.heal_last_hp > 0 && st.hp < self.heal_last_hp {
                self.stop_ttnl(st, now_ms, out);
                if hp_pct >= 35 {
                    self.healing_edge = false;
                    self.heal_done_ms = now_ms;
                    return false;
                }
                let pxw = st.map_grid.as_ref().map(|g| g.pxw()).unwrap_or(1400);
                let opp_x = if self.heal_x < pxw / 2 { (pxw - 36).max(36) } else { 36 };
                let opp_y = st
                    .map_grid
                    .as_ref()
                    .map(|g| g.find_floor_y(&st.tile_types, opp_x, 24))
                    .unwrap_or(self.heal_y);
                self.heal_x = opp_x;
                self.heal_y = opp_y;
                self.heal_last_hp = st.hp;
                self.move_camp_to(st, opp_x, opp_y, false, false, now_ms, out);
                *status_out = format!("Góc hồi bị đánh ({}%) -> đổi sang mép map đối diện...", hp_pct);
                return true;
            }
            self.heal_last_hp = st.hp;
            if st.gender == 1 && has_skill_tpl(st, world, SK_HEAL) {
                if (self.heal_last_cast_ms == 0 || now_ms - self.heal_last_cast_ms >= 1_000)
                    && skill_ready(st, world, SK_HEAL, now_ms)
                {
                    if let Some(sk_id) = find_skill_id(st, world, SK_HEAL) {
                        out.push(tx::select_skill(SK_HEAL as i16));
                        st.selected_skill_tpl = SK_HEAL as i16;
                        out.push(tx::self_heal_char(st.char_id));
                        st.skill_last_use_ms.insert(sk_id, now_ms);
                        self.heal_last_cast_ms = now_ms;
                    }
                }
            } else if has_skill_tpl(st, world, SK_TTNL) {
                self.tick_ttnl_charge(st, world, now_ms, out);
            }
            *status_out = format!("Hồi máu ở góc map ({}% HP, {}% KI)...", hp_pct, mp_pct);
            return true;
        }

        // Original ModDoanhTrai uses 20% HP; only raise slightly (28%) vs live Boss without TĐLT so regular mobs don't over-heal at 40%+ HP!
        let hp_thresh = if st.can_auto_play || boss.is_none() { 20 } else { 28 };
        let emergency_pct = if st.can_auto_play { 12 } else { 22 };
        let need_heal = hp_pct <= hp_thresh || (mp_pct <= 20 && has_heal_sk);
        let cd_ok = hp_pct <= emergency_pct || self.heal_done_ms == 0 || now_ms - self.heal_done_ms >= 8_000;
        if !need_heal || !cd_ok {
            return false;
        }

        // Mode 1: Capsule home eat chicken -> return to camp
        if cfg.heal_mode == 1 && find_capsule_slot(st).is_some() {
            self.stop_ttnl(st, now_ms, out);
            self.heal_home_capsule = true;
            *status_out = "Máu yếu -> bay Capsule về nhà ăn đùi gà...".into();
            return true;
        }

        // Mode 0: Pick farthest safe spot from ALL alive mobs & boss (ModDoanhTrai.healSpot)
        let (safe_x, safe_y) = pick_safe_heal_spot(st, boss, &self.ghost_mobs, world, now_ms);
        self.healing_edge = true;
        self.heal_started_ms = now_ms;
        self.heal_back_x = st.cx;
        self.heal_back_y = st.cy;
        self.heal_x = safe_x;
        self.heal_y = safe_y;
        self.heal_last_hp = st.hp;
        self.move_camp_to(st, safe_x, safe_y, false, false, now_ms, out);
        *status_out = format!("Máu yếu ({}%) -> chạy về góc hồi phục...", hp_pct);
        true
    }

    pub(crate) fn tick_buff_items(
        &mut self,
        st: &SessionState,
        cfg: &WinDtConfig,
        world: &SharedWorld,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) {
        let std_buffs = [
            (cfg.item_cn, "cuongno"),
            (cfg.item_bh, "bohuyet"),
            (cfg.item_gx, "giapxen"),
        ];
        for (enabled, key) in std_buffs {
            if !enabled {
                continue;
            }
            if let Some((slot_idx, tpl_id)) = find_bag_item_by_folded_name(st, world, key) {
                let icon = world.item_icon(tpl_id);
                if icon <= 0 || !st.has_item_icon(icon, now_ms) {
                    out.push(tx::use_item(0, 1, slot_idx, -1));
                    return;
                }
            }
        }
        if cfg.item_adv_on {
            for &adv_id in &cfg.item_adv_ids {
                if let Some((slot_idx, _)) = st.bag.iter().enumerate().find(|(_, s)| {
                    s.as_ref()
                        .map(|it| it.template_id == adv_id && it.quantity > 0)
                        .unwrap_or(false)
                }) {
                    let icon = world.item_icon(adv_id);
                    if icon <= 0 || !st.has_item_icon(icon, now_ms) {
                        out.push(tx::use_item(0, 1, slot_idx as i8, -1));
                        return;
                    }
                }
            }
        }
    }

    /// Stamina (`Thể lực`) & HP/MP emergency recovery inside camp (mirrors `ModAuto.survivalTick`):
    /// - When `st.stamina` drops below `12%` or `<= 25`, eat `Nho tím/Nho xanh` (`211/212`) first, then `Đậu thần`.
    /// - If `st.stamina <= 5` with NO grape and NO bean in bag (and no grape on the floor), fly home via Capsule
    ///   to eat chicken / harvest Magic Tree so we never get stuck dealing 0 damage at 0 stamina!
    pub(crate) fn tick_stamina_and_bean(
        &mut self,
        st: &SessionState,
        world: &SharedWorld,
        now_ms: i64,
        out: &mut Vec<Packet>,
        status_out: &mut String,
    ) -> bool {
        let low_stam = is_low_stamina(st, 12, 25);
        if low_stam {
            if now_ms - self.last_bean_ms >= 2_500 {
                if let Some(slot) = find_grape_bag_slot(st, world) {
                    out.push(tx::use_item(0, 1, slot, -1));
                    self.last_bean_ms = now_ms;
                    return false;
                }
                if let Some(bean_tpl) = st.find_bean_template_id(world) {
                    out.push(tx::use_item(0, 1, -1, bean_tpl));
                    self.last_bean_ms = now_ms;
                    return false;
                }
            }
            if st.stamina <= 5
                && find_grape_bag_slot(st, world).is_none()
                && st.find_bean_template_id(world).is_none()
            {
                let floor_grape = st.items.iter().any(|it| {
                    GRAPE_TPLS.contains(&it.template_id) && !self.virtual_drops.contains(&it.item_map_id)
                });
                if !floor_grape && find_capsule_slot(st).is_some() {
                    self.heal_home_capsule = true;
                    *status_out = "Hết thể lực & hết đậu/nho -> bay Capsule về nhà hồi phục...".into();
                    return true;
                }
            }
            return false;
        }
        if (st.hp_percent() < 30 || st.mp_percent() < 30) && now_ms - self.last_bean_ms >= 3_000 {
            if let Some(bean_tpl) = st.find_bean_template_id(world) {
                out.push(tx::use_item(0, 1, -1, bean_tpl));
                self.last_bean_ms = now_ms;
            }
        }
        false
    }

    pub(crate) fn tick_camp_pickup(
        &mut self,
        st: &mut SessionState,
        cfg: &WinDtConfig,
        gate: &mut DtGateState,
        world: &SharedWorld,
        now_ms: i64,
        out: &mut Vec<Packet>,
        status_out: &mut String,
    ) -> bool {
        if gate.bag_full_signal {
            gate.bag_full_signal = false;
            return false;
        }
        if cfg.clear_virtual_drops && now_ms - self.last_clear_ms >= 10_000 {
            self.last_clear_ms = now_ms;
            for (&imid, &cnt) in &self.pick_tries {
                if cnt >= 3 {
                    self.virtual_drops.insert(imid);
                }
            }
        }

        let pxw = st.map_grid.as_ref().map(|g| g.pxw()).unwrap_or(1600);
        let want_grape = is_low_stamina(st, 60, 120) || count_grapes_in_bag(st, world) < 5;
        let sprinting_back = !self.back_picking && camp_stage(st.map_id) < self.max_stage_reached;
        let target = st
            .items
            .iter()
            .filter(|it| {
                !self.virtual_drops.contains(&it.item_map_id)
                    && it.x <= pxw - 35
                    && !(sprinting_back && world.item_type(it.template_id) == 9)
                    && (is_wanted_camp_drop(it.template_id, st.map_id, self.back_picking, world)
                        || (want_grape && GRAPE_TPLS.contains(&it.template_id)))
                    && st.bag_qty(it.template_id) < 999
            })
            .min_by_key(|it| (it.x - st.cx).abs() + (it.y - st.cy).abs())
            .cloned();

        let Some(drop) = target else {
            self.pick_chase_id = 0;
            return false;
        };

        // 2-tick loot invariant (`move_camp_to` first, `pick_item` next tick once in range!)
        // Blacklist immediately if drop sits below a solid platform / unreachable pit or >4s chase!
        if (st.cx - drop.x).abs() > 36 || (st.cy - drop.y).abs() > 36 {
            if self.pick_chase_id != drop.item_map_id {
                self.pick_chase_id = drop.item_map_id;
                self.pick_chase_since_ms = now_ms;
            }
            let d_floor = st
                .map_grid
                .as_ref()
                .map(|g| g.find_floor_y(&st.tile_types, drop.x, drop.y))
                .unwrap_or(drop.y);
            let drop_air = drop.y < d_floor - 48;
            let arrived = self.move_camp_to(st, drop.x, drop.y, drop_air, drop_air, now_ms, out);
            let still_far = (st.cx - drop.x).abs() > 36 || (st.cy - drop.y).abs() > 36;
            if (arrived && still_far) || now_ms - self.pick_chase_since_ms >= 4_000 {
                self.virtual_drops.insert(drop.item_map_id);
                self.pick_chase_id = 0;
                return false;
            }
            *status_out = format!("Tới nhặt {}...", world.item_name(drop.template_id));
            return true;
        }
        self.pick_chase_id = 0;

        if now_ms - self.last_pick_ms >= 380 {
            out.push(tx::pick_item(drop.item_map_id));
            st.pick_tx += 1;
            let tries = self.pick_tries.entry(drop.item_map_id).or_insert(0);
            *tries = tries.saturating_add(1);
            if *tries >= 3 && cfg.clear_virtual_drops {
                self.virtual_drops.insert(drop.item_map_id);
            }
            self.last_pick_ms = now_ms;
            *status_out = format!("Nhặt {}...", world.item_name(drop.template_id));
        }
        true
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn tick_back_pick(
        &mut self,
        st: &mut SessionState,
        cfg: &WinDtConfig,
        gate: &mut DtGateState,
        world: &SharedWorld,
        graph: &MapGraph,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
        status_out: &mut String,
    ) {
        if now_ms - self.back_start_ms > 360_000 {
            self.back_picking = false;
            gate.on_turn_won(cfg, now_ms);
            self.need_exit_camp = true;
            return;
        }
        if self.tick_camp_pickup(st, cfg, gate, world, now_ms, out, status_out) {
            return;
        }
        if now_ms - self.back_map_at_ms < 1_500 {
            *status_out = format!("Dò Ngọc Rồng tầng {}/10...", camp_stage(st.map_id));
            return;
        }
        if let Some(prev) = camp_prev_map(st.map_id) {
            *status_out = format!("Quay lại tầng {}/10 dò Ngọc Rồng...", camp_stage(prev));
            nav_step_to(nav, prev, st, graph, world, now_ms, out);
        } else {
            self.back_picking = false;
            gate.on_turn_won(cfg, now_ms);
            self.need_exit_camp = true;
            *status_out = "Dò Ngọc Rồng xong 10 tầng -> rời trại!".into();
        }
    }

    pub(crate) fn tick_exit_camp(
        &mut self,
        st: &mut SessionState,
        world: &SharedWorld,
        dest_map: u16,
        now_ms: i64,
        out: &mut Vec<Packet>,
        status_out: &mut String,
    ) {
        // 1. If Capsule menu (`-91`) is already open -> pick destination!
        if st.capsule.open && !st.capsule.maps.is_empty() {
            let dest_hint = if dest_map == GATE_MAP { "bamboo" } else { "venha" };
            let idx = st
                .capsule
                .maps
                .iter()
                .position(|(name, _)| {
                    let f = fold_vi(name).replace(' ', "");
                    f.contains(dest_hint) || f.contains("venha") || f.contains("lang")
                })
                .unwrap_or(0);
            out.push(tx::capsule_select(idx as i8));
            st.capsule.open = false;
            self.capsule_used_ms = now_ms;
            *status_out = "Bay Capsule rời khỏi Doanh Trại...".into();
            return;
        }

        // 2. Use Capsule VIP (194) or normal (193)
        if let Some((_, cap_tpl)) = find_capsule_slot(st) {
            if now_ms - self.capsule_used_ms >= 2_500 {
                out.push(tx::use_item(0, 1, -1, cap_tpl));
                self.capsule_used_ms = now_ms;
                *status_out = "Mở Capsule rời Doanh Trại...".into();
            }
            return;
        }

        // 3. No Capsule: Xayda Bomb (`14`: sub=7 arm -> server bm timer -> sub=8 detonate -> 5s silent hold)
        if st.gender == 2 && st.bomb_charge_end_ms > 0 {
            if now_ms >= st.bomb_charge_end_ms + 80 {
                self.cast_bomb_sub(st, world, 8, now_ms, out);
                st.bomb_charge_end_ms = 0;
                self.last_bomb_ms = now_ms;
                *status_out = "BÙM! Tự phát nổ rời trại...".into();
            } else {
                *status_out = "Đang gồng Tự phát nổ rời trại...".into();
            }
            return;
        }
        if st.gender == 2 && self.last_bomb_ms > 0 && now_ms - self.last_bomb_ms < 5_000 {
            *status_out = "Đang chờ Tự phát nổ rời trại...".into();
            return;
        }
        if st.gender == 2 && skill_ready(st, world, SK_BOMB, now_ms) {
            self.cast_bomb_sub(st, world, 7, now_ms, out);
            st.bomb_charge_end_ms = now_ms + 3_200;
            *status_out = "Không có Capsule -> gồng Tự phát nổ rời trại...".into();
            return;
        }
        if st.c_flag != 8 {
            out.push(tx::get_flag(1, 8));
            self.exit_flag_ms = now_ms;
            *status_out = "Bật cờ đen tự sát rời trại...".into();
        } else if now_ms - self.exit_flag_ms >= 1_000 && now_ms - self.last_hit_ms >= 800 {
            if let Some((sk_id, tpl_id)) = pick_ready_basic(st, world, now_ms) {
                out.push(tx::select_skill(tpl_id as i16));
                st.selected_skill_tpl = tpl_id as i16;
                out.push(tx::attack_char(st.char_id, 1));
                st.skill_last_use_ms.insert(sk_id, now_ms);
                self.last_hit_ms = now_ms;
            }
        }
    }

    pub(crate) fn cast_no_focus(
        &mut self,
        st: &mut SessionState,
        world: &SharedWorld,
        tpl_id: i8,
        sub: i8,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) {
        let last = self.no_focus_at.get(&tpl_id).copied().unwrap_or(0);
        if last > 0 && now_ms - last < 2_500 {
            return;
        }
        if let Some(sk_id) = find_skill_id(st, world, tpl_id) {
            out.push(tx::select_skill(tpl_id as i16));
            st.selected_skill_tpl = tpl_id as i16;
            out.push(tx::skill_not_focus(sub));
            st.skill_last_use_ms.insert(sk_id, now_ms);
            self.no_focus_at.insert(tpl_id, now_ms);
        }
    }

    /// TeaMobi v250 Xayda TTNL (`SK_TTNL = 8`) protocol: `1` start -> `2` every 1s -> `3` stop/cancel.
    pub(crate) fn tick_ttnl_charge(
        &mut self,
        st: &mut SessionState,
        world: &SharedWorld,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) {
        if self.ttnl_charging {
            let elapsed = now_ms - self.ttnl_start_ms;
            let server_stopped = !st.is_charge && elapsed >= 350;
            let stalled = elapsed >= 2_600 && st.hp <= self.ttnl_start_hp && st.mp <= self.ttnl_start_mp;
            if server_stopped || stalled || elapsed >= 11_500 {
                if st.is_charge || !server_stopped {
                    out.push(tx::skill_not_focus(3));
                }
                self.ttnl_charging = false;
                st.is_charge = false;
                return;
            }
            if now_ms - self.ttnl_last_tick_ms >= 1_000 {
                out.push(tx::skill_not_focus(2));
                self.ttnl_last_tick_ms = now_ms;
            }
            return;
        }
        if skill_ready(st, world, SK_TTNL, now_ms) {
            let last = self.no_focus_at.get(&SK_TTNL).copied().unwrap_or(0);
            if last > 0 && now_ms - last < 2_500 {
                return;
            }
            if let Some(sk_id) = find_skill_id(st, world, SK_TTNL) {
                if st.selected_skill_tpl != SK_TTNL as i16 {
                    out.push(tx::select_skill(SK_TTNL as i16));
                    st.selected_skill_tpl = SK_TTNL as i16;
                }
                out.push(tx::skill_not_focus(1));
                st.skill_last_use_ms.insert(sk_id, now_ms);
                self.no_focus_at.insert(SK_TTNL, now_ms);
                st.is_charge = true;
                self.ttnl_charging = true;
                self.ttnl_start_ms = now_ms;
                self.ttnl_last_tick_ms = now_ms;
                self.ttnl_start_hp = st.hp;
                self.ttnl_start_mp = st.mp;
            }
        }
    }

    pub(crate) fn stop_ttnl(&mut self, st: &mut SessionState, _now_ms: i64, out: &mut Vec<Packet>) {
        if self.ttnl_charging || st.is_charge {
            if !st.is_die && st.hp > 0 && st.in_world() {
                out.push(tx::skill_not_focus(3));
            }
            self.ttnl_charging = false;
            st.is_charge = false;
        }
    }

    pub(crate) fn kite_away_from(
        &mut self,
        st: &mut SessionState,
        boss: &OtherCharState,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) {
        if (st.cx - boss.x).abs() <= 200 && (st.cy - boss.y).abs() <= 150 {
            let pxw = st.map_grid.as_ref().map(|g| g.pxw()).unwrap_or(1400);
            let target_x = if boss.x > pxw / 2 { 80 } else { (pxw - 80).max(80) };
            self.move_camp_to(st, target_x, st.cy, false, false, now_ms, out);
        }
    }

    /// Anti-air-hover guard (`ModTrain hoverKeep ±4px / 2.5s`) preventing TeaMobi RESET_POINT mid-air.
    pub(crate) fn tick_hover_keep(
        &mut self,
        st: &mut SessionState,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) {
        let airborne_now = !crate::world::shared::is_air_map(st.map_id)
            && st
                .map_grid
                .as_ref()
                .map(|g| {
                    g.tile_type_at_pixel(&st.tile_types, st.cx, st.cy) == 0
                        && st.cy < g.find_floor_y(&st.tile_types, st.cx, st.cy) - 12
                })
                .unwrap_or(false);
        if !airborne_now
            || st.cx != self.last_air_x
            || st.cy != self.last_air_y
            || self.last_air_move_ms <= 0
        {
            self.last_air_x = st.cx;
            self.last_air_y = st.cy;
            self.last_air_move_ms = if airborne_now { now_ms } else { 0 };
            return;
        }
        if should_hover_keep_nudge(
            true,
            st.cx,
            st.cy,
            self.last_air_x,
            self.last_air_y,
            self.last_air_move_ms,
            now_ms,
        ) {
            if self.hover_dir == 0 {
                self.hover_dir = HOVER_KEEP_PX;
            }
            let max_w = st.map_grid.as_ref().map(|g| (g.pxw() - 2).max(20)).unwrap_or(2000);
            let mut nx = (st.cx + self.hover_dir).clamp(2, max_w);
            if nx == st.cx {
                nx = (st.cx - self.hover_dir).clamp(2, max_w);
            }
            self.hover_dir = -self.hover_dir;
            st.cdir = if nx >= st.cx { 1 } else { -1 };
            st.cx = nx;
            st.cx_send = nx;
            st.cy_send = st.cy;
            self.last_air_x = nx;
            self.last_air_y = st.cy;
            self.last_air_move_ms = now_ms;
            out.push(tx::char_move(true, nx, Some(st.cy)));
        }
    }

    /// Server-authoritative camp movement (mirrors `ModDoanhTrai.teleTo` + `combat.rs` flying glide):
    /// - With TĐLT (`can_auto_play`) active and not RESET_POINT-paused: 1-packet `instant_blink_to`.
    /// - Without TĐLT: walks ground `<=96px`/step (`move_toward`), and for flying mobs (`allow_air=true`)
    ///   walks ground under target first then glides upward in `AIR_GLIDE_STEP_PX` (`30px`) air hops!
    pub(crate) fn move_camp_to(
        &mut self,
        st: &mut SessionState,
        x: i16,
        y: i16,
        allow_air: bool,
        exact: bool,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> bool {
        let pxw = st.map_grid.as_ref().map(|g| g.pxw()).unwrap_or(1600);
        let nx = x.clamp(36, (pxw - 36).max(36));
        let floor_y = st
            .map_grid
            .as_ref()
            .map(|g| g.find_floor_y(&st.tile_types, nx, y))
            .unwrap_or(y);
        let ny = compute_combat_stand_y(y, floor_y, allow_air);
        let snap_floor = !allow_air || ny == floor_y;
        let tol = if exact {
            12
        } else if allow_air {
            18
        } else {
            36
        };
        if (st.cx - nx).abs() <= tol && (st.cy - ny).abs() <= tol {
            return true;
        }
        if st.can_auto_play && !is_tdlt_blink_paused(st, now_ms) {
            instant_blink_to(st, nx, ny, snap_floor, now_ms, out);
            return true;
        }
        if !snap_floor {
            let cur_air = st
                .map_grid
                .as_ref()
                .map(|g| g.tile_type_at_pixel(&st.tile_types, st.cx, st.cy) == 0)
                .unwrap_or(false);
            let gfy = st
                .map_grid
                .as_ref()
                .map(|g| g.find_floor_y(&st.tile_types, nx, st.cy))
                .unwrap_or(st.cy);
            if !cur_air && (st.cx - nx).abs() > 48 && gfy <= st.cy + 48 {
                move_toward(st, nx, gfy, 72, false, now_ms, &mut self.last_move_ms, out);
                return false;
            }
            return move_toward(
                st,
                nx,
                ny,
                AIR_GLIDE_STEP_PX,
                true,
                now_ms,
                &mut self.last_move_ms,
                out,
            );
        }
        move_toward(st, nx, ny, 96, exact, now_ms, &mut self.last_move_ms, out)
    }

    /// 2-stage zero-damage detector mirroring `ModTrain.probe` + `ModDoanhTrai.campGhost`.
    pub(crate) fn probe_camp_mob(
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

    pub(crate) fn track_bulon_ghost(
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
