//! Pure, deterministic Win Doanh Trại multi-account coordinators:
//! 1. `CampDispatch`: Main + Helper pairing, scoring (`+16/+8/+4/+2/+1`), pre-launch & auto-park (`10s`/`60s`).
//! 2. `GearPlan`: Equipment set rotation between Mains on same server & gender (`steal`/`giveOnly`/`noRoom`).
//! 3. `GomPlan` + `GomEp`: Multi-GOM Dragon Ball collection (`IDLE/TRADE/STASH`, cap `999`/`1998`) & Bà Hạt Mít auto/manual fusion.
//! 4. `WinDtBatch`: 2-pass rolling thread scheduler (gear holders first!) with group-aware proxy mutual exclusion.

use std::collections::{HashMap, HashSet};

pub use crate::dt_gear_plan::GearPlan;
use crate::dt_model::{dt_today_key, DtAccount, DtDirectives, DtGlobalConfig, GearPack};
use crate::dt_parser::proxy_dedup_key;

#[derive(Clone, Debug, Default)]
pub struct AccLiveView {
    pub id: String,
    pub role: String,
    pub server: i32,
    pub server_name: String,
    pub gender: i32,
    pub partner_id: String,
    pub proxy_key: String,
    pub checked: bool,
    pub running: bool,
    pub in_game: bool,
    pub char_id: i32,
    pub char_name: String,
    pub clan_id: i32,
    pub bot_mem_clan: String,
    pub runs: i32,
    pub max_runs: i32,
    pub day_done: bool,
    pub in_camp: bool,
    pub map_id: i32,
    pub zone_id: i32,
    pub cx: i32,
    pub cy: i32,
    pub dt_need: String,
    pub dt_spot: String,
    pub dt_ready: bool,
    pub dt_go: bool,
    pub dt_sub_open: String,
    pub dt_open: String,
    pub nogd: bool,
    pub gear_body: String,
    pub gear_bag: String,
    pub gear_spot: String,
    pub gear_done: String,
    pub giv_r: String,
    pub giv_s: String,
    pub giv_done: String,
    pub giv_stash: String,
    pub giv_unstash: String,
    pub balls_bag: [i32; 7],
    pub balls_box: [i32; 7],
    pub bag_free: i32,
    pub box_max: i32,
    pub warn: String,
}

#[derive(Clone, Debug, Default)]
pub struct DispatchTickOut {
    pub directives: HashMap<String, DtDirectives>,
    pub launch_ids: Vec<String>,
    pub stop_ids: Vec<String>,
    pub disable_sub_fallback: Vec<(String, String)>,
    pub gear_warns: Vec<(String, String)>,
    pub gear_packs_dirty: bool,
    pub batch_text: String,
}

#[derive(Default)]
pub struct CampDispatch {
    pub day: String,
    pub used_openers: HashSet<String>,
    pub out_why: HashMap<String, String>,
    pub fail_until: HashMap<String, i64>,
    pub served_at: HashMap<String, i64>,
    pub idle_since: HashMap<String, i64>,
    pub launch_for: HashMap<String, String>,
    pub launch_at: HashMap<String, i64>,
}

impl CampDispatch {
    pub fn reset_if_new_day(&mut self, today: &str) {
        if self.day != today {
            self.day = today.to_string();
            self.used_openers.clear();
            self.out_why.clear();
            self.fail_until.clear();
            self.served_at.clear();
            self.idle_since.clear();
        }
    }

    pub fn retry(&mut self, ids: &[String]) {
        for id in ids {
            self.out_why.remove(id);
            self.fail_until.remove(id);
            self.idle_since.remove(id);
        }
    }

