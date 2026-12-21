# 📖 Hướng Dẫn Sử Dụng — MOD X · H TEAM Auto Win Doanh Trại (`v2.0.0 Full Rust`)

## 1. Khởi Chạy Nhanh (Không Cần Cài Java / .NET / Go)
1. **Giải nén (`Extract All`)** toàn bộ gói `.zip` ra một thư mục riêng (không chạy trực tiếp bên trong cửa sổ WinRAR / 7-Zip).
2. Chạy **`ModX_HTeam_AutoWinDT.exe`**.
   - Tương thích trực tiếp **Windows Server 2012 R2 / 2016 / 2019 / 2022 và Windows 10 / 11 (64-bit)**.
   - Không cần cài JRE, .NET Framework, WebView2 hay VC++ Redistributable.
3. Trình quản lý Web QLTK tự động mở tại **`http://127.0.0.1:20285`** (kèm biểu tượng System Tray để mở lại bảng hoặc tắt toàn bộ dàn acc).

---

## 2. Nhập Danh Sách Cặp Acc Chính + Acc Phụ
- Bấm nút **`➕ Thêm Cặp Acc / Nhập List`** trên thanh công cụ:
  - **Thêm 1 cặp:** Điền Tài khoản Chính, Mật khẩu, Tài khoản Phụ mở trại (tùy chọn), Vũ trụ (`SV1..SV14`, `Super 1..3`, ...) và Proxy (`HTTP` hoặc `SOCKS5`, **Fail-Closed 100%**).
  - **Nhập hàng loạt nhiều dòng (Smart Paste):** Mỗi dòng theo cú pháp:
    ```text
    tk_chinh|tk_phu|matkhau|sv1|host:port:user:pass
    tk_chinh|matkhau|super3
    ```
  - Hỗ trợ nhập riêng mật khẩu phụ hoặc để trống để dùng chung mật khẩu chính.

---

## 3. Cấu Hình 13 Chức Năng Thực Chiến Doanh Trại
Tại tab **`⚙️ 2. Lựa Chọn 13 Chức Năng Win DT`**, có thể bật/tắt tức thì (có hiệu lực ngay cho acc đang chạy):
1. **Đi bằng Ngọc (3 lượt/ngày — reset 04:00 sáng):** Lượt 1 miễn phí, lượt 2 tốn 5 ngọc xanh, lượt 3 tốn 10 ngọc xanh.
2. **Dùng Acc Phụ mở Doanh Trại (`CampDispatch`):** Khi Acc Chính vào bang chưa đủ 2 ngày hoặc đã thoát vào lại, tự gọi Acc Phụ (`SĐ gốc ≥ 300`, `≥ 5 ngọc xanh`) tới Rừng Bamboo (`Map 27`, NPC `25` Lính Canh) mở trại cho Acc Chính vào.
3. **Khiên Năng Lượng thông minh (chỉ bật ở map có Boss):** Tuyệt đối không lãng phí Khiên trên các map không có Boss (`53 / 58 / 60 / 61 / 56`) hay khi Boss đã chết; tự đứng chờ hồi Khiên ở Map `54` trước khi vào Tầng 4 và tự bật Khiên đúng lúc gặp Boss.
4. **Đấm thuần & Bom Boss Xayda 7 bước cho đủ cả 5 Boss (`59 / 62 / 55 / 54 / 57` — Chống Bom Hụt / 0 Dame):** Quái thường, Bulon và boss ngoài Map 55 dùng **Đấm thuần (`0/2/4`)** (tuyệt đối không tự xả Chưởng khi Đấm hồi chiêu); riêng **Trung Úy Thép (`Map 55`)** dùng **Chưởng + Trói** khi không có Bom. Khi bật **Bom Boss Xayda**, hệ thống **dịch chuyển thẳng tới tâm Boss rồi mới bật Khiên (kiểm soát đủ KI cho cả Khiên lv1 51% lẫn lv2–7) rồi nổ 1 phát** dọn sạch cả 5 Boss: **`Map 59` (tâm Trung Úy Trắng + 2 Bulon)**, **`Map 62` (Trung Úy Xanh Lơ)**, **`Map 55` (Trung Úy Thép)**, **`Map 54` (Ninja Áo Tím)** và **`Map 57` (đón sẵn tại `(220/300, 312)` bấm `sub=7` đúng tick Robot rơi xuống)**. Nếu đang hồi Bom tại **Map 62 / Map 54**, bot tự **dọn quái thường trước trong lúc chờ CD** (Map 62) rồi đứng góc an toàn đợi đủ Bom mới áp sát nổ 1 phát; trước khi gồng tự dừng đánh `3.0s` sạch nhịp, chốt CD theo ACK thật `cmd=-45 sub=7` và giữ yên hoàn toàn sau `sub=8` (`bomb_step = 7`).
5. **Tranh slot Doanh Trại đông:** Khi Lính Canh báo doanh trại quá đông / đã đầy, bot tự động spam bấm mở & xác nhận liên tục (`450ms`) cho tới khi vào được trại (không bỏ cuộc).
6. **Hồi phục thông minh (`< 20% HP`):** Chế độ `0` dịch ra góc map xa Boss để TTNL / Trị thương; Chế độ `1` bay Capsule về nhà ăn đùi gà rồi quay lại trại.
7. **Tự dùng Item bổ trợ & Mua TĐLT Hồng Ngọc / Capsule:** Tự bật Cuồng Nộ, Bổ Huyết, Giáp Xên (hoặc ID vật phẩm tùy chọn); tự mua thẻ TĐLT khi còn `≤ 5 phút` theo mốc chọn (`Tự động 500p → 5h → 30p`, hoặc cố định `521` 30p / `1523` 5h / `1524` 500p), **mặc định chỉ mua bằng Hồng Ngọc (`Chỉ mua TĐLT bằng Hồng Ngọc`) để giữ nguyên 100% Ngọc xanh**, tự ghé Cửa hàng làng trước rồi fallback Santa Đảo Kame; tự mua Capsule dự phòng chống kẹt Ninja Áo Tím tàng hình.
8. **Luân chuyển Gói Trang Bị chuẩn v250 (`GearPlan` + `cmd = -86`):** Giải mã chuẩn gói khóa giao dịch đa món v250 (`readShort` + `readInt`), giữ nguyên acc cầm gói trực tuyến sau khi xong lượt / `"Hôm nay đã tham gia doanh trại"` để giao xong mới tắt, không báo đầy túi giả trước khi đồng bộ hành trang và tự phục hồi nếu giao dịch bị hủy/chờ CD.
7. **Dọn vật phẩm ảo & Tự vứt rác:** Chống kẹt nhặt vật phẩm ảo (3 lần không nhặt được tự bỏ qua) và tự vứt đồ rác theo danh sách ID.
8. **Tự Ép Ngọc Rồng tại Bà Hạt Mít (`NPC 21`):** Sau khi đi hết lượt trại trong ngày, tự động tới làng hành tinh ép `7 viên → 1 viên sao cao hơn` theo ngưỡng cài đặt.
9. **Tự Giao Ngọc Rồng cho Acc GOM tại Đảo Kame:** Khi đủ ngưỡng Ngọc Rồng (`1⭐–7⭐`), tự ra Đảo Kame giao dịch gom về **Acc GOM** (hỗ trợ tự cất/rút rương đồ tại nhà).
10. **Tự Giải Captcha NRO:** Nhập API Key tại khung Captcha ở đầu Tab 2 để tự giải khi gặp quái Captcha.

