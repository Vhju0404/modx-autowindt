//! Doanh Trại, Giao Dịch (`-86`), Kết Hợp Bà Hạt Mít (`-81`), Capsule (`-91`),
//! ItemTime Icon (`-106`) & TextTimer (`65`) packet decoders.
//! Wire layouts verified 1-to-1 against TeaMobi `Controller.java` (`-86`, `-81`, `-91`, `65`)
//! and `Controller.cs` (`-106`).

use std::io;

use crate::proto::codec::Reader;
use crate::state::{ItemOption, SessionState, TextTimerEntry, TradeItemSnap};

pub fn handle_dt_packet(
    cmd: i8,
    rd: &mut Reader<'_>,
    st: &mut SessionState,
    now_ms: i64,
) -> io::Result<()> {
    match cmd {
        -106 => handle_item_time(rd, st, now_ms),
        65 => handle_text_timer(rd, st, now_ms),
        -91 => handle_capsule_list(rd, st, now_ms),
        -86 => handle_trade(rd, st, now_ms),
        -81 => handle_combine(rd, st, now_ms),
        _ => Ok(()),
    }
}

/// `cmd = -106` (`ITEM_TIME`): icon_id (i16), secs (i16).
/// Tracks TĐLT (`4387`), Khiên Năng Lượng (`3784`), Cuồng Nộ / Bổ Huyết / Giáp Xên icons, etc.
fn handle_item_time(rd: &mut Reader<'_>, st: &mut SessionState, now_ms: i64) -> io::Result<()> {
    let icon_id = rd.read_i16()?;
    let secs = rd.read_i16()? as i32;
    if secs <= 0 {
        st.item_times.remove(&icon_id);
    } else {
        st.item_times.insert(icon_id, (secs, now_ms));
    }
    if icon_id == 4387 {
        st.tdlt_item_time_sec = secs.max(0);
        st.tdlt_item_time_at_ms = now_ms;
    }
    Ok(())
}

/// `cmd = 65` (`ITEM_TIME_TEXT`): id (i8), text (utf), secs (i16).
/// Used by TeaMobi servers for Doanh Trại countdown (`"Doanh trại độc nhãn"`).
fn handle_text_timer(rd: &mut Reader<'_>, st: &mut SessionState, now_ms: i64) -> io::Result<()> {
    let id = rd.read_i8()?;
    let text = rd.read_utf()?;
    let secs = rd.read_i16().unwrap_or(0) as i32;
    if secs <= 0 {
        st.text_timers.remove(&id);
    } else {
        if !text.trim().is_empty() {
            st.pending_info_queue.push(text.clone());
        }
        st.text_timers.insert(
            id,
            TextTimerEntry {
                id,
                text,
                secs,
                updated_ms: now_ms,
            },
        );
    }
    Ok(())
}

/// `cmd = -91` (`MAP_SELECT` / Capsule list): count (i8), count * (map_name: utf, planet_name: utf).
fn handle_capsule_list(rd: &mut Reader<'_>, st: &mut SessionState, now_ms: i64) -> io::Result<()> {
    let n = rd.read_i8()?.max(0) as usize;
    let mut maps = Vec::with_capacity(n);
    for _ in 0..n {
        let name = rd.read_utf()?;
        let planet = rd.read_utf()?;
        maps.push((name, planet));
    }
    st.capsule.open = !maps.is_empty();
    st.capsule.maps = maps;
    st.capsule.opened_ms = now_ms;
    Ok(())
}

/// `cmd = -86` (`GIAO_DICH` / Trade):
/// - `0`: incoming invite (`from_id: i32`)
/// - `1`: trade opened (`partner_id: i32`)
/// - `2`: item removed (`bag_index: i8`)
/// - `6`: partner locked (`money: i32`, `count: i8`, `count * Item`)
/// - `7`: trade closed/finished/cancelled
fn handle_trade(rd: &mut Reader<'_>, st: &mut SessionState, now_ms: i64) -> io::Result<()> {
    let act = rd.read_i8()?;
    match act {
        0 => {
            let from_id = rd.read_i32()?;
            st.trade.pending_invite_from = from_id;
            st.trade.pending_invite_ms = now_ms;
        }
        1 => {
            let partner_id = rd.read_i32()?;
            st.trade.open = true;
            st.trade.partner_id = partner_id;
            st.trade.opened_ms = now_ms;
            st.trade.friend_locked = false;
            st.trade.friend_money = 0;
            st.trade.friend_items.clear();
            st.trade.pending_invite_from = 0;
        }
        2 => {
            let _removed_idx = rd.read_i8()?;
        }
        6 => {
            let money = rd.read_i32()?;
            let start = rd.pos();
            let items = match read_trade_items(rd, false) {
                Ok(v) if rd.remaining() == 0 => v,
                _ => {
                    rd.set_pos(start);
                    read_trade_items(rd, true)?
                }
            };
            st.trade.friend_locked = true;
            st.trade.friend_money = money;
            st.trade.friend_items = items;
        }
        7 => {
            st.trade.open = false;
            st.trade.partner_id = 0;
            st.trade.friend_locked = false;
            st.trade.friend_money = 0;
            st.trade.friend_items.clear();
            st.trade.closed_seq = st.trade.closed_seq.wrapping_add(1);
            st.trade.last_close_ms = now_ms;
        }
        _ => {}
    }
    Ok(())
}