    pub fn tick(&mut self, now_ms: i64, views: &[AccLiveView], out: &mut DispatchTickOut) {
        let today = dt_today_key();
        self.reset_if_new_day(&today);

        let by_id: HashMap<&str, &AccLiveView> = views.iter().map(|v| (v.id.as_str(), v)).collect();
        let subs: Vec<&AccLiveView> = views.iter().filter(|v| v.role == "sub").collect();
        let mains: Vec<&AccLiveView> = views
            .iter()
            .filter(|v| v.role == "main" && v.running && !v.day_done)
            .collect();

        // Record opener outcomes
        for s in &subs {
            if s.dt_open == "opened" {
                self.used_openers.insert(s.id.clone());
                self.served_at.insert(s.id.clone(), now_ms);
            } else if s.dt_open.starts_with("fail|") || s.dt_open.starts_with("nogem|") {
                self.out_why.insert(s.id.clone(), s.dt_open.clone());
            }
        }

        let mut assigned_subs: HashSet<String> = HashSet::new();

        for m in &mains {
            let wants_open = m.dt_sub_open == "1" || m.dt_sub_open == "f";
            let need_comp = m.dt_need == "comp" || wants_open || m.dt_go;
            if !need_comp {
                continue;
            }

            // Score online usable helpers
            let mut best_online: Option<(&AccLiveView, i32)> = None;
            for s in &subs {
                if !s.running || !s.in_game || assigned_subs.contains(&s.id) {
                    continue;
                }
                if s.server != m.server {
                    continue;
                }
                let linked = m.partner_id == s.id || s.partner_id == m.id;
                if !m.partner_id.is_empty() && !linked {
                    continue;
                }
                if m.clan_id > 0 && s.clan_id > 0 && s.clan_id != m.clan_id {
                    continue;
                }
                if wants_open && (self.used_openers.contains(&s.id) || self.out_why.contains_key(&s.id)) {
                    continue;
                }
                let mut score = 0;
                if linked {
                    score += 16;
                }
                if self.launch_for.get(&s.id).map(|x| x == &m.id).unwrap_or(false) {
                    score += 8;
                }
                if !m.dt_spot.is_empty() && s.dt_spot == m.dt_spot {
                    score += 4;
                } else if s.dt_spot.starts_with("27|") {
                    score += 2;
                }
                if s.dt_ready {
                    score += 1;
                }
                if best_online.map(|(_, bs)| score > bs).unwrap_or(true) {
                    best_online = Some((s, score));
                }
            }

            if let Some((h, _)) = best_online {
                assigned_subs.insert(h.id.clone());
                self.idle_since.remove(&h.id);
                let main_zone = m.dt_spot.split('|').nth(1).unwrap_or("-1");
                let open_suffix = if m.dt_sub_open == "1" {
                    "|open"
                } else if m.dt_sub_open == "f" {
                    "|openfree"
                } else {
                    ""
                };
                let dm = out.directives.entry(m.id.clone()).or_default();
                dm.camp_peer = format!("{}|{}|{}", h.char_id, h.char_name, h.zone_id);
                if !h.dt_open.is_empty() {
                    dm.camp_peer_st = format!("{}|{}", h.dt_open, h.char_name);
                }
                let ds = out.directives.entry(h.id.clone()).or_default();
                ds.camp_go = format!("{}|{}|{}{}", main_zone, m.char_id, m.char_name, open_suffix);
                continue;
            }

            // Check if a matching helper is currently logging in (`running && !in_game`)
            let logging_in_sub = subs.iter().find(|s| {
                s.running
                    && !s.in_game
                    && s.server == m.server
                    && (m.partner_id.is_empty() || m.partner_id == s.id || s.partner_id == m.id)
            });
            if let Some(sub_boot) = logging_in_sub {
                assigned_subs.insert(sub_boot.id.clone());
                self.idle_since.remove(&sub_boot.id);
                let dm = out.directives.entry(m.id.clone()).or_default();
                dm.camp_peer = format!("login|{}", sub_boot.char_name);
                continue;
            }

            // Try launching linked / matching offline helper
            let cand_offline = subs.iter().find(|s| {
                !s.running
                    && s.checked
                    && s.server == m.server
                    && (m.partner_id.is_empty() || m.partner_id == s.id || s.partner_id == m.id)
                    && now_ms >= self.fail_until.get(&s.id).copied().unwrap_or(0)
                    && (!wants_open || (!self.used_openers.contains(&s.id) && !self.out_why.contains_key(&s.id)))
            });
            if let Some(off) = cand_offline {
                self.launch_for.insert(off.id.clone(), m.id.clone());
                self.launch_at.insert(off.id.clone(), now_ms);
                out.launch_ids.push(off.id.clone());
                let dm = out.directives.entry(m.id.clone()).or_default();
                dm.camp_peer = format!("login|{}", off.char_name);
            } else {
                // Propagate failure reason when wants_open has no usable helper (even when partner_id is empty!)
                // so Main cleanly marks sub_open_exhausted + day_done instead of ping-ponging in Map 27!
                let mut fail_why: Option<String> = None;
                if wants_open {
                    if !m.partner_id.is_empty() {
                        fail_why = self.out_why.get(&m.partner_id).cloned();
                    }
                    if fail_why.is_none() {
                        fail_why = subs
                            .iter()
                            .find(|s| {
                                s.server == m.server
                                    && (m.clan_id <= 0 || s.clan_id <= 0 || s.clan_id == m.clan_id)
                                    && (m.partner_id.is_empty() || m.partner_id == s.id || s.partner_id == m.id)
                                    && self.out_why.contains_key(&s.id)
                            })
                            .and_then(|s| self.out_why.get(&s.id).cloned());
                    }
                    if let Some(ref why) = fail_why {
                        if !m.partner_id.is_empty() {
                            out.disable_sub_fallback.push((m.id.clone(), why.clone()));
                        }
                    }
                }
                let dm = out.directives.entry(m.id.clone()).or_default();
                dm.camp_peer = "0".into();
                if let Some(why) = fail_why {
                    dm.camp_peer_st = why;
                }
            }
        }

        // Auto-park idle helpers (`10s` after serving / main on last run, `60s` idle)
        for s in &subs {
            if !s.running || assigned_subs.contains(&s.id) {
                continue;
            }
            let partner_running = !s.partner_id.is_empty()
                && by_id
                    .get(s.partner_id.as_str())
                    .map(|m| m.running && !m.day_done)
                    .unwrap_or(false);
            let partner_last_in = !s.partner_id.is_empty()
                && by_id
                    .get(s.partner_id.as_str())
                    .map(|m| m.in_camp && m.runs + 1 >= m.max_runs)
                    .unwrap_or(false);
            let just_served = now_ms - self.served_at.get(&s.id).copied().unwrap_or(0) < 300_000;
            let limit_ms = if partner_last_in || just_served {
                10_000
            } else if partner_running {
                180_000
            } else {
                60_000
            };
            let since = *self.idle_since.entry(s.id.clone()).or_insert(now_ms);
            if now_ms - since >= limit_ms {
                out.stop_ids.push(s.id.clone());
                self.idle_since.remove(&s.id);
            }
        }
    }
}

