//! Configuration, constants, option-signature hashing, and live telemetry snapshot types
//! for 100% Pure Rust Auto Win Doanh Trại (`swarm-rs`).

use serde::{Deserialize, Serialize};

use crate::state::{ItemSlot, SessionState};
use crate::world::shared::SharedWorld;

pub const GATE_MAP: u16 = 27;
pub const GATE_NPC: i8 = 25;
pub const BOSS_NPC: i8 = 26;
pub const GATE_X: i16 = 1462;
pub const GATE_Y: i16 = 336;

pub const KAME_MAP: u16 = 5;
pub const SANTA_NPC: i8 = 39;
pub const HAT_MIT_NPC: i8 = 21;
pub const BOX_NPC: i8 = 3;

#[allow(dead_code)]
pub const CAMP_FIRST: u16 = 53;
pub const CAMP_LAST: u16 = 57;
pub const CAMP_ORDER: [u16; 10] = [53, 58, 59, 60, 61, 62, 55, 56, 54, 57];
pub const BULON_TPL: i16 = 22;

pub const SK_HEAL: i8 = 7;
pub const SK_TTNL: i8 = 8;
pub const SK_MONKEY: i8 = 13;
pub const SK_BOMB: i8 = 14;
pub const SK_SHIELD: i8 = 19;
pub const SK_TROI: i8 = 23;
#[allow(dead_code)]
pub const ICON_SHIELD: i16 = 3784;
#[allow(dead_code)]
pub const ICON_TDLT: i16 = 4387;

pub const CAP_NORMAL_TPL: i16 = 193;
pub const CAP_VIP_TPL: i16 = 194;
pub const TDLT1_TPL: i16 = 521;
pub const TDLT2_TPL: i16 = 1523;
pub const TDLT3_TPL: i16 = 1524;

pub const GEM_COST: [i32; 4] = [0, 0, 5, 10];
pub const PICK_EXTRA_IDS: [i16; 5] = [611, 191, 74, 861, 1560];
pub const NO_GOLD_IDS: [i16; 2] = [189, 76];

pub const SUB_MIN_SDG: i32 = 300;
pub const SUB_MIN_GEM: i32 = 5;
pub const MATE_DX: i16 = 120;
pub const MATE_DY: i16 = 100;
pub const OPEN_DX: i16 = 110;
pub const OPEN_DY: i16 = 64;

pub const FINISH_ALL: i32 = 0;
pub const FINISH_62: i32 = 1;
pub const FINISH_BALLS: i32 = 2;

pub fn is_camp_map(map_id: u16) -> bool {
    (53..=62).contains(&map_id)
}

pub fn camp_stage(map_id: u16) -> usize {
    CAMP_ORDER
        .iter()
        .position(|&m| m == map_id)
        .map(|i| i + 1)
        .unwrap_or(0)
}

pub fn camp_next_map(map_id: u16) -> Option<u16> {
    let idx = CAMP_ORDER.iter().position(|&m| m == map_id)?;
    CAMP_ORDER.get(idx + 1).copied()
}

pub fn camp_prev_map(map_id: u16) -> Option<u16> {
    let idx = CAMP_ORDER.iter().position(|&m| m == map_id)?;
    if idx == 0 {
        None
    } else {
        CAMP_ORDER.get(idx - 1).copied()
    }
}

pub fn camp_map_name(map_id: u16) -> &'static str {
    match map_id {
        53 => "Tường thành 1",
        58 => "Tường thành 2",
        59 => "Tường thành 3 (T.Úy Trắng)",
        60 => "Trại độc nhãn 1",
        61 => "Trại độc nhãn 2",
        62 => "Trại độc nhãn 3 (T.Úy Xanh Lơ)",
        55 => "Tầng 1 (T.Úy Thép)",
        56 => "Tầng 2",
        54 => "Tầng 3 (Ninja Áo Tím)",
        57 => "Tầng 4 (Robot / Độc Nhãn)",
        27 => "Rừng Bamboo",
        5 => "Đảo Kame",
        _ => "",
    }
}

