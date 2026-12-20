//! Xayda Self-Destruct (`SK_BOMB = 14`) 7-step boss-nuke state machine (`Maps 59 / 62 / 55 / 54 / 57`).
//! - Pre-selects `SK_BOMB` cleanly 1 tick before `skill_not_focus(7)` so server always ACKs `cmd=-45 sub=7`.
//! - Enforces `3.0s` attack-silence settle (`now_ms - last_hit_ms >= 3_000`) BEFORE `sub=7` (0ms delay on
//!   fresh boss rooms!) and a post-`sub=8` silent hold (`bomb_step = 7`) until caster dies (`hp=0`) or `5s`,
//!   eliminating attack/skill-switch races that caused 0-damage Bombs on TeaMobi servers.
//! - On Map `57` (Tầng 4 — Robot Vệ Sĩ): pre-stages at `(220,312)` and arms the exact tick Robots drop.
//! - Verifies real server ACK `st.bomb_charge_end_ms > 0` within `1.2s`; if rejected, aborts cleanly
//!   WITHOUT sending blind `sub=8`, WITHOUT setting `bombed_map_done`, and WITHOUT faking cooldown.

use crate::bot::dt_combat::DtCombatState;
use crate::bot::dt_combat_sel::{
    can_bomb_boss_map, can_xayda_bomb, find_camp_boss, find_skill_id, floor4_bomb_wait_secs,
    has_any_map57_robot_entity, has_skill_tpl, is_boss_bomb_map, is_camp_mob_alive,
    is_pre_boss_bomb_map, skill_dx, skill_ready,
};
use crate::bot::dt_config::{
    camp_map_name, camp_next_map, camp_stage, WinDtConfig, BULON_TPL, CAMP_LAST, SK_BOMB,
    SK_SHIELD, SK_TTNL,
};
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::world::shared::SharedWorld;

impl DtCombatState {
    /// Pre-boss-room Bomb CD & HP/KI top-up gate across all 5 boss approaches (`58->59`, `61->62`, `62->55`, `56->54`, `54->57`).
    /// Guarantees Xayda crosses every boss door with Bomb ready and `HP >= 85% / KI >= 90%` for a guaranteed one-shot!
    pub(crate) fn tick_pre_boss_bomb_gate(
        &mut self,
        st: &mut SessionState,
        cfg: &WinDtConfig,
        world: &SharedWorld,
        now_ms: i64,
        out: &mut Vec<Packet>,
        status_out: &mut String,
    ) -> bool {
        let Some(next_map) = camp_next_map(st.map_id) else {
            return false;
        };
        // Skip pre-boss Bomb CD wait when sprinting back through ALREADY-REACHED or ALREADY-BOMBED rooms!
        // Saves 6-8+ minutes per run after dying from Boss Bombs and rejoining from home!
        if camp_stage(next_map) <= self.max_stage_reached || self.bombed_maps_this_run.contains(&next_map) {
            if self.ttnl_charging {
                self.stop_ttnl(st, now_ms, out);
            }
            return false;
        }
        let next_name = camp_map_name(next_map);
        let floor_y = st
            .map_grid
            .as_ref()
            .map(|g| g.find_floor_y(&st.tile_types, st.cx, st.cy))
            .unwrap_or(st.cy);
        let airborne = st.cy < floor_y - 12;
        if let Some(cd_left) = floor4_bomb_wait_secs(st, cfg, world, now_ms) {
            if self.ttnl_charging && st.hp_percent() >= 95 && st.mp_percent() >= 95 {
                self.stop_ttnl(st, now_ms, out);
            } else if st.hp_percent() < 85 || st.mp_percent() < 90 {
                if airborne {
                    self.move_camp_to(st, st.cx, floor_y, false, false, now_ms, out);
                } else {
                    self.tick_ttnl_charge(st, world, now_ms, out);
                }
            }
            *status_out = format!("Chờ hồi Bom ({}s) trước khi vào {}...", cd_left, next_name);
            return true;
        }
        if is_pre_boss_bomb_map(st.map_id)
            && can_xayda_bomb(st, cfg, world, now_ms)
            && (st.hp_percent() < 85 || st.mp_percent() < 90)
        {
            if airborne {
                self.move_camp_to(st, st.cx, floor_y, false, false, now_ms, out);
            } else {
                self.tick_ttnl_charge(st, world, now_ms, out);
            }
            *status_out = format!(
                "Nạp đầy HP {}% / KI {}% trước khi vào Bom {}...",
                st.hp_percent(),
                st.mp_percent(),
                next_name
            );
            return true;
        }
        if self.ttnl_charging {
            self.stop_ttnl(st, now_ms, out);
        }
        false
    }

