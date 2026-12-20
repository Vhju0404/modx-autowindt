# ModX HTeam — Auto Win Doanh Trại v2.0.0 (`auto-win-dt` · 100% Pure Rust)

## 1. Tổng Quan Kiến Trúc (100% Pure Rust · Win Server 2012 R2 → Win 11)
Dự án chuyên biệt cho **Auto Win Doanh Trại Độc Nhãn (NRO TeaMobi)**, xây dựng 100% bằng **Rust (`rustc 1.77.2`, `x86_64-pc-windows-gnu`, `msvcrt.dll` sạch)** gồm 3 binary — **0 JRE, 0 Go, 0 .NET, 0 WebView2**:
1. **`qltk-rs` → `ModX_HTeam_AutoWinDT.exe`:**
   - HTTP/1.1 Server nhúng `frontend/*` (`127.0.0.1:20285`), System Tray, Single-Instance Mutex (`Local\ModXHTeamAutoWinDT_Instance`), Win32 Job Object (`KILL_ON_JOB_CLOSE`), AES-256-GCM Vault (`data/windt_state.json`), Captcha Solver (`winhttp.rs`).
   - 4 Bộ điều phối chéo tài khoản (`dt_dispatch.rs`):
     - `CampDispatch`: ghép cặp Acc Chính + Acc Phụ tại Map `27` NPC `25` (Lính Canh), kiểm `SĐ gốc ≥ 300`, `gem ≥ 5`, đợi đứng sát `2.5s`.
     - `GearPlan`: luân chuyển gói trang bị qua lại giữa các Acc Chính cùng Vũ trụ & Hệ (`cmd = -86` + `cmd = -40`).
     - `GomCoordinator`: điều phối gom Ngọc Rồng (`1⭐–7⭐`) tại Đảo Kame + cất/rút rương đồ tại nhà + nút Ép NR thủ công.
     - `WinDtBatch`: chạy cuốn chiếu theo số luồng (`threads`), ưu tiên acc giữ gói đồ, chống trùng proxy theo cặp.
2. **`swarm-rs` → `game\nro-swarm.exe`:**
   - Multi-session Tokio IOCP headless engine (sharded, hỗ trợ HTTP/SOCKS5 **Fail-Closed 100%**).
   - Gói tin protocol Doanh Trại (`rx_dt.rs` + `tx.rs`): `-106` (buff icon timers), `65` (timer trại), `-91` (Capsule), `-86` (Trade), `-81` (Bà Hạt Mít combine), `-40` (equip/stash), `-108` (pet home), `-16` (gem revive).
   - Engine WinDT modular (`bot/dt_*.rs`, mọi file `< 800` dòng):
     - `dt_config.rs`, `dt_engine.rs`: cấu hình, vòng lặp ưu tiên (GOM > Gear > Chores > Camp > Gate > Ep), telemetry.
     - `dt_gate.rs` + `dt_gate_helper.rs`: reset ngày `04:00 AM`, 3 lượt/ngày (`0/5/10` ngọc xanh), `ModDtFix` normalizeText/standY, Helper open flow.
     - `dt_combat.rs` + `dt_combat_aux.rs` + `dt_bomb.rs` + `dt_combat_sel.rs`: 10 tầng tuyến tính (`53→58→59→60→61→62→55→56→54→57`), Thuần Đấm (`MELEE_TPLS = [0, 2, 4]`) cho quái & boss thường, Chưởng (`1/3/5`) + Trói (`23`) riêng Map 55 (Trung Úy Thép), Bom Boss Xayda 7 bước cho đủ cả 5 Boss (`59/62/55/54/57`), Robot drop-sync `(220,312)` + NPC `26` Độc Nhãn (`57`), Heal Mode `0/1`, Item buffs, Finish Mode `0/1/2`.
     - `dt_trade.rs` + `dt_gear.rs`: giao dịch GOM Ngọc Rồng + luân chuyển Gói Trang Bị.
     - `dt_combine.rs`: ép Ngọc Rồng tại Bà Hạt Mít (`NPC 21`), tự mua TĐLT 3 (`1524`, mua TĐLT 1 `521` trước nếu chưa có), tự mua Capsule (`193`), vứt đồ rác.
3. **`viewer-rs` → `game\nro-viewer.exe`:**
   - Cửa sổ xem 2D GDI gốc siêu nhẹ gắn vào `Hub` qua TCP localhost, đóng mở tức thì không rớt socket game.

## 2. Lệnh Build, Test & Đóng Gói Sạch
- **Test toàn bộ workspace:** `cargo +1.77.2 test --workspace`
- **Build 3 EXE Release + Win2012R2 DLL Import Audit:** `cmd /c build.bat`
- **Đóng gói ZIP phát hành sạch (`release\ModX_HTeam_AutoWinDT_v200_FullRust_Public.zip`):** `cmd /c pack_release.bat`
- **Kiểm tra độ dài file (`< 800` dòng):** `& "$HOME\.gemini\tools\checksize\checksize.exe" .`
- **Nhánh backup bản Go + Java cũ:** `git branch backup-go-java-v1` (commit `7e3616f`).

