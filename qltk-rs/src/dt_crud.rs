//! Account, Feature Config, Rolling Batch, and GearPack CRUD operations for `DtManager`.

use serde_json::{json, Value};

use crate::dt_manager::DtManager;
use crate::dt_model::{DtAccount, GearPack, GearPiece, OPT_KEYS};
use crate::dt_parser::{parse_proxy_line, parse_smart_paste};
use crate::dt_snapshot::{extract_ids, json_str, parse_json_i32, value_to_plain_str};

impl DtManager {
    pub fn add_accounts(&self, body: &Value) -> Result<Value, String> {
        let server = parse_json_i32(body.get("server"), 21);
        let default_socks = json_str(body.get("proxyMode")) == "2";
        let batch_raw = json_str(body.get("batch"));

        let mut g = self.inner.lock().unwrap();
        if !batch_raw.trim().is_empty() {
            let rows = parse_smart_paste(&batch_raw, server, default_socks);
            let mut added = 0;
            for r in rows {
                if g.state.accounts.iter().any(|a| a.user.eq_ignore_ascii_case(&r.main_user)) {
                    continue;
                }
                let mid = format!("acc{}", g.state.next_acc_num);
                g.state.next_acc_num += 1;
                let mut sub_id = String::new();
                if !r.sub_user.is_empty() {
                    if let Some(ex) = g
                        .state
                        .accounts
                        .iter()
                        .find(|a| a.user.eq_ignore_ascii_case(&r.sub_user) && a.role == "sub")
                    {
                        sub_id = ex.id.clone();
                    } else {
                        sub_id = format!("acc{}", g.state.next_acc_num);
                        g.state.next_acc_num += 1;
                        let mut sub = DtAccount::default();
                        sub.id = sub_id.clone();
                        sub.order = g.state.accounts.len() as i32 + 1;
                        sub.user = r.sub_user;
                        sub.pass = r.sub_pass;
                        sub.server = r.server;
                        sub.proxy = r.proxy.clone();
                        sub.role = "sub".into();
                        sub.partner_id = mid.clone();
                        g.state.accounts.push(sub);
                    }
                }
                let mut main = DtAccount::default();
                main.id = mid;
                main.order = g.state.accounts.len() as i32 + 1;
                main.user = r.main_user;
                main.pass = r.main_pass;
                main.server = r.server;
                main.proxy = r.proxy;
                main.role = "main".into();
                main.partner_id = sub_id;
                main.opts = g.state.global.values.clone();
                g.state.accounts.push(main);
                added += 1;
            }
            drop(g);
            self.save_now();
            return Ok(json!({ "ok": true, "added": added }));
        }

        let main_user = json_str(body.get("mainUser")).trim().to_string();
        if main_user.is_empty() {
            return Err("Thiếu tên tài khoản chính".into());
        }
        let main_pass = json_str(body.get("mainPass"));
        let sub_user = json_str(body.get("subUser")).trim().to_string();
        let sub_pass_raw = json_str(body.get("subPass"));
        let note = json_str(body.get("note"));
        let is_gom = json_str(body.get("isGom")) == "1";
        let raw_proxy = json_str(body.get("proxy")).trim().to_string();
        let proxy = if raw_proxy.is_empty() {
            String::new()
        } else {
            parse_proxy_line(&raw_proxy, default_socks, false)
                .map(|p| p.canonical_stored())
                .ok_or_else(|| format!("Proxy sai định dạng: {}", raw_proxy))?
        };

        let mid = format!("acc{}", g.state.next_acc_num);
        g.state.next_acc_num += 1;
        let mut sub_id = String::new();
        if !is_gom && !sub_user.is_empty() {
            sub_id = format!("acc{}", g.state.next_acc_num);
            g.state.next_acc_num += 1;
            let mut sub = DtAccount::default();
            sub.id = sub_id.clone();
            sub.order = g.state.accounts.len() as i32 + 1;
            sub.user = sub_user;
            sub.pass = if sub_pass_raw.is_empty() {
                main_pass.clone()
            } else {
                sub_pass_raw
            };
            sub.server = server;
            sub.proxy = proxy.clone();
            sub.role = "sub".into();
            sub.partner_id = mid.clone();
            g.state.accounts.push(sub);
        }

        let mut acc = DtAccount::default();
        acc.id = mid.clone();
        acc.order = g.state.accounts.len() as i32 + 1;
        acc.user = main_user;
        acc.pass = main_pass;
        acc.server = server;
        acc.proxy = proxy;
        acc.note = note;
        acc.role = if is_gom { "gom".into() } else { "main".into() };
        acc.partner_id = sub_id;
        acc.opts = g.state.global.values.clone();
        g.state.accounts.push(acc);
        drop(g);
        self.save_now();
        Ok(json!({ "ok": true, "id": mid }))
    }

