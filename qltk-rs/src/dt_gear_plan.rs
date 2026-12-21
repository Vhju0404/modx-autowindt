//! `GearPlan`: Equipment set rotation coordinator between Mains on same server & planet/gender
//! (`proactive gear_hold`, same-tick handoff, `give_only` wake, gender-mismatch abort, 15s launch throttle).

use std::collections::{HashMap, HashSet};

use crate::dt_dispatch::{AccLiveView, DispatchTickOut};
use crate::dt_model::{DtDirectives, GearPack, GearPiece};

#[derive(Clone, Debug)]
pub struct GearMove {
    pub serial: i32,
    pub pack_id: i32,
    pub from_id: String,
    pub to_id: String,
    pub started_ms: i64,
    pub give_only: bool,
}

#[derive(Default)]
pub struct GearPlan {
    pub seq: i32,
    pub moves: HashMap<i32, GearMove>,
    pub fails: HashMap<String, i32>,
    pub no_room: HashMap<String, String>,
    pub wanted: HashMap<String, i64>,
    pub launch_at: HashMap<String, i64>,
}

impl GearPlan {
    /// Build initial gear directives for an account being launched so a `day_done` holder or
    /// incoming recipient NEVER self-exits or walks to Map 27 before the first coordinator push!
    pub fn initial_directives(&self, acc_id: &str, packs: &[GearPack], views: &[AccLiveView]) -> DtDirectives {
        let mut d = DtDirectives::default();
        for mv in self.moves.values() {
            if mv.from_id == acc_id {
                d.gear_hold = true;
                d.gear_give_only = mv.give_only;
            }
            if mv.to_id == acc_id {
                d.gear_wait = true;
                d.gear_wait_msg = "Chờ nhận gói trang bị...".into();
            }
        }
        for pack in packs {
            if pack.holder_id == acc_id && !pack.items.is_empty() {
                d.gear_wear = pack.wants_wire();
                if self.has_eligible_recipient(pack, views) {
                    d.gear_hold = true;
                }
            }
        }
        d
    }

    fn has_eligible_recipient(&self, pack: &GearPack, views: &[AccLiveView]) -> bool {
        views.iter().any(|v| {
            v.role == "main"
                && v.id != pack.holder_id
                && !v.day_done
                && !v.nogd
                && v.checked
                && (pack.server.is_empty() || v.server_name.eq_ignore_ascii_case(&pack.server))
                && (!(0..=2).contains(&pack.gender) || v.gender < 0 || v.gender == pack.gender)
                && !self.no_room.contains_key(&v.id)
                && self.fails.get(&v.id).copied().unwrap_or(0) < 3
        })
    }

    fn queue_launch(&mut self, id: &str, now_ms: i64, out: &mut DispatchTickOut) {
        if out.launch_ids.iter().any(|x| x == id) {
            return;
        }
        let last = self.launch_at.get(id).copied().unwrap_or(0);
        if last == 0 || now_ms - last >= 15_000 {
            self.launch_at.insert(id.to_string(), now_ms);
            out.launch_ids.push(id.to_string());
        }
    }