pub fn village_map_for_gender(gender: i8) -> u16 {
    match gender {
        1 => 43, // Vách núi Moori (Namek - Bà Hạt Mít)
        2 => 44, // Vách núi Kakarot (Xayda - Bà Hạt Mít)
        _ => 42, // Vách núi Aru (Trái Đất - Bà Hạt Mít)
    }
}

/// Race village shop map & NPC for Capsule 193 (`Bunma M0:7 / Dende M7:8 / Appule M14:9`).
pub fn shop_map_for_gender(gender: i8) -> (u16, i16) {
    match gender {
        1 => (7, 8),
        2 => (14, 9),
        _ => (0, 7),
    }
}

/// SSOT NPC menu reply honoring TeaMobi `cmd=22` (`OPEN_UI_MENU`) vs `cmd=32` (`OPEN_UI_CONFIRM`).
pub fn reply_menu(menu: &crate::state::MenuState, sel: i8) -> crate::proto::codec::Packet {
    if menu.use_cmd22 {
        crate::proto::tx::menu(menu.npc_id as i8, sel, 0)
    } else {
        crate::proto::tx::confirm_menu(menu.npc_id, sel)
    }
}

pub fn home_map_for_gender(gender: i8) -> u16 {
    match gender {
        1 => 22,
        2 => 23,
        _ => 21,
    }
}

/// Doanh Trại daily reset at 04:00 local time (`YYYY-M-D`, 1-based month without leading zero).
pub fn dt_day_key_from_unix_secs(unix_secs: i64, tz_offset_secs: i64) -> String {
    let local = unix_secs + tz_offset_secs - 4 * 3600;
    let days = local.div_euclid(86_400);
    // Civil date from days since 1970-01-01 (Howard Hinnant algorithm)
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

pub fn current_dt_day_key() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    // Vietnam UTC+7 (or system local offset; 7*3600 matches NRO VN servers cleanly)
    dt_day_key_from_unix_secs(secs, 7 * 3600)
}

/// Java-compatible `String.hashCode()` hex signature for `ModGear` option matching.
pub fn gear_option_sig(slot: &ItemSlot, world: &SharedWorld) -> String {
    let mut parts: Vec<String> = slot
        .options
        .iter()
        .map(|o| {
            let name = world.option_name(o.id);
            let label = if name.is_empty() {
                format!("opt{}", o.id)
            } else {
                name
            };
            format!("{}={}", label, o.param)
        })
        .collect();
    parts.sort();
    let mut joined = String::new();
    for p in parts {
        joined.push_str(&p);
        joined.push(',');
    }
    let mut h: i32 = 0;
    for u in joined.encode_utf16() {
        h = h.wrapping_mul(31).wrapping_add(u as i32);
    }
    format!("{:x}", h as u32)
}

pub fn encode_gear_pieces(slots: &[Option<ItemSlot>], world: &SharedWorld) -> String {
    let mut out = Vec::new();
    for (idx, opt_it) in slots.iter().enumerate() {
        let Some(it) = opt_it else { continue };
        let Some(meta) = world.item_meta(it.template_id) else {
            continue;
        };
        if !(0..=4).contains(&meta.item_type) {
            continue;
        }
        let sig = gear_option_sig(it, world);
        let stars = it
            .options
            .iter()
            .find(|o| o.id == 102)
            .or_else(|| it.options.iter().find(|o| o.id == 107))
            .map(|o| o.param)
            .unwrap_or(0);
        let reflect: i32 = it
            .options
            .iter()
            .filter(|o| {
                let n = crate::text::fold_vi(&world.option_name(o.id)).replace(' ', "");
                n.contains("phan") && n.contains("satthuong")
            })
            .map(|o| o.param)
            .sum();
        let clean_name = meta.name.replace([',', ';', '|'], " ");
        out.push(format!(
            "{},{},{},{},{},{},{},{},{}",
            idx,
            it.template_id,
            sig,
            meta.gender,
            meta.str_require,
            stars,
            reflect,
            meta.item_type,
            clean_name
        ));
    }
    out.join(";")
}

