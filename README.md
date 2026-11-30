<p align="center">
  <img src="build/promo_banner.png" alt="MOD X · H TEAM — Auto Win Doanh Trại VIPPRO (Siêu Nhẹ 1-JVM • NRO Chính)" width="100%" />
</p>

# MOD X · H TEAM — Auto Win Doanh Trại VIPPRO (`Siêu Nhẹ 1-JVM` • NRO Chính)

Hệ thống điều phối & cày **Doanh Trại Độc Nhãn (Ngọc Rồng Online - Teamobi)** cuốn chiếu 24/7 với kiến trúc **Single-JVM Multi-Account Headless Engine (`1-JVM`)**, phát triển miễn phí & công khai **100% mã nguồn (Golang + Java)** bởi **H TEAM**. Toàn bộ dàn tài khoản chạy chung trong **1 tiến trình JVM duy nhất** với **0% CPU vẽ hình khi ẩn**, hỗ trợ xem & điều khiển màn hình game trực tiếp ở **25 FPS** ngay trên giao diện Web QLTK.

> 🔓 **100% FULL MÃ NGUỒN MỞ — NÓI KHÔNG VỚI KEYLOG & BACKDOOR:**
> Toàn bộ mã nguồn Golang (`main.go`, `app.go`, `internal/launcher/`) và Java Headless Engine (`engine_src/nrojvm/host/`) đều công khai minh bạch tại repo này, không mã hóa rối (obfuscate), tự biên dịch lại được chỉ bằng 1 click (`build.bat`). **Không rành đọc code? Cứ quăng thẳng link GitHub này cho AI (ChatGPT / Gemini / Claude) soi sạch từng dòng!**

> 📖 **Xem hướng dẫn sử dụng chi tiết:** **[HDSD.md](HDSD.md)** *(hoặc mở file `HDSD.txt` bằng Notepad trong bản ZIP tải về)*

---

## 🔥 4 Cơ Chế Điều Phối Thực Chiến Độc Quyền

1. **⚡ Kiến Trúc `1-JVM Headless` + Xem Live `25 FPS` Tức Thì:**
   - Toàn bộ dàn tài khoản J2ME chạy chung trong **1 tiến trình JVM duy nhất** (`-XX:+UseSerialGC -XX:+UseCompactObjectHeaders`), mỗi tài khoản cô lập trong một `GameLoader` (`URLClassLoader`) riêng và dùng chung bộ đệm ảnh `ImageCache`.
   - Khi chạy ngầm (`visible = false`), tắt hoàn toàn render đồ họa (**0% CPU render**). Khi bấm **`👁 Xem Live`**, stream màn hình game `320×360` mượt **25 FPS / 15 FPS / 8 FPS** kèm click chuột và bàn phím thời gian thực, đóng khung Live lập tức trả về 0% CPU.
2. **🤝 Ghép Cặp `Acc Chính + Acc Phụ` Mở Trại & Chạy Cuốn Chiếu (`CampDispatch` & `WinDtLogic`):**
   - Hỗ trợ đi **3 lượt/ngày bằng Ngọc** (Lượt 1 miễn phí, Lượt 2 = 5 ngọc, Lượt 3 = 10 ngọc).
   - Khi Acc Chính vào bang chưa đủ 2 ngày hoặc đã thoát vào lại, tự động gọi **Acc Phụ** (`SĐ gốc ≥ 300`, `≥ 5 ngọc xanh`) mở Doanh Trại cho Acc Chính vào.
   - Đợi **Khiên Năng Lượng** trước khi bước vào Tầng 4, tự giữ khoảng cách **Chưởng Trung Úy Thép**, **Bom Boss hệ Xayda** (map `54 / 59`), bay Capsule chống lỗi **Ninja Áo Tím tàng hình**, tự mua thẻ **TĐLT 500 phút** và dùng Item bổ trợ (Cuồng Nộ, Bổ Huyết, Giáp Xên).
3. **🛡️ Luân Chuyển Gói Trang Bị Tự Động (`GearPlan`):**
   - Chỉ cần 1 hoặc vài sét đồ ngon, hệ thống tự động giao dịch chuyền sét đồ qua lại giữa toàn bộ dàn Acc Chính cùng Vũ trụ & Hệ theo đúng thứ tự chạy cuốn chiếu.
4. **🐉 Thống Kê, Tự Ép Ngọc Rồng (`1⭐–7⭐`) & Giao Acc GOM (`GomPlan`):**
   - Sau khi đi hết lượt trại trong ngày, tự động tới **Bà Hạt Mít** ép Ngọc Rồng (`7 viên → 1 viên sao cao hơn`) theo ngưỡng cài đặt.
   - Đủ số lượng tự ra **Đảo Kame** giao dịch gom toàn bộ Ngọc Rồng về **Acc GOM**, thống kê trực tiếp từng bậc sao (`1⭐` đến `7⭐`) và xuất báo cáo **Excel / CSV**.

---

## 🚀 Cách Mở Nhanh
Chạy trực tiếp **`ModX_HTeam_AutoWinDT.exe`** → trình quản lý Web QLTK tự mở tại `http://127.0.0.1:20285`.