    pub fn tick(
        &mut self,
        now_ms: i64,
        packs: &mut [GearPack],
        views: &[AccLiveView],
        out: &mut DispatchTickOut,
    ) {
        let by_id: HashMap<&str, &AccLiveView> = views.iter().map(|v| (v.id.as_str(), v)).collect();

        // 1. Auto-detect holder shifts ONLY after `gear_body`/`gear_bag` synced from server!
        for pack in packs.iter_mut() {
            if pack.items.is_empty() || self.moves.contains_key(&pack.id) {
                continue;
            }
            let holder_has = by_id
                .get(pack.holder_id.as_str())
                .map(|v| {
                    !v.in_game
                        || (v.gear_body.is_empty() && v.gear_bag.is_empty())
                        || count_matching_pieces(&pack.items, &v.gear_body, &v.gear_bag) > 0
                })
                .unwrap_or(true);
            if !holder_has {
                let threshold = (pack.items.len() + 1) / 2;
                if let Some(new_holder) = views.iter().find(|v| {
                    v.role == "main"
                        && v.in_game
                        && v.id != pack.holder_id
                        && count_matching_pieces(&pack.items, &v.gear_body, &v.gear_bag) >= threshold
                }) {
                    pack.holder_id = new_holder.id.clone();
                    out.gear_packs_dirty = true;
                }
            }
        }

        // 2. Start new transfers FIRST (and proactively keep `gear_hold=true` on active holders
        //    so a holder hitting `day_done` NEVER self-exits before handing off its pack!)
        let mut busy_targets: HashSet<String> = self.moves.values().map(|m| m.to_id.clone()).collect();
        for pack in packs.iter_mut() {
            if self.moves.contains_key(&pack.id) || pack.items.is_empty() {
                continue;
            }
            let holder = by_id.get(pack.holder_id.as_str()).copied();
            let holder_done = holder.map(|h| h.day_done).unwrap_or(false);
            let holder_offline = holder.map(|h| !h.running).unwrap_or(false);
            if !holder_done && !holder_offline {
                let d = out.directives.entry(pack.holder_id.clone()).or_default();
                d.gear_wear = pack.wants_wire();
                if self.has_eligible_recipient(pack, views) {
                    d.gear_hold = true;
                }
                pack.state = format!("Đang dùng bởi {}", pack.holder_id);
                continue;
            }
            // Pick next eligible recipient (same server, matching gender, !day_done, !nogd, not already targeted)
            let next_rec = views.iter().find(|v| {
                v.role == "main"
                    && v.id != pack.holder_id
                    && !busy_targets.contains(&v.id)
                    && !v.day_done
                    && !v.nogd
                    && v.checked
                    && (pack.server.is_empty() || v.server_name.eq_ignore_ascii_case(&pack.server))
                    && (!(0..=2).contains(&pack.gender) || v.gender < 0 || v.gender == pack.gender)
                    && !self.no_room.contains_key(&v.id)
                    && self.fails.get(&v.id).copied().unwrap_or(0) < 3
                    && (holder_done || self.wanted.contains_key(&v.id))
            });
            if let Some(rec) = next_rec {
                self.seq += 1;
                busy_targets.insert(rec.id.clone());
                let mv = GearMove {
                    serial: self.seq,
                    pack_id: pack.id,
                    from_id: pack.holder_id.clone(),
                    to_id: rec.id.clone(),
                    started_ms: now_ms,
                    give_only: holder_offline && !holder_done,
                };
                self.wanted.remove(&rec.id);
                self.moves.insert(pack.id, mv);
            } else if holder_done {
                pack.state = "Đã xong hết acc nhận hôm nay".into();
            }
        }

        // 3. Advance active moves IMMEDIATELY (including moves just created in Step 2 on the same tick!)
        let mut finished_moves = Vec::new();
        let mut launches_needed = Vec::new();
        for (&pid, mv) in &self.moves {
            let Some(pack) = packs.iter_mut().find(|p| p.id == pid) else {
                finished_moves.push((pid, false, String::new()));
                continue;
            };
            let from_v = by_id.get(mv.from_id.as_str()).copied();
            let to_v = by_id.get(mv.to_id.as_str()).copied();
            if let Some(tv) = to_v {
                if tv.gear_done.starts_with(&format!("{}|1|", mv.serial)) {
                    pack.holder_id = mv.to_id.clone();
                    pack.state = "Đã chuyền xong".into();
                    out.gear_packs_dirty = true;
                    finished_moves.push((pid, true, String::new()));
                    continue;
                }
                if tv.gear_done.starts_with(&format!("{}|-1|", mv.serial)) {
                    let msg = tv.gear_done.split('|').nth(2).unwrap_or("lỗi nhận đồ").to_string();
                    self.no_room.insert(mv.to_id.clone(), msg.clone());
                    out.gear_warns.push((mv.to_id.clone(), msg.clone()));
                    out.stop_ids.push(mv.to_id.clone());
                    finished_moves.push((pid, false, msg));
                    continue;
                }
                // Abort BEFORE trading if recipient logged in with a different planet/gender than the pack!
                if tv.in_game
                    && (0..=2).contains(&pack.gender)
                    && (0..=2).contains(&tv.gender)
                    && tv.gender != pack.gender
                {
                    let msg = format!("Khác hành tinh gói đồ ({})", pack.name);
                    self.no_room.insert(mv.to_id.clone(), msg.clone());
                    out.gear_warns.push((mv.to_id.clone(), msg.clone()));
                    finished_moves.push((pid, false, msg));
                    continue;
                }
            }
            if let Some(fv) = from_v {
                if fv.gear_done.starts_with(&format!("{}|-1|", mv.serial)) {
                    let msg = fv.gear_done.split('|').nth(2).unwrap_or("lỗi tháo đồ").to_string();
                    self.no_room.insert(mv.from_id.clone(), msg.clone());
                    out.gear_warns.push((mv.from_id.clone(), msg.clone()));
                    out.stop_ids.push(mv.from_id.clone());
                    finished_moves.push((pid, false, msg));
                    continue;
                }
            }
            if now_ms - mv.started_ms > 720_000 {
                *self.fails.entry(mv.to_id.clone()).or_insert(0) += 1;
                finished_moves.push((pid, false, "quá thời gian 12p".into()));
                continue;
            }

            if from_v.map(|v| !v.running).unwrap_or(false) {
                launches_needed.push(mv.from_id.clone());
            }
            if to_v.map(|v| !v.running).unwrap_or(false) {
                launches_needed.push(mv.to_id.clone());
            }
            if let (Some(fv), Some(tv)) = (from_v, to_v) {
                let spot_parts: Vec<&str> = tv.gear_spot.split('|').collect();
                let zone_s = spot_parts.get(2).copied().unwrap_or("-1");
                let x_s = spot_parts.get(3).copied().unwrap_or("400");
                let y_s = spot_parts.get(4).copied().unwrap_or("336");
                let wants = pack.wants_wire();
                let df = out.directives.entry(mv.from_id.clone()).or_default();
                df.gear_hold = true;
                df.gear_give_only = mv.give_only;
                df.gear_give = format!(
                    "{}|{}|{}|{}|{}|{}|{}",
                    mv.serial, tv.char_id, tv.char_name, zone_s, wants, x_s, y_s
                );
                let dt = out.directives.entry(mv.to_id.clone()).or_default();
                dt.gear_wait = true;
                dt.gear_take = format!(
                    "{}|{}|{}|-1|-1|-1|{}",
                    mv.serial, fv.char_id, fv.char_name, wants
                );
                pack.state = format!("Đang chuyền {} → {}", mv.from_id, mv.to_id);
            }
        }
        for lid in launches_needed {
            self.queue_launch(&lid, now_ms, out);
        }
        for (pid, ok, _) in finished_moves {
            if let Some(mv) = self.moves.remove(&pid) {
                self.launch_at.remove(&mv.from_id);
                self.launch_at.remove(&mv.to_id);
                if ok {
                    let from_still_holds = packs.iter().any(|p| p.holder_id == mv.from_id && !p.items.is_empty());
                    let from_done = by_id.get(mv.from_id.as_str()).map(|v| v.day_done).unwrap_or(false);
                    if !from_still_holds && (mv.give_only || from_done) {
                        out.stop_ids.push(mv.from_id);
                    }
                }
            }
        }
    }
}

pub(crate) fn count_matching_pieces(items: &[GearPiece], body_raw: &str, bag_raw: &str) -> usize {
    let combined = format!("{};{}", body_raw, bag_raw);
    items
        .iter()
        .filter(|p| combined.contains(&format!(",{},{},", p.tpl, p.sig)))
        .count()
}
