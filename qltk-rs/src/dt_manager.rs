//! Central Win Doanh Trại Runtime Manager (`qltk-rs`):
//! Connects `DtStore` + `CampDispatch` + `GearPlan` + `GomCoordinator` + `WinDtBatch`
//! with `ShardPool` (`nro-swarm.exe`), `Hub`, `ViewerManager` (`nro-viewer.exe`), and `CaptchaSolver`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};

use crate::captcha::solve_base64 as captcha_solve_b64;
use crate::dt_dispatch::{CampDispatch, DispatchTickOut, GearPlan, GomCoordinator, WinDtBatch};
use crate::dt_model::{build_swarm_windt_json, dt_today_key, now_unix_ms, server_info};
use crate::dt_parser::{resolve_swarm_proxy_uri, DtStore};
use crate::dt_snapshot::{
    build_bag_json_inner, build_live_views, build_state_json_inner, export_nr_csv_inner,
    extract_ids, json_str, parse_i32_arr7, parse_json_i32, CaptchaStats, MgrInner,
};
use crate::hub::{CaptchaPayload, EventPayload, Hub, HubHandler, TelemetryPayload};
use crate::shard_pool::{ShardPool, SwarmLaunchSpec};
use crate::store::layout;
use crate::viewer_proc::ViewerManager;
use crate::win32::util;

pub struct DtManager {
    pub base_dir: PathBuf,
    store: DtStore,
    pub hub: Arc<Hub>,
    pub hub_port: u16,
    pub shards: Arc<ShardPool>,
    pub viewers: Arc<ViewerManager>,
    pub captcha_stats: Arc<CaptchaStats>,
    pub(crate) inner: Arc<Mutex<MgrInner>>,
}

impl DtManager {
    pub fn new(base_dir: PathBuf, hub_port: u16) -> Arc<Self> {
        let store = DtStore::open(&base_dir);
        let state = store.load();
        let inner = Arc::new(Mutex::new(MgrInner {
            state,
            rt: HashMap::new(),
            camp: CampDispatch::default(),
            gear: GearPlan::default(),
            gom: GomCoordinator::default(),
            batch: WinDtBatch::default(),
            batch_text: "Chế độ chạy cuốn chiếu đang tắt".into(),
            trims: 0,
        }));

        let inner_exit = inner.clone();
        let on_exit = Arc::new(move |acc_id: String, reason: String| {
            let mut g = inner_exit.lock().unwrap();
            let mut warn_msg: Option<String> = None;
            {
                let slot = g.rt.entry(acc_id.clone()).or_default();
                slot.running = false;
                slot.in_game = false;
                slot.queued = false;
                if reason.contains("proxy error") {
                    slot.status = format!("PROXY LỖI: {}", reason);
                    warn_msg = Some(format!("PROXY LỖI: {}", reason));
                } else if reason.contains("FatalAuth") {
                    slot.status = format!("LỖI ĐĂNG NHẬP: {}", reason);
                    warn_msg = Some(reason.clone());
                } else {
                    slot.status = "Đã dừng".into();
                }
                slot.push_log(&format!("Phiên kết thúc ({})", reason));
            }
            if let Some(w) = warn_msg {
                if let Some(a) = g.state.accounts.iter_mut().find(|a| a.id == acc_id) {
                    a.warn = w;
                }
            }
        });

        let shards = Arc::new(ShardPool::new(base_dir.clone(), on_exit));
        let viewers = Arc::new(ViewerManager::new(base_dir.clone()));
        let hub = Arc::new(Hub::new(hub_port));

        Arc::new(Self {
            base_dir,
            store,
            hub,
            hub_port,
            shards,
            viewers,
            captcha_stats: Arc::new(CaptchaStats::default()),
            inner,
        })
    }

    pub fn start_background_loop(self: &Arc<Self>) {
        let mgr = self.clone();
        tokio::spawn(async move {
            let mut iv = tokio::time::interval(Duration::from_secs(1));
            loop {
                iv.tick().await;
                mgr.tick_coordinators().await;
            }
        });
    }

