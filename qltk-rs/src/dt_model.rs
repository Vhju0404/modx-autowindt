//! Win Doanh Trại data models, exact 22-server table (0..=21 matching `AccConf.SERVERS`),
//! 26 `OPT_KEYS` defaults, and `WinDtConfig` JSON builder for `nro-swarm.exe`.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

pub const SERVERS: [(&str, &str, &str, u16); 22] = [
    ("sv1", "Vũ trụ 1", "dragon1.teamobi.com", 14445),
    ("sv2", "Vũ trụ 2", "dragon2.teamobi.com", 14445),
    ("sv3", "Vũ trụ 3", "dragon3.teamobi.com", 14445),
    ("sv4", "Vũ trụ 4", "dragon4.teamobi.com", 14445),
    ("sv5", "Vũ trụ 5", "dragon5.teamobi.com", 14445),
    ("sv6", "Vũ trụ 6", "dragon6.teamobi.com", 14445),
    ("sv7", "Vũ trụ 7", "dragon7.teamobi.com", 14445),
    ("sv8", "Vũ trụ 8", "dragon10.teamobi.com", 14446),
    ("sv9", "Vũ trụ 9", "dragon10.teamobi.com", 14447),
    ("sv10", "Vũ trụ 10", "dragon10.teamobi.com", 14445),
    ("sv11", "Vũ trụ 11", "dragon11.teamobi.com", 14445),
    ("sv12", "Vũ trụ 12", "dragon12.teamobi.com", 14445),
    ("vodai", "Võ đài liên vũ trụ", "dragon12.teamobi.com", 14445),
    ("u1", "Universe 1", "dragon.indonaga.com", 14445),
    ("naga", "Naga", "dragon.indonaga.com", 14446),
    ("super1", "Super 1", "dragon11.teamobi.com", 14446),
    ("super2", "Super 2", "dragonsuper.teamobi.com", 17001),
    ("sv13", "Vũ trụ 13", "dragon13.teamobi.com", 14446),
    ("vip2", "VIP 2", "dragon11.teamobi.com", 18001),
    ("sv14", "Vũ trụ 14", "dragon14.teamobi.com", 18001),
    ("sv15", "Vũ trụ 15", "dragon15.teamobi.com", 14445),
    ("super3", "Super 3", "dragonsuper3.teamobi.com", 17001),
];

pub const OPT_KEYS: [&str; 29] = [
    "windt.f.ngoc",
    "windt.f.phu",
    "windt.f.khien",
    "windt.shieldhp",
    "windt.f.bom",
    "windt.finish",
    "windt.zone",
    "windt.f.hs",
    "windt.healmode",
    "windt.f.an",
    "windt.item.cn",
    "windt.item.bh",
    "windt.item.gx",
    "windt.item.adv",
    "windt.item.ids",
    "windt.f.tdlt",
    "windt.tdlt.tier",
    "windt.tdlt.qty",
    "windt.tdlt.ruby",
    "windt.f.muacap",
    "windt.f.clear",
    "windt.f.nogd",
    "windt.vut",
    "windt.f.ep",
    "windt.ep.tiers",
    "windt.ep.min",
    "windt.ep.n",
    "windt.f.giao",
    "windt.giao.ids",
];

pub fn default_opts() -> HashMap<String, String> {
    let pairs = [
        ("windt.f.ngoc", "1"),
        ("windt.f.phu", "0"),
        ("windt.f.khien", "1"),
        ("windt.shieldhp", "50"),
        ("windt.f.bom", "0"),
        ("windt.finish", "0"),
        ("windt.zone", "-1"),
        ("windt.f.hs", "1"),
        ("windt.healmode", "0"),
        ("windt.f.an", "1"),
        ("windt.item.cn", "1"),
        ("windt.item.bh", "1"),
        ("windt.item.gx", "1"),
        ("windt.item.adv", "0"),
        ("windt.item.ids", ""),
        ("windt.f.tdlt", "1"),
        ("windt.tdlt.tier", "0"),
        ("windt.tdlt.qty", "1"),
        ("windt.tdlt.ruby", "1"),
        ("windt.f.muacap", "1"),
        ("windt.f.clear", "1"),
        ("windt.f.nogd", "1"),
        ("windt.vut", "220,221,222,223,224,225,441,442,443,444,445,446,447,1526,1505"),
        ("windt.f.ep", "0"),
        ("windt.ep.tiers", "7,6,5,4,3,2"),
        ("windt.ep.min", "300"),
        ("windt.ep.n", ""),
        ("windt.f.giao", "0"),
        ("windt.giao.ids", "20:100,19:100,18:100,17:100,16:100,15:100,14:100"),
    ];
    pairs.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect()
}

