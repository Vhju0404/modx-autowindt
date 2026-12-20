//! Interactive HUD, Skill Bar, Action Buttons, NPC Menu, and Bag/Box Panel overlays for `nro-viewer.exe`.

use crate::fb::FrameBuffer;
use crate::renderer::{CameraState, TextLabel};
use crate::wire::{fmt_num, ViewerBagItem, ViewerFramePayload};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiAction {
    ToggleBag,
    ToggleBox,
    ClosePanel,
    EatBean,
    TogglePause,
    ToggleFlag,
    ZonePrev,
    ZoneNext,
    UseSkill(i8),
    UseBagItem(i8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActivePanel {
    #[default]
    None,
    Bag,
    Box,
}

#[derive(Debug, Clone, Copy)]
pub struct UiHitRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub action: UiAction,
}

impl UiHitRect {
    pub fn contains(&self, mx: i32, my: i32) -> bool {
        mx >= self.x && mx <= self.x + self.w && my >= self.y && my <= self.y + self.h
    }
}

pub fn draw_hud_and_controls(
    fb: &mut FrameBuffer,
    f: &ViewerFramePayload,
    username: &str,
    eco: &str,
    cam: &mut CameraState,
    labels: &mut Vec<TextLabel>,
) {
    let w = fb.w as i32;
    let h = fb.h as i32;

    // 1. Compact Top-Left HUD Card
    let hud_w = (w - 176).clamp(195, 360);
    let hud_h = 84;
    fb.blend_rect(6, 5, hud_w, hud_h, 0x000B_1220, 215);
    fb.draw_rect_outline(6, 5, hud_w, hud_h, 0x0038_BDF8);

    // HP & KI Bars
    let hp_pct = if f.hp_max > 0 { ((f.hp.max(0) as f64) / (f.hp_max as f64)).clamp(0.0, 1.0) } else { 0.0 };
    let mp_pct = if f.mp_max > 0 { ((f.mp.max(0) as f64) / (f.mp_max as f64)).clamp(0.0, 1.0) } else { 0.0 };
    let bar_w = (hud_w - 16) / 2 - 3;
    fb.fill_rect(12, 10, bar_w, 12, 0x0033_1418);
    fb.fill_rect(12, 10, (bar_w as f64 * hp_pct) as i32, 12, 0x00DC_2626);
    labels.push(TextLabel {
        x: 14, y: 9, w: bar_w - 4, h: 13,
        text: format!("HP {}/{}", fmt_num(f.hp), fmt_num(f.hp_max)),
        color: 0x00FF_FFFF, center: false, bold: true,
    });
    let mp_x = 12 + bar_w + 6;
    fb.fill_rect(mp_x, 10, bar_w, 12, 0x0012_253E);
    fb.fill_rect(mp_x, 10, (bar_w as f64 * mp_pct) as i32, 12, 0x0025_63EB);
    labels.push(TextLabel {
        x: mp_x + 2, y: 9, w: bar_w - 4, h: 13,
        text: format!("KI {}/{}", fmt_num(f.mp), fmt_num(f.mp_max)),
        color: 0x00FF_FFFF, center: false, bold: true,
    });

    let map_title = if f.map_name.is_empty() { format!("Map #{}", f.map_id) } else { f.map_name.clone() };
    let clan_tag = if f.clan_name.is_empty() { String::new() } else { format!(" · [{}]", f.clan_name) };
    labels.push(TextLabel {
        x: 12, y: 25, w: hud_w - 10, h: 14,
        text: format!("{} [M{} K{}] ({},{}){}", map_title, f.map_id, f.zone_id, f.cx, f.cy, clan_tag),
        color: 0x007D_D3FC, center: false, bold: true,
    });

    labels.push(TextLabel {
        x: 12, y: 40, w: hud_w - 10, h: 14,
        text: format!(
            "SM:{} | Vàng:{} | Ngọc:{} | HN:{} | TL:{} | {}",
            fmt_num(f.power), fmt_num(f.gold), f.gem, f.ruby, f.stamina, username
        ),
        color: 0x00FE_F08A, center: false, bold: false,
    });

    let state_tag = if f.paused { "DỪNG" } else { &f.fsm_state };
    let tdlt_tag = if f.has_tdlt_active { format!(" · TĐLT {}p", f.tdlt_minutes) } else { String::new() };
    labels.push(TextLabel {
        x: 12, y: 55, w: hud_w - 10, h: 14,
        text: format!("[{}]{} · {}", state_tag, tdlt_tag, f.status_text),
        color: if f.paused { 0x00FB_923C } else { 0x004A_DE80 },
        center: false, bold: true,
    });

    // Live Lính Canh / Server info line inside HUD
    let note = f
        .last_dialog
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| f.last_info.as_deref().filter(|s| !s.trim().is_empty()))
        .unwrap_or("");
    if !note.is_empty() {
        labels.push(TextLabel {
            x: 12, y: 70, w: hud_w - 10, h: 14,
            text: note.to_string(),
            color: 0x00FD_E68A, center: false, bold: false,
        });
    }

    // 2. Top-Right Interactive Action Buttons Bar (2 rows x 3 cols)
    draw_action_buttons(fb, f, cam, labels);

    // 3. Bottom Skill Bar (clickable 1..6 slots)
    draw_skill_bar(fb, f, cam, labels);

    // 4. Bag or Box Overlay Panel (when user clicks [Túi] / [Rương])
    match cam.active_panel {
        ActivePanel::Bag => draw_item_panel(fb, "HÀNH TRANG (Bấm để dùng)", &f.bag_items, f.bag_max, true, cam, labels),
        ActivePanel::Box => draw_item_panel(fb, "RƯƠNG ĐỒ", &f.box_items, f.box_max, false, cam, labels),
        ActivePanel::None => {}
    }

    // 5. NPC Menu Overlay
    draw_menu_overlay(fb, f, cam, labels);

    // 6. Bottom Status Strip
    fb.blend_rect(0, h - 18, w, 18, 0x0008_0E1A, 225);
    labels.push(TextLabel {
        x: 6, y: h - 16, w: w - 12, h: 14,
        text: format!(
            "Ô kẻ siêu nhẹ [{}] · Click: Đi/NPC · Phím [1-6]: Skill · [B] Túi · [R] Rương · [P] Dừng · [E] Tối đen",
            eco
        ),
        color: 0x0094_A3B8, center: false, bold: false,
    });
}

