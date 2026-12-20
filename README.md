<p align="center">
  <img src="build/promo_banner.png" alt="MOD X · H TEAM — Auto Win Doanh Trại v2.0.0 (100% Pure Rust • NRO Chính)" width="100%" />
</p>

# MOD X · H TEAM — Auto Win Doanh Trại v2.0.0 (`100% Pure Rust` • NRO Chính)

Hệ thống điều phối & cày **Doanh Trại Độc Nhãn (Ngọc Rồng Online - TeaMobi)** cuốn chiếu 24/7, nâng cấp toàn diện lên kiến trúc **100% Pure Rust** (`ModX_HTeam_AutoWinDT.exe` + `game\nro-swarm.exe` + `game\nro-viewer.exe`), biên dịch bằng `rustc 1.77.2` chạy mượt từ **Windows Server 2012 R2 → Windows 11** (**0 JRE · 0 Go · 0 .NET · 0 WebView2**).

> 🔓 **100% MÃ NGUỒN MỞ — NÓI KHÔNG VỚI KEYLOG & BACKDOOR:**
> Toàn bộ 3 crate Rust (`qltk-rs/`, `swarm-rs/`, `viewer-rs/`) và giao diện Web (`frontend/`) công khai minh bạch tại repo này, không mã hóa rối (obfuscate), tự biên dịch lại được chỉ bằng 1 click (`build.bat`). Mật khẩu tài khoản được mã hóa AES-256-GCM tại chỗ (`data/windt_state.json`) và tuyệt đối không truyền qua dòng lệnh (CLI args).

> 📖 **Xem hướng dẫn sử dụng chi tiết:** **[HDSD.md](HDSD.md)** *(hoặc mở file `HDSD.txt` bằng Notepad trong bản ZIP tải về)*

---

## 🔥 4 Trụ Cột Điều Phối Thực Chiến Doanh Trại (`v2.0.0 Full Rust`)

1. **⚡ 100% Pure Rust IOCP Swarm + Xem Live 2 Chế Độ (Web Canvas & Cửa Sổ GDI `nro-viewer.exe`):**
   - Loại bỏ hoàn toàn OpenJDK (`~90 MB` JRE), Golang và .NET. Toàn bộ tài khoản kết nối thẳng TCP socket IOCP trong `game\nro-swarm.exe` với **0% CPU vẽ hình khi treo ngầm**, cực nhẹ RAM cho VPS treo số lượng lớn (SLL).
   - Hỗ trợ **2 chế độ xem trực tiếp không ngắt kết nối game**:
     - **`👁 Live`** / **Tab 5 (Lưới nhiều tab):** Canvas 2D thời gian thực ngay trên trình duyệt Web QLTK, đóng lại lập tức trả về 0% CPU.
     - **`🖥 Cửa Sổ GDI` (`nro-viewer.exe`):** Cửa sổ game 2D sprite gốc siêu nhẹ (~5–8 MB RAM), hỗ trợ xếp lưới tự động.
   - Proxy **Fail-Closed 100%**: sai định dạng proxy hoặc proxy chết tuyệt đối không rơi về IP máy thật.
2. **🤝 Ghép Cặp `Acc Chính + Acc Phụ` Mở Trại & Chạy Cuốn Chiếu (`CampDispatch` & `WinDtBatch`):**
   - Hỗ trợ đi **3 lượt/ngày bằng Ngọc** (Lượt 1 miễn phí, Lượt 2 = 5 ngọc xanh, Lượt 3 = 10 ngọc xanh; reset ngày DT lúc **04:00 sáng**).
   - Tự động gọi **Acc Phụ** (`SĐ gốc ≥ 300`, `≥ 5 ngọc xanh`, đứng sát Lính Canh Map `27` NPC `25` trong 2.5s) mở Doanh Trại khi Acc Chính vào bang chưa đủ 2 ngày hoặc vừa thoát vào lại.
   - Chiến đấu chuẩn server TeaMobi xuyên 10 tầng (`53 → 58 → 59 → 60 → 61 → 62 → 55 → 56 → 54 → 57`): **Đấm thuần (`0/2/4`)** cho quái thường/boss thường (không xả Chưởng lãng phí KI), giữ khoảng cách **Chưởng Trung Úy Thép (`Map 55`)** khi không dùng Bom, **Bom Boss Xayda 7 bước cho đủ cả 5 Boss (`59 / 62 / 55 / 54 / 57`)** có dừng đánh `3s` sạch nhịp trước gồng & giữ yên sau nổ `sub=8`, đón sẵn **Robot Vệ Sĩ (`Map 57`)** tại `(220, 312)` + bấm **Độc Nhãn (`NPC 26`)**, tự mua thẻ **TĐLT đa mốc (`521 / 1523 / 1524`)**, mua **Capsule**, dùng Item bổ trợ (Cuồng Nộ, Bổ Huyết, Giáp Xên).
3. **🛡️ Luân Chuyển Gói Trang Bị Tự Động (`GearPlan`):**
   - Chỉ cần 1 hoặc vài sét đồ ngon, hệ thống tự động tháo → giao dịch (`cmd = -86`) tại Đảo Kame → mặc (`cmd = -40`) luân chuyển giữa toàn bộ dàn Acc Chính cùng Vũ trụ & Hệ theo thứ tự cuốn chiếu.
4. **🐉 Thống Kê, Tự Ép Ngọc Rồng (`1⭐–7⭐`) & Giao Acc GOM (`GomPlan` + `GomEp`):**
   - Sau khi đi hết lượt trại trong ngày, tự động tới **Bà Hạt Mít (`NPC 21`)** ép Ngọc Rồng (`7 viên → 1 viên sao cao hơn`, `cmd = -81`) theo ngưỡng cài đặt.
   - Đủ số lượng tự ra **Đảo Kame** giao dịch gom Ngọc Rồng về **Acc GOM** (có tự cất/rút rương ở nhà `cmd = -40`), thống kê từng bậc sao (`1⭐`–`7⭐`) và xuất báo cáo **Excel / CSV**.

---

## 🚀 Cách Mở Nhanh
Chạy trực tiếp **`ModX_HTeam_AutoWinDT.exe`** → trình quản lý Web QLTK tự mở tại `http://127.0.0.1:20285` (có biểu tượng System Tray góc phải màn hình).