pub fn server_info(index: i32) -> (&'static str, &'static str, &'static str, u16) {
    if (0..SERVERS.len() as i32).contains(&index) {
        SERVERS[index as usize]
    } else {
        SERVERS[21] // Default Super 3 if out-of-range
    }
}

pub fn server_names_vec() -> Vec<String> {
    SERVERS.iter().map(|s| s.1.to_string()).collect()
}

/// Doanh Trại daily reset at 04:00 UTC+7 (`YYYY-M-D`).
pub fn dt_today_key() -> String {
    let secs = now_unix_ms() / 1000;
    let local = secs + 7 * 3600 - 4 * 3600;
    let days = local.div_euclid(86_400);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let yr = if m <= 2 { y + 1 } else { y };
    format!("{}-{}-{}", yr, m, d)
}

pub fn now_unix_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct DtAccount {
    pub id: String,
    pub order: i32,
    pub user: String,
    pub pass: String,
    pub server: i32,
    /// Canonical stored proxy: `""` (direct), `"host:port[:u:p]"` (HTTP), `"socks5://[u:p@]host:port"`.
    pub proxy: String,
    pub note: String,
    /// `"main"`, `"sub"`, or `"gom"`.
    pub role: String,
    /// For `"main"`: partner helper id (`windt.phu`). For `"sub"`: owner main id (`windt.chinh`).
    pub partner_id: String,
    pub checked: bool,
    pub opts: HashMap<String, String>,

    // Persisted runtime stats
    pub char_name: String,
    pub gender: i32,
    pub clan_id: i32,
    pub clan_name: String,
    pub bot_mem_clan: String,
    pub bot_mem_server: String,
    pub runs: i32,
    pub count_day: String,
    pub won_until_ms: i64,
    pub day_done: bool,
    pub balls_bag: [i32; 7],
    pub balls_box: [i32; 7],
    pub gem: i32,
    pub ruby: i32,
    pub gold: i64,
    pub bag_used: i32,
    pub bag_max: i32,
    pub box_used: i32,
    pub box_max: i32,
    pub warn: String,
    pub warn_hint: String,
}

impl Default for DtAccount {
    fn default() -> Self {
        Self {
            id: String::new(),
            order: 0,
            user: String::new(),
            pass: String::new(),
            server: 21,
            proxy: String::new(),
            note: String::new(),
            role: "main".into(),
            partner_id: String::new(),
            checked: true,
            opts: default_opts(),
            char_name: String::new(),
            gender: -1,
            clan_id: -1,
            clan_name: String::new(),
            bot_mem_clan: String::new(),
            bot_mem_server: String::new(),
            runs: 0,
            count_day: String::new(),
            won_until_ms: 0,
            day_done: false,
            balls_bag: [0; 7],
            balls_box: [0; 7],
            gem: 0,
            ruby: 0,
            gold: 0,
            bag_used: 0,
            bag_max: 0,
            box_used: 0,
            box_max: 0,
            warn: String::new(),
            warn_hint: String::new(),
        }
    }
}

impl DtAccount {
    pub fn opt(&self, key: &str, global: &HashMap<String, String>) -> String {
        if let Some(v) = self.opts.get(key) {
            return v.clone();
        }
        if let Some(v) = global.get(key) {
            return v.clone();
        }
        default_opts().remove(key).unwrap_or_default()
    }

