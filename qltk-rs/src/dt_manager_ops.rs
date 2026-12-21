//! Live viewer control, RAM working-set trimming, and Captcha key check operations for `DtManager`.

use std::sync::Arc;

use serde_json::{json, Value};

use crate::captcha::{check_key as captcha_check_key, CheckResult};
use crate::dt_manager::DtManager;
use crate::dt_snapshot::{json_str, parse_json_i32};
use crate::win32::util;

impl DtManager {
    pub fn open_native_viewer(&self, id: &str) -> Result<(), String> {
        let title = {
            let g = self.inner.lock().unwrap();
            g.state
                .accounts
                .iter()
                .find(|a| a.id == id)
                .map(|a| format!("MODX-DT | {} ({})", a.user, a.server_name()))
                .unwrap_or_else(|| format!("MODX-DT | {}", id))
        };
        let hub_c = self.hub.clone();
        self.viewers.open_viewer(
            id,
            &title,
            self.hub_port,
            560,
            380,
            "grid",
            true,
            Arc::new(move |aid, _| {
                let _ = hub_c.send_cmd(&aid, "viewer_detach", None);
            }),
        )?;
        Ok(())
    }

    pub fn arrange_native_viewers(&self) {
        let hwnds = self.viewers.visible_hwnds_ordered();
        util::arrange_grid_with_options(&hwnds, 560, 380, true);
    }

    pub fn detach_web_live(&self, id: &str) {
        if !id.is_empty() && !self.hub.has_viewers(id) {
            let _ = self.hub.send_cmd(id, "viewer_detach", None);
        }
    }

    pub fn send_live_input(&self, body: &Value) {
        let id = json_str(body.get("id"));
        let ty = json_str(body.get("type"));
        if id.is_empty() {
            return;
        }
        match ty.as_str() {
            "click" | "down" => {
                let x = parse_json_i32(body.get("x"), 0);
                let y = parse_json_i32(body.get("y"), 0);
                let _ = self
                    .hub
                    .send_cmd(&id, "viewer_click_move", Some(json!({ "x": x, "y": y })));
            }
            "npc" => {
                let nid = parse_json_i32(body.get("npc_id"), 0);
                let _ = self
                    .hub
                    .send_cmd(&id, "viewer_click_npc", Some(json!({ "npc_id": nid })));
            }
            "menu" => {
                let nid = parse_json_i32(body.get("npc_id"), 0);
                let sel = parse_json_i32(body.get("select"), 0);
                let _ = self.hub.send_cmd(
                    &id,
                    "viewer_menu",
                    Some(json!({ "npc_id": nid, "select": sel })),
                );
            }
            "skill" => {
                let tpl = parse_json_i32(body.get("tpl_id"), 0);
                let _ = self.hub.send_cmd(&id, "viewer_use_skill", Some(json!({ "tpl_id": tpl })));
            }
            "bean" => {
                let _ = self.hub.send_cmd(&id, "viewer_eat_bean", None);
            }
            "use_item" => {
                let idx = parse_json_i32(body.get("index"), 0);
                let _ = self.hub.send_cmd(&id, "viewer_use_item", Some(json!({ "index": idx })));
            }
            "zone" => {
                let z = parse_json_i32(body.get("zone_id"), -1);
                let _ = self.hub.send_cmd(&id, "switch_zone", Some(json!({ "zone_id": z })));
            }
            "pause" => {
                let _ = self.hub.send_cmd(&id, "pause", None);
            }
            "resume" => {
                let _ = self.hub.send_cmd(&id, "resume", None);
            }
            "flag" => {
                let fl = parse_json_i32(body.get("flag"), 8);
                let _ = self.hub.send_cmd(&id, "set_flag", Some(json!({ "flag": fl })));
            }
            "chat" => {
                let txt = json_str(body.get("text"));
                if !txt.is_empty() {
                    let _ = self.hub.send_cmd(&id, "viewer_chat", Some(json!({ "text": txt })));
                }
            }
            _ => {}
        }
    }

    pub fn trim_ram(&self) -> Value {
        util::trim_self_working_set();
        for (pid, _) in self.shards.shard_pids_with_counts() {
            util::trim_process_working_set(pid);
        }
        let mut g = self.inner.lock().unwrap();
        g.trims += 1;
        let qltk_mb = util::get_process_memory_kb(std::process::id()).0 / 1024;
        let sw_mb = self.shards.total_memory_kb() / 1024;
        json!({ "ok": true, "qltkRamMb": qltk_mb, "swarmRamMb": sw_mb, "goRamMb": qltk_mb, "jvmRamMb": sw_mb })
    }

    pub async fn check_captcha(&self, body: &Value) -> Value {
        let mut url = json_str(body.get("url"));
        let mut key = json_str(body.get("api_key"));
        if url.is_empty() || key.is_empty() {
            let g = self.inner.lock().unwrap();
            if url.is_empty() {
                url = g
                    .state
                    .global
                    .get_str("cap.url", "https://antibug.online/api/solve-text");
            }
            if key.is_empty() {
                key = g.state.global.get_str("cap.key", "");
            }
        }
        let res = tokio::task::spawn_blocking(move || captcha_check_key(&url, &key))
            .await
            .unwrap_or_else(|_| CheckResult {
                alive: false,
                status: "error".into(),
                message: "Lỗi kiểm tra captcha".into(),
                detail: String::new(),
                latency_ms: 0,
                protocol: String::new(),
            });
        json!({
            "ok": true,
            "alive": res.alive,
            "status": res.status,
            "message": res.message,
            "detail": res.detail,
            "latency_ms": res.latency_ms,
            "protocol": res.protocol,
        })
    }
}