    async fn tick_coordinators(self: &Arc<Self>) {
        let now_ms = now_unix_ms();
        let (out, push_cmds, need_save) = {
            let mut g = self.inner.lock().unwrap();
            let today = dt_today_key();
            for a in &mut g.state.accounts {
                if !a.count_day.is_empty() && a.count_day != today {
                    a.count_day = today.clone();
                    a.runs = 0;
                    a.day_done = false;
                    a.won_until_ms = 0;
                }
            }

            let views = build_live_views(&g);
            let mut out = DispatchTickOut::default();

            let MgrInner {
                ref mut state,
                ref mut rt,
                ref mut camp,
                ref mut gear,
                ref mut gom,
                ref mut batch,
                ref mut batch_text,
                ..
            } = *g;

            camp.tick(now_ms, &views, &mut out);
            gear.tick(now_ms, &mut state.gear_packs, &views, &mut out);
            gom.tick(now_ms, &state.global, &views, &mut out);
            batch.tick(
                now_ms,
                &state.global,
                &state.accounts,
                &state.gear_packs,
                gear,
                &views,
                &mut out,
            );
            *batch_text = out.batch_text.clone();

            for (mid, why) in &out.disable_sub_fallback {
                if let Some(a) = state.accounts.iter_mut().find(|a| &a.id == mid) {
                    a.opts.insert("windt.f.phu".into(), "0".into());
                    a.warn = format!("Acc phụ lỗi ({}) -> tự tắt dùng acc phụ", why);
                }
            }
            for (aid, why) in &out.gear_warns {
                if let Some(a) = state.accounts.iter_mut().find(|a| &a.id == aid) {
                    a.warn = why.clone();
                }
            }

            let mut cmds: Vec<(String, Value)> = Vec::new();
            let packs_snapshot = state.gear_packs.clone();
            for acc in &state.accounts {
                let Some(rt_slot) = rt.get_mut(&acc.id) else { continue };
                if !rt_slot.running || !rt_slot.in_game {
                    continue;
                }
                let dir = out.directives.get(&acc.id).cloned().unwrap_or_default();
                if rt_slot.last_directives.as_ref() != Some(&dir) {
                    let has_pack = packs_snapshot
                        .iter()
                        .any(|p| p.holder_id == acc.id || !p.items.is_empty());
                    let cfg_json = build_swarm_windt_json(acc, &state.global, &dir, has_pack);
                    rt_slot.last_directives = Some(dir);
                    cmds.push((acc.id.clone(), cfg_json));
                }
            }
            let dirty = out.gear_packs_dirty || !out.disable_sub_fallback.is_empty() || !out.gear_warns.is_empty();
            (out, cmds, dirty)
        };

        if need_save {
            self.save_now();
        }
        for (aid, cfg_json) in push_cmds {
            let _ = self.hub.send_cmd(&aid, "dt_config", Some(cfg_json));
        }
        for sid in out.stop_ids {
            self.stop_account(&sid);
        }
        let mut launched_seen = std::collections::HashSet::new();
        for lid in out.launch_ids {
            if launched_seen.insert(lid.clone()) {
                let _ = self.start_account(&lid).await;
            }
        }
    }

    pub fn save_now(&self) {
        let snap = self.inner.lock().unwrap().state.clone();
        let _ = self.store.save(&snap);
    }