    pub fn opt_bool(&self, key: &str, global: &HashMap<String, String>) -> bool {
        self.opt(key, global).trim() == "1"
    }

    pub fn max_runs(&self, global: &HashMap<String, String>) -> i32 {
        let fin = self.opt("windt.finish", global).parse::<i32>().unwrap_or(0);
        if fin == 1 {
            1
        } else if self.opt_bool("windt.f.ngoc", global) {
            3
        } else {
            1
        }
    }

    pub fn total_balls(&self) -> [i64; 7] {
        let mut out = [0i64; 7];
        for i in 0..7 {
            out[i] = (self.balls_bag[i].max(0) as i64) + (self.balls_box[i].max(0) as i64);
        }
        out
    }

    pub fn server_name(&self) -> &'static str {
        if self.server < 0 {
            "Theo game"
        } else {
            server_info(self.server).1
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct GearPiece {
    pub slot: usize,
    pub tpl: i16,
    pub sig: String,
    pub gender: i32,
    pub power: i64,
    pub stars: i32,
    pub reflect: i32,
    pub item_type: i32,
    pub name: String,
}

impl Default for GearPiece {
    fn default() -> Self {
        Self {
            slot: 0,
            tpl: 0,
            sig: String::new(),
            gender: 3,
            power: 0,
            stars: 0,
            reflect: 0,
            item_type: 0,
            name: String::new(),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GearPack {
    pub id: i32,
    pub name: String,
    pub holder_id: String,
    pub server: String,
    pub gender: i32,
    pub items: Vec<GearPiece>,
    #[serde(skip)]
    pub state: String,
}

impl GearPack {
    pub fn items_text(&self) -> String {
        self.items
            .iter()
            .map(|p| {
                if p.stars > 0 {
                    format!("{} ({}⭐)", p.name, p.stars)
                } else {
                    p.name.clone()
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    pub fn wants_wire(&self) -> String {
        self.items
            .iter()
            .map(|p| format!("{}:{}", p.tpl, p.sig))
            .collect::<Vec<_>>()
            .join(",")
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct DtGlobalConfig {
    pub values: HashMap<String, String>,
}

impl Default for DtGlobalConfig {
    fn default() -> Self {
        let mut m = default_opts();
        let extras = [
            ("windt.threads", "3"),
            ("windt.from", "1"),
            ("windt.to", "0"),
            ("windt.opt", "0"),
            ("gap", "4"),
            ("relaunch", "1"),
            ("relaunchSec", "10"),
            ("fps", "0"),
            ("fpslevel", "0"),
            ("gfx", "0"),
            ("cap.on", "1"),
            ("cap.key", ""),
            ("cap.url", "https://antibug.online/api/solve-text"),
            ("windt.gom.auto", "1"),
            ("windt.gom.ep", "7,6,5,4,3,2"),
            ("windt.gom.n", "7:300,6:300,5:300,4:300,3:300,2:300"),
        ];
        for (k, v) in extras {
            m.insert(k.into(), v.into());
        }
        Self { values: m }
    }
}

impl DtGlobalConfig {
    pub fn get_str(&self, key: &str, fallback: &str) -> String {
        self.values
            .get(key)
            .cloned()
            .unwrap_or_else(|| fallback.to_string())
    }

    pub fn get_i32(&self, key: &str, fallback: i32) -> i32 {
        self.values
            .get(key)
            .and_then(|v| v.trim().parse::<i32>().ok())
            .unwrap_or(fallback)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DtDirectives {
    pub camp_peer: String,
    pub camp_peer_st: String,
    pub camp_go: String,
    pub gear_wait: bool,
    pub gear_wait_msg: String,
    pub gear_hold: bool,
    pub gear_give_only: bool,
    pub gear_wear: String,
    pub gear_give: String,
    pub gear_take: String,
    pub give_to: String,
    pub give_allow: String,
    pub give_take: String,
    pub give_stash: String,
    pub give_unstash: String,
    pub give_full: Vec<i16>,
    pub ep_force_now: bool,
}

/// Build the exact `WinDtConfig` JSON payload expected by `swarm-rs/src/bot/dt_config.rs`.
pub fn build_swarm_windt_json(
    acc: &DtAccount,
    global: &DtGlobalConfig,
    dir: &DtDirectives,
    has_pack_for_acc: bool,
) -> serde_json::Value {
    let g = &global.values;
    let use_gems = acc.opt_bool("windt.f.ngoc", g);
    let finish_mode = acc.opt("windt.finish", g).parse::<i32>().unwrap_or(0);
    let max_runs = acc.max_runs(g);
    let shield_hp = acc.opt("windt.shieldhp", g).parse::<i32>().unwrap_or(50).clamp(10, 90);
    let zone27 = acc.opt("windt.zone", g).parse::<i8>().unwrap_or(-1);
    let heal_mode = acc.opt("windt.healmode", g).parse::<i32>().unwrap_or(0);
    let use_buff = acc.opt_bool("windt.f.an", g);
    let adv_ids: Vec<i16> = acc
        .opt("windt.item.ids", g)
        .split(',')
        .filter_map(|s| s.trim().parse::<i16>().ok())
        .collect();
    let vut_ids: Vec<i16> = acc
        .opt("windt.vut", g)
        .split(',')
        .filter_map(|s| s.trim().parse::<i16>().ok())
        .collect();
    let ep_tiers: Vec<i32> = acc
        .opt("windt.ep.tiers", g)
        .split(',')
        .filter_map(|s| s.trim().parse::<i32>().ok())
        .filter(|t| (2..=7).contains(t))
        .collect();
    let ep_min = acc.opt("windt.ep.min", g).parse::<i32>().unwrap_or(300).clamp(7, 9999);
    let giao_thresholds: Vec<(i16, i32)> = acc
        .opt("windt.giao.ids", g)
        .split(',')
        .filter_map(|part| {
            let mut it = part.trim().split(':');
            let id = it.next()?.trim().parse::<i16>().ok()?;
            let min_q = it.next().and_then(|v| v.trim().parse::<i32>().ok()).unwrap_or(1);
            Some((id, min_q.max(1)))
        })
        .collect();
    let nogd = acc.opt_bool("windt.f.nogd", g);
    let is_gom = acc.role == "gom";
    let is_sub = acc.role == "sub";

    let mut m = serde_json::Map::new();
    m.insert("enabled".into(), serde_json::json!(true));
    m.insert("role".into(), serde_json::json!(acc.role));
    m.insert("runs_today".into(), serde_json::json!(acc.runs));
    m.insert("count_day".into(), serde_json::json!(acc.count_day));
    m.insert("day_done".into(), serde_json::json!(acc.day_done));
    m.insert("won_until_ms".into(), serde_json::json!(acc.won_until_ms));
    m.insert("max_runs".into(), serde_json::json!(max_runs));
    m.insert("use_gems".into(), serde_json::json!(use_gems));
    m.insert("sub_open_fallback".into(), serde_json::json!(acc.opt_bool("windt.f.phu", g)));
    m.insert("finish_mode".into(), serde_json::json!(finish_mode));
    m.insert("zone27".into(), serde_json::json!(zone27));
    m.insert("wait_shield_t4".into(), serde_json::json!(acc.opt_bool("windt.f.khien", g)));
    m.insert("shield_hp_pct".into(), serde_json::json!(shield_hp));
    m.insert("bomb_boss".into(), serde_json::json!(acc.opt_bool("windt.f.bom", g)));
    m.insert("heal_enabled".into(), serde_json::json!(acc.opt_bool("windt.f.hs", g)));
    m.insert("heal_mode".into(), serde_json::json!(heal_mode));
    m.insert("revive_gem".into(), serde_json::json!(false));
    m.insert("dead_wait_secs".into(), serde_json::json!(5));
    m.insert("use_buff_items".into(), serde_json::json!(use_buff && !is_gom && !is_sub));
    m.insert("item_cn".into(), serde_json::json!(use_buff && acc.opt_bool("windt.item.cn", g)));
    m.insert("item_bh".into(), serde_json::json!(use_buff && acc.opt_bool("windt.item.bh", g)));
    m.insert("item_gx".into(), serde_json::json!(use_buff && acc.opt_bool("windt.item.gx", g)));
    m.insert("item_adv_on".into(), serde_json::json!(use_buff && acc.opt_bool("windt.item.adv", g)));
    m.insert("item_adv_ids".into(), serde_json::json!(adv_ids));
    let tdlt_tier = acc.opt("windt.tdlt.tier", g).parse::<i16>().unwrap_or(0);
    let tdlt_qty = acc.opt("windt.tdlt.qty", g).parse::<i16>().unwrap_or(1).clamp(1, 20);
    let tdlt_ruby_only = acc.opt("windt.tdlt.ruby", g).trim() != "0";
    m.insert("use_tdlt".into(), serde_json::json!(!is_gom && !is_sub && acc.opt_bool("windt.f.tdlt", g)));
    m.insert("tdlt_tier".into(), serde_json::json!(tdlt_tier));
    m.insert("tdlt_qty".into(), serde_json::json!(tdlt_qty));
    m.insert("tdlt_ruby_only".into(), serde_json::json!(tdlt_ruby_only));
    m.insert("buy_capsule".into(), serde_json::json!(!is_gom && !is_sub && acc.opt_bool("windt.f.muacap", g)));
    m.insert("clear_virtual_drops".into(), serde_json::json!(acc.opt_bool("windt.f.clear", g)));
    m.insert(
        "drop_trash_ids".into(),
        serde_json::json!(if is_gom { Vec::<i16>::new() } else { vut_ids }),
    );
    m.insert("exit_after_done".into(), serde_json::json!(!is_gom && !is_sub));
    m.insert(
        "ep_enabled".into(),
        serde_json::json!(if is_gom { dir.ep_force_now } else { !is_sub && acc.opt_bool("windt.f.ep", g) }),
    );
    m.insert(
        "ep_tiers".into(),
        serde_json::json!(if ep_tiers.is_empty() { vec![7, 6, 5, 4, 3, 2] } else { ep_tiers }),
    );
    m.insert("ep_min".into(), serde_json::json!(ep_min));
    m.insert("ep_force_now".into(), serde_json::json!(dir.ep_force_now));
    m.insert("gom_send_enabled".into(), serde_json::json!(!is_gom && !is_sub && acc.opt_bool("windt.f.giao", g)));
    m.insert("gom_recv_enabled".into(), serde_json::json!(is_gom));
    m.insert("gom_send_thresholds".into(), serde_json::json!(giao_thresholds));
    m.insert("gear_enabled".into(), serde_json::json!(!is_gom && !is_sub && !nogd && has_pack_for_acc));
    m.insert("camp_peer".into(), serde_json::json!(dir.camp_peer));
    m.insert("camp_peer_st".into(), serde_json::json!(dir.camp_peer_st));
    m.insert("camp_go".into(), serde_json::json!(dir.camp_go));
    m.insert("gear_wait".into(), serde_json::json!(dir.gear_wait));
    m.insert("gear_wait_msg".into(), serde_json::json!(dir.gear_wait_msg));
    m.insert("gear_hold".into(), serde_json::json!(dir.gear_hold));
    m.insert("gear_give_only".into(), serde_json::json!(dir.gear_give_only));
    m.insert("gear_wear".into(), serde_json::json!(dir.gear_wear));
    m.insert("gear_give".into(), serde_json::json!(dir.gear_give));
    m.insert("gear_take".into(), serde_json::json!(dir.gear_take));
    m.insert("give_to".into(), serde_json::json!(dir.give_to));
    m.insert("give_allow".into(), serde_json::json!(dir.give_allow));
    m.insert("give_take".into(), serde_json::json!(dir.give_take));
    m.insert("give_stash".into(), serde_json::json!(dir.give_stash));
    m.insert("give_unstash".into(), serde_json::json!(dir.give_unstash));
    m.insert("give_full".into(), serde_json::json!(dir.give_full));
    serde_json::Value::Object(m)
}
