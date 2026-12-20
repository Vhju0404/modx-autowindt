//! Smart paste parser (1-to-1 with `WinDtLogic.java`), strict fail-closed Proxy parser,
//! AES-256-GCM encrypted store (`data/windt_state.json`), and legacy `quanly*.txt` / `gear-packs.txt` importer.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::dt_model::{default_opts, DtAccount, DtGlobalConfig, GearPack, GearPiece, SERVERS};
use crate::store::SecretVault;

#[derive(Clone, Debug, Default)]
pub struct ParsedProxy {
    pub socks: bool,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub pass: String,
}

impl ParsedProxy {
    pub fn canonical_stored(&self) -> String {
        if self.socks {
            if !self.user.is_empty() {
                format!("socks5://{}:{}@{}:{}", self.user, self.pass, self.host, self.port)
            } else {
                format!("socks5://{}:{}", self.host, self.port)
            }
        } else if !self.user.is_empty() {
            format!("{}:{}:{}:{}", self.host, self.port, self.user, self.pass)
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }

    pub fn swarm_uri(&self) -> String {
        let scheme = if self.socks { "socks5" } else { "http" };
        if !self.user.is_empty() {
            format!("{}://{}:{}@{}:{}", scheme, self.user, self.pass, self.host, self.port)
        } else {
            format!("{}://{}:{}", scheme, self.host, self.port)
        }
    }

    pub fn dedup_key(&self) -> String {
        format!("{}:{}:{}", self.host.to_ascii_lowercase(), self.port, self.user)
    }
}

pub fn fold_vi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        let c = match ch {
            'à' | 'á' | 'ạ' | 'ả' | 'ã' | 'â' | 'ầ' | 'ấ' | 'ậ' | 'ẩ' | 'ẫ' | 'ă' | 'ằ' | 'ắ' | 'ặ' | 'ẳ' | 'ẵ'
            | 'À' | 'Á' | 'Ạ' | 'Ả' | 'Ã' | 'Â' | 'Ầ' | 'Ấ' | 'Ậ' | 'Ẩ' | 'Ẫ' | 'Ă' | 'Ằ' | 'Ắ' | 'Ặ' | 'Ẳ' | 'Ẵ' => 'a',
            'è' | 'é' | 'ẹ' | 'ẻ' | 'ẽ' | 'ê' | 'ề' | 'ế' | 'ệ' | 'ể' | 'ễ'
            | 'È' | 'É' | 'Ẹ' | 'Ẻ' | 'Ẽ' | 'Ê' | 'Ề' | 'Ế' | 'Ệ' | 'Ể' | 'Ễ' => 'e',
            'ì' | 'í' | 'ị' | 'ỉ' | 'ĩ' | 'Ì' | 'Í' | 'Ị' | 'Ỉ' | 'Ĩ' => 'i',
            'ò' | 'ó' | 'ọ' | 'ỏ' | 'õ' | 'ô' | 'ồ' | 'ố' | 'ộ' | 'ổ' | 'ỗ' | 'ơ' | 'ờ' | 'ớ' | 'ợ' | 'ở' | 'ỡ'
            | 'Ò' | 'Ó' | 'Ọ' | 'Ỏ' | 'Õ' | 'Ô' | 'Ồ' | 'Ố' | 'Ộ' | 'Ổ' | 'Ỗ' | 'Ơ' | 'Ờ' | 'Ớ' | 'Ợ' | 'Ở' | 'Ỡ' => 'o',
            'ù' | 'ú' | 'ụ' | 'ủ' | 'ũ' | 'ư' | 'ừ' | 'ứ' | 'ự' | 'ử' | 'ữ'
            | 'Ù' | 'Ú' | 'Ụ' | 'Ủ' | 'Ũ' | 'Ư' | 'Ừ' | 'Ứ' | 'Ự' | 'Ử' | 'Ữ' => 'u',
            'ỳ' | 'ý' | 'ỵ' | 'ỷ' | 'ỹ' | 'Ỳ' | 'Ý' | 'Ỵ' | 'Ỷ' | 'Ỹ' => 'y',
            'đ' | 'Đ' => 'd',
            other => other.to_ascii_lowercase(),
        };
        out.push(c);
    }
    out
}