fn push_btn(
    fb: &mut FrameBuffer,
    cam: &mut CameraState,
    labels: &mut Vec<TextLabel>,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    bg: u32,
    border: u32,
    fg: u32,
    text: String,
    action: UiAction,
) {
    fb.fill_rect(x, y, w, h, bg);
    fb.draw_rect_outline(x, y, w, h, border);
    cam.ui_buttons.push(UiHitRect { x, y, w, h, action });
    labels.push(TextLabel {
        x: x + 2,
        y: y + (h - 13) / 2,
        w: w - 4,
        h: 14,
        text,
        color: fg,
        center: true,
        bold: true,
    });
}

fn draw_action_buttons(
    fb: &mut FrameBuffer,
    f: &ViewerFramePayload,
    cam: &mut CameraState,
    labels: &mut Vec<TextLabel>,
) {
    let w = fb.w as i32;
    let bw = 78;
    let bh = 22;
    let gap = 4;
    let x1 = (w - bw * 2 - gap - 6).max(6);
    let x2 = x1 + bw + gap;
    let y0 = 5;

    let bag_on = cam.active_panel == ActivePanel::Bag;
    let box_on = cam.active_panel == ActivePanel::Box;
    push_btn(
        fb, cam, labels, x1, y0, bw, bh,
        if bag_on { 0x001D_4ED8 } else { 0x0011_1C30 },
        if bag_on { 0x0093_C5FD } else { 0x0038_BDF8 },
        0x00F8_FAFC,
        format!("Túi {}/{}", f.bag_items.len(), f.bag_max.max(20)),
        UiAction::ToggleBag,
    );
    push_btn(
        fb, cam, labels, x2, y0, bw, bh,
        if box_on { 0x001D_4ED8 } else { 0x0011_1C30 },
        if box_on { 0x0093_C5FD } else { 0x0064_748B },
        0x00F8_FAFC,
        format!("Rương {}/{}", f.box_items.len(), f.box_max.max(20)),
        UiAction::ToggleBox,
    );

    let y1 = y0 + bh + gap;
    push_btn(
        fb, cam, labels, x1, y1, bw, bh,
        0x0014_532D, 0x004A_DE80, 0x00DC_FCE7,
        format!("Đậu ({})", f.beans),
        UiAction::EatBean,
    );
    push_btn(
        fb, cam, labels, x2, y1, bw, bh,
        if f.paused { 0x009A_3412 } else { 0x001E_293B },
        if f.paused { 0x00FB_923C } else { 0x0047_5569 },
        0x00FF_FFFF,
        if f.paused { "▶ Chạy".into() } else { "⏸ Dừng".into() },
        UiAction::TogglePause,
    );

    let y2 = y1 + bh + gap;
    let half = (bw - 2) / 2;
    push_btn(
        fb, cam, labels, x1, y2, half, bh,
        0x001E_293B, 0x0047_5569, 0x00E2_E8F0,
        "K-".into(),
        UiAction::ZonePrev,
    );
    push_btn(
        fb, cam, labels, x1 + half + 2, y2, half, bh,
        0x001E_293B, 0x0047_5569, 0x00E2_E8F0,
        "K+".into(),
        UiAction::ZoneNext,
    );
    let flag_on = f.c_flag == 8;
    push_btn(
        fb, cam, labels, x2, y2, bw, bh,
        if flag_on { 0x007F_1D1D } else { 0x001E_293B },
        if flag_on { 0x00F8_7171 } else { 0x0047_5569 },
        0x00F8_FAFC,
        if flag_on { "Cờ Đen ON".into() } else { "Cờ Đen".into() },
        UiAction::ToggleFlag,
    );
}

