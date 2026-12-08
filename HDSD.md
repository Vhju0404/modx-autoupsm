# HƯỚNG DẪN SỬ DỤNG — MOD X · H TEAM AUTO UP SỨC MẠNH · AUTO-REG USER · DÂY CHUYỀN BANG (v2.5.8)

1. **Mở phần mềm:** Giải nén ZIP ra thư mục riêng (vd `C:\ModX_AutoUpSM\`) → chạy `ModX_HTeam_AutoUpSM.exe` (tương thích Windows Server 2012 R2 → Windows 11, không cần WebView2). Bảng điều khiển tự mở tại `http://127.0.0.1:20279`.
2. **Cài Proxy (khi chạy dàn nhiều acc / tự tạo User):**
   - Vào tab **🌐 Proxy Manager** → dán Proxy HTTP/SOCKS5 (hỗ trợ Sticky Proxy `-session-` tự chia mỗi acc 1 IP riêng & tự xoay khi dính chặn tạo NV).
   - Chưa biết mua Proxy ở đâu hoặc cần tư vấn cấu hình → nhắn thẳng **Zalo Admin (H TEAM): `0961.916.167` ([zalo.me/84961916167](https://zalo.me/84961916167))**.
3. **Cách 1 — Tự Tạo Hàng Loạt Acc User (`-101`) & Cày Theo Mốc:**
   - Tại tab **📋 Dàn Clone** → bấm **⚡ Tạo Acc User**.
   - Nhập số lượng (`1–500`), chọn **Server**, **Profile Mốc** (`Mốc 1 Karin`, `Mốc 2 NV #12 Bang`, `Mốc 3 1tr5 SM`), giữ mục **Ghi đè NV** ở **`Theo Profile Mốc đã chọn`** (hoặc chọn dừng đúng `NV #10` / `NV #12` / số NV bất kỳ).
   - Chọn chế độ chạy ngay: **👻 Rust IOCP ẩn (~50 KB/acc)** hoặc **👁 .NET 10 hiện cửa sổ** → bấm **⚡ Tạo & Bắt Đầu**.
   - Tool tự nhận `User...` từ server, tự lưu vào `data/accounts.json` + backup `data/registered_users.txt`, tự tạo NV + qua 18+ và cày tới đích!
   - Bấm **⤓ Xuất User Chuẩn** để xuất định dạng `User||SV` / `Full Pipe` / `JSON (login_type: 1)` dùng cho tool khác.
4. **Cách 2 — Dùng Tab `🏰 Dây Chuyền Bang` (Bơm Clone NV #12 Vào Loạt Bang Tự Động):**
   - **Chế độ 1 (Acc Chủ Bang — Tự Dò & Tự Duyệt):** Bấm **👑 Thêm Acc Chủ Bang** → dán `user|pass|sv|quota` → tool tự dò tên Bang + sĩ số rồi tự đóng Chủ Bang cho nhẹ RAM → bấm **⚡ Tự Sinh Đủ Acc User** để tự tạo đúng số clone NV #12 còn thiếu → đủ lô `K` clone đạt NV #12, Chủ Bang tự thức dậy duyệt đơn (`-49`) rồi tự đóng!
   - **Chế độ 2 (List Tên Bang):** Bấm **📝 Thêm List Tên Bang** → dán `TenBang|sv|quota` → bấm **⚡ Tự Sinh Đủ Acc User** → clone đạt NV #12 tự chia đều `K` acc/bang, tìm đúng tên Bang gửi đơn rồi xoay acc kế!
   - Acc Chủ Bang được cách ly 100%: không bao giờ farm, đánh quái, di chuyển hay tiêu tiền.
5. **Chạy Dàn Clone Có Sẵn & Xoay Vòng 24/7:**
   - Bấm **＋ Thêm Dàn Clone** dán `user|pass` hoặc `User...||sv7` (hỗ trợ nhập ngược lại file đã xuất).
   - Chỉnh ô **🚀 Luồng** trên thanh đầu trang (`400–500` luồng cho 1 gói Proxy xoay; khuyến nghị `100–150` acc/server đều 3 hành tinh).
   - Bấm **▶ Bật Auto Xoay Vòng** → chọn **👁 1. Chạy hiện tab** hoặc **👻 2. Chạy ẩn tab (Rust IOCP)**. Đang treo ngầm muốn mở hình soi 1 acc bất kỳ → bấm **👁** ngay dòng acc đó.