/// Decode trade locked items list for both TeaMobi v250 (`readShort` + `readInt` options, `Controller.cs:744,6613-6614`)
/// and legacy 3-byte options (`readUnsignedByte` + `readUnsignedShort`).
fn read_trade_items(rd: &mut Reader<'_>, legacy_opt: bool) -> io::Result<Vec<TradeItemSnap>> {
    let count = rd.read_i8()?.max(0) as usize;
    let mut items = Vec::with_capacity(count);
    for _ in 0..count {
        let tpl_id = rd.read_i16()?;
        let qty = rd.read_i32()?;
        let n_opt = rd.read_u8()? as usize;
        let mut options = Vec::with_capacity(n_opt);
        for _ in 0..n_opt {
            let (oid, param) = if legacy_opt {
                let id = rd.read_u8()? as i16;
                let p = rd.read_u16()? as i32;
                (if id == 255 { -1 } else { id }, p)
            } else {
                (rd.read_i16()?, rd.read_i32()?)
            };
            if oid != -1 {
                options.push(ItemOption { id: oid, param });
            }
        }
        items.push(TradeItemSnap {
            template_id: tpl_id,
            quantity: qty,
            options,
        });
    }
    Ok(items)
}

/// `cmd = -81` (`COMBINE` / Bà Hạt Mít):
/// - `0`: open combine panel (`info1: utf`, `info2: utf`)
/// - `1`: slots acked (`count: i8`, `count * bag_index: i8`)
/// - `2`: success, `3`: fail, `4..8`: special result (with optional icon shorts)
fn handle_combine(rd: &mut Reader<'_>, st: &mut SessionState, now_ms: i64) -> io::Result<()> {
    let act = rd.read_i8()?;
    match act {
        0 => {
            let info1 = rd.read_utf()?;
            let info2 = rd.read_utf()?;
            st.combine.panel_open = true;
            st.combine.info1 = info1;
            st.combine.info2 = info2;
            st.combine.acked_slots.clear();
            st.combine.last_event_ms = now_ms;
        }
        1 => {
            let n = rd.read_i8()?.max(0) as usize;
            let mut slots = Vec::with_capacity(n);
            for _ in 0..n {
                slots.push(rd.read_i8()?);
            }
            st.combine.acked_slots = slots;
            st.combine.last_event_ms = now_ms;
        }
        2 | 4 | 5 | 6 | 7 => {
            if matches!(act, 4 | 5 | 7) && rd.remaining() >= 2 {
                let _ = rd.read_i16();
            } else if act == 6 && rd.remaining() >= 4 {
                let _ = rd.read_i16();
                let _ = rd.read_i16();
            }
            st.combine.result_seq = st.combine.result_seq.wrapping_add(1);
            st.combine.last_success = true;
            st.combine.last_event_ms = now_ms;
        }
        3 | 8 => {
            st.combine.result_seq = st.combine.result_seq.wrapping_add(1);
            st.combine.last_success = false;
            st.combine.last_event_ms = now_ms;
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::codec::Writer;

    #[test]
    fn decodes_trade_invite_open_lock_and_close() {
        let mut st = SessionState::default();
        // Invite from 12345
        let mut w = Writer::with_capacity(16);
        w.write_i8(0);
        w.write_i32(12345);
        let b = w.into_bytes();
        handle_dt_packet(-86, &mut Reader::new(&b), &mut st, 1000).unwrap();
        assert_eq!(st.trade.pending_invite_from, 12345);

        // Open with 12345
        let mut w = Writer::with_capacity(16);
        w.write_i8(1);
        w.write_i32(12345);
        let b = w.into_bytes();
        handle_dt_packet(-86, &mut Reader::new(&b), &mut st, 1100).unwrap();
        assert!(st.trade.open);
        assert_eq!(st.trade.partner_id, 12345);

        // Partner lock: 0 gold, 1 item (tpl=20, qty=7, 1 opt id=102 param=3)
        let mut w = Writer::with_capacity(32);
        w.write_i8(6);
        w.write_i32(0);
        w.write_i8(1);
        w.write_i16(20);
        w.write_i32(7);
        w.write_u8(1);
        w.write_u8(102);
        w.write_i16(3);
        let b = w.into_bytes();
        handle_dt_packet(-86, &mut Reader::new(&b), &mut st, 1500).unwrap();
        assert!(st.trade.friend_locked);
        assert_eq!(st.trade.friend_items.len(), 1);
        assert_eq!(st.trade.friend_items[0].template_id, 20);
        assert_eq!(st.trade.friend_items[0].quantity, 7);
        assert_eq!(st.trade.friend_items[0].options[0].param, 3);

        // Close
        let b = [7u8];
        handle_dt_packet(-86, &mut Reader::new(&b), &mut st, 2000).unwrap();
        assert!(!st.trade.open);
        assert_eq!(st.trade.closed_seq, 1);
    }

    #[test]
    fn decodes_v250_multi_item_gear_pack_trade_lock() {
        let mut st = SessionState::default();
        st.trade.open = true;
        // Real TeaMobi v250 cmd=-86 sub=6: 0 gold, 3 gear items, each with 2 v250 options (i16 id + i32 param)!
        let mut w = Writer::with_capacity(96);
        w.write_i8(6);
        w.write_i32(0);
        w.write_i8(3);
        for &(tpl, hp_param) in &[(555i16, 120_000i32), (556, 80_000), (557, 9_500)] {
            w.write_i16(tpl);
            w.write_i32(1);
            w.write_u8(2);
            w.write_i16(6); // HP +param (v250 2-byte id + 4-byte param)
            w.write_i32(hp_param);
            w.write_i16(107); // Star slots
            w.write_i32(7);
        }
        let b = w.into_bytes();
        handle_dt_packet(-86, &mut Reader::new(&b), &mut st, 3000).unwrap();
        assert!(st.trade.friend_locked, "v250 multi-item trade lock must set friend_locked=true");
        assert_eq!(st.trade.friend_items.len(), 3);
        assert_eq!(st.trade.friend_items[0].template_id, 555);
        assert_eq!(st.trade.friend_items[0].options[0].param, 120_000);
        assert_eq!(st.trade.friend_items[1].template_id, 556);
        assert_eq!(st.trade.friend_items[2].template_id, 557);
        assert_eq!(st.trade.friend_items[2].options[1].id, 107);
        assert_eq!(st.trade.friend_items[2].options[1].param, 7);
    }

    #[test]
    fn decodes_combine_capsule_item_time_and_camp_timer() {
        let mut st = SessionState::default();
        // Shield icon 3784 for 45s
        let mut w = Writer::with_capacity(4);
        w.write_i16(3784);
        w.write_i16(45);
        let b = w.into_bytes();
        handle_dt_packet(-106, &mut Reader::new(&b), &mut st, 1000).unwrap();
        assert!(st.has_energy_shield(10_000));
        assert!(!st.has_energy_shield(50_000));

        // Camp text timer cmd=65
        let mut w = Writer::with_capacity(32);
        w.write_i8(5);
        w.write_utf("Doanh trại độc nhãn");
        w.write_i16(1200);
        let b = w.into_bytes();
        handle_dt_packet(65, &mut Reader::new(&b), &mut st, 1000).unwrap();
        assert_eq!(st.camp_timer_left_secs(11_000), Some(1190));

        // Capsule list cmd=-91
        let mut w = Writer::with_capacity(64);
        w.write_i8(2);
        w.write_utf("Về nhà");
        w.write_utf("Trái đất");
        w.write_utf("Đảo Kame");
        w.write_utf("Trái đất");
        let b = w.into_bytes();
        handle_dt_packet(-91, &mut Reader::new(&b), &mut st, 2000).unwrap();
        assert!(st.capsule.open);
        assert_eq!(st.capsule.maps.len(), 2);
        assert_eq!(st.capsule.maps[1].0, "Đảo Kame");

        // Combine cmd=-81 open + ack + success
        let mut w = Writer::with_capacity(32);
        w.write_i8(0);
        w.write_utf("Nhập Ngọc Rồng");
        w.write_utf("7 viên thành 1");
        let b = w.into_bytes();
        handle_dt_packet(-81, &mut Reader::new(&b), &mut st, 3000).unwrap();
        assert!(st.combine.panel_open);

        let b = [2u8];
        handle_dt_packet(-81, &mut Reader::new(&b), &mut st, 3500).unwrap();
        assert_eq!(st.combine.result_seq, 1);
        assert!(st.combine.last_success);
    }
}