pub fn parse_server_index(raw: &str, allow_bare_number: bool) -> Option<i32> {
    let f = fold_vi(raw.trim()).replace(' ', "");
    if f.is_empty() {
        return None;
    }
    for (idx, (_, name, _, _)) in SERVERS.iter().enumerate() {
        if fold_vi(name).replace(' ', "") == f {
            return Some(idx as i32);
        }
    }
    if f == "naga" {
        return Some(14);
    }
    if f == "vodailienvutru" || f == "vodai" {
        return Some(12);
    }
    if f == "u1" || f == "universe1" {
        return Some(13);
    }
    if let Some(rest) = f
        .strip_prefix("super")
        .or_else(|| f.strip_prefix("supper"))
        .or_else(|| f.strip_prefix("sp"))
    {
        match rest {
            "1" => return Some(15),
            "2" => return Some(16),
            "3" => return Some(21),
            _ => {}
        }
    }
    if let Some(rest) = f.strip_prefix("vip") {
        if rest == "2" {
            return Some(18);
        }
    }
    let num_str = f
        .strip_prefix("vutru")
        .or_else(|| f.strip_prefix("vt"))
        .or_else(|| f.strip_prefix("server"))
        .or_else(|| f.strip_prefix("sv"))
        .or_else(|| f.strip_prefix("maychu"))
        .or_else(|| if allow_bare_number { Some(f.as_str()) } else { None })?;
    let n = num_str.parse::<i32>().ok()?;
    match n {
        1..=12 => Some(n - 1),
        13 => Some(17),
        14 => Some(19),
        15 => Some(20),
        _ => None,
    }
}

pub fn is_valid_ipv4(s: &str) -> bool {
    let parts: Vec<&str> = s.trim().split('.').collect();
    if parts.len() != 4 {
        return false;
    }
    parts.iter().all(|p| p.parse::<u8>().is_ok())
}

