//! Runtime slot state, JSON snapshot serialization (`GET /api/state`, `/api/bag`, `/api/logs`),
//! CSV Dragon Ball export (`GET /api/sys/export-nr`), and coordinator live views.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Mutex;

use serde_json::{json, Map, Value};

use crate::dt_dispatch::{AccLiveView, CampDispatch, GearPlan, GomCoordinator, WinDtBatch};
use crate::dt_model::{
    default_opts, dt_today_key, now_unix_ms, server_names_vec, DtDirectives, OPT_KEYS,
};
use crate::dt_parser::{proxy_dedup_key, proxy_plain_display, PersistedState};

const MAX_LOG_LINES: usize = 200;

#[derive(Clone, Debug, Default)]
pub struct SlotRuntime {
    pub running: bool,
    pub queued: bool,
    pub in_game: bool,
    pub char_id: i32,
    pub char_name: String,
    pub gender: i32,
    pub map_id: i32,
    pub map_name: String,
    pub zone_id: i32,
    pub cx: i32,
    pub cy: i32,
    pub hp: i64,
    pub hp_max: i64,
    pub power: i64,
    pub sd_goc: i32,
    pub clan_id: i32,
    pub clan_name: String,
    pub status: String,
    pub stage: i32,
    pub dt_need: String,
    pub dt_spot: String,
    pub dt_ready: bool,
    pub dt_go: bool,
    pub dt_sub_open: String,
    pub dt_open: String,
    pub gear_body: String,
    pub gear_bag: String,
    pub gear_st: String,
    pub gear_spot: String,
    pub gear_done: String,
    pub giv_r: String,
    pub giv_s: String,
    pub giv_done: String,
    pub giv_stash: String,
    pub giv_unstash: String,
    pub ep_active: bool,
    pub body_items: Vec<Value>,
    pub bag_items: Vec<Value>,
    pub box_items: Vec<Value>,
    pub last_directives: Option<DtDirectives>,
    pub logs: VecDeque<String>,
}

impl SlotRuntime {
    pub fn push_log(&mut self, msg: &str) {
        if msg.trim().is_empty() {
            return;
        }
        let ts = now_unix_ms() / 1000;
        let line = format!(
            "[{:02}:{:02}:{:02}] {}",
            (ts / 3600 + 7) % 24,
            (ts / 60) % 60,
            ts % 60,
            msg
        );
        if self.logs.len() >= MAX_LOG_LINES {
            self.logs.pop_front();
        }
        self.logs.push_back(line);
    }
}

#[derive(Default)]
pub struct CaptchaStats {
    pub asked: AtomicI64,
    pub right: AtomicI64,
    pub wrong: AtomicI64,
    pub errors: AtomicI64,
    pub last_note: Mutex<String>,
}

pub(crate) struct MgrInner {
    pub state: PersistedState,
    pub rt: HashMap<String, SlotRuntime>,
    pub camp: CampDispatch,
    pub gear: GearPlan,
    pub gom: GomCoordinator,
    pub batch: WinDtBatch,
    pub batch_text: String,
    pub trims: i64,
}