#[derive(Default)]
pub struct GomCoordinator {
    pub seq: i32,
    pub active_trade: HashMap<String, (i32, String, i64)>, // gom_id -> (serial, sender_id, started_ms)
    pub manual_ep: HashSet<String>,
    pub auto_ep_after: HashMap<String, i64>,
}

impl GomCoordinator {
    pub fn toggle_manual_ep(&mut self, gom_id: &str) -> bool {
        if self.manual_ep.remove(gom_id) {
            false
        } else {
            self.manual_ep.insert(gom_id.to_string());
            true
        }
    }

    pub fn tick(
        &mut self,
        now_ms: i64,
        global: &DtGlobalConfig,
        views: &[AccLiveView],
        out: &mut DispatchTickOut,
    ) {
        let goms: Vec<&AccLiveView> = views.iter().filter(|v| v.role == "gom" && v.running && v.in_game).collect();
        let senders: Vec<&AccLiveView> = views.iter().filter(|v| v.role == "main" && v.running && v.in_game).collect();

        for g in &goms {
            // Check manual or auto Bà Hạt Mít upgrade (`GomEp`)
            let mut ep_active = self.manual_ep.contains(&g.id);
            let total_balls: [i32; 7] = std::array::from_fn(|i| g.balls_bag[i] + g.balls_box[i]);
            if !ep_active
                && global.get_str("windt.gom.auto", "1") != "0"
                && now_ms >= self.auto_ep_after.get(&g.id).copied().unwrap_or(0)
                && !self.active_trade.contains_key(&g.id)
            {
                let min_auto = global.get_i32("windt.ep.min", 300).max(7);
                if (1..7).any(|i| total_balls[i] >= min_auto) {
                    ep_active = true;
                }
            }
            if ep_active {
                let has_bag_7 = (1..7).any(|i| g.balls_bag[i] >= 7);
                let has_box_7 = (1..7).any(|i| g.balls_box[i] >= 7 && g.balls_bag[i] < 999);
                let dg = out.directives.entry(g.id.clone()).or_default();
                if has_box_7 && !has_bag_7 {
                    self.seq += 1;
                    let reqs: Vec<String> = (1..7)
                        .filter(|&i| g.balls_box[i] > 0)
                        .map(|i| format!("{}:999", 14 + i))
                        .collect();
                    dg.give_unstash = format!("{}|{}", self.seq, reqs.join(","));
                } else if has_bag_7 {
                    dg.ep_force_now = true;
                } else {
                    self.manual_ep.remove(&g.id);
                    self.auto_ep_after.insert(g.id.clone(), now_ms + 600_000);
                }
                continue;
            }

            // Stash to box if any Dragon Ball bag stack >= 990 and box has room
            if (0..7).any(|i| g.balls_bag[i] >= 990 && g.balls_box[i] < 999) {
                self.seq += 1;
                let dg = out.directives.entry(g.id.clone()).or_default();
                dg.give_stash = self.seq.to_string();
                continue;
            }

            // Pair ready senders on same server
            let same_sv_senders: Vec<&&AccLiveView> = senders
                .iter()
                .filter(|s| s.server == g.server && (0..7).any(|i| s.balls_bag[i] > 0))
                .collect();
            for s in &same_sv_senders {
                let ds = out.directives.entry(s.id.clone()).or_default();
                ds.give_to = format!("{}|{}|{}|{}|{}", g.char_id, g.char_name, g.zone_id, g.cx, g.cy);
            }

            // Manage active trade or start next trade
            if let Some((ser, sid, started)) = self.active_trade.get(&g.id).cloned() {
                if g.giv_done.starts_with(&format!("{}|", ser)) || now_ms - started > 150_000 {
                    self.active_trade.remove(&g.id);
                } else if let Some(s) = senders.iter().find(|x| x.id == sid) {
                    let allow = build_gom_allow_str(s, g);
                    if !allow.is_empty() {
                        let dg = out.directives.entry(g.id.clone()).or_default();
                        dg.give_take = format!("{}|{}|{}|{}", ser, s.char_id, s.char_name, allow);
                        let ds = out.directives.entry(s.id.clone()).or_default();
                        ds.give_allow = format!("{}|{}", ser, allow);
                    }
                }
            } else if let Some(ready_s) = same_sv_senders.iter().find(|s| s.giv_s.starts_with("13|1|")) {
                let allow = build_gom_allow_str(ready_s, g);
                if !allow.is_empty() {
                    self.seq += 1;
                    self.active_trade.insert(g.id.clone(), (self.seq, ready_s.id.clone(), now_ms));
                }
            }
        }
    }
}