fn short_skill_name(name: &str, tpl_id: i8) -> String {
    match tpl_id {
        0 => "Đấm Dragon".into(),
        1 => "Kamejoko".into(),
        2 => "Đấm Demon".into(),
        3 => "Masenko".into(),
        4 => "Galick".into(),
        5 => "Antomic".into(),
        6 => "TDHS".into(),
        7 => "Trị thương".into(),
        8 => "TTNL".into(),
        13 => "Biến Khỉ".into(),
        14 => "Tự Phát Nổ".into(),
        19 => "Khiên NL".into(),
        23 => "Trói".into(),
        _ => name.chars().take(10).collect(),
    }
}

fn draw_skill_bar(
    fb: &mut FrameBuffer,
    f: &ViewerFramePayload,
    cam: &mut CameraState,
    labels: &mut Vec<TextLabel>,
) {
    if f.skill_slots.is_empty() {
        return;
    }
    let w = fb.w as i32;
    let h = fb.h as i32;
    let count = f.skill_slots.len().min(6) as i32;
    let slot_w = ((w - 20) / count - 4).clamp(64, 88);
    let slot_h = 34;
    let total_w = count * slot_w + (count - 1) * 4;
    let sx0 = (w - total_w) / 2;
    let sy = h - 18 - slot_h - 4;

    for (idx, sk) in f.skill_slots.iter().take(6).enumerate() {
        let sx = sx0 + idx as i32 * (slot_w + 4);
        let on_cd = sk.cd_left_ms > 200;
        let bg = if sk.active {
            0x001E_3A8A
        } else if on_cd {
            0x001F_1626
        } else {
            0x000F_172A
        };
        let border = if sk.active {
            0x00FA_CC15
        } else if on_cd {
            0x0064_748B
        } else {
            0x0038_BDF8
        };
        fb.blend_rect(sx, sy, slot_w, slot_h, bg, 225);
        fb.draw_rect_outline(sx, sy, slot_w, slot_h, border);
        cam.ui_buttons.push(UiHitRect {
            x: sx,
            y: sy,
            w: slot_w,
            h: slot_h,
            action: UiAction::UseSkill(sk.tpl_id),
        });
        labels.push(TextLabel {
            x: sx + 3,
            y: sy + 2,
            w: slot_w - 6,
            h: 14,
            text: format!("[{}] {}", idx + 1, short_skill_name(&sk.name, sk.tpl_id)),
            color: if sk.active { 0x00FD_E047 } else { 0x00F8_FAFC },
            center: true,
            bold: true,
        });
        let sub_txt = if on_cd {
            format!("CD {}s", (sk.cd_left_ms + 999) / 1000)
        } else {
            format!("Lv.{}", sk.point)
        };
        labels.push(TextLabel {
            x: sx + 3,
            y: sy + 18,
            w: slot_w - 6,
            h: 13,
            text: sub_txt,
            color: if on_cd { 0x00FB_7185 } else { 0x0086_EFAC },
            center: true,
            bold: false,
        });
    }
}