    pub async fn start_account(self: &Arc<Self>, id: &str) -> Result<(), String> {
        let spec = {
            let mut g = self.inner.lock().unwrap();
            let Some(acc) = g.state.accounts.iter().find(|a| a.id == id).cloned() else {
                return Err(format!("không tìm thấy acc {}", id));
            };
            let proxy_uri = match resolve_swarm_proxy_uri(&acc.proxy) {
                Ok(u) => u,
                Err(e) => {
                    if let Some(a) = g.state.accounts.iter_mut().find(|a| a.id == id) {
                        a.warn = e.clone();
                    }
                    g.rt.entry(id.to_string()).or_default().status = e.clone();
                    return Err(e);
                }
            };
            let (sv_id, _, host, port) = server_info(acc.server);
            let has_pack = g.state.gear_packs.iter().any(|p| !p.items.is_empty());
            let views = build_live_views(&g);
            let init_dir = g.gear.initial_directives(id, &g.state.gear_packs, &views);
            let windt_json = build_swarm_windt_json(&acc, &g.state.global, &init_dir, has_pack);
            let rt = g.rt.entry(id.to_string()).or_default();
            if rt.running {
                return Ok(());
            }
            rt.running = true;
            rt.queued = false;
            rt.last_directives = None;
            rt.status = format!("Đang kết nối {}...", server_info(acc.server).1);
            rt.push_log(&format!("Khởi chạy phiên Rust IOCP -> {}:{}", host, port));
            SwarmLaunchSpec {
                account_id: acc.id.clone(),
                username: acc.user.clone(),
                password: acc.pass.clone(),
                server_id: sv_id.into(),
                host: host.into(),
                port,
                proxy_uri,
                hub_port: self.hub_port,
                is_guest_user: acc.pass.is_empty(),
                windt: windt_json,
            }
        };

        if let Err(e) = self.shards.start_account(spec).await {
            let mut g = self.inner.lock().unwrap();
            if let Some(rt) = g.rt.get_mut(id) {
                rt.running = false;
                rt.status = format!("Lỗi khởi chạy: {}", e);
                rt.push_log(&e);
            }
            return Err(e);
        }
        Ok(())
    }

    pub fn stop_account(&self, id: &str) {
        let _ = self.hub.send_cmd(id, "exit", None);
        self.shards.stop_account(id);
        self.viewers.close_viewer(id);
        let mut g = self.inner.lock().unwrap();
        if let Some(rt) = g.rt.get_mut(id) {
            rt.running = false;
            rt.in_game = false;
            rt.queued = false;
            rt.status = "Đã dừng".into();
        }
    }

    pub fn stop_all(&self, force_include_gom: bool) {
        let ids: Vec<String> = {
            let mut g = self.inner.lock().unwrap();
            g.batch.enabled = false;
            let non_gom: Vec<String> = g
                .state
                .accounts
                .iter()
                .filter(|a| a.role != "gom" && g.rt.get(&a.id).map(|r| r.running).unwrap_or(false))
                .map(|a| a.id.clone())
                .collect();
            if force_include_gom || non_gom.is_empty() {
                g.state.accounts.iter().map(|a| a.id.clone()).collect()
            } else {
                non_gom
            }
        };
        for id in ids {
            self.stop_account(&id);
        }
    }

    pub fn shutdown(&self) {
        self.stop_all(true);
        self.viewers.close_all();
        self.shards.shutdown();
        self.save_now();
    }