pub(crate) fn build_state_json_inner(
    g: &MgrInner,
    captcha_stats: &CaptchaStats,
    qltk_ram_mb: u64,
    swarm_ram_mb: u64,
) -> Value {
    let today = dt_today_key();
    let mut total_balls = [0i64; 7];
    let mut total_gold = 0i64;
    let mut total_gem = 0i64;
    let mut total_ruby = 0i64;
    let mut running_count = 0usize;
    let mut main_count = 0usize;
    let mut running_main_count = 0usize;
    let mut running_sub_count = 0usize;

    let mut accounts_json: Vec<Value> = Vec::with_capacity(g.state.accounts.len());
    for a in &g.state.accounts {
        let rt = g.rt.get(&a.id);
        let running = rt.map(|r| r.running).unwrap_or(false);
        let in_game = rt.map(|r| r.in_game).unwrap_or(false);
        if running {
            running_count += 1;
            if a.role == "sub" {
                running_sub_count += 1;
            } else {
                running_main_count += 1;
            }
        }
        if a.role != "sub" {
            main_count += 1;
            let tb = a.total_balls();
            for i in 0..7 {
                total_balls[i] += tb[i];
            }
            total_gold += a.gold;
            total_gem += a.gem as i64;
            total_ruby += a.ruby as i64;
        }
        let partner = if !a.partner_id.is_empty() {
            g.state.accounts.iter().find(|p| p.id == a.partner_id)
        } else {
            None
        };
        let partner_rt = partner.and_then(|p| g.rt.get(&p.id));
        let (proxy_plain, proxy_socks) = proxy_plain_display(&a.proxy);
        let pack_name = g
            .state
            .gear_packs
            .iter()
            .find(|p| p.holder_id == a.id)
            .map(|p| p.name.clone())
            .unwrap_or_default();
        let mut opts_map = default_opts();
        for k in OPT_KEYS {
            opts_map.insert(k.into(), a.opt(k, &g.state.global.values));
        }
        let tb = a.total_balls();
        let ball_total: i64 = tb.iter().sum();
        let char_name = rt
            .filter(|r| !r.char_name.is_empty())
            .map(|r| r.char_name.clone())
            .unwrap_or_else(|| a.char_name.clone());

        let mut m = Map::new();
        m.insert("id".into(), json!(a.id));
        m.insert("user".into(), json!(a.user));
        m.insert("charName".into(), json!(char_name));
        m.insert("server".into(), json!(a.server));
        m.insert("serverName".into(), json!(a.server_name()));
        m.insert("proxy".into(), json!(a.proxy));
        m.insert("proxyPlain".into(), json!(proxy_plain));
        m.insert("proxySocks".into(), json!(proxy_socks));
        m.insert("note".into(), json!(a.note));
        m.insert("role".into(), json!(a.role));
        m.insert("partnerId".into(), json!(a.partner_id));
        m.insert("partnerUser".into(), json!(partner.map(|p| p.user.clone()).unwrap_or_default()));
        m.insert("partnerRunning".into(), json!(partner_rt.map(|r| r.running).unwrap_or(false)));
        m.insert("partnerPhase".into(), json!(partner_rt.map(|r| r.status.clone()).unwrap_or_default()));
        m.insert("running".into(), json!(running));
        m.insert("queued".into(), json!(rt.map(|r| r.queued).unwrap_or(false)));
        m.insert("inGame".into(), json!(in_game));
        m.insert("checked".into(), json!(a.checked));
        m.insert("status".into(), json!(rt.map(|r| r.status.clone()).unwrap_or_else(|| "Nghỉ".into())));
        m.insert("runs".into(), json!(a.runs));
        m.insert("maxRuns".into(), json!(a.max_runs(&g.state.global.values)));
        m.insert("dayDone".into(), json!(a.day_done));
        m.insert("stage".into(), json!(rt.map(|r| r.stage).unwrap_or(0)));
        m.insert("map".into(), json!(rt.map(|r| r.map_name.clone()).unwrap_or_default()));
        m.insert("zone".into(), json!(rt.map(|r| r.zone_id).unwrap_or(-1)));
        m.insert("hp".into(), json!(rt.map(|r| r.hp).unwrap_or(0)));
        m.insert("hpmax".into(), json!(rt.map(|r| r.hp_max).unwrap_or(0)));
        m.insert("power".into(), json!(rt.map(|r| r.power).unwrap_or(0)));
        m.insert("sdgoc".into(), json!(rt.map(|r| r.sd_goc).unwrap_or(0)));
        m.insert("clanName".into(), json!(rt.map(|r| r.clan_name.clone()).filter(|s| !s.is_empty()).unwrap_or_else(|| a.clan_name.clone())));
        m.insert("gold".into(), json!(a.gold));
        m.insert("gem".into(), json!(a.gem));
        m.insert("ruby".into(), json!(a.ruby));
        m.insert("bagUsed".into(), json!(a.bag_used));
        m.insert("bagMax".into(), json!(a.bag_max));
        m.insert("boxUsed".into(), json!(a.box_used));
        m.insert("boxMax".into(), json!(a.box_max));
        m.insert("balls".into(), json!(tb));
        m.insert("ballTotal".into(), json!(ball_total));
        m.insert("gearPack".into(), json!(pack_name));
        m.insert(
            "epBusy".into(),
            json!(g.gom.manual_ep.contains(&a.id) || rt.map(|r| r.ep_active).unwrap_or(false)),
        );
        m.insert("warn".into(), json!(a.warn));
        m.insert("warnHint".into(), json!(a.warn_hint));
        m.insert("opts".into(), json!(opts_map));
        accounts_json.push(Value::Object(m));
    }

    let gear_packs_json: Vec<Value> = g
        .state
        .gear_packs
        .iter()
        .map(|p| {
            let holder_disp = g
                .state
                .accounts
                .iter()
                .find(|a| a.id == p.holder_id)
                .map(|a| format!("{} ({})", a.user, a.char_name))
                .unwrap_or_else(|| p.holder_id.clone());
            json!({
                "id": p.id,
                "name": p.name,
                "holder": holder_disp,
                "holderId": p.holder_id,
                "server": p.server,
                "gender": p.gender,
                "state": p.state,
                "itemsText": p.items_text(),
            })
        })
        .collect();

    let cap_note = captcha_stats.last_note.lock().unwrap().clone();
    let ball_sum: i64 = total_balls.iter().sum();

    let mut root = Map::new();
    root.insert("qltkRamMb".into(), json!(qltk_ram_mb));
    root.insert("swarmRamMb".into(), json!(swarm_ram_mb));
    root.insert("goRamMb".into(), json!(qltk_ram_mb));
    root.insert("jvmWorkingSetMb".into(), json!(swarm_ram_mb));
    root.insert("jvmHeapMb".into(), json!(swarm_ram_mb));
    root.insert("jvmProcessMb".into(), json!(swarm_ram_mb));
    root.insert("jvmCpu".into(), json!(0.0));
    root.insert("imgCacheSize".into(), json!(0));
    root.insert("imgCacheHits".into(), json!(0));
    root.insert("trims".into(), json!(g.trims));
    root.insert("today".into(), json!(today));
    root.insert("batchOn".into(), json!(g.batch.enabled));
    root.insert("batchText".into(), json!(g.batch_text));
    root.insert("servers".into(), json!(server_names_vec()));
    root.insert("global".into(), json!(g.state.global.values));
    root.insert(
        "captcha".into(),
        json!({
            "asked": captcha_stats.asked.load(Ordering::Relaxed),
            "right": captcha_stats.right.load(Ordering::Relaxed),
            "wrong": captcha_stats.wrong.load(Ordering::Relaxed),
            "errors": captcha_stats.errors.load(Ordering::Relaxed),
            "lastNote": cap_note,
        }),
    );
    root.insert("accounts".into(), Value::Array(accounts_json));
    root.insert("runningCount".into(), json!(running_count));
    root.insert("mainCount".into(), json!(main_count));
    root.insert("runningMainCount".into(), json!(running_main_count));
    root.insert("runningSubCount".into(), json!(running_sub_count));
    root.insert(
        "totals".into(),
        json!({
            "balls": total_balls,
            "ballTotal": ball_sum,
            "gold": total_gold,
            "gem": total_gem,
            "ruby": total_ruby,
        }),
    );
    root.insert("gearPacks".into(), Value::Array(gear_packs_json));
    Value::Object(root)
}

