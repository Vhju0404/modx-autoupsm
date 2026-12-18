# HƯỚNG DẪN SỬ DỤNG — MOD X · H TEAM AUTO UP SỨC MẠNH · 1-CLICK TỚI CHỈ SỐ WIN DOANH TRẠI (`v3.0.0 Full Rust`)

1. **Mở phần mềm (Giải nén là chạy ngay):** Giải nén ZIP ra thư mục riêng (vd `C:\ModX_AutoUpSM\`) → chạy thẳng `ModX_HTeam_AutoUpSM.exe`.
   - **100% Pure Rust** (`qltk-rs` + `swarm-rs` + `viewer-rs`), chạy trực tiếp từ **Windows Server 2012 R2 → Windows 11**, **không** cần cài `.NET`, **không** cần Go, **không** cần Edge WebView2.
   - Cửa sổ QLTK Win32 thuần siêu nhẹ (`~10 MB` RAM) kèm trang Web Cài Đặt tự mở tại `http://127.0.0.1:20279`.
2. **Cài Proxy (khi chạy dàn nhiều acc / tự tạo User):**
   - Vào tab **🌐 Proxy Manager** → dán Proxy HTTP/SOCKS5 (hỗ trợ Sticky Proxy `-session-` tự chia mỗi acc 1 IP riêng, cơ chế **Fail-Closed** tuyệt đối không lộ IP máy thật khi proxy lỗi).
   - Cần tư vấn Proxy hoặc cấu hình → nhắn thẳng **Zalo Admin (H TEAM): `0961.916.167` ([zalo.me/84961916167](https://zalo.me/84961916167))**.
3. **Chọn 1 Trong 3 Mốc Chuẩn (`🎯 Profile Theo Mốc`):**
   - **🥇 Mốc 1 — Thần Mèo Karin (`NV #10`):** Cày acc trắng mở Giao Dịch rồi dừng.
   - **🥈 Mốc 2 — Vào Bang Hội (`NV #12`):** Chạy tới lúc gặp Sư Phụ nhận NV vào bang là dừng (không tự lập bang, dùng bơm vào Dây Chuyền Bang có sẵn).
   - **🏆 Mốc 3 — Map `12K` Tới Thẳng Chỉ Số Win Doanh Trại (`20M SM`):**
     - Để mặc định không cần nhập gì phức tạp: tool tự làm cốt truyện → tự kiếm `10K` vàng lập bang & gom cả bang vào cùng 1 khu → tự cắm `3/3` Vệ Tinh → trước khi đánh 50 Bulon/Ukulele/Quỷ Mập (`NV #15`) tự giữ bang up & cộng tiềm năng tới thẳng **`HP 10.000 / KI 1.000 / SĐ 300`** (hoặc mốc SM/chỉ số tự đặt) → xong Bulon tự làm **`NV #16` Thách Đấu 10 Người** bằng **Pool Đa Bia song song** (`1 bia / 2 thợ săn`, tối đa `12` bia/server, tự tách khu & tự thừa kế proxy của thợ săn, xong tự hủy sạch) → đủ vàng tự mua đồ cửa hàng làng → tự kéo cả bang sang **Thung Lũng Namếc (`Map 10` — quái `12K` HP)** cắm Vệ Tinh + Bùa + TĐLT up 1 mạch tới **`20.000.000 SM`** là báo `DONE`!
     - Người dùng vẫn có thể tùy chỉnh riêng mốc SM dừng, mốc HP/KI/SĐ, map sau `NV #16` (**Thung Lũng Namếc `Map 10`**, **Thành Phố Vegeta `Map 19`**, **Đông Nam Guru `Map 34`**, **Đông Karin `Map 6`**, **Đông Nam Karin `Map 111`**), thứ tự mua đồ vàng, lộ trình học kỹ năng tuần tự `0` ngọc & chế độ thách đấu `NV #16`.
4. **Cách 1 — Tự Tạo Hàng Loạt Acc User (`-101`) & Cày 1-Click:**
   - Tab **📋 Dàn Clone** → bấm **⚡ Tạo Acc User** → nhập số lượng (`1–500`), chọn **Server** và **Profile** (vd Mốc 3 Win Doanh Trại) → bấm **⚡ Tạo & Bắt Đầu**.
   - Xong chỉ số bấm **⤓ Xuất User Chuẩn** (`User||SV` / `Full Pipe` / `JSON`) để nạp thẳng sang tool **Auto Win Doanh Trại** hoặc tool khác.
5. **Cách 2 — Dây Chuyền Bơm Bang (`🏰 Dây Chuyền Bang`):**
   - Hỗ trợ **Chế Độ 1 (Acc Chủ Bang tự dò & tự duyệt `-49`, cách ly 100%)** và **Chế Độ 2 (List Tên Bang thủ công)**.
6. **Chạy Dàn Clone SLL 24/7 & Chuyển Nóng Ngầm ⇄ Có Hình:**
   - Bấm **＋ Thêm Dàn Clone** dán `user|pass` hoặc `User...||sv7` → chỉnh ô **🚀 Luồng** → bấm **▶ Treo Ngầm** (1 bộ não Rust IOCP duy nhất `game\nro-swarm.exe`, tự chia shard `30–50` acc/tiến trình) hoặc **▶ Mở Có Hình**.
   - Đang treo ngầm muốn soi trực tiếp cửa sổ game của 1 acc bất kỳ bấm **👁 Soi Tab** (`game\nro-viewer.exe`) — gắn trực tiếp vào phiên Rust đang chạy, **không cần thoát game đăng nhập lại**, đóng cửa sổ vẫn treo ngầm bình thường.