    pub async fn account_action(self: &Arc<Self>, body: &Value) -> Value {
        let act = json_str(body.get("action"));
        let ids = extract_ids(body);
        match act.as_str() {
            "start" | "start_now" => {
                for id in ids {
                    let _ = self.start_account(&id).await;
                }
            }
            "stop" => {
                for id in ids {
                    self.stop_account(&id);
                }
            }
            "start_all" => {
                let all: Vec<String> = self
                    .inner
                    .lock()
                    .unwrap()
                    .state
                    .accounts
                    .iter()
                    .filter(|a| a.role != "sub" && a.checked)
                    .map(|a| a.id.clone())
                    .collect();
                for id in all {
                    let _ = self.start_account(&id).await;
                }
            }
            "stop_all" => self.stop_all(false),
            "stop_all_force" => self.stop_all(true),
            "gom_ep" => {
                let mut to_start = Vec::new();
                {
                    let mut g = self.inner.lock().unwrap();
                    for id in &ids {
                        let on = g.gom.toggle_manual_ep(id);
                        if on && !g.rt.get(id).map(|r| r.running).unwrap_or(false) {
                            to_start.push(id.clone());
                        }
                    }
                }
                for id in to_start {
                    let _ = self.start_account(&id).await;
                }
            }
            "toggle_check" => {
                let chk = json_str(body.get("checked")) != "0";
                {
                    let mut g = self.inner.lock().unwrap();
                    for a in &mut g.state.accounts {
                        if ids.contains(&a.id) {
                            a.checked = chk;
                        }
                    }
                }
                self.save_now();
            }
            "retry_sub" => {
                let mut g = self.inner.lock().unwrap();
                let mut retry_ids = ids.clone();
                for a in &mut g.state.accounts {
                    if ids.contains(&a.id) {
                        a.opts.insert("windt.f.phu".into(), "1".into());
                        a.warn.clear();
                        if !a.partner_id.is_empty() {
                            retry_ids.push(a.partner_id.clone());
                        }
                    }
                }
                g.camp.retry(&retry_ids);
                drop(g);
                self.save_now();
            }
            "clear_warn" => {
                {
                    let mut g = self.inner.lock().unwrap();
                    let MgrInner {
                        ref mut state,
                        ref mut gear,
                        ..
                    } = *g;
                    for a in &mut state.accounts {
                        if ids.is_empty() || ids.contains(&a.id) {
                            a.warn.clear();
                            a.warn_hint.clear();
                            gear.no_room.remove(&a.id);
                            gear.fails.remove(&a.id);
                        }
                    }
                }
                self.save_now();
            }
            _ => {}
        }
        json!({ "ok": true })
    }

    pub fn build_state_json(&self) -> Value {
        let g = self.inner.lock().unwrap();
        let qltk_mb = (util::get_process_memory_kb(std::process::id()).0 / 1024).max(0) as u64;
        let swarm_mb = (self.shards.total_memory_kb() / 1024).max(0) as u64;
        build_state_json_inner(&g, &self.captcha_stats, qltk_mb, swarm_mb)
    }

    pub fn build_bag_json(&self, id: &str) -> Value {
        let _ = self.hub.send_cmd(id, "dt_request_bag", None);
        let g = self.inner.lock().unwrap();
        build_bag_json_inner(&g, id)
    }

    pub fn get_logs_json(&self, id: &str) -> Value {
        let g = self.inner.lock().unwrap();
        let text = g
            .rt
            .get(id)
            .map(|r| r.logs.iter().cloned().collect::<Vec<_>>().join("\n"))
            .unwrap_or_default();
        json!({ "id": id, "log": text })
    }

    pub fn export_nr_csv(&self) -> (String, String) {
        let g = self.inner.lock().unwrap();
        export_nr_csv_inner(&g)
    }
}

impl HubHandler for DtManager {
    fn validate_hello(&self, account_id: &str, _username: &str, _pid: u32, sig: &str) -> bool {
        let expected = layout::compute_session_sig(account_id);
        sig.eq_ignore_ascii_case(&expected)
    }

    fn on_hello(&self, account_id: &str, _username: &str, _pid: u32, _sig: &str) {
        let mut g = self.inner.lock().unwrap();
        let rt = g.rt.entry(account_id.to_string()).or_default();
        rt.running = true;
        rt.last_directives = None;
        rt.push_log("Đã kết nối Hub Full Rust");
    }