pub(crate) fn build_bag_json_inner(g: &MgrInner, id: &str) -> Value {
    let acc = g.state.accounts.iter().find(|a| a.id == id);
    let rt = g.rt.get(id);
    json!({
        "id": id,
        "user": acc.map(|a| a.user.clone()).unwrap_or_default(),
        "charName": rt.map(|r| r.char_name.clone()).or_else(|| acc.map(|a| a.char_name.clone())).unwrap_or_default(),
        "bagUsed": acc.map(|a| a.bag_used).unwrap_or(0),
        "bagMax": acc.map(|a| a.bag_max).unwrap_or(0),
        "boxUsed": acc.map(|a| a.box_used).unwrap_or(0),
        "boxMax": acc.map(|a| a.box_max).unwrap_or(0),
        "body": rt.map(|r| r.body_items.clone()).unwrap_or_default(),
        "bag": rt.map(|r| r.bag_items.clone()).unwrap_or_default(),
        "box": rt.map(|r| r.box_items.clone()).unwrap_or_default(),
        "gearBody": Vec::<Value>::new(),
        "gearBag": Vec::<Value>::new(),
    })
}

pub(crate) fn export_nr_csv_inner(g: &MgrInner) -> (String, String) {
    let today = dt_today_key();
    let mut csv = String::from(
        "\u{feff}ID,Tài khoản,Nhân vật,Vũ trụ,Vai trò,1 Sao,2 Sao,3 Sao,4 Sao,5 Sao,6 Sao,7 Sao,Tổng NR,Ngọc xanh,Hồng ngọc,Vàng,Túi đồ\r\n",
    );
    let mut sum_b = [0i64; 7];
    let mut sum_gem = 0i64;
    let mut sum_ruby = 0i64;
    let mut sum_gold = 0i64;
    for a in &g.state.accounts {
        if a.role == "sub" {
            continue;
        }
        let b = a.total_balls();
        let bt: i64 = b.iter().sum();
        for i in 0..7 {
            sum_b[i] += b[i];
        }
        sum_gem += a.gem as i64;
        sum_ruby += a.ruby as i64;
        sum_gold += a.gold;
        csv.push_str(&format!(
            "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}/{}\r\n",
            csv_esc(&a.id),
            csv_esc(&a.user),
            csv_esc(&a.char_name),
            csv_esc(a.server_name()),
            csv_esc(&a.role),
            b[0],
            b[1],
            b[2],
            b[3],
            b[4],
            b[5],
            b[6],
            bt,
            a.gem,
            a.ruby,
            a.gold,
            a.bag_used,
            a.bag_max
        ));
    }
    let full_sets = sum_b.iter().copied().min().unwrap_or(0);
    let all_bt: i64 = sum_b.iter().sum();
    csv.push_str(&format!(
        "\"TỔNG\",\"TOÀN DÀN\",\"{} Bộ đủ 7 sao\",\"-\",\"ALL\",{},{},{},{},{},{},{},{},{},{},{},\"-\"\r\n",
        full_sets,
        sum_b[0],
        sum_b[1],
        sum_b[2],
        sum_b[3],
        sum_b[4],
        sum_b[5],
        sum_b[6],
        all_bt,
        sum_gem,
        sum_ruby,
        sum_gold
    ));
    (format!("ThongKe_NgocRong_{}.csv", today), csv)
}

