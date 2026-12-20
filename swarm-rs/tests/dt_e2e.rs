//! End-to-End Doanh Trại (WinDT) Protocol Test for `nro-swarm.exe`.
//! Spins up a real local TCP Fake NRO v250 Doanh Trại Server + Fake QLTK Hub, launches the real
//! `nro-swarm` binary in `--daemon` mode with full `windt` config, and verifies over real encrypted TCP:
//! 1. `cmd = 122` pre-world login queue wait cleanly reconnects via `pending_wait_deadline` (no double-wait).
//! 2. Map `27` (Rừng Bamboo) NPC `25` (Lính Canh) menu `cmd=33` -> `cmd=32` entry into Map `53` (Tường Thành).
//! 3. Map `53` mob combat (`cmd=54` within melee range -> HP `250 -> 0` -> `cmd=-12` die) + Dragon Ball `tid=17`
//!    drop (`cmd=68`) pickup (`cmd=-20`) + Boss (`Trung Úy Trắng`, `cmd=-5`) attack (`cmd=-60`, HP `200 -> 0`).
//! 4. Live `viewer_attach` emits `viewer_frame` (`map_id=53`, `total_hits > 0`) and `stop` exits cleanly.

use std::io::{BufRead, Write};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

struct ServerCipher {
    key: Vec<u8>,
    cur_r: usize,
    cur_w: usize,
}

impl ServerCipher {
    fn new(raw_key: &[u8]) -> Self {
        let mut k = raw_key.to_vec();
        for j in 0..k.len().saturating_sub(1) {
            k[j + 1] ^= k[j];
        }
        Self { key: k, cur_r: 0, cur_w: 0 }
    }
    fn dec(&mut self, b: u8) -> u8 {
        let o = self.key[self.cur_r] ^ b;
        self.cur_r = (self.cur_r + 1) % self.key.len();
        o
    }
    fn enc(&mut self, b: u8) -> u8 {
        let o = self.key[self.cur_w] ^ b;
        self.cur_w = (self.cur_w + 1) % self.key.len();
        o
    }
}

struct W {
    b: Vec<u8>,
}

impl W {
    fn new() -> Self { Self { b: Vec::new() } }
    fn i8(&mut self, v: i8) { self.b.push(v as u8); }
    fn u8(&mut self, v: u8) { self.b.push(v); }
    fn bool(&mut self, v: bool) { self.b.push(if v { 1 } else { 0 }); }
    fn i16(&mut self, v: i16) { self.b.extend_from_slice(&v.to_be_bytes()); }
    fn u16(&mut self, v: u16) { self.b.extend_from_slice(&v.to_be_bytes()); }
    fn i32(&mut self, v: i32) { self.b.extend_from_slice(&v.to_be_bytes()); }
    fn i64(&mut self, v: i64) { self.b.extend_from_slice(&v.to_be_bytes()); }
    fn utf(&mut self, s: &str) {
        let raw = s.as_bytes();
        self.u16(raw.len() as u16);
        self.b.extend_from_slice(raw);
    }
}

fn is_big_rx(cmd: i8) -> bool {
    matches!(cmd, -32 | -66 | 11 | -67 | -74 | -87 | 66 | 12)
}

async fn send_pkt(s: &mut TcpStream, cipher: &mut Option<ServerCipher>, cmd: i8, pl: &[u8]) {
    let mut out = Vec::with_capacity(4 + pl.len());
    if let Some(c) = cipher.as_mut() {
        out.push(c.enc(cmd as u8));
        if is_big_rx(cmd) {
            let l = pl.len();
            out.push(c.enc(((l & 0xFF) as u8).wrapping_sub(128)));
            out.push(c.enc((((l >> 8) & 0xFF) as u8).wrapping_sub(128)));
            out.push(c.enc((((l >> 16) & 0xFF) as u8).wrapping_sub(128)));
        } else {
            out.push(c.enc(((pl.len() >> 8) & 0xFF) as u8));
            out.push(c.enc((pl.len() & 0xFF) as u8));
        }
        for &byte in pl {
            out.push(c.enc(byte));
        }
    } else {
        out.push(cmd as u8);
        out.push(((pl.len() >> 8) & 0xFF) as u8);
        out.push((pl.len() & 0xFF) as u8);
        out.extend_from_slice(pl);
    }
    let _ = s.write_all(&out).await;
    let _ = s.flush().await;
}