    fn on_telemetry(&self, account_id: &str, tp: TelemetryPayload) {
        let mut g = self.inner.lock().unwrap();
        let rt = g.rt.entry(account_id.to_string()).or_default();
        rt.running = true;
        rt.in_game = !tp.char_name.is_empty();
        rt.char_name = tp.char_name.clone();
        rt.gender = tp.gender;
        rt.map_id = tp.map_id;
        rt.map_name = tp.map_name.clone();
        rt.zone_id = tp.zone_id;
        rt.cx = tp.cx;
        rt.cy = tp.cy;
        rt.hp = tp.hp;
        rt.hp_max = tp.hp_max;
        rt.power = tp.power;
        rt.sd_goc = tp.sd_goc;
        rt.clan_id = tp.clan_id;
        rt.clan_name = tp.clan_name.clone();
        rt.status = tp.status_text.clone();

        let mut parsed_dt: Option<(
            i32,
            bool,
            [i32; 7],
            [i32; 7],
            i32,
            i32,
            i32,
            i32,
            String,
            String,
            String,
        )> = None;
        if let Some(ref w) = tp.windt {
            rt.char_id = parse_json_i32(w.get("char_id"), rt.char_id);
            rt.stage = parse_json_i32(w.get("stage"), 0);
            rt.dt_need = json_str(w.get("dt_need"));
            rt.dt_spot = json_str(w.get("dt_spot"));
            rt.dt_ready = w.get("dt_ready").and_then(|v| v.as_bool()).unwrap_or(false);
            rt.dt_go = w.get("dt_go").and_then(|v| v.as_bool()).unwrap_or(false);
            rt.dt_sub_open = json_str(w.get("dt_sub_open"));
            rt.dt_open = json_str(w.get("dt_open"));
            rt.gear_body = json_str(w.get("gear_body"));
            rt.gear_bag = json_str(w.get("gear_bag"));
            rt.gear_st = json_str(w.get("gear_st"));
            rt.gear_spot = json_str(w.get("gear_spot"));
            rt.gear_done = json_str(w.get("gear_done"));
            rt.giv_r = json_str(w.get("giv_r"));
            rt.giv_s = json_str(w.get("giv_s"));
            rt.giv_done = json_str(w.get("giv_done"));
            rt.giv_stash = json_str(w.get("giv_stash"));
            rt.giv_unstash = json_str(w.get("giv_unstash"));
            rt.ep_active = w.get("ep_active").and_then(|v| v.as_bool()).unwrap_or(false);
            if let Some(arr) = w.get("body_items").and_then(|v| v.as_array()) {
                if !arr.is_empty() {
                    rt.body_items = arr.clone();
                }
            }
            if let Some(arr) = w.get("bag_items").and_then(|v| v.as_array()) {
                if !arr.is_empty() {
                    rt.bag_items = arr.clone();
                }
            }
            if let Some(arr) = w.get("box_items").and_then(|v| v.as_array()) {
                if !arr.is_empty() {
                    rt.box_items = arr.clone();
                }
            }
            let runs = parse_json_i32(w.get("runs"), 0);
            let day_done = w.get("day_done").and_then(|v| v.as_bool()).unwrap_or(false);
            let balls_bag = parse_i32_arr7(w.get("balls_bag"));
            let balls_box = parse_i32_arr7(w.get("balls_box"));
            let bag_used = parse_json_i32(w.get("bag_used"), tp.bag_used);
            let bag_max = parse_json_i32(w.get("bag_max"), tp.bag_max);
            let box_used = parse_json_i32(w.get("box_used"), tp.box_used);
            let box_max = parse_json_i32(w.get("box_max"), tp.box_max);
            let warn = json_str(w.get("warn"));
            let warn_hint = json_str(w.get("warn_hint"));
            let count_mem = json_str(w.get("dt_count_mem"));
            parsed_dt = Some((
                runs, day_done, balls_bag, balls_box, bag_used, bag_max, box_used, box_max, warn,
                warn_hint, count_mem,
            ));
        }

        if let Some(a) = g.state.accounts.iter_mut().find(|a| a.id == account_id) {
            if !tp.char_name.is_empty() {
                a.char_name = tp.char_name;
            }
            if tp.gender >= 0 {
                a.gender = tp.gender;
            }
            if tp.clan_id > 0 {
                a.clan_id = tp.clan_id;
            }
            if !tp.clan_name.is_empty() {
                a.clan_name = tp.clan_name;
            }
            a.gold = tp.gold;
            a.gem = tp.gem;
            a.ruby = tp.gem_lock;
            if let Some((runs, day_done, b_bag, b_box, bu, bm, xu, xm, warn, whint, cmem)) =
                parsed_dt
            {
                if runs > a.runs {
                    a.runs = runs;
                }
                if day_done {
                    a.day_done = true;
                }
                a.balls_bag = b_bag;
                if xm > 0 {
                    a.balls_box = b_box;
                }
                a.bag_used = bu;
                a.bag_max = bm;
                a.box_used = xu;
                a.box_max = xm;
                if !warn.is_empty() {
                    a.warn = warn;
                }
                if !whint.is_empty() {
                    a.warn_hint = whint;
                }
                let mut parts = cmem.split('|');
                if let Some(d) = parts.next() {
                    if !d.is_empty() {
                        a.count_day = d.to_string();
                    }
                }
                if let Some(r_s) = parts.next() {
                    if let Ok(r) = r_s.parse::<i32>() {
                        a.runs = a.runs.max(r);
                    }
                }
                if let Some(w_s) = parts.next() {
                    if let Ok(w) = w_s.parse::<i64>() {
                        a.won_until_ms = w;
                    }
                }
            }
        }
    }

