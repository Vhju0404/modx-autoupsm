# HƯỚNG DẪN SỬ DỤNG — MOD X · H TEAM AUTO UP ZIN (`v3.2.2-beta Full Rust`)

1. **Mở phần mềm (Giải nén chạy ngay — Windows Server 2012 R2 → Windows 11):**
   - Giải nén ZIP ra thư mục riêng (ví dụ `C:\ModX_AutoUpSM\`) → chạy thẳng `ModX_HTeam_AutoUpSM.exe`.
   - **100% Pure Rust (`qltk-rs` + `client-rs` + `swarm-rs`, `msvcrt.dll` sạch)** — không cần `.NET`, không cần Go, không cần Edge WebView2.
   - Mở bảng QLTK Web tại `http://127.0.0.1:20279` (có thể thu về khay hệ thống để xả RAM trình duyệt, tool vẫn chạy ngầm 24/7).

2. **Nhập tài khoản (Hỗ trợ đầy đủ acc thường & acc User ở cả 3 khu vực):**
   - Hỗ trợ đồng nhất mọi định dạng như bản Mod PC: `tk|mk`, `tk|mk|sv7`, `User16325...||sv7`, `User16325...|sv7`, `User16325...` (và thêm acc lẻ bỏ trống mật khẩu cho acc User).
   - Nhập Proxy tại tab **🌐 Proxy Manager** (HTTP/SOCKS5, hỗ trợ Sticky `-session-`, **Fail-Closed** tuyệt đối không lộ IP gốc khi proxy lỗi).

3. **Khu vực 1 — `📋 Dàn Clone` & `🎯 Profile Theo Mốc` (`data/accounts.json`, `data/profiles.json`):**
   - **Cộng tiềm năng 3 giai đoạn cố định (không xung đột):**
     1. *Tạo acc → hết Thần Mèo / Tàu 77 / Vào Bang (`NV #0 → #12`):* HP gốc `200`, giữ nguyên KI, dồn hết Sức Đánh.
     2. *Bắt đầu NV Heo rừng (`NV #13 → #14`):* HP `1.000` · KI `400` · SĐ `300`.
     3. *Trước Bulon / Ukulele / Quỷ mập (`NV #15+`):* Cả đội gom bãi up tới `HP 10.000 · KI 1.000 · SĐ 300` rồi đi làm tiếp tới hết **NV #16 (Thách Đấu thắng 10 người)**.
   - **Dừng sạch khi xong NV #16 & Tự nạp sang Win DT:** Hoàn thành NV #16 (`task_id >= 17`) là chốt Xong (không ép cày 20Tr SM) và tự động nạp acc (chống trùng theo `user@sv`) sang Tab **`🏆 Setup Tới Win DT`**.
   - **Lấy Bang đang chạy (`📡`):** Chỉ lấy các Bang thực sự đang có acc online, tự xóa Bang 0 acc online khỏi bảng.

4. **Khu vực 2 — `🏰 Tự Tham Gia Bang` (Tool mini tách riêng 100% data `data/clan_join_*.json`):**
   - Nhập danh sách **Chủ Bang** (đặt riêng **Chỉ tiêu** số acc nhận cho từng Bang) và danh sách **Acc Cần Vào Bang**.
   - Tùy chọn **`☑ Rời bang cũ nếu đã có bang khác`** (gửi lệnh rời bang cũ, tự bỏ qua nếu đã ở đúng bang đích, tự báo lỗi an toàn nếu là chủ bang chỉ còn 1 mình).
   - Khi đủ chỉ tiêu hoặc hết acc chờ → tự chốt **Xong** và đóng sạch tab xả RAM.

5. **Khu vực 3 — `🏆 Setup Tới Win DT` (Dưới cùng sidebar, tách riêng 100% data `data/windt_*.json`):**
   - **Chỉ áp dụng cho acc đã xong NV #16 (Thách Đấu thắng 10 người)** — acc chưa xong NV #16 bị chặn an toàn.
   - Gồm 2 màn gọn: **Dàn Acc Win DT** (acc tự nạp từ Tab 1 hoặc nhập tay) và **Cài Đặt Win DT** (bảng chọn bãi up + tách khu theo từng Bang riêng biệt, **Chiến thuật Cộng Tiềm Năng 5 chế độ** và **Tự Học Kỹ Năng Tuần Tự 0 Ngọc**).
   - Nếu không tùy chỉnh gì, mặc định up tới **`HP 10.000 · KI 1.000 · SĐ 300`** rồi đi hoàn thành **NV #19 (Tambourine Map 6 · Drum Map 10 · Akkuman Map 19 → xong lên NV #20)** theo chế độ ai đủ chỉ số trước làm trước hoặc chờ cả nhóm.

6. **Nâng cấp Lõi & Đồ họa `v3.2.2-beta`:**
   - **Tối ưu Up lâu dài mượt + nhanh:** Khóa chuẩn `AutoPacer` chống trôi nhịp về `+125ms` khi chạy dài ngày, lọc chuẩn gói `cmd=-9` regen `dmg=1` & echo 1-HP, hạ chu kỳ tick chiến đấu xuống `16ms/20ms`.
   - **Sửa sạch `[Soi]` Relay & Full Icon Hành Trang/Quái:** Đồng bộ trực tiếp trạng thái quái sống, vàng, túi, thời gian buff & tự lưu cache hình ảnh công khai (`rms_cache`), tự nối lại `Session_ME2` không rớt icon.
   - **Đồ họa Map Lưới Siêu Nhẹ mặc định:** Loại bỏ cây cối, hiệu ứng tuyết rơi, tia nắng, hào quang sức mạnh để treo nhiều tab siêu nhẹ; hiển thị rõ **Cờ PK** (Cờ Đen / Cờ màu) trên cả Client trực tiếp, tab `[SOI]` và bảng QLTK.
   - **Di chuyển & Bay tàu tức thì:** Khi có TĐLT lướt 1 nhịp êm mượt tới cổng, bay tàu vũ trụ qua hành tinh bấm bỏ qua hoạt ảnh ngay lập tức.
   - **Chiến đấu bắt nhịp Server:** Đồng bộ nhịp đánh theo phản hồi server (`AIMD`) giảm nuốt dame khi lag, tuyệt đối không bỏ sót quái 1 máu.
   - **Cửa hàng làng thông minh, Tự đeo Ván bay ô 10, Auto vứt đồ 2 bước:** Tự kiểm tra đồ đang mặc + giá vàng cached trước khi chạy về làng; tự dùng/đeo Ván bay ở ô số 10; xác nhận vứt đồ 2 bước dứt điểm; hỗ trợ mua Bùa/TĐLT bằng cả Ngọc Xanh và Hồng Ngọc.