    pub fn update_account(&self, body: &Value) -> Result<Value, String> {
        let id = json_str(body.get("id"));
        if id.is_empty() {
            return Err("Thiếu id".into());
        }
        let default_socks = json_str(body.get("proxyMode")) == "2";
        let mut g = self.inner.lock().unwrap();
        let Some(idx) = g.state.accounts.iter().position(|a| a.id == id) else {
            return Err("Không tìm thấy tài khoản".into());
        };
        if let Some(u) = body.get("user").and_then(|v| v.as_str()) {
            if !u.trim().is_empty() {
                g.state.accounts[idx].user = u.trim().to_string();
            }
        }
        if let Some(p) = body.get("pass").and_then(|v| v.as_str()) {
            if !p.is_empty() {
                g.state.accounts[idx].pass = p.to_string();
            }
        }
        if body.get("server").is_some() {
            g.state.accounts[idx].server =
                parse_json_i32(body.get("server"), g.state.accounts[idx].server);
        }
        if let Some(px) = body.get("proxy").and_then(|v| v.as_str()) {
            let trimmed = px.trim();
            if trimmed.is_empty() {
                g.state.accounts[idx].proxy.clear();
            } else {
                let parsed = parse_proxy_line(trimmed, default_socks, false)
                    .ok_or_else(|| format!("Proxy sai định dạng: {}", trimmed))?;
                g.state.accounts[idx].proxy = parsed.canonical_stored();
            }
        }
        if let Some(n) = body.get("note").and_then(|v| v.as_str()) {
            g.state.accounts[idx].note = n.to_string();
        }
        g.state.accounts[idx].warn.clear();
        g.state.accounts[idx].warn_hint.clear();

        if let Some(sub_u) = body.get("subUser").and_then(|v| v.as_str()) {
            let sub_u = sub_u.trim().to_string();
            let sub_p = json_str(body.get("subPass"));
            let cur_partner = g.state.accounts[idx].partner_id.clone();
            let sv = g.state.accounts[idx].server;
            let px = g.state.accounts[idx].proxy.clone();
            let main_pass = g.state.accounts[idx].pass.clone();
            if sub_u.is_empty() {
                g.state.accounts[idx].partner_id.clear();
            } else if !cur_partner.is_empty() {
                if let Some(s) = g.state.accounts.iter_mut().find(|a| a.id == cur_partner) {
                    s.user = sub_u;
                    if !sub_p.is_empty() {
                        s.pass = sub_p;
                    }
                    s.server = sv;
                }
            } else {
                let sid = format!("acc{}", g.state.next_acc_num);
                g.state.next_acc_num += 1;
                let mut sub = DtAccount::default();
                sub.id = sid.clone();
                sub.order = g.state.accounts.len() as i32 + 1;
                sub.user = sub_u;
                sub.pass = if sub_p.is_empty() { main_pass } else { sub_p };
                sub.server = sv;
                sub.proxy = px;
                sub.role = "sub".into();
                sub.partner_id = id.clone();
                g.state.accounts.push(sub);
                g.state.accounts[idx].partner_id = sid;
            }
        }
        drop(g);
        self.save_now();
        Ok(json!({ "ok": true }))
    }

    pub fn delete_accounts(&self, body: &Value) -> Value {
        let mut ids = extract_ids(body);
        if ids.is_empty() {
            let single = json_str(body.get("id"));
            if !single.is_empty() {
                ids.push(single);
            }
        }
        for id in &ids {
            self.stop_account(id);
        }
        let mut g = self.inner.lock().unwrap();
        let mut to_del: Vec<String> = ids.clone();
        for id in &ids {
            if let Some(m) = g
                .state
                .accounts
                .iter()
                .find(|a| &a.id == id && a.role == "main")
            {
                if !m.partner_id.is_empty() {
                    let shared = g
                        .state
                        .accounts
                        .iter()
                        .filter(|a| a.partner_id == m.partner_id)
                        .count()
                        > 1;
                    if !shared {
                        to_del.push(m.partner_id.clone());
                    }
                }
            }
        }
        let before = g.state.accounts.len();
        g.state.accounts.retain(|a| !to_del.contains(&a.id));
        for a in &mut g.state.accounts {
            if to_del.contains(&a.partner_id) {
                a.partner_id.clear();
            }
        }
        for d in &to_del {
            g.rt.remove(d);
        }
        let deleted = before.saturating_sub(g.state.accounts.len());
        drop(g);
        self.save_now();
        json!({ "ok": true, "deleted": deleted })
    }

