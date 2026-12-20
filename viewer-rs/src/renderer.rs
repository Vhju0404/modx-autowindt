//! Ultra-lightweight Pure Rust 32-bit BGRX Grid-Map 2D NRO Game Renderer (`ô kẻ` zero-lag mode).
//! Replaces heavy `.cpx` parallax/tile sprites with clean grid ground blocks, colored entities,
//! portals, NPCs, ground items, mobs/bosses with HP bars, attack beams, floating damage, and full interactive HUD.

use std::time::Instant;

use crate::assets::AssetCache;
pub use crate::fb::FrameBuffer;
use crate::renderer_ui::{draw_hud_and_controls, ActivePanel, UiHitRect};
use crate::wire::{fmt_num, ViewerModel};

#[derive(Debug, Clone)]
pub struct TextLabel {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub text: String,
    /// `0x00RRGGBB`
    pub color: u32,
    pub center: bool,
    pub bold: bool,
}

#[derive(Debug, Clone, Default)]
pub struct CameraState {
    pub cam_x: i32,
    pub cam_y: i32,
    pub menu_rects: Vec<(i32, i32, i32, i32, usize)>,
    pub ui_buttons: Vec<UiHitRect>,
    pub active_panel: ActivePanel,
}

pub fn render_viewer(
    fb: &mut FrameBuffer,
    model: &ViewerModel,
    _assets: &mut AssetCache,
    cam: &mut CameraState,
) -> Vec<TextLabel> {
    let mut labels = Vec::with_capacity(96);
    cam.menu_rects.clear();
    cam.ui_buttons.clear();
    let w = fb.w as i32;
    let h = fb.h as i32;

    let Some(f) = model.frame.as_ref() else {
        fb.fill_vgradient(0x000B_1A30, 0x000A_0F1A);
        let msg = if model.connected {
            "Đã kết nối QLTK Hub — Đang chờ dữ liệu bản đồ..."
        } else {
            "Đang kết nối tới QLTK Hub (Full Rust Grid Viewer)..."
        };
        labels.push(TextLabel {
            x: 12,
            y: h / 2 - 14,
            w: w - 24,
            h: 28,
            text: msg.to_string(),
            color: 0x0093_C5FD,
            center: true,
            bold: true,
        });
        return labels;
    };

    let eco = model
        .eco_override
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or(f.eco_mode.as_str());

    // Ultra-light Blackout eco mode (still keeps HUD + interactive buttons usable)
    if eco.eq_ignore_ascii_case("blackout") {
        fb.clear(0x0006_0911);
        draw_hud_and_controls(fb, f, &model.username, eco, cam, &mut labels);
        return labels;
    }

    let world_w = (model.tmw as i32 * 24).max(w);
    let world_h = (model.tmh as i32 * 24).max(h);
    cam.cam_x = (f.cx as i32 - w / 2).clamp(0, (world_w - w).max(0));
    cam.cam_y = (f.cy as i32 - h * 55 / 100).clamp(0, (world_h - h).max(0));

    // 1. Clean Dark Sky + Subtle 24px Grid (Zero heavy textures, zero lag!)
    let in_camp = (53..=62).contains(&f.map_id);
    let sky_col = if in_camp { 0x0018_1224 } else { 0x000B_1A30 };
    let grid_sky = if in_camp { 0x0023_1B33 } else { 0x0012_2540 };
    let tile_fill = if in_camp { 0x003B_2E52 } else { 0x0028_4A3B };
    let tile_edge = if in_camp { 0x002A_1F3D } else { 0x001C_362B };
    let tile_top = if in_camp { 0x006D_5394 } else { 0x003D_7A5E };

    fb.clear(sky_col);
    let mut gx = -(cam.cam_x % 24);
    while gx < w {
        fb.fill_rect(gx, 0, 1, h, grid_sky);
        gx += 24;
    }
    let mut gy = -(cam.cam_y % 24);
    while gy < h {
        fb.fill_rect(0, gy, w, 1, grid_sky);
        gy += 24;
    }

    // 2. Grid Ground Blocks (`ô kẻ`)
    if model.tmw > 0 && model.tmh > 0 && model.tiles.len() >= (model.tmw as usize * model.tmh as usize) {
        let tmw = model.tmw as i32;
        let tmh = model.tmh as i32;
        let c0 = (cam.cam_x / 24).max(0);
        let c1 = ((cam.cam_x + w) / 24 + 1).min(tmw);
        let r0 = (cam.cam_y / 24).max(0);
        let r1 = ((cam.cam_y + h) / 24 + 1).min(tmh);
        for r in r0..r1 {
            let sy = r * 24 - cam.cam_y;
            for c in c0..c1 {
                let tv = model.tiles[(r * tmw + c) as usize];
                if tv != 0 {
                    let sx = c * 24 - cam.cam_x;
                    fb.fill_rect(sx, sy, 24, 24, tile_fill);
                    fb.draw_rect_outline(sx, sy, 24, 24, tile_edge);
                    if r == 0 || model.tiles[((r - 1) * tmw + c) as usize] == 0 {
                        fb.fill_rect(sx, sy, 24, 2, tile_top);
                    }
                }
            }
        }
    } else {
        let fy = (f.cy as i32 + 4 - cam.cam_y).clamp(90, h - 56);
        fb.fill_rect(0, fy, w, h - fy, tile_fill);
        fb.fill_rect(0, fy, w, 2, tile_top);
    }

    // 3. Waypoints / Portals
    for wp in &model.waypoints {
        let sx = ((wp.min_x as i32 + wp.max_x as i32) / 2) - cam.cam_x;
        let sy = wp.max_y as i32 - cam.cam_y;
        if sx < -40 || sx > w + 40 {
            continue;
        }
        fb.blend_rect(sx - 10, sy - 42, 20, 42, 0x0038_BDF8, 110);
        fb.draw_rect_outline(sx - 10, sy - 42, 20, 42, 0x007D_D3FC);
        if !wp.name.is_empty() {
            labels.push(TextLabel {
                x: sx - 52, y: sy - 56, w: 104, h: 14,
                text: wp.name.clone(), color: 0x007D_D3FC, center: true, bold: false,
            });
        }
    }

    // 4. NPCs (clean gold blocks like screenshot)
    for npc in &f.npcs {
        let sx = npc.x as i32 - cam.cam_x;
        let sy = npc.y as i32 - cam.cam_y;
        if sx < -40 || sx > w + 40 || sy < -40 || sy > h + 40 {
            continue;
        }
        fb.fill_rect(sx - 9, sy - 28, 18, 28, 0x00FA_CC15);
        fb.draw_rect_outline(sx - 9, sy - 28, 18, 28, 0x00FE_F08A);
        labels.push(TextLabel {
            x: sx - 55, y: sy - 44, w: 110, h: 14,
            text: npc.name.clone(), color: 0x00FE_F08A, center: true, bold: true,
        });
    }

    // 5. Ground Loot Items (Dragon Balls orange, others gold)
    for it in &f.items {
        let sx = it.x as i32 - cam.cam_x;
        let sy = it.y as i32 - cam.cam_y;
        if sx < -20 || sx > w + 20 || sy < -20 || sy > h + 20 {
            continue;
        }
        let is_ball = (14..=20).contains(&it.tpl);
        let col = if is_ball { 0x00FB_923C } else { 0x00FD_E047 };
        fb.fill_circle(sx, sy - 6, if is_ball { 7 } else { 4 }, col, 255);
        let txt = if is_ball { format!("{}★", it.tpl - 13) } else { it.name.clone() };
        if !txt.is_empty() {
            labels.push(TextLabel {
                x: sx - 45, y: sy - 24, w: 90, h: 13,
                text: txt, color: if is_ball { 0x00FE_D7AA } else { 0x00FD_E047 }, center: true, bold: is_ball,
            });
        }
    }

    // 6. Mobs
    let mut locked_mob_pos: Option<(i32, i32)> = None;
    for m in &f.mobs {
        let sx = m.x as i32 - cam.cam_x;
        let sy = m.y as i32 - cam.cam_y;
        if sx < -50 || sx > w + 50 || sy < -50 || sy > h + 50 {
            continue;
        }
        let alive = !m.is_die && m.status != 0 && m.status != 1 && m.hp > 0;
        let is_target = f.target_mob_id == Some(m.id);
        if is_target {
            locked_mob_pos = Some((sx, sy - 14));
        }
        if !alive {
            fb.fill_rect(sx - 8, sy - 4, 16, 4, 0x0047_5569);
            continue;
        }
        let body_col = if m.tpl == 22 {
            0x00F9_7316 // Bulon
        } else if m.is_boss {
            0x00C0_26D3
        } else if m.fly {
            0x000E_A5E9
        } else {
            0x00EF_4444
        };
        fb.fill_rect(sx - 10, sy - 22, 20, 22, body_col);
        fb.draw_rect_outline(sx - 10, sy - 22, 20, 22, if is_target { 0x00FA_CC15 } else { 0x001E_293B });
        let bw = 30;
        let bx = sx - bw / 2;
        let by = sy - 29;
        fb.fill_rect(bx, by, bw, 4, 0x0011_1827);
        let pct = if m.max_hp > 0 { ((m.hp.max(0) as f64) / (m.max_hp as f64)).clamp(0.0, 1.0) } else { 1.0 };
        let fw = (bw as f64 * pct).round() as i32;
        if fw > 0 {
            fb.fill_rect(bx, by, fw, 4, if pct > 0.4 { 0x0022_C55E } else { 0x00EF_4444 });
        }
        labels.push(TextLabel {
            x: sx - 52, y: by - 14, w: 104, h: 13,
            text: format!("{} {}", m.name, fmt_num(m.hp)),
            color: if is_target { 0x00FD_E047 } else { 0x00F8_FAFC },
            center: true, bold: is_target || m.is_boss,
        });
    }

    // 7. Other Players & Camp Bosses (`id < 0`)
    for o in &f.others {
        if o.is_die {
            continue;
        }
        let sx = o.x as i32 - cam.cam_x;
        let sy = o.y as i32 - cam.cam_y;
        if sx < -40 || sx > w + 40 || sy < -40 || sy > h + 40 {
            continue;
        }
        let is_boss = o.id < 0;
        let col = if is_boss { 0x00D9_46EF } else { 0x0060_A5FA };
        fb.fill_rect(sx - 9, sy - 30, 18, 30, col);
        fb.draw_rect_outline(sx - 9, sy - 30, 18, 30, if is_boss { 0x00F5_D0FE } else { 0x001E_3A5F });
        if o.max_hp > 0 {
            let bw = 34;
            let bx = sx - bw / 2;
            let by = sy - 36;
            fb.fill_rect(bx, by, bw, 4, 0x0011_1827);
            let pct = ((o.hp.max(0) as f64) / (o.max_hp as f64)).clamp(0.0, 1.0);
            fb.fill_rect(bx, by, (bw as f64 * pct).round() as i32, 4, if is_boss { 0x00E8_79F9 } else { 0x0038_BDF8 });
        }
        labels.push(TextLabel {
            x: sx - 58, y: sy - 50, w: 116, h: 13,
            text: if is_boss { format!("{} ({})", o.name, fmt_num(o.hp)) } else { o.name.clone() },
            color: if is_boss { 0x00F5_D0FE } else { 0x00BF_DBFE },
            center: true, bold: is_boss,
        });
    }

    // 8. My Character + Attack Beam
    let my_sx = f.cx as i32 - cam.cam_x;
    let my_sy = f.cy as i32 - cam.cam_y;
    let attacking = f.last_attack_ms > 0 && (f.now_ms - f.last_attack_ms).abs() < 420;
    if attacking {
        if let Some((tx, ty)) = locked_mob_pos {
            let beam_col = match f.gender {
                0 => 0x0038_BDF8,
                1 => 0x00FD_E047,
                _ => 0x00F4_72B6,
            };
            fb.draw_line(my_sx, my_sy - 16, tx, ty, beam_col, 4);
            fb.draw_line(my_sx, my_sy - 16, tx, ty, 0x00FF_FFFF, 2);
        }
    }
    let me_col = if f.is_die { 0x0064_748B } else { 0x0022_C55E };
    fb.fill_rect(my_sx - 9, my_sy - 32, 18, 32, me_col);
    fb.draw_rect_outline(my_sx - 9, my_sy - 32, 18, 32, 0x00FF_FFFF);
    let name_display = if f.char_name.is_empty() { model.username.clone() } else { f.char_name.clone() };
    let flag_tag = if f.c_flag == 8 { " [Cờ]" } else { "" };
    labels.push(TextLabel {
        x: my_sx - 70, y: my_sy - 48, w: 140, h: 14,
        text: format!("{}{}", name_display, flag_tag),
        color: 0x0086_EFAC, center: true, bold: true,
    });

    // 9. Floating Damage Popups
    let now = Instant::now();
    for d in &model.dmg_floats {
        let age_ms = now.duration_since(d.created_at).as_millis() as i32;
        let lift = (age_ms * 26) / 950;
        let sx = d.x as i32 - cam.cam_x;
        let sy = d.y as i32 - cam.cam_y - lift;
        labels.push(TextLabel {
            x: sx - 40, y: sy, w: 80, h: 15,
            text: d.text.clone(), color: d.color, center: true, bold: true,
        });
    }

    // 10. Interactive HUD + Action Buttons + Skill Bar + Bag/Box + NPC Menu
    draw_hud_and_controls(fb, f, &model.username, eco, cam, &mut labels);
    labels
}