pub(crate) fn build_live_views(g: &MgrInner) -> Vec<AccLiveView> {
    g.state
        .accounts
        .iter()
        .map(|a| {
            let rt = g.rt.get(&a.id);
            let map_id = rt.map(|r| r.map_id).unwrap_or(0);
            AccLiveView {
                id: a.id.clone(),
                role: a.role.clone(),
                server: a.server,
                server_name: a.server_name().to_string(),
                gender: rt.map(|r| r.gender).unwrap_or(a.gender),
                partner_id: a.partner_id.clone(),
                proxy_key: proxy_dedup_key(&a.proxy),
                checked: a.checked,
                running: rt.map(|r| r.running).unwrap_or(false),
                in_game: rt.map(|r| r.in_game).unwrap_or(false),
                char_id: rt.map(|r| r.char_id).unwrap_or(0),
                char_name: rt.map(|r| r.char_name.clone()).unwrap_or_else(|| a.char_name.clone()),
                clan_id: rt.map(|r| r.clan_id).unwrap_or(a.clan_id),
                bot_mem_clan: a.bot_mem_clan.clone(),
                runs: a.runs,
                max_runs: a.max_runs(&g.state.global.values),
                day_done: a.day_done,
                in_camp: (53..=62).contains(&map_id),
                map_id,
                zone_id: rt.map(|r| r.zone_id).unwrap_or(-1),
                cx: rt.map(|r| r.cx).unwrap_or(0),
                cy: rt.map(|r| r.cy).unwrap_or(0),
                dt_need: rt.map(|r| r.dt_need.clone()).unwrap_or_default(),
                dt_spot: rt.map(|r| r.dt_spot.clone()).unwrap_or_default(),
                dt_ready: rt.map(|r| r.dt_ready).unwrap_or(false),
                dt_go: rt.map(|r| r.dt_go).unwrap_or(false),
                dt_sub_open: rt.map(|r| r.dt_sub_open.clone()).unwrap_or_default(),
                dt_open: rt.map(|r| r.dt_open.clone()).unwrap_or_default(),
                nogd: a.opt_bool("windt.f.nogd", &g.state.global.values),
                gear_body: rt.map(|r| r.gear_body.clone()).unwrap_or_default(),
                gear_bag: rt.map(|r| r.gear_bag.clone()).unwrap_or_default(),
                gear_spot: rt.map(|r| r.gear_spot.clone()).unwrap_or_default(),
                gear_done: rt.map(|r| r.gear_done.clone()).unwrap_or_default(),
                giv_r: rt.map(|r| r.giv_r.clone()).unwrap_or_default(),
                giv_s: rt.map(|r| r.giv_s.clone()).unwrap_or_default(),
                giv_done: rt.map(|r| r.giv_done.clone()).unwrap_or_default(),
                giv_stash: rt.map(|r| r.giv_stash.clone()).unwrap_or_default(),
                giv_unstash: rt.map(|r| r.giv_unstash.clone()).unwrap_or_default(),
                balls_bag: a.balls_bag,
                balls_box: a.balls_box,
                bag_free: (a.bag_max - a.bag_used).max(0),
                box_max: a.box_max,
                warn: a.warn.clone(),
            }
        })
        .collect()
}