fn build_gom_allow_str(sender: &AccLiveView, recv: &AccLiveView) -> String {
    let mut parts = Vec::new();
    for i in (0..7).rev() {
        let send_q = sender.balls_bag[i];
        let room = (999 - recv.balls_bag[i]).max(0);
        let q = send_q.min(room);
        if q > 0 {
            parts.push(format!("{}:{}", 14 + i, q));
        }
    }
    parts.join(",")
}

#[derive(Default)]
pub struct WinDtBatch {
    pub enabled: bool,
    pub skip_until: HashMap<String, i64>,
    pub launched_at: HashMap<String, i64>,
}

impl WinDtBatch {
    pub fn tick(
        &mut self,
        now_ms: i64,
        global: &DtGlobalConfig,
        accounts: &[DtAccount],
        packs: &[GearPack],
        gear: &mut GearPlan,
        views: &[AccLiveView],
        out: &mut DispatchTickOut,
    ) {
        if !self.enabled {
            out.batch_text = "Chế độ chạy cuốn chiếu đang tắt".into();
            return;
        }
        let threads = global.get_i32("windt.threads", 3).clamp(1, 50) as usize;
        let from = global.get_i32("windt.from", 1).max(1) as usize;
        let to_raw = global.get_i32("windt.to", 0).max(0) as usize;

        let by_id: HashMap<&str, &AccLiveView> = views.iter().map(|v| (v.id.as_str(), v)).collect();
        let mains: Vec<&DtAccount> = accounts.iter().filter(|a| a.role == "main").collect();
        let start = (from - 1).min(mains.len());
        let end = if to_raw == 0 { mains.len() } else { to_raw.min(mains.len()) };
        let slice = if start < end { &mains[start..end] } else { &[] };
        let slice_ids: HashSet<&str> = slice.iter().map(|a| a.id.as_str()).collect();

        // If a pack's holder is offline and OUTSIDE the batch slice (or unchecked), request
        // GearPlan (`wanted`) to wake that offline holder in `give_only` mode for the first waiter!
        for pack in packs {
            if pack.items.is_empty() || gear.moves.contains_key(&pack.id) {
                continue;
            }
            let holder_outside_offline = by_id
                .get(pack.holder_id.as_str())
                .map(|h| !h.running && (!slice_ids.contains(h.id.as_str()) || !h.checked))
                .unwrap_or(false);
            if !holder_outside_offline {
                continue;
            }
            if let Some(waiter) = slice.iter().find(|a| {
                by_id
                    .get(a.id.as_str())
                    .map(|v| {
                        !v.running
                            && !v.day_done
                            && !v.nogd
                            && a.checked
                            && v.id != pack.holder_id
                            && (pack.server.is_empty() || v.server_name.eq_ignore_ascii_case(&pack.server))
                            && (!(0..=2).contains(&pack.gender) || v.gender < 0 || v.gender == pack.gender)
                            && !gear.no_room.contains_key(&v.id)
                            && gear.fails.get(&v.id).copied().unwrap_or(0) < 3
                    })
                    .unwrap_or(false)
            }) {
                gear.wanted.entry(waiter.id.clone()).or_insert(now_ms);
            }
        }

        // Track busy proxies + already-queued launches from GearPlan/CampDispatch (ZERO double-launch!)
        let mut busy_proxies: HashMap<String, HashSet<String>> = HashMap::new();
        let mut running_mains = 0usize;
        let queued_set: HashSet<String> = out.launch_ids.iter().cloned().collect();
        for v in views {
            let active = v.running || queued_set.contains(&v.id);
            if !active {
                continue;
            }
            if v.role == "main" {
                running_mains += 1;
            }
            if !v.proxy_key.is_empty() {
                let grp = if v.role == "sub" && !v.partner_id.is_empty() {
                    v.partner_id.clone()
                } else {
                    v.id.clone()
                };
                busy_proxies.entry(v.proxy_key.clone()).or_default().insert(grp);
            }
        }

        let mut room = threads.saturating_sub(running_mains);
        let mut started_now = 0usize;

        // Pass 0: gear holders FIRST; Pass 1: nogd mains (never open !nogd non-holder while gear packs exist!)
        for pass in 0..2 {
            for acc in slice {
                if room == 0 {
                    break;
                }
                let Some(v) = by_id.get(acc.id.as_str()) else { continue };
                if v.running || queued_set.contains(&acc.id) || v.day_done || !acc.checked {
                    continue;
                }
                if now_ms < self.skip_until.get(&acc.id).copied().unwrap_or(0) {
                    continue;
                }
                if now_ms - self.launched_at.get(&acc.id).copied().unwrap_or(0) < 60_000 {
                    continue;
                }
                if gear.no_room.contains_key(&acc.id) {
                    continue;
                }
                let is_holder = packs.iter().any(|p| p.holder_id == acc.id)
                    || gear.moves.values().any(|m| m.to_id == acc.id);
                let wait_gear = !v.nogd && !is_holder && !packs.is_empty();
                if pass == 0 && !is_holder {
                    continue;
                }
                if pass == 1 && (is_holder || wait_gear) {
                    continue;
                }

                // Group-aware proxy exclusivity check
                let pk = proxy_dedup_key(&acc.proxy);
                if !pk.is_empty() {
                    if let Some(groups) = busy_proxies.get(&pk) {
                        if groups.iter().any(|g| g != &acc.id) {
                            continue;
                        }
                    }
                }

                self.launched_at.insert(acc.id.clone(), now_ms);
                out.launch_ids.push(acc.id.clone());
                if !pk.is_empty() {
                    busy_proxies.entry(pk).or_default().insert(acc.id.clone());
                }
                room -= 1;
                started_now += 1;
            }
        }

        let done_cnt = slice.iter().filter(|a| by_id.get(a.id.as_str()).map(|v| v.day_done).unwrap_or(false)).count();
        out.batch_text = format!(
            "Cuốn chiếu {}/{} luồng · Xong {}/{} acc (phạm vi {}..{})",
            running_mains + started_now,
            threads,
            done_cnt,
            slice.len(),
            from,
            if to_raw == 0 { mains.len() } else { to_raw }
        );
    }
}

#[cfg(test)]
#[path = "dt_dispatch_tests.rs"]
mod tests;