fn draw_item_panel(
    fb: &mut FrameBuffer,
    title: &str,
    items: &[ViewerBagItem],
    max_slots: usize,
    clickable_use: bool,
    cam: &mut CameraState,
    labels: &mut Vec<TextLabel>,
) {
    let w = fb.w as i32;
    let h = fb.h as i32;
    let pw = (w - 24).clamp(240, 440);
    let ph = (h - 150).clamp(110, 220);
    let px = (w - pw) / 2;
    let py = 94;

    fb.blend_rect(px, py, pw, ph, 0x000A_1020, 238);
    fb.draw_rect_outline(px, py, pw, ph, 0x0038_BDF8);
    labels.push(TextLabel {
        x: px + 8,
        y: py + 5,
        w: pw - 66,
        h: 16,
        text: format!("{} ({}/{})", title, items.len(), max_slots.max(20)),
        color: 0x007D_D3FC,
        center: false,
        bold: true,
    });
    push_btn(
        fb, cam, labels, px + pw - 52, py + 3, 46, 18,
        0x007F_1D1D, 0x00F8_7171, 0x00FF_FFFF,
        "Đóng".into(),
        UiAction::ClosePanel,
    );

    if items.is_empty() {
        labels.push(TextLabel {
            x: px + 10,
            y: py + 36,
            w: pw - 20,
            h: 16,
            text: "(Trống)".into(),
            color: 0x0094_A3B8,
            center: true,
            bold: false,
        });
        return;
    }

    let cols = if pw >= 360 { 2 } else { 1 };
    let cell_w = (pw - 16 - (cols - 1) * 4) / cols;
    let cell_h = 20;
    let max_rows = ((ph - 30) / (cell_h + 2)).max(1);
    let max_items = (cols * max_rows) as usize;

    for (i, it) in items.iter().take(max_items).enumerate() {
        let col = (i as i32) % cols;
        let row = (i as i32) / cols;
        let cx = px + 8 + col * (cell_w + 4);
        let cy = py + 26 + row * (cell_h + 2);
        let is_ball = (14..=20).contains(&it.tpl);
        let is_util = matches!(it.tpl, 193 | 194 | 521 | 1523 | 1524 | 211 | 212 | 13 | 60..=64 | 352 | 523 | 595);
        let bg = if is_ball {
            0x0043_1407
        } else if is_util {
            0x000F_293A
        } else {
            0x0016_2033
        };
        let fg = if is_ball {
            0x00FD_BA74
        } else if is_util {
            0x0086_EFAC
        } else {
            0x00E2_E8F0
        };
        fb.fill_rect(cx, cy, cell_w, cell_h, bg);
        fb.draw_rect_outline(cx, cy, cell_w, cell_h, 0x0033_4155);
        if clickable_use {
            cam.ui_buttons.push(UiHitRect {
                x: cx,
                y: cy,
                w: cell_w,
                h: cell_h,
                action: UiAction::UseBagItem(it.index),
            });
        }
        let lbl = if it.name.is_empty() {
            format!("#{} x{}", it.tpl, it.qty)
        } else {
            format!("{} x{}", it.name, it.qty)
        };
        labels.push(TextLabel {
            x: cx + 5,
            y: cy + 3,
            w: cell_w - 10,
            h: 14,
            text: lbl,
            color: fg,
            center: false,
            bold: is_ball || is_util,
        });
    }
}

fn draw_menu_overlay(
    fb: &mut FrameBuffer,
    f: &ViewerFramePayload,
    cam: &mut CameraState,
    labels: &mut Vec<TextLabel>,
) {
    if f.menu_options.is_empty() {
        return;
    }
    let w = fb.w as i32;
    let h = fb.h as i32;
    let mw = 210.min(w - 24);
    let item_h = 22;
    let total_h = (f.menu_options.len() as i32 * item_h + 26).min(h - 150);
    let mx = w - mw - 10;
    let my = (h - total_h - 60).max(94);

    fb.blend_rect(mx, my, mw, total_h, 0x000F_172A, 232);
    fb.draw_rect_outline(mx, my, mw, total_h, 0x00FA_CC15);
    labels.push(TextLabel {
        x: mx + 6,
        y: my + 4,
        w: mw - 12,
        h: 14,
        text: format!("Menu NPC #{} (Click / 1-9)", f.menu_npc_id),
        color: 0x00FD_E047,
        center: true,
        bold: true,
    });

    for (idx, opt) in f.menu_options.iter().enumerate() {
        let ry = my + 22 + idx as i32 * item_h;
        if ry + item_h > my + total_h {
            break;
        }
        fb.fill_rect(mx + 6, ry, mw - 12, item_h - 3, 0x001E_293B);
        fb.draw_rect_outline(mx + 6, ry, mw - 12, item_h - 3, 0x0047_5569);
        cam.menu_rects.push((mx + 6, ry, mw - 12, item_h - 3, idx));
        labels.push(TextLabel {
            x: mx + 10,
            y: ry + 2,
            w: mw - 20,
            h: 15,
            text: format!("{}. {}", idx + 1, opt),
            color: 0x00F8_FAFC,
            center: false,
            bold: false,
        });
    }
}