    fn on_event(&self, account_id: &str, payload: EventPayload) {
        let mut g = self.inner.lock().unwrap();
        let rt = g.rt.entry(account_id.to_string()).or_default();
        if !payload.message.is_empty() {
            rt.push_log(&format!("[{}] {}", payload.kind, payload.message));
            if payload.kind == "login_heartbeat" || payload.kind == "fatal_error" {
                rt.status = payload.message.clone();
            }
        }
        if payload.kind == "fatal_error" {
            if let Some(a) = g.state.accounts.iter_mut().find(|a| a.id == account_id) {
                a.warn = payload.message;
            }
        }
    }

    fn on_captcha(&self, account_id: &str, payload: CaptchaPayload) {
        let (cap_on, url, key) = {
            let g = self.inner.lock().unwrap();
            (
                g.state.global.get_str("cap.on", "1") == "1",
                g.state
                    .global
                    .get_str("cap.url", "https://antibug.online/api/solve-text"),
                g.state.global.get_str("cap.key", ""),
            )
        };
        if !cap_on || key.trim().is_empty() || payload.image_b64.is_empty() {
            return;
        }
        self.captcha_stats.asked.fetch_add(1, Ordering::Relaxed);
        let hub = self.hub.clone();
        let stats = self.captcha_stats.clone();
        let aid = account_id.to_string();
        let b64 = payload.image_b64;
        tokio::spawn(async move {
            let res = tokio::task::spawn_blocking(move || captcha_solve_b64(&url, &key, &b64)).await;
            match res {
                Ok(Ok((ans, _ms))) if !ans.trim().is_empty() => {
                    stats.right.fetch_add(1, Ordering::Relaxed);
                    *stats.last_note.lock().unwrap() =
                        format!("Giải OK ({} -> {})", aid, ans.trim());
                    let _ = hub.send_cmd(
                        &aid,
                        "captcha_answer",
                        Some(json!({ "answer": ans.trim() })),
                    );
                }
                Ok(Err((e, _ms))) => {
                    stats.errors.fetch_add(1, Ordering::Relaxed);
                    *stats.last_note.lock().unwrap() = format!("Lỗi giải: {}", e);
                }
                _ => {
                    stats.errors.fetch_add(1, Ordering::Relaxed);
                }
            }
        });
    }

    fn on_disconnect(&self, account_id: &str) {
        let mut g = self.inner.lock().unwrap();
        if let Some(rt) = g.rt.get_mut(account_id) {
            rt.in_game = false;
            rt.push_log("Ngắt kết nối Hub");
        }
    }
}