/// Complete Win DT per-account runtime config + dynamic QLTK coordinator directives.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct WinDtConfig {
    pub enabled: bool,
    /// `"main"`, `"sub"`, or `"gom"`.
    pub role: String,
    pub runs_today: i32,
    pub count_day: String,
    #[serde(rename = "day_done")]
    pub day_done_init: bool,
    pub won_until_ms: i64,
    pub max_runs: i32,
    pub use_gems: bool,
    pub sub_open_fallback: bool,
    pub finish_mode: i32,
    pub zone27: i8,

    // Combat & survival
    pub wait_shield_t4: bool,
    pub shield_hp_pct: i32,
    pub bomb_boss: bool,
    pub heal_enabled: bool,
    pub heal_mode: i32, // 0=edge, 1=capsule home
    pub revive_gem: bool,
    pub dead_wait_secs: i32,

    // Buffs & purchases
    pub use_buff_items: bool,
    pub item_cn: bool,
    pub item_bh: bool,
    pub item_gx: bool,
    pub item_adv_on: bool,
    pub item_adv_ids: Vec<i16>,
    pub use_tdlt: bool,
    /// `0` = Auto highest affordable (`1524 -> 1523 -> 521`), `521` = 30p/1 gem, `1523` = 5h/9 gems, `1524` = 500p/22 gems.
    pub tdlt_tier: i16,
    pub tdlt_qty: i16,
    /// When true (default), strictly buy TĐLT using Hồng ngọc (`st.luong_khoa`) only — never spend Ngọc xanh (`st.luong`).
    pub tdlt_ruby_only: bool,
    pub buy_capsule: bool,

    // Loot, trash & exit
    pub clear_virtual_drops: bool,
    pub drop_trash_ids: Vec<i16>,
    pub exit_after_done: bool,

    // Combine (Bà Hạt Mít)
    pub ep_enabled: bool,
    pub ep_tiers: Vec<i32>, // e.g. [7,6,5,4,3,2]
    pub ep_min: i32,
    pub ep_force_now: bool,

    // Gom (Dragon Ball trading)
    pub gom_send_enabled: bool,
    pub gom_recv_enabled: bool,
    pub gom_send_thresholds: Vec<(i16, i32)>, // (tpl_id 14..=20, min_qty)

    // Gear rotation
    pub gear_enabled: bool,

    // Dynamic coordinator directives pushed live via Hub `dt_directives`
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
}

impl Default for WinDtConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            role: "main".into(),
            runs_today: 0,
            count_day: String::new(),
            day_done_init: false,
            won_until_ms: 0,
            max_runs: 3,
            use_gems: true,
            sub_open_fallback: false,
            finish_mode: FINISH_ALL,
            zone27: -1,
            wait_shield_t4: true,
            shield_hp_pct: 50,
            bomb_boss: false,
            heal_enabled: true,
            heal_mode: 0,
            revive_gem: false,
            dead_wait_secs: 5,
            use_buff_items: true,
            item_cn: true,
            item_bh: true,
            item_gx: true,
            item_adv_on: false,
            item_adv_ids: Vec::new(),
            use_tdlt: true,
            tdlt_tier: 0,
            tdlt_qty: 1,
            tdlt_ruby_only: true,
            buy_capsule: true,
            clear_virtual_drops: true,
            drop_trash_ids: vec![
                220, 221, 222, 223, 224, 225, 441, 442, 443, 444, 445, 446, 447, 1526, 1505,
            ],
            exit_after_done: true,
            ep_enabled: false,
            ep_tiers: vec![7, 6, 5, 4, 3, 2],
            ep_min: 300,
            ep_force_now: false,
            gom_send_enabled: false,
            gom_recv_enabled: false,
            gom_send_thresholds: vec![
                (20, 100),
                (19, 100),
                (18, 100),
                (17, 100),
                (16, 100),
                (15, 100),
                (14, 100),
            ],
            gear_enabled: false,
            camp_peer: String::new(),
            camp_peer_st: String::new(),
            camp_go: String::new(),
            gear_wait: false,
            gear_wait_msg: String::new(),
            gear_hold: false,
            gear_give_only: false,
            gear_wear: String::new(),
            gear_give: String::new(),
            gear_take: String::new(),
            give_to: String::new(),
            give_allow: String::new(),
            give_take: String::new(),
            give_stash: String::new(),
            give_unstash: String::new(),
            give_full: Vec::new(),
        }
    }
}