## 3. Ràng Buộc Kỹ Thuật Bắt Buộc
- Ghim toolchain **`cargo +1.77.2`** (`x86_64-pc-windows-gnu`) + `-C link-self-contained=yes` + `--remap-path-prefix` để đảm bảo chạy Win Server 2012 R2 và 0 lộ đường dẫn máy dev.
- Tuyệt đối không sửa làm hồi quy lỗi *"đánh quái không mất máu"* và không fail-open proxy.
- Không đóng gói `data/`, `logs/`, `jre/`, `lib/`, `.jar`, `GEMINI.md` vào ZIP phát hành.

## 4. Quy Tắc Chiến Đấu Doanh Trại & Kỷ Luật Test Live (Bắt Buộc)
1. **Thuần Đấm vs Chưởng:** Mọi quái thường, Bulon và Boss ngoài Map 55 **chỉ đánh Đấm (`MELEE_TPLS = [0, 2, 4]`)** — khi acc sở hữu chiêu Đấm, `pick_ready_basic` tuyệt đối không rơi xuống Chưởng (`1/3/5`) lúc Đấm đang hồi chiêu. Chưởng (`1/3/5`) + Trói (`23`) chỉ dùng riêng tại **Map 55 (Trung Úy Thép)** khi không dùng Bom.
2. **Bất biến Bom Boss Xayda 7 bước (`59 / 62 / 55 / 54 / 57`):**
   - **Trước `sub=7`:** Dừng mọi gói đánh (`attack_mob` / `attack_char` / `Trói`) tối thiểu **`3.0s`** (`now_ms - last_hit_ms >= 3_000`) trước khi gồng nổ (phòng boss mới vào chưa đánh thì `0ms` delay).
   - **Xác thực ACK thật:** Chỉ tính CD và `bombed_map_done` khi nhận `cmd=-45 sub=7` thật từ server (`st.bomb_charge_end_ms > 0`); không gửi `sub=8` mù nếu server từ chối.
   - **Sau `sub=8`:** Bắt buộc giữ yên tuyệt đối ở **`bomb_step = 7`** (0 di chuyển, 0 chọn chiêu, 0 đấm/chưởng, 0 ăn đậu/TĐLT/vứt đồ) đến khi server trả chết (`hp = 0` / `is_die`) hoặc timeout `5s`. Cấm đặt `bomb_step = 0` ngay cùng tick `sub=8` (gây lag/Bom 0 dame).
   - **Map 59 (`Trung Úy Trắng + 2 Bulon`):** Nếu Bom sẵn sàng, vào thẳng tâm giữa Trung Úy Trắng + 2 Bulon nổ 1 phát dọn cả 3 (0 đấm trước); không có Bom mới cấu 2 Bulon xuống `≤ 35%` rồi kết liễu cùng lúc.
   - **Map 57 (`4× Rôbốt Vệ Sĩ`):** Chờ hồi Bom tại Map 54, sang Map 57 đón sẵn tại `(220, 312)` chọn sẵn `SK_BOMB = 14`, bắn `sub=7` đúng tick thực thể Rôbốt xuất hiện (`has_any_map57_robot_entity`, kể cả `type_pk == 0`).
3. **Cổng trại, đồ rơi & hồi phục:**
   - Trại đông phải spam bấm liên tục đến khi vào được (không bỏ cuộc); bang `< 3` thành viên tự dừng sạch (`day_done = true` + `RequestExit`) và nhả slot.
   - Đồ rơi ngoài tầm với dưới vách/hố (`arrived && dist > 36px` hoặc đuổi `≥ 4s`) phải đưa ngay vào `virtual_drops`; khi chạy xuyên lại tầng đã dọn thì bỏ qua nhặt vàng lẻ (`item_type == 9`).
   - Trước khi gồng TTNL tại cửa chờ Bom phải hạ xuống sàn (`cy >= floor_y - 12`).
4. **Kỷ luật test live, UI & bảo mật:**
   - Khi test live chỉ chạy **từng cặp 1** (cấm bật nhiều cặp làm cháy lượt cả giàn test) và luôn mở **có hình** (`ModX_HTeam_AutoWinDT.exe` + `nro-viewer.exe`) để người dùng theo dõi.
   - Giữ mặc định tắt buff tốn đồ (`windt.item.cn / bh / gx = "0"`) trừ khi người dùng yêu cầu; không in email, tên đăng nhập hay mật khẩu thô vào phản hồi, tài liệu hay commit.
   - Giữ Live UI dạng bản đồ lưới nhẹ có đủ nút điều khiển, ô skill, hành trang và tùy chọn mốc mua TĐLT (`auto / 521 / 1523 / 1524`).
   - Trước khi bàn giao bản mới phải chạy đủ `cargo +1.77.2 test --workspace`, `checksize.exe .`, `node --check frontend/js/*.js`, `cmd /c pack_release.bat` và audit sạch ZIP (`NON_ASSET_PRIVATE_ENTRIES=0`, `TOTAL_LEAK_HITS=0`, `BAD_CRT=False`).