pub fn is_valid_host(s: &str) -> bool {
    let t = s.trim();
    if t.is_empty() {
        return false;
    }
    if is_valid_ipv4(t) || t.eq_ignore_ascii_case("localhost") {
        return true;
    }
    t.contains('.')
        && !t.starts_with('.')
        && !t.ends_with('.')
        && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

/// Parse proxy string (HTTP or SOCKS5). In `strict` mode (smart-paste), bare `host:port[:u:p]` requires IPv4.
pub fn parse_proxy_line(raw: &str, default_socks: bool, strict: bool) -> Option<ParsedProxy> {
    let mut s = raw.trim().trim_end_matches('/').to_string();
    if s.is_empty() {
        return None;
    }
    let mut socks = default_socks;
    let mut has_scheme = false;
    let low = s.to_ascii_lowercase();
    for (pfx, is_sk) in [
        ("socks5h://", true),
        ("socks5://", true),
        ("socks4://", true),
        ("socks://", true),
        ("https://", false),
        ("http://", false),
    ] {
        if low.starts_with(pfx) {
            s = s[pfx.len()..].to_string();
            socks = is_sk;
            has_scheme = true;
            break;
        }
    }
    if let Some(slash) = s.find('/') {
        s.truncate(slash);
    }

    // `user:pass@host:port`
    if let Some(at) = s.rfind('@') {
        let auth = &s[..at];
        let hp = &s[at + 1..];
        let colon_auth = auth.find(':')?;
        let user = auth[..colon_auth].trim().to_string();
        let pass = auth[colon_auth + 1..].trim().to_string();
        let (h, p) = hp.rsplit_once(':')?;
        let port = p.trim().parse::<u16>().ok().filter(|&v| v > 0)?;
        if !is_valid_host(h) {
            return None;
        }
        return Some(ParsedProxy {
            socks,
            host: h.trim().to_string(),
            port,
            user,
            pass,
        });
    }

    // `host:port` or `host:port:user:pass` (pass may contain `:`)
    let parts: Vec<&str> = s.splitn(4, ':').collect();
    if parts.len() == 2 || parts.len() == 4 {
        let host = parts[0].trim();
        let port = parts[1].trim().parse::<u16>().ok().filter(|&v| v > 0)?;
        if strict && !has_scheme && !is_valid_ipv4(host) {
            return None;
        }
        if !is_valid_host(host) {
            return None;
        }
        let (user, pass) = if parts.len() == 4 {
            (parts[2].trim().to_string(), parts[3].trim().to_string())
        } else {
            (String::new(), String::new())
        };
        return Some(ParsedProxy {
            socks,
            host: host.to_string(),
            port,
            user,
            pass,
        });
    }
    None
}

/// Strictly convert a stored account proxy into a Swarm proxy URI (`""` for direct; `Err` if malformed — FAIL-CLOSED!).
pub fn resolve_swarm_proxy_uri(stored: &str) -> Result<String, String> {
    let t = stored.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("direct") || t.eq_ignore_ascii_case("home") {
        return Ok(String::new());
    }
    parse_proxy_line(t, false, false)
        .map(|p| p.swarm_uri())
        .ok_or_else(|| format!("Proxy sai định dạng (Fail-Closed): {}", t))
}

pub fn proxy_dedup_key(stored: &str) -> String {
    parse_proxy_line(stored, false, false)
        .map(|p| p.dedup_key())
        .unwrap_or_default()
}

pub fn proxy_plain_display(stored: &str) -> (String, bool) {
    if let Some(p) = parse_proxy_line(stored, false, false) {
        let plain = if !p.user.is_empty() {
            format!("{}:{}:{}:{}", p.host, p.port, p.user, p.pass)
        } else {
            format!("{}:{}", p.host, p.port)
        };
        (plain, p.socks)
    } else {
        (stored.trim().to_string(), stored.trim().to_ascii_lowercase().starts_with("socks"))
    }
}

#[derive(Clone, Debug)]
pub struct SmartPasteRow {
    pub main_user: String,
    pub main_pass: String,
    pub sub_user: String,
    pub sub_pass: String,
    pub server: i32,
    pub proxy: String,
}

fn looks_like_acc(tok: &str) -> bool {
    let t = tok.trim();
    if t.contains('@') && t.contains('.') {
        return true;
    }
    let digits: String = t.chars().filter(|c| c.is_ascii_digit()).collect();
    digits.len() >= 9 && digits.len() <= 12 && t.chars().all(|c| c.is_ascii_digit() || c == '+')
}

/// Parse multi-line smart paste (`tk|mk`, `tk|mk|tk_phu|mk_phu`, `tk|tk_phu|mk`, server hints, inline or pooled proxies).
pub fn parse_smart_paste(raw: &str, default_server: i32, default_socks: bool) -> Vec<SmartPasteRow> {
    let mut rows: Vec<SmartPasteRow> = Vec::new();
    let mut proxy_pool: Vec<String> = Vec::new();

    for line_raw in raw.lines() {
        let line = line_raw.trim_start_matches('\u{feff}').trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
            continue;
        }
        // Standalone proxy line -> add to pool
        if let Some(p) = parse_proxy_line(line, default_socks, true) {
            proxy_pool.push(p.canonical_stored());
            continue;
        }

        let tokens: Vec<String> = if line.contains('|') || line.contains('\t') || line.contains(';') {
            line.split(|c| matches!(c, '|' | '\t' | ';'))
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        } else if line.contains(',') {
            line.split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        } else if line.contains(char::is_whitespace) {
            line.split_whitespace().map(|s| s.to_string()).collect()
        } else if let Some((a, b)) = line.split_once(':') {
            vec![a.trim().to_string(), b.trim().to_string()]
        } else {
            continue;
        };

        if tokens.len() < 2 {
            continue;
        }

        let main_user = tokens[0].clone();
        let mut server = default_server;
        let mut proxy = String::new();
        let mut rest: Vec<String> = Vec::new();

        for (i, tok) in tokens.iter().enumerate().skip(1) {
            if proxy.is_empty() {
                if let Some(p) = parse_proxy_line(tok, default_socks, true) {
                    proxy = p.canonical_stored();
                    continue;
                }
            }
            let is_last = i + 1 == tokens.len();
            if server == default_server && tokens.len() >= 3 {
                if let Some(sv) = parse_server_index(tok, is_last && rest.len() >= 1) {
                    server = sv;
                    continue;
                }
            }
            rest.push(tok.clone());
        }

        if rest.is_empty() {
            continue;
        }
        let (main_pass, sub_user, sub_pass) = match rest.len() {
            1 => (rest[0].clone(), String::new(), String::new()),
            2 => (rest[0].clone(), rest[1].clone(), rest[0].clone()),
            _ => {
                if looks_like_acc(&rest[1]) && !looks_like_acc(&rest[0]) {
                    // main | pass | sub [| sub_pass]
                    let sp = rest.get(2).cloned().unwrap_or_else(|| rest[0].clone());
                    (rest[0].clone(), rest[1].clone(), sp)
                } else if looks_like_acc(&rest[0]) && !looks_like_acc(&rest[1]) {
                    // main | sub | pass [| sub_pass]
                    let sp = rest.get(2).cloned().unwrap_or_else(|| rest[1].clone());
                    (rest[1].clone(), rest[0].clone(), sp)
                } else {
                    let sp = rest.get(2).cloned().unwrap_or_else(|| rest[0].clone());
                    (rest[0].clone(), rest[1].clone(), sp)
                }
            }
        };

        rows.push(SmartPasteRow {
            main_user,
            main_pass,
            sub_user,
            sub_pass,
            server,
            proxy,
        });
    }

    if !proxy_pool.is_empty() {
        let mut pi = 0usize;
        for row in &mut rows {
            if row.proxy.is_empty() {
                row.proxy = proxy_pool[pi % proxy_pool.len()].clone();
                pi += 1;
            }
        }
    }
    rows
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PersistedState {
    pub global: DtGlobalConfig,
    pub accounts: Vec<DtAccount>,
    pub gear_packs: Vec<GearPack>,
    pub next_acc_num: u32,
    pub next_pack_id: i32,
}

pub struct DtStore {
    data_dir: PathBuf,
    vault: SecretVault,
}

impl DtStore {
    pub fn open(base_dir: &Path) -> Self {
        let data_dir = base_dir.join("data");
        let _ = fs::create_dir_all(&data_dir);
        let vault = SecretVault::open(&data_dir);
        Self { data_dir, vault }
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn load(&self) -> PersistedState {
        let json_path = self.data_dir.join("windt_state.json");
        if let Ok(raw) = fs::read_to_string(&json_path) {
            if let Ok(mut st) = serde_json::from_str::<PersistedState>(&raw) {
                // Decrypt passwords & captcha key in memory
                for a in &mut st.accounts {
                    a.pass = self.vault.decrypt(&a.pass);
                }
                if let Some(ck) = st.global.values.get_mut("cap.key") {
                    *ck = self.vault.decrypt(ck);
                }
                if st.next_acc_num == 0 {
                    st.next_acc_num = compute_next_acc_num(&st.accounts);
                }
                if st.next_pack_id == 0 {
                    st.next_pack_id = st.gear_packs.iter().map(|p| p.id).max().unwrap_or(0) + 1;
                }
                return st;
            }
        }
        // Fallback: migrate legacy Java `quanly-chung.txt` + `accN/quanly.txt` + `gear-packs.txt`!
        self.import_legacy()
    }

    pub fn save(&self, state: &PersistedState) -> Result<(), String> {
        let mut copy = state.clone();
        for a in &mut copy.accounts {
            a.pass = self.vault.encrypt(&a.pass);
        }
        if let Some(ck) = copy.global.values.get_mut("cap.key") {
            *ck = self.vault.encrypt(ck);
        }
        let body = serde_json::to_string_pretty(&copy).map_err(|e| e.to_string())?;
        let tmp = self.data_dir.join("windt_state.json.tmp");
        let dst = self.data_dir.join("windt_state.json");
        fs::write(&tmp, body).map_err(|e| e.to_string())?;
        fs::rename(&tmp, &dst).map_err(|e| e.to_string())?;
        Ok(())
    }

    fn import_legacy(&self) -> PersistedState {
        let mut st = PersistedState {
            global: DtGlobalConfig::default(),
            accounts: Vec::new(),
            gear_packs: Vec::new(),
            next_acc_num: 1,
            next_pack_id: 1,
        };
        if let Ok(raw) = fs::read_to_string(self.data_dir.join("quanly-chung.txt")) {
            for line in raw.lines() {
                let t = line.trim();
                if t.is_empty() || t.starts_with('#') {
                    continue;
                }
                if let Some((k, v)) = t.split_once('=') {
                    st.global.values.insert(k.trim().to_string(), v.trim().to_string());
                }
            }
        }
        if let Ok(rd) = fs::read_dir(&self.data_dir) {
            let mut dirs: Vec<(u32, String, PathBuf)> = Vec::new();
            for ent in rd.flatten() {
                let p = ent.path();
                if !p.is_dir() {
                    continue;
                }
                let name = ent.file_name().to_string_lossy().to_string();
                if let Some(num_s) = name.strip_prefix("acc") {
                    if let Ok(num) = num_s.parse::<u32>() {
                        let q = p.join("quanly.txt");
                        if q.is_file() {
                            dirs.push((num, name, q));
                        }
                    }
                }
            }
            dirs.sort_by_key(|d| d.0);
            for (num, id, qpath) in dirs {
                if let Ok(raw) = fs::read_to_string(&qpath) {
                    let mut kv: HashMap<String, String> = HashMap::new();
                    for line in raw.lines() {
                        if let Some((k, v)) = line.split_once('=') {
                            kv.insert(k.trim().to_string(), v.trim().to_string());
                        }
                    }
                    let mut acc = DtAccount::default();
                    acc.id = id;
                    acc.order = kv.get("order").and_then(|v| v.parse().ok()).unwrap_or(num as i32);
                    acc.user = kv.get("user").cloned().unwrap_or_default();
                    acc.pass = self.vault.decrypt(kv.get("pass").map(|s| s.as_str()).unwrap_or(""));
                    acc.server = kv.get("server").and_then(|v| v.parse().ok()).unwrap_or(21);
                    acc.proxy = kv.get("proxy").cloned().unwrap_or_default();
                    acc.note = kv.get("note").cloned().unwrap_or_default();
                    acc.char_name = kv.get("name").cloned().unwrap_or_default();
                    let is_gom = kv.get("cfg.windt.gom").map(|v| v == "1").unwrap_or(false);
                    let is_sub = kv.get("cfg.dt.role").map(|v| v == "1").unwrap_or(false);
                    acc.role = if is_gom {
                        "gom".into()
                    } else if is_sub {
                        "sub".into()
                    } else {
                        "main".into()
                    };
                    acc.partner_id = if is_sub {
                        kv.get("cfg.windt.chinh").cloned().unwrap_or_default()
                    } else {
                        kv.get("cfg.windt.phu").cloned().unwrap_or_default()
                    };
                    acc.opts = default_opts();
                    for (k, v) in &kv {
                        if let Some(ok) = k.strip_prefix("cfg.") {
                            acc.opts.insert(ok.to_string(), v.clone());
                        }
                    }
                    if !acc.user.is_empty() {
                        st.accounts.push(acc);
                    }
                }
            }
        }
        if let Ok(raw) = fs::read_to_string(self.data_dir.join("gear-packs.txt")) {
            for line in raw.lines() {
                let parts: Vec<&str> = line.trim().split('|').collect();
                if parts.len() < 6 {
                    continue;
                }
                let Ok(pid) = parts[0].parse::<i32>() else { continue };
                let items: Vec<GearPiece> = parts[5]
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
                st.gear_packs.push(GearPack {
                    id: pid,
                    name: parts[1].to_string(),
                    holder_id: parts[2].to_string(),
                    server: parts[3].to_string(),
                    gender: parts[4].parse().unwrap_or(-1),
                    items,
                    state: String::new(),
                });
            }
        }
        st.next_acc_num = compute_next_acc_num(&st.accounts);
        st.next_pack_id = st.gear_packs.iter().map(|p| p.id).max().unwrap_or(0) + 1;
        st
    }
}

fn compute_next_acc_num(accs: &[DtAccount]) -> u32 {
    accs.iter()
        .filter_map(|a| a.id.strip_prefix("acc").and_then(|s| s.parse::<u32>().ok()))
        .max()
        .unwrap_or(0)
        + 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_smart_paste_servers_and_fail_closed_proxies() {
        let raw = "
            # comment
            103.1.2.3:8080:u1:p1
            main1@gmail.com|pass1|0912345678|subpass|super 3
            main2@gmail.com|pass2|sv13
        ";
        let rows = parse_smart_paste(raw, 0, false);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].main_user, "main1@gmail.com");
        assert_eq!(rows[0].sub_user, "0912345678");
        assert_eq!(rows[0].sub_pass, "subpass");
        assert_eq!(rows[0].server, 21); // Super 3
        assert_eq!(rows[0].proxy, "103.1.2.3:8080:u1:p1");
        assert_eq!(rows[1].server, 17); // Vũ trụ 13

        assert!(resolve_swarm_proxy_uri("103.1.2.3:8080:u1:p1").is_ok());
        assert!(resolve_swarm_proxy_uri("socks5://u:p@1.2.3.4:1080").is_ok());
        assert!(resolve_swarm_proxy_uri("not-a-valid-proxy").is_err(), "Must fail closed on bad proxy");
    }
}
