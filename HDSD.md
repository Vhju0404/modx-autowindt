# 📖 Hướng Dẫn Sử Dụng — MOD X · H TEAM Auto Win Doanh Trại (`VIPPRO 1-JVM`)

## 1. Khởi Chạy Nhanh
1. **Giải nén (`Extract All`)** toàn bộ gói `.zip` ra một thư mục riêng (không chạy trực tiếp bên trong cửa sổ WinRAR / 7-Zip).
2. Chạy **`ModX_HTeam_AutoWinDT.exe`** (hoặc `Chay-Auto-WinDT.bat`).
3. Trình quản lý Web QLTK sẽ tự động mở tại **`http://127.0.0.1:20285`** (kèm biểu tượng dưới khay hệ thống System Tray).
   - Gói tải về đã **tích hợp sẵn `jre/` và `lib/`** nên không cần cài đặt thêm Java hay thư viện ngoài.

---

## 2. Nhập Danh Sách Cặp Acc Chính + Acc Phụ
- Bấm nút **`➕ Thêm Cặp Acc / Nhập List`** trên thanh công cụ:
  - **Thêm 1 cặp:** Điền Tài khoản Chính, Mật khẩu, Tài khoản Phụ mở trại (tùy chọn), Vũ trụ và Proxy (`HTTP` / `SOCKS5`).
  - **Nhập hàng loạt nhiều dòng:** Mỗi dòng theo cú pháp:
    ```text
    tk_chinh|tk_phu|matkhau|sv1|host:port:user:pass
    tk_chinh|matkhau|sv2
    ```

---

## 3. Cấu Hình 13 Chức Năng Thực Chiến Doanh Trại
Tại tab **`⚙️ 2. Lựa Chọn 13 Chức Năng Win DT`**, bạn có thể bật/tắt tức thì:
1. **Đi bằng Ngọc (3 lượt/ngày):** Lượt 1 miễn phí, lượt 2 tốn 5 ngọc xanh, lượt 3 tốn 10 ngọc xanh.
2. **Dùng Acc Phụ mở Doanh Trại (`CampDispatch`):** Khi Acc Chính vào bang chưa đủ 2 ngày hoặc thoát vào lại, tự động gọi Acc Phụ (`SĐ gốc ≥ 300`, `≥ 5 ngọc xanh`) mở trại cho Acc Chính vào.
3. **Đợi Khiên Năng Lượng trước khi vào Tầng 4:** Tự đứng ở map trước tầng 4 chờ hồi xong Khiên và tự bật Khiên theo ngưỡng `% HP` cài đặt.
4. **Chưởng Trung Úy Thép & Bom Boss Xayda:** Tự động giữ khoảng cách né đòn chưởng Trung Úy Thép; acc Xayda tự nổ Bom hạ boss nhanh tại map `54 / 59`.
5. **Hồi phục thông minh (`< 20% HP`):** Dịch ra đầu map xa Boss để TTNL / Trị thương hoặc bay Capsule về nhà ăn đùi gà rồi quay lại trại.
6. **Tự dùng Item bổ trợ & Mua TĐLT / Capsule:** Tự bật Cuồng Nộ, Bổ Huyết, Giáp Xên (hoặc ID vật phẩm tùy chọn); tự mua thẻ TĐLT 3 (`500 phút`) tại Santa khi còn `≤ 5 phút` và tự mua Capsule dự phòng chống kẹt Ninja Áo Tím tàng hình.
7. **Dọn vật phẩm ảo & Tự vứt rác:** Chống kẹt nhặt đồ trong trại và tự vứt các vật phẩm rác theo danh sách ID.
8. **Tự Ép Ngọc Rồng tại Bà Hạt Mít:** Sau khi hoàn thành lượt trại trong ngày, tự động đem ép `7 viên → 1 viên sao cao hơn` theo ngưỡng cài đặt.
9. **Tự Giao Ngọc Rồng cho Acc GOM tại Đảo Kame:** Khi đủ ngưỡng Ngọc Rồng (`1⭐–7⭐`), tự ra Đảo Kame giao dịch chuyển thẳng về Acc GOM.

---

## 4. Luân Chuyển Gói Trang Bị (`GearPlan`) & Xem Live 25 FPS
- **Tab `🛡️ 4. Luân Chuyển Gói Trang Bị`:** Chọn 1 acc đang mặc sét đồ đi trại → bấm **`➕ Tạo Gói Đồ Từ Acc Đang Mặc`**. Hệ thống sẽ tự động chuyền sét đồ đó qua lại giữa các Acc Chính cùng Vũ trụ & Hệ khi tới lượt chạy cuốn chiếu.
- **Tab `🐉 3. Bảng Ngọc Rồng (1⭐–7⭐) & Acc GOM`:** Theo dõi tổng số viên Ngọc Rồng từ `1⭐` đến `7⭐` của toàn dàn theo thời gian thực và xuất báo cáo ra file **Excel / CSV**.
- **Xem Màn Hình Game Live (`25 FPS / 15 FPS / 8 FPS`):** Khi ẩn, toàn bộ dàn tài khoản tiêu thụ **0% CPU vẽ hình**. Bấm nút **`👁 Xem Live`** ở bất kỳ dòng tài khoản nào để mở khung stream trực tiếp `320×360` kèm điều khiển chuột và bàn phím ngay trên giao diện Web!