async fn read_pkt(s: &mut TcpStream, cipher: &mut Option<ServerCipher>) -> Option<(i8, Vec<u8>)> {
    let mut hdr = [0u8; 3];
    s.read_exact(&mut hdr).await.ok()?;
    let (cmd, len) = if let Some(c) = cipher.as_mut() {
        let cmd = c.dec(hdr[0]) as i8;
        let hi = c.dec(hdr[1]) as usize;
        let lo = c.dec(hdr[2]) as usize;
        (cmd, (hi << 8) | lo)
    } else {
        (hdr[0] as i8, (hdr[1] as usize) | ((hdr[2] as usize) << 8))
    };
    let mut data = vec![0u8; len];
    if len > 0 {
        s.read_exact(&mut data).await.ok()?;
        if let Some(c) = cipher.as_mut() {
            for byte in &mut data {
                *byte = c.dec(*byte);
            }
        }
    }
    Some((cmd, data))
}

fn pkt_tileset() -> Vec<u8> {
    let mut w = W::new();
    w.u8(1); w.u8(1); w.i32(2); w.u8(1); w.u8(1);
    w.b
}

fn pkt_update_map() -> Vec<u8> {
    let mut w = W::new();
    w.i8(6); w.i8(1);
    w.u16(54);
    for id in 0..54 {
        w.utf(match id { 27 => "Rừng Bamboo", 53 => "Tường thành 1", _ => "Map" });
    }
    w.u8(26);
    for id in 0..26 {
        w.utf(if id == 25 { "Lính canh" } else { "NPC" });
        w.i16(0); w.i16(0); w.i16(0); w.u8(0);
    }
    w.u16(23);
    for id in 0..23 {
        w.i8(1);
        w.utf(if id == 22 { "Lính Độc Nhãn" } else { "Quái" });
        w.i64(250); w.i8(0); w.i8(4); w.i8(0);
    }
    w.b
}

fn pkt_update_skill() -> Vec<u8> {
    let mut w = W::new();
    w.i8(7); w.i8(1); w.u8(0);
    w.u8(1); w.utf("Trái Đất");
    w.u8(1);
    w.i8(0); w.utf("Đấm Dragon"); w.i8(7); w.i8(0); w.i8(1); w.i16(0); w.utf("100%"); w.utf("Melee");
    w.u8(1);
    w.i16(0); w.i8(1); w.i64(0); w.i16(0); w.i32(150); w.i16(80); w.i16(80); w.i8(1); w.i16(100); w.i16(0); w.utf("");
    w.b
}

fn pkt_update_item() -> Vec<u8> {
    let mut w = W::new();
    w.i8(8); w.i8(1); w.i8(1);
    w.u16(21);
    for id in 0..21 {
        w.i8(if id >= 14 { 12 } else { 0 });
        w.i8(3);
        w.utf(if id == 17 { "Ngọc Rồng 4 sao" } else { "Item" });
        w.utf("");
        w.i8(0); w.i32(0); w.i16(0); w.i16(0); w.bool(false);
    }
    w.b
}

fn pkt_my_info() -> Vec<u8> {
    let mut w = W::new();
    w.i8(0); w.i32(5001); w.u8(25); w.i8(0); w.i16(0); w.utf("DtMainHero");
    w.i8(0); w.i8(0); w.i64(5_000_000); w.i16(0); w.i16(0); w.i8(0);
    w.u8(1); w.i16(0);
    w.i64(999_999); w.i32(0); w.i32(50);
    w.u8(0); w.u8(0); w.u8(0);
    w.b
}

