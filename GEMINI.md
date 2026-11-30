# ModX HTeam — Auto Win Doanh Trại (`auto-win-dt`)

## 1. Tổng quan Kiến trúc
Dự án chuyên biệt 100% cho **Auto Win Doanh Trại (NRO)** với kiến trúc siêu nhẹ 2 tầng:
1. **Golang Manager & Web UI (`ModX_HTeam_AutoWinDT.exe`)**:
   - Quản lý tiến trình JVM Headless duy nhất, khay hệ thống (System Tray), Single-Instance Mutex (`Local\ModXHTeamAutoWinDT_Instance`), cửa sổ App UI (`http://127.0.0.1:20285`).
   - Đo RAM/CPU thật của cả Go + JVM qua Win32 API (`psapi.dll`), tự động thu gọn WorkingSet.
2. **Java Headless Multi-Acc Engine (`lib/runner.jar` + `bridge.jar` + `shim.jar` + `nro.jar`)**:
   - Toàn bộ dàn tài khoản J2ME chạy chung trong **1 tiến trình JVM duy nhất** (`-XX:+UseSerialGC -XX:+UseCompactObjectHeaders -XX:TieredStopAtLevel=1`), mỗi tài khoản cô lập trong 1 `GameLoader` (`URLClassLoader`) riêng và dùng chung bộ đệm ảnh `nrojvm.bridge.ImageCache`.
   - Tích hợp 4 bộ điều phối thuần logic (0 Swing, 0 License):
     - `CampDispatch`: Ghép cặp Acc Chính + Acc Phụ mở Doanh Trại.
     - `GearPlan`: Luân chuyển gói trang bị (sét đồ) giữa các Acc Chính.
     - `GomPlan`: Tự động gom Ngọc Rồng (1⭐–7⭐) về Acc GOM & ép Ngọc Rồng tại Bà Hạt Mít.
     - `WinDtLogic`: Chạy cuốn chiếu theo số luồng (`threads`) từ tài khoản `from` đến `to`.
   - Tắt hoàn toàn vẽ hình khi ẩn (`visible = false`, 0% CPU render); khi mở xem Live trên Web UI thì stream JPEG `320×360` ở **25 FPS (Mượt) / 8 FPS (Tiết kiệm)** kèm điều khiển chuột & bàn phím thời gian thực.

## 2. Lệnh Build, Test & Kiểm tra
- **Biên dịch `lib/runner.jar` & `ModX_HTeam_AutoWinDT.exe`:**
  ```powershell
  .\build.bat
  ```
- **Chạy kiểm thử Go:**
  ```powershell
  go test ./...
  ```
- **Kiểm tra độ dài file (`checksize`):**
  ```powershell
  & "$HOME\.gemini\tools\checksize\checksize.exe" .
  ```

## 3. Cấu trúc Thư mục
- `main.go`, `app.go`, `app_http.go`: Điểm vào ứng dụng Go, quản lý vòng đời JVM Runner và HTTP/Stream proxy.
- `internal/launcher/`: Quản lý tiến trình JVM, đo RAM/CPU, cửa sổ App và System Tray trên Windows.
- `engine_src/nrojvm/host/`: Mã nguồn Java của Headless Runner (`HeadlessMain.java`, `RunnerEngine.java`, `RunnerServer.java`, `RunnerJson.java`, `RunnerActions.java`).
- `frontend/`: Giao diện Web UI chuyên biệt cho Auto Win Doanh Trại (`index.html`, `styles.css`, `js/app.js`, `js/live.js`).
- `lib/`: `bridge.jar`, `shim.jar`, `nro.jar`, `runner.jar`.
- `data/`: Lưu cấu hình chung `quanly-chung.txt`, dữ liệu từng tài khoản `data/accN/quanly.txt`, `data/shared/`.