    /// Direct Xayda Self-Destruct (`SK_BOMB = 14`) wire cast:
    /// - `sub = 7`: arm / start charging bomb (server replies `cmd=-45 sub=7` with `short charge_ms`)
    /// - `sub = 8`: fallback detonate if server does not auto-detonate on timer.
    pub(crate) fn cast_bomb_sub(
        &mut self,
        st: &mut SessionState,
        world: &SharedWorld,
        sub: i8,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) {
        if let Some(sk_id) = find_skill_id(st, world, SK_BOMB) {
            if st.selected_skill_tpl != SK_BOMB as i16 {
                out.push(tx::select_skill(SK_BOMB as i16));
                st.selected_skill_tpl = SK_BOMB as i16;
            }
            out.push(tx::skill_not_focus(sub));
            if sub == 8 {
                st.skill_last_use_ms.insert(sk_id, now_ms);
            }
        }
    }

    pub(crate) fn start_bomb(&mut self, map_id: u16, now_ms: i64) {
        self.bomb_step = 1;
        self.bomb_map = map_id;
        self.bomb_step_ms = now_ms;
    }

    /// Map 59 (`Tường thành 3` — Trung Úy Trắng + 2 Bulons): start Bomb BEFORE punching Bulons so
    /// Xayda runs straight into the center of Trung Úy Trắng + both Bulons with 0 prior attacks!
    pub(crate) fn try_map59_early_bomb(
        &mut self,
        st: &SessionState,
        cfg: &WinDtConfig,
        has_boss: bool,
        world: &SharedWorld,
        now_ms: i64,
        status_out: &mut String,
    ) -> bool {
        if st.map_id != 59
            || !has_boss
            || self.bombed_map_done == 59
            || !can_bomb_boss_map(st, cfg, 59, world, now_ms)
            || (self.last_bomb_ms != 0 && now_ms - self.last_bomb_ms <= 10_000)
        {
            return false;
        }
        self.start_bomb(59, now_ms);
        *status_out = "Bom Boss Xayda tại Tường thành 3 (Trung Úy Trắng + 2 Bulon)!".into();
        true
    }

    /// Map 57 (`CAMP_LAST`) pre-drop staging: on first visit BEFORE Robots drop into `st.others`,
    /// hold at `(220, 312)` (inside Lv1 `200px` blast radius of all 4 Robots at `300..336`, yet `80px`
    /// clear of instant melee fists) with `SK_BOMB` pre-selected so `sub=7` fires the exact drop tick!
    /// Never stalls on visit #2 after Robots are already dead (`bombed_maps_this_run.contains(&57)`).
    pub(crate) fn tick_map57_bomb_stage(
        &mut self,
        st: &mut SessionState,
        cfg: &WinDtConfig,
        surrender_seen: bool,
        world: &SharedWorld,
        now_ms: i64,
        out: &mut Vec<Packet>,
        status_out: &mut String,
    ) -> bool {
        if st.map_id != CAMP_LAST || surrender_seen {
            return false;
        }
        // If we re-enter Map 57 and living Robots are STILL there while Bomb is on CD,
        // clear CAMP_LAST from bombed_maps_this_run so if we die, Map 54 waits for Bomb #2!
        if has_any_map57_robot_entity(st) {
            if !can_xayda_bomb(st, cfg, world, now_ms) {
                self.bombed_maps_this_run.remove(&CAMP_LAST);
            }
            return false;
        }
        if self.bombed_maps_this_run.contains(&CAMP_LAST)
            || !can_xayda_bomb(st, cfg, world, now_ms)
            || now_ms - self.map_entered_ms >= 12_000
        {
            return false;
        }
        if !st.has_energy_shield(now_ms) && skill_ready(st, world, SK_SHIELD, now_ms) {
            self.cast_no_focus(st, world, SK_SHIELD, 9, now_ms, out);
        } else if find_skill_id(st, world, SK_BOMB).is_some()
            && st.selected_skill_tpl != SK_BOMB as i16
        {
            out.push(tx::select_skill(SK_BOMB as i16));
            st.selected_skill_tpl = SK_BOMB as i16;
        }
        if (st.cx - 220).abs() > 32 || (st.cy - 312).abs() > 36 {
            self.move_camp_to(st, 220, 312, false, true, now_ms, out);
        }
        *status_out = "Tầng 4: đón sẵn tại (220,312) — chờ Robot rơi để Bom 1 phát!".into();
        true
    }