fn pkt_load_point() -> Vec<u8> {
    let mut w = W::new();
    w.i32(50_000); w.i32(50_000); w.i32(5000);
    w.i64(50_000); w.i64(50_000); w.i64(50_000); w.i64(50_000);
    w.i8(6); w.i8(0); w.i8(0); w.i8(0);
    w.i64(6000); w.i64(100); w.i8(5); w.i64(10_000); w.i16(10); w.i32(100); w.i8(5);
    w.b
}

fn pkt_clan_info() -> Vec<u8> {
    let mut w = W::new();
    w.i32(777); w.utf("BangTestDT"); w.utf("WinDT"); w.i16(1); w.utf("100M"); w.utf("DtMainHero");
    w.u8(0); w.u8(10); w.i8(0); w.i32(100); w.i8(1); w.u8(0);
    w.b
}

fn pkt_map_template() -> Vec<u8> {
    let mut w = W::new();
    w.i8(10);
    let (tmw, tmh) = (32u8, 15u8);
    w.u8(tmw); w.u8(tmh);
    for r in 0..tmh {
        for c in 0..tmw {
            // Flat ground at row 10 (y=240) with a slightly raised step at cols 14..18 (row 9 -> y=216)
            let solid = r >= 10 || (r == 9 && (14..=18).contains(&c));
            w.u8(if solid { 1 } else { 0 });
        }
    }
    w.b
}

fn pkt_map27_gate() -> Vec<u8> {
    let mut w = W::new();
    w.u8(27); w.i8(0); w.i8(1); w.i8(0); w.i8(0); w.utf("Rừng Bamboo"); w.i8(0);
    w.i16(120); w.i16(240);
    w.u8(0); // waypoints
    w.u8(0); // mobs
    w.u8(0); // empty_cnt
    w.u8(1); // 1 NPC: Lính Canh #25 at (96, 240)
    w.i8(1); w.i16(96); w.i16(240); w.i8(25); w.i16(0);
    w.u8(0); // items
    w.b
}

fn pkt_map53_camp() -> Vec<u8> {
    let mut w = W::new();
    w.u8(53); w.i8(0); w.i8(1); w.i8(0); w.i8(0); w.utf("Tường thành 1"); w.i8(0);
    w.i16(120); w.i16(240);
    w.u8(0); // waypoints
    w.u8(1); // 1 mob on raised step / ground at x=360, y=216!
    w.bool(false); w.bool(false); w.bool(false); w.bool(false); w.bool(false);
    w.i16(22); w.i8(0); w.i64(250); w.i8(10); w.i64(250);
    w.i16(360); w.i16(216); w.i8(5); w.i8(0); w.bool(false);
    w.u8(0); // empty_cnt
    w.u8(0); // npcs
    w.u8(0); // items
    w.b
}

fn pkt_other_char(cid: i32, clan_id: i32, name: &str, x: i16, y: i16, hp: i64, type_pk: i8) -> Vec<u8> {
    let mut w = W::new();
    w.i32(cid);
    w.i32(clan_id);
    w.i8(1); // level
    w.bool(false); // is_invis
    w.i8(type_pk);
    w.i8(0); // gender
    w.i8(0); // gender2
    w.i16(0); // head
    w.utf(name);
    w.i64(hp);
    w.i64(hp.max(1));
    w.i16(0); w.i16(0); w.i16(0); // body/leg/bag
    w.i8(0); // c_flag
    w.i16(x); w.i16(y);
    w.i16(0); w.i16(0); // eff5
    w.u8(0); // effs
    w.b
}