impl WinDtConfig {
    pub fn effective_max_runs(&self) -> i32 {
        if self.finish_mode == FINISH_62 {
            1
        } else if !self.use_gems {
            1
        } else {
            self.max_runs.clamp(1, 3)
        }
    }

    pub fn is_sub(&self) -> bool {
        self.role == "sub"
    }

    pub fn is_gom(&self) -> bool {
        self.role == "gom"
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct BagItemDto {
    pub slot: usize,
    pub id: i16,
    pub name: String,
    pub qty: i32,
    pub opt: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct WinDtTelemetry {
    pub char_id: i32,
    pub runs: i32,
    pub max_runs: i32,
    pub day_done: bool,
    pub stage: i32,
    pub dt_count_mem: String,
    pub dt_need: String,
    pub dt_spot: String,
    pub dt_ready: bool,
    pub dt_go: bool,
    pub dt_sub_open: String,
    pub dt_open: String,
    pub warn: String,
    pub warn_hint: String,
    pub balls_bag: [i32; 7],
    pub balls_box: [i32; 7],
    pub bag_used: usize,
    pub bag_max: usize,
    pub box_used: usize,
    pub box_max: usize,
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
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub body_items: Vec<BagItemDto>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bag_items: Vec<BagItemDto>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub box_items: Vec<BagItemDto>,
}

pub fn serialize_item_slots(slots: &[Option<ItemSlot>], world: &SharedWorld) -> Vec<BagItemDto> {
    let mut out = Vec::new();
    for (idx, opt_it) in slots.iter().enumerate() {
        let Some(it) = opt_it else { continue };
        let name = world.item_name(it.template_id);
        let opts: Vec<String> = it
            .options
            .iter()
            .map(|o| world.format_item_option(o.id, o.param))
            .filter(|s| !s.is_empty())
            .collect();
        out.push(BagItemDto {
            slot: idx,
            id: it.template_id,
            name: if name.is_empty() {
                format!("Item#{}", it.template_id)
            } else {
                name
            },
            qty: it.quantity.max(1),
            opt: opts.join(" | "),
        });
    }
    out
}

pub fn count_used_slots(slots: &[Option<ItemSlot>]) -> usize {
    slots.iter().filter(|s| s.is_some()).count()
}

pub fn find_capsule_slot(st: &SessionState) -> Option<(i8, i16)> {
    // Prefer infinite VIP capsule 194, fallback normal 193
    for target in [CAP_VIP_TPL, CAP_NORMAL_TPL] {
        for (i, slot) in st.bag.iter().enumerate() {
            if let Some(it) = slot {
                if it.template_id == target && it.quantity > 0 {
                    return Some((i as i8, target));
                }
            }
        }
    }
    None
}

/// Drive `Navigator` toward `target_map` in one call.
pub fn nav_step_to(
    nav: &mut crate::world::xmap::Navigator,
    target_map: u16,
    st: &mut SessionState,
    graph: &crate::world::graph::MapGraph,
    world: &SharedWorld,
    now_ms: i64,
    out: &mut Vec<crate::proto::codec::Packet>,
) {
    if nav.target_map != Some(target_map) {
        nav.goto(target_map, st.map_id);
    }
    out.extend(nav.tick(st, graph, world, now_ms));
}