pub(crate) fn json_str(v: Option<&Value>) -> String {
    v.map(value_to_plain_str).unwrap_or_default()
}

pub(crate) fn value_to_plain_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => if *b { "1".into() } else { "0".into() },
        _ => String::new(),
    }
}

pub(crate) fn parse_json_i32(v: Option<&Value>, def: i32) -> i32 {
    match v {
        Some(Value::Number(n)) => n.as_i64().map(|x| x as i32).unwrap_or(def),
        Some(Value::String(s)) => s.trim().parse::<i32>().unwrap_or(def),
        _ => def,
    }
}

pub(crate) fn parse_i32_arr7(v: Option<&Value>) -> [i32; 7] {
    let mut out = [0i32; 7];
    if let Some(arr) = v.and_then(|x| x.as_array()) {
        for (i, item) in arr.iter().take(7).enumerate() {
            out[i] = item.as_i64().unwrap_or(0) as i32;
        }
    }
    out
}

pub(crate) fn extract_ids(body: &Value) -> Vec<String> {
    if let Some(arr) = body.get("ids").and_then(|v| v.as_array()) {
        return arr.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect();
    }
    let single = json_str(body.get("id"));
    if !single.is_empty() {
        vec![single]
    } else {
        Vec::new()
    }
}

fn csv_esc(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}