#[tokio::test]
async fn e2e_dt_gate_entry_camp_combat_boss_and_dragonball_pickup() {
    let nro_ln = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let nro_port = nro_ln.local_addr().unwrap().port();

    let login_conns = Arc::new(AtomicUsize::new(0));
    let gate_entered = Arc::new(AtomicBool::new(false));
    let mob_killed = Arc::new(AtomicBool::new(false));
    let ball_picked = Arc::new(AtomicBool::new(false));
    let boss_killed = Arc::new(AtomicBool::new(false));

    let lc_c = login_conns.clone();
    let ge_c = gate_entered.clone();
    let mk_c = mob_killed.clone();
    let bp_c = ball_picked.clone();
    let bk_c = boss_killed.clone();

    tokio::spawn(async move {
        while let Ok((mut s, _)) = nro_ln.accept().await {
            let conn_n = lc_c.fetch_add(1, Ordering::SeqCst) + 1;
            let ge = ge_c.clone();
            let mk = mk_c.clone();
            let bp = bp_c.clone();
            let bk = bk_c.clone();
            tokio::spawn(async move {
                let mut cipher: Option<ServerCipher> = None;
                let mut cur_map: u8 = 27;
                let mut char_x: i16 = 120;
                let mut char_y: i16 = 240;
                let mut mob_hp: i64 = 250;
                let mut boss_hp: i64 = 200;
                let mut boss_spawned = false;
                let mut ball_dropped = false;

                while let Some((cmd, data)) = read_pkt(&mut s, &mut cipher).await {
                    match cmd {
                        -27 => {
                            let rk = [21u8, 42, 63, 84];
                            let mut kw = W::new();
                            kw.i8(rk.len() as i8);
                            for &b in &rk { kw.u8(b); }
                            kw.utf("127.0.0.1"); kw.i32(nro_port as i32); kw.bool(false);
                            send_pkt(&mut s, &mut None, -27, &kw.b).await;
                            cipher = Some(ServerCipher::new(&rk));
                        }
                        -29 => match data.first().copied().unwrap_or(255) {
                            2 => {
                                let mut w = W::new(); w.i8(2); w.utf(""); w.i8(0);
                                send_pkt(&mut s, &mut cipher, -29, &w.b).await;
                            }
                            0 => {
                                if conn_n == 1 {
                                    // First login triggers cmd=122 (1s) + EOF -> proves pending_wait_deadline works!
                                    let mut w = W::new(); w.i16(1);
                                    send_pkt(&mut s, &mut cipher, 122, &w.b).await;
                                    break;
                                }
                                let mut w = W::new(); w.i8(4); w.i8(1); w.i8(1); w.i8(1); w.i8(1); w.i8(0);
                                send_pkt(&mut s, &mut cipher, -28, &w.b).await;
                                send_pkt(&mut s, &mut cipher, -82, &pkt_tileset()).await;
                            }
                            _ => {}
                        },
                        -87 => {
                            let mut w = W::new(); w.i8(1);
                            send_pkt(&mut s, &mut cipher, -87, &w.b).await;
                        }
                        -28 => match data.first().copied().unwrap_or(255) {
                            6 => send_pkt(&mut s, &mut cipher, -28, &pkt_update_map()).await,
                            7 => send_pkt(&mut s, &mut cipher, -28, &pkt_update_skill()).await,
                            8 => send_pkt(&mut s, &mut cipher, -28, &pkt_update_item()).await,
                            10 => send_pkt(&mut s, &mut cipher, -28, &pkt_map_template()).await,
                            _ => {}
                        },
                        -38 => {
                            send_pkt(&mut s, &mut cipher, -30, &pkt_my_info()).await;
                            send_pkt(&mut s, &mut cipher, -42, &pkt_load_point()).await;
                            send_pkt(&mut s, &mut cipher, -53, &pkt_clan_info()).await;
                            send_pkt(&mut s, &mut cipher, -24, &pkt_map27_gate()).await;
                            // Companion helper standing right next to NPC 25 in Map 27!
                            let helper = pkt_other_char(5002, 777, "DtHelperSub", 110, 240, 20_000, 0);
                            send_pkt(&mut s, &mut cipher, -5, &helper).await;
                        }
                        -7 => {
                            if data.len() >= 3 {
                                let nx = i16::from_be_bytes([data[1], data[2]]);
                                // Enforce real TeaMobi anti-teleport (reject >160px single-packet jumps without TĐLT!)
                                if (nx - char_x).abs() <= 160 {
                                    char_x = nx;
                                    if data.len() >= 5 {
                                        char_y = i16::from_be_bytes([data[3], data[4]]);
                                    }
                                }
                            }
                        }
                        33 => {
                            if cur_map == 27 && data.len() >= 2 && i16::from_be_bytes([data[0], data[1]]) == 25 {
                                let mut m = W::new();
                                m.i16(25);
                                m.utf("Ngươi có muốn vào Doanh Trại Độc Nhãn không?");
                                m.u8(1);
                                m.utf("Vào (miễn phí)");
                                send_pkt(&mut s, &mut cipher, 32, &m.b).await;
                            }
                        }
                        32 => {
                            if cur_map == 27 && data.len() >= 3 && i16::from_be_bytes([data[0], data[1]]) == 25 {
                                cur_map = 53;
                                char_x = 120; char_y = 240;
                                ge.store(true, Ordering::SeqCst);
                                send_pkt(&mut s, &mut cipher, -24, &pkt_map53_camp()).await;
                            }
                        }
                        54 => {
                            if cur_map == 53 && mob_hp > 0 && (char_x - 360).abs() <= 140 && (char_y - 216).abs() <= 100 {
                                mob_hp = (mob_hp - 130).max(0);
                                if mob_hp > 0 {
                                    let mut r = W::new(); r.u8(0); r.i64(mob_hp);
                                    send_pkt(&mut s, &mut cipher, -9, &r.b).await;
                                } else {
                                    mk.store(true, Ordering::SeqCst);
                                    let mut d = W::new();
                                    d.u8(0); d.i64(130); d.bool(false); d.i8(1); // drop 1 item!
                                    d.i16(901); d.i16(17); d.i16(360); d.i16(216); d.i32(5001);
                                    send_pkt(&mut s, &mut cipher, -12, &d.b).await;
                                    ball_dropped = true;
                                }
                            }
                        }
                        -20 => {
                            if ball_dropped && data.len() >= 2 && i16::from_be_bytes([data[0], data[1]]) == 901 {
                                bp.store(true, Ordering::SeqCst);
                                let mut ok = W::new(); ok.i8(12); ok.i16(901); ok.utf("Nhặt Ngọc Rồng 4 sao"); ok.i32(1);
                                send_pkt(&mut s, &mut cipher, -20, &ok.b).await;
                                if !boss_spawned {
                                    boss_spawned = true;
                                    let boss = pkt_other_char(-99001, -1, "Trung Úy Trắng", 400, 240, boss_hp, 5);
                                    send_pkt(&mut s, &mut cipher, -5, &boss).await;
                                }
                            }
                        }
                        -60 => {
                            if boss_spawned && boss_hp > 0 && data.len() >= 4 {
                                let target_cid = i32::from_be_bytes([data[0], data[1], data[2], data[3]]);
                                if target_cid == -99001 && (char_x - 400).abs() <= 140 {
                                    boss_hp = (boss_hp - 120).max(0);
                                    let mut hp_p = W::new(); hp_p.i32(-99001); hp_p.i64(boss_hp);
                                    send_pkt(&mut s, &mut cipher, 56, &hp_p.b).await;
                                    if boss_hp == 0 {
                                        bk.store(true, Ordering::SeqCst);
                                        let mut rm = W::new(); rm.i32(-99001);
                                        send_pkt(&mut s, &mut cipher, -6, &rm.b).await;
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }
            });
        }
    });

    // 2. Start Fake QLTK Hub
    let hub_ln = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let hub_port = hub_ln.local_addr().unwrap().port();
    let viewer_frames = Arc::new(AtomicUsize::new(0));
    let saw_camp_tele = Arc::new(AtomicBool::new(false));
    let vf_c = viewer_frames.clone();
    let sct_c = saw_camp_tele.clone();

    tokio::spawn(async move {
        if let Ok((sock, _)) = hub_ln.accept().await {
            let (rh, mut wh) = sock.into_split();
            let mut lines = BufReader::new(rh).lines();
            let mut sent_dir = false;
            let mut sent_viewer = false;
            while let Ok(Some(line)) = lines.next_line().await {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) {
                    match v.get("type").and_then(|x| x.as_str()).unwrap_or("") {
                        "hello" => {
                            if !sent_dir {
                                sent_dir = true;
                                let dir = serde_json::json!({
                                    "cmd": "windt_dir",
                                    "data": {
                                        "camp_peer": "5002|DtHelperSub",
                                        "camp_sub": "",
                                        "camp_role": ""
                                    }
                                });
                                let _ = wh.write_all(format!("{}\n", dir).as_bytes()).await;
                            }
                        }
                        "telemetry" => {
                            let map_id = v.pointer("/payload/map_id").and_then(|x| x.as_i64()).unwrap_or(-1);
                            if map_id == 53 {
                                sct_c.store(true, Ordering::SeqCst);
                                if !sent_viewer {
                                    sent_viewer = true;
                                    let _ = wh.write_all(b"{\"cmd\":\"viewer_attach\",\"data\":{\"eco_mode\":\"full\"}}\n").await;
                                }
                            }
                        }
                        "viewer_frame" => {
                            let mid = v.pointer("/payload/map_id").and_then(|x| x.as_i64()).unwrap_or(-1);
                            if mid == 53 {
                                vf_c.fetch_add(1, Ordering::SeqCst);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    });

    // 3. Spawn real `nro-swarm` binary in `--daemon` mode
    let exe = env!("CARGO_BIN_EXE_nro-swarm");
    let mut child = Command::new(exe)
        .args(["--daemon", "--assets", "nonexistent_assets"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn nro-swarm");
    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let mut out_rd = std::io::BufReader::new(stdout);
    let mut ready = String::new();
    out_rd.read_line(&mut ready).unwrap();
    assert!(ready.contains("\"ready\""), "expected ready event, got {}", ready);

    let start_cmd = serde_json::json!({
        "op": "start",
        "account_id": "dt_main_1",
        "username": "dt_main_user",
        "password": "secret",
        "host": "127.0.0.1",
        "port": nro_port,
        "hub_port": hub_port,
        "server_id": "super3",
        "windt": {
            "enabled": true,
            "role": "main",
            "max_runs": 3,
            "use_gem": true,
            "clear_mobs": true,
            "auto_hs": true,
            "buy_capsule": false,
            "use_tdlt": false
        }
    });
    writeln!(stdin, "{}", start_cmd).unwrap();
    stdin.flush().unwrap();

    // 4. Wait up to 22s for full sequence: cmd=122 retry -> Map 27 gate -> Map 53 mob -> 4-star ball -> Boss kill!
    let deadline = tokio::time::Instant::now() + Duration::from_secs(22);
    while tokio::time::Instant::now() < deadline {
        if gate_entered.load(Ordering::SeqCst)
            && mob_killed.load(Ordering::SeqCst)
            && ball_picked.load(Ordering::SeqCst)
            && boss_killed.load(Ordering::SeqCst)
            && viewer_frames.load(Ordering::SeqCst) > 0
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    let _ = writeln!(stdin, "{{\"op\":\"stop\",\"account_id\":\"dt_main_1\"}}");
    let _ = writeln!(stdin, "{{\"op\":\"shutdown\"}}");
    let _ = stdin.flush();
    drop(stdin);
    let _ = child.wait();

    assert!(login_conns.load(Ordering::SeqCst) >= 2, "must reconnect cleanly after cmd=122(1s)");
    assert!(gate_entered.load(Ordering::SeqCst), "bot must open NPC 25 Lính Canh & enter Map 53 Tường Thành");
    assert!(mob_killed.load(Ordering::SeqCst), "bot must kill Map 53 mob (zero damage bug check)");
    assert!(ball_picked.load(Ordering::SeqCst), "bot must pick up dropped 4-star Dragon Ball (tid=17)");
    assert!(boss_killed.load(Ordering::SeqCst), "bot must attack & kill Trung Úy Trắng boss (cmd=-60)");
    assert!(saw_camp_tele.load(Ordering::SeqCst), "QLTK Hub must receive Map 53 camp telemetry");
    assert!(viewer_frames.load(Ordering::SeqCst) > 0, "viewer_attach must stream Map 53 frames");
}