    pub(crate) fn tick_bomb_sequence(
        &mut self,
        st: &mut SessionState,
        world: &SharedWorld,
        now_ms: i64,
        out: &mut Vec<Packet>,
        status_out: &mut String,
    ) {
        if st.map_id != self.bomb_map || !is_boss_bomb_map(st.map_id) || now_ms - self.bomb_step_ms > 30_000 {
            self.bomb_step = 0;
            return;
        }
        let min_hp = if st.has_energy_shield(now_ms) { 65 } else { 80 };
        let boss_hp = find_camp_boss(st).map(|b| b.hp).unwrap_or(0);
        let hp_enough = st.hp_percent() >= min_hp || (boss_hp > 0 && st.hp >= boss_hp.saturating_mul(13) / 10);
        match self.bomb_step {
            1 => {
                if !st.has_energy_shield(now_ms) && skill_ready(st, world, SK_SHIELD, now_ms) {
                    self.cast_no_focus(st, world, SK_SHIELD, 9, now_ms, out);
                } else if find_skill_id(st, world, SK_BOMB).is_some()
                    && st.selected_skill_tpl != SK_BOMB as i16
                {
                    // Pre-select SK_BOMB on tick 1 so server registers active skill BEFORE sub=7 arrives!
                    out.push(tx::select_skill(SK_BOMB as i16));
                    st.selected_skill_tpl = SK_BOMB as i16;
                }
                self.bomb_step = 2;
                self.bomb_step_ms = now_ms;
                *status_out = "Bom Boss: chuẩn bị Tự Phát Nổ...".into();
            }
            2 => {
                if hp_enough && st.mp_percent() >= 60 {
                    // Proceed straight to Step 4 (on Map 57 door entry, Step 4 takes 1 fast step to Robot spawn center (300,312) -> Step 5!).
                    self.bomb_step = 4;
                    self.bomb_step_ms = now_ms;
                    *status_out = "Bom Boss: vào vị trí gồng Tự Phát Nổ...".into();
                    return;
                }
                if !self.ttnl_charging && has_skill_tpl(st, world, SK_TTNL) && skill_ready(st, world, SK_TTNL, now_ms) {
                    self.tick_ttnl_charge(st, world, now_ms, out);
                    self.bomb_step = 3;
                    self.bomb_step_ms = now_ms;
                    *status_out = format!("Bom Boss: nạp HP {}% / KI {}%...", st.hp_percent(), st.mp_percent());
                    return;
                }
                // TTNL is on cooldown — NEVER sit frozen in Step 3 getting beaten to death!
                if boss_hp > 0 && st.hp >= boss_hp && st.mp_percent() >= 60 {
                    self.bomb_step = 4;
                    self.bomb_step_ms = now_ms;
                    *status_out = "Bom Boss: máu đủ diệt Boss -> áp sát nổ ngay!".into();
                } else {
                    self.bomb_step = 0;
                    *status_out = "Bom Boss: TTNL đang hồi & máu yếu -> lui hồi phục trước!".into();
                }
            }
            3 => {
                if (hp_enough && st.mp_percent() >= 60) || now_ms - self.bomb_step_ms >= 15_000 {
                    self.stop_ttnl(st, now_ms, out);
                    if find_skill_id(st, world, SK_BOMB).is_some() && st.selected_skill_tpl != SK_BOMB as i16 {
                        out.push(tx::select_skill(SK_BOMB as i16));
                        st.selected_skill_tpl = SK_BOMB as i16;
                    }
                    self.bomb_step = 4;
                    self.bomb_step_ms = now_ms + 450; // 450ms settle after TTNL stop so server clears isCharge!
                } else if self.ttnl_charging {
                    self.tick_ttnl_charge(st, world, now_ms, out);
                } else {
                    // TTNL got interrupted / stopped while HP still low -> abort so smart heal takes over safely!
                    self.bomb_step = 0;
                    *status_out = "Bom Boss: TTNL bị ngắt -> lui hồi máu an toàn!".into();
                    return;
                }
                *status_out = format!("Bom Boss: nạp HP {}% / KI {}%...", st.hp_percent(), st.mp_percent());
            }
            4 => {
                if now_ms < self.bomb_step_ms {
                    *status_out = "Bom Boss: chuẩn bị gồng Tự Phát Nổ...".into();
                    return;
                }
                // Ensure SK_BOMB is pre-selected even if Step 1 cast Khiên Năng Lượng instead!
                if find_skill_id(st, world, SK_BOMB).is_some()
                    && st.selected_skill_tpl != SK_BOMB as i16
                {
                    out.push(tx::select_skill(SK_BOMB as i16));
                    st.selected_skill_tpl = SK_BOMB as i16;
                }
                if st.map_id == CAMP_LAST {
                    // On Map 57, target centroid of ALL living Robot entities (including type_pk=0 drop!).
                    // Without Khiên, offset -84px (~220,312): deep inside Lv1 200px blast radius of ALL 4 Robots
                    // (300..336) while avoiding instant 60K/s melee drain during the 2.5s charge!
                    let robots: Vec<(i16, i16)> = st
                        .others
                        .iter()
                        .filter(|c| {
                            c.char_id < 0
                                && !c.is_die
                                && c.hp > 0
                                && !c.name.to_ascii_lowercase().contains("broly")
                        })
                        .map(|c| (c.x, c.y))
                        .collect();
                    let (cx_avg, cy_avg) = if robots.is_empty() {
                        (300i16, 312i16)
                    } else {
                        let sx: i32 = robots.iter().map(|p| p.0 as i32).sum();
                        let sy: i32 = robots.iter().map(|p| p.1 as i32).sum();
                        ((sx / robots.len() as i32) as i16, (sy / robots.len() as i32) as i16)
                    };
                    let desired_x = if st.has_energy_shield(now_ms) {
                        cx_avg
                    } else {
                        (cx_avg - 84).clamp(160, 1400)
                    };
                    let b_floor = st
                        .map_grid
                        .as_ref()
                        .map(|g| g.find_floor_y(&st.tile_types, desired_x, cy_avg))
                        .unwrap_or(312);
                    if ((st.cx - desired_x).abs() > 40 || (st.cy - b_floor).abs() > 48)
                        && now_ms - self.bomb_step_ms < 800
                    {
                        self.move_camp_to(st, desired_x, b_floor, false, true, now_ms, out);
                        *status_out = format!("Bom Tầng 4: vào tầm nổ ({},{})...", desired_x, b_floor);
                        return;
                    }
                } else if let Some(boss) = find_camp_boss(st) {
                    // Map 59: center between Trung Úy Trắng and any nearby alive Bulons (#22) so ONE blast
                    // clears both Bulons AND Trung Úy Trắng together; other bosses snap directly under boss.x!
                    let target_x = if st.map_id == 59 {
                        let mut sum_x = boss.x as i32;
                        let mut cnt = 1i32;
                        for m in &st.mobs {
                            if m.template_id == BULON_TPL
                                && is_camp_mob_alive(m, &self.ghost_mobs, world, now_ms)
                                && (m.x - boss.x).abs() <= 280
                            {
                                sum_x += m.x as i32;
                                cnt += 1;
                            }
                        }
                        ((sum_x / cnt) as i16).clamp(boss.x.saturating_sub(120), boss.x.saturating_add(120))
                    } else {
                        boss.x
                    };
                    let b_floor = st
                        .map_grid
                        .as_ref()
                        .map(|g| g.find_floor_y(&st.tile_types, target_x, boss.y))
                        .unwrap_or(boss.y);
                    if (st.cx - target_x).abs() > 28 || (st.cy - b_floor).abs() > 48 {
                        self.move_camp_to(st, target_x, b_floor, false, true, now_ms, out);
                        if now_ms - self.bomb_step_ms < 4_000 {
                            *status_out = format!("Bom Boss: áp sát tâm {}...", boss.name);
                            return;
                        }
                    }
                }
                // Pre-bomb attack-silence settle (3.0s since last attack_mob/attack_char):
                // 0ms delay on fresh boss rooms; pauses cleanly when transitioning out of melee/chuong!
                const PRE_BOMB_ATTACK_SETTLE_MS: i64 = 3_000;
                if self.last_hit_ms > 0 && now_ms - self.last_hit_ms < PRE_BOMB_ATTACK_SETTLE_MS {
                    let left_ms = (self.last_hit_ms + PRE_BOMB_ATTACK_SETTLE_MS - now_ms).max(0);
                    *status_out = format!(
                        "Bom Boss: dừng đánh chờ sạch nhịp ({:.1}s) rồi nổ...",
                        left_ms as f64 / 1000.0
                    );
                    return;
                }
                self.bomb_step = 5;
                self.bomb_step_ms = now_ms;
                *status_out = "Bom Boss: bắt đầu gồng Tự Phát Nổ...".into();
            }
            5 => {
                st.bomb_charge_end_ms = 0;
                self.cast_bomb_sub(st, world, 7, now_ms, out);
                self.bomb_step = 6;
                self.bomb_step_ms = now_ms;
                *status_out = "Đang gồng Tự Phát Nổ (chờ server xác nhận)...".into();
            }
            6 => {
                if st.bomb_charge_end_ms == 0 {
                    if now_ms - self.bomb_step_ms >= 1_200 {
                        // Server rejected sub=7 (e.g. CD/KI/lag): abort cleanly WITHOUT fake cooldown or bombed_map_done!
                        st.selected_skill_tpl = -1;
                        self.bomb_step = 0;
                        self.last_bomb_ms = now_ms;
                        *status_out = "Bom chưa nhận gồng -> thử lại ngay...".into();
                    }
                    return;
                }
                // Record real cooldown + bombed_map_done IMMEDIATELY upon real server ACK (cmd=-45 sub=7)!
                // TeaMobi server auto-detonates after dur_ms and kills caster (hp=0) before sub=8 ever runs,
                // so recording CD here guarantees pre-boss gates always wait the real cooldown!
                if self.bombed_map_done != st.map_id || now_ms - self.last_bomb_ms > 10_000 {
                    if let Some(sk_id) = find_skill_id(st, world, SK_BOMB) {
                        st.skill_last_use_ms.insert(sk_id, now_ms);
                    }
                    self.bombed_map_done = st.map_id;
                    self.bombed_maps_this_run.insert(st.map_id);
                    self.last_bomb_ms = now_ms;
                }
                let deadline = st.bomb_charge_end_ms + 80;
                if now_ms < deadline {
                    let left_ms = (deadline - now_ms).max(0);
                    *status_out = format!("Đang gồng Bom Boss ({:.1}s)...", left_ms as f64 / 1000.0);
                    return;
                }
                // Smart blast-radius detonation: fire immediately once ANY boss is inside blast_r, or at +2.4s max!
                let blast_r = skill_dx(st, world, SK_BOMB).max(180);
                let any_boss_in_range = st.others.iter().any(|c| {
                    c.char_id < 0
                        && !c.is_die
                        && c.hp > 0
                        && (st.cx - c.x).abs() <= blast_r - 15
                        && (st.cy - c.y).abs() <= blast_r - 15
                });
                let hold_expired = now_ms >= deadline + 2_400;
                if any_boss_in_range || hold_expired {
                    self.cast_bomb_sub(st, world, 8, now_ms, out);
                    st.bomb_charge_end_ms = 0;
                    // Enter Step 7 (post-sub=8 silent hold): ZERO skill switches / attacks until server confirms death!
                    self.bomb_step = 7;
                    self.bomb_step_ms = now_ms;
                    self.bombed_map_done = st.map_id;
                    self.bombed_maps_this_run.insert(st.map_id);
                    self.last_bomb_ms = now_ms;
                    *status_out = "BÙM! Đã kích nổ Tự Phát Nổ — giữ nguyên chờ sát thương...".into();
                } else {
                    *status_out = "Bom đã gồng xong — canh Boss vào tầm nổ...".into();
                }
            }
            7 => {
                // Post-sub=8 silent hold (mirrors ModDoanhTrai.bombHoldTick): zero packets until hp==0/is_die or 5s!
                if now_ms - self.bomb_step_ms >= 5_000 {
                    st.selected_skill_tpl = -1;
                    self.bomb_step = 0;
                    *status_out = "Hết chờ nổ 5s -> tiếp tục đánh Boss...".into();
                } else {
                    *status_out = "BÙM! Đang giữ yên cho nổ hết sát thương...".into();
                }
            }
            _ => {
                self.bomb_step = 0;
            }
        }
    }
}