---

## 4. Luân Chuyển Gói Trang Bị (`GearPlan`) & Xem Live 2 Chế Độ
- **Tab `🛡️ 4. Luân Chuyển Gói Trang Bị`:** Mở 1 acc đang mặc sét đồ vào game → chọn acc → bấm **`➕ Tạo Gói Đồ Từ Acc Đang Mặc`**. Bỏ tích *"Không giao dịch gói đồ"* để hệ thống tự luân chuyển sét đồ qua lại giữa các Acc Chính cùng Vũ trụ & Hệ.
- **Tab `🐉 3. Bảng Ngọc Rồng (1⭐–7⭐) & Acc GOM`:** Theo dõi tổng số viên Ngọc Rồng (`1⭐`–`7⭐`) trong Hành trang + Rương đồ và bấm **`📥 Xuất File Excel / CSV`**.
- **Xem Live Ô Kẻ Siêu Nhẹ (0% CPU khi ẩn):**
  - Bấm **`👁 Live`** (hoặc **Tab 5: Xem Nhiều Tab**) để xem khung Canvas ô kẻ siêu nhẹ ngay trên Web QLTK, tích hợp đầy đủ **ô Skill `[1..6]`**, **Hành trang / Rương**, **Ăn đậu**, **Đổi khu**, **Dừng/Chạy**, **Cờ Đen**, **Menu NPC** và **Chat**. Đóng lại lập tức về 0% CPU.
  - Bấm **`🖥`** (hoặc **`🖥 Cửa Sổ GDI`** / **`🖥 Xếp Lưới GDI`**) để mở cửa sổ **`nro-viewer.exe`** chế độ **ô kẻ không tải nền nặng (đỡ lag tối đa)** kèm đầy đủ thanh Skill `[1..6]`, nút `Túi` (`[B]`), `Rương` (`[R]`), `Đậu`, `K- / K+`, `Dừng` (`[P]`), `Cờ Đen` (`[F]`) và Menu NPC.