    pub fn update_features(&self, body: &Value) -> Value {
        let force_all = json_str(body.get("force_all")) == "1";
        let target_ids = extract_ids(body);
        let Some(obj) = body.as_object() else {
            return json!({ "ok": true });
        };
        {
            let mut g = self.inner.lock().unwrap();
            for (k, v) in obj {
                if k == "ids" || k == "force_all" {
                    continue;
                }
                let val_s = value_to_plain_str(v);
                g.state.global.values.insert(k.clone(), val_s.clone());
                if OPT_KEYS.contains(&k.as_str()) {
                    for a in &mut g.state.accounts {
                        if force_all && a.role == "main" {
                            a.opts.insert(k.clone(), val_s.clone());
                        } else if !target_ids.is_empty() && target_ids.contains(&a.id) {
                            a.opts.insert(k.clone(), val_s.clone());
                        }
                    }
                }
            }
            for rt in g.rt.values_mut() {
                rt.last_directives = None;
            }
        }
        self.save_now();
        json!({ "ok": true })
    }

    pub fn update_batch(&self, body: &Value) -> Value {
        {
            let mut g = self.inner.lock().unwrap();
            if let Some(v) = body.get("batchOn") {
                let on = value_to_plain_str(v) == "1";
                g.batch.enabled = on;
                if on {
                    g.batch.skip_until.clear();
                    g.batch.launched_at.clear();
                    g.gear.no_room.clear();
                }
            }
            for (field, key) in [
                ("threads", "windt.threads"),
                ("from", "windt.from"),
                ("to", "windt.to"),
                ("opt", "windt.opt"),
            ] {
                if let Some(v) = body.get(field) {
                    g.state
                        .global
                        .values
                        .insert(key.into(), value_to_plain_str(v));
                }
            }
        }
        self.save_now();
        json!({ "ok": true })
    }

    pub fn gear_action(&self, body: &Value) -> Result<Value, String> {
        let act = json_str(body.get("action"));
        let mut g = self.inner.lock().unwrap();
        match act.as_str() {
            "create" => {
                let hid = json_str(body.get("holderId"));
                let Some(acc) = g.state.accounts.iter().find(|a| a.id == hid).cloned() else {
                    return Err("Không tìm thấy acc cầm đồ".into());
                };
                let raw_body = g
                    .rt
                    .get(&hid)
                    .map(|r| r.gear_body.clone())
                    .unwrap_or_default();
                let items: Vec<GearPiece> = raw_body
                    .split(';')
                    .filter_map(|p| {
                        let c: Vec<&str> = p.split(',').collect();
                        if c.len() < 9 {
                            return None;
                        }
                        Some(GearPiece {
                            slot: c[0].parse().unwrap_or(0),
                            tpl: c[1].parse().unwrap_or(0),
                            sig: c[2].to_string(),
                            gender: c[3].parse().unwrap_or(3),
                            power: c[4].parse().unwrap_or(0),
                            stars: c[5].parse().unwrap_or(0),
                            reflect: c[6].parse().unwrap_or(0),
                            item_type: c[7].parse().unwrap_or(0),
                            name: c[8].to_string(),
                        })
                    })
                    .collect();
                if items.is_empty() {
                    return Err(
                        "Acc chưa vào game hoặc đang không mặc trang bị (Áo/Quần/Găng/Giày/Rada)"
                            .into(),
                    );
                }
                let pid = g.state.next_pack_id.max(1);
                g.state.next_pack_id = pid + 1;
                let gender = items
                    .iter()
                    .find(|p| (0..=2).contains(&p.gender))
                    .map(|p| p.gender)
                    .unwrap_or(acc.gender);
                g.state.gear_packs.push(GearPack {
                    id: pid,
                    name: format!("Gói #{}", pid),
                    holder_id: hid,
                    server: acc.server_name().to_string(),
                    gender,
                    items,
                    state: "Sẵn sàng".into(),
                });
            }
            "remove" => {
                let pid = parse_json_i32(body.get("packId"), -1);
                g.state.gear_packs.retain(|p| p.id != pid);
                g.gear.moves.remove(&pid);
            }
            "set_holder" => {
                let pid = parse_json_i32(body.get("packId"), -1);
                let hid = json_str(body.get("holderId"));
                if let Some(p) = g.state.gear_packs.iter_mut().find(|p| p.id == pid) {
                    p.holder_id = hid;
                }
            }
            _ => return Err("Hành động gear không hợp lệ".into()),
        }
        drop(g);
        self.save_now();
        Ok(json!({ "ok": true }))
    }
}
