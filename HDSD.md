# HƯỚNG DẪN SỬ DỤNG — MOD X · H TEAM AUTO UP ZIN · 1 CLICK TẠO ACC → QUA NAPPA (`v3.2.5 Full Rust`)

1. **Mở phần mềm & Tự Cập Nhật Nhanh Không Mất Data (Windows Server 2012 R2 → Windows 11):**
   - Giải nén ZIP ra thư mục riêng (ví dụ `C:\ModX_AutoUpSM\`) → chạy thẳng `ModX_HTeam_AutoUpSM.exe`.
   - **100% Pure Rust (`qltk-rs` + `client-rs` + `swarm-rs` + `updater-rs`, `msvcrt.dll` sạch)** — không cần `.NET`, không cần Go, không cần Edge WebView2.
   - Mở bảng QLTK Web tại `http://127.0.0.1:20279` (có thể thu về khay hệ thống để xả RAM trình duyệt, tool vẫn chạy ngầm 24/7).
   - **Cập nhật bản mới 1 Click:** Khi có bản mới, bấm nút **`⬆ Cập nhật`** trên QLTK hoặc bấm đúp chạy `update.exe` — tự tải và cập nhật cả QLTK + Client + Swarm trong vài giây, **bảo toàn 100% thư mục `data/` và `reg_backup/`**.

2. **Nhập tài khoản & Proxy:**
   - Hỗ trợ đầy đủ acc thường & acc `User` ở tất cả các Trạm: `tk|mk`, `tk|mk|sv7`, `User16325...||sv7`, `User16325...|sv7`, `User16325...`.
   - Nhập Proxy tại tab **🌐 Proxy Manager** (HTTP/SOCKS5, hỗ trợ Sticky `-session-`, **Fail-Closed** tuyệt đối không lộ IP gốc khi proxy lỗi).

3. **Dây Chuyền 5 Trạm Khép Kín (1 Click Tạo Acc → Qua Nappa → Up Tự Do):**
   - **Trạm 1 — Reg & Up NV #16:** Tự tạo acc User (`-101`), cộng tiềm năng 3 giai đoạn (`NV#0..12` HP `200`→SĐ · `NV#13..14` `1K/400/300` · `NV#15+` `10K/1K/300`), qua Thách Đấu 10 người → tự đẩy sang Trạm 2.
   - **Trạm 2 — Tiền ĐHVT · 15M SM:** Làm NV #17–19 (Tambourine · Drum · Akkuman) và cày `15.000.000 SM` → tự đẩy sang Trạm 3.
   - **Trạm 3 — Auto ĐHVT:** Canh giờ VN tự ngủ ngoài giờ giải (`0` RAM), tự bật trước `2` phút đi ĐHVT thắng Vòng 2 & báo cáo NV #20.2 → tự đẩy sang Trạm 4.
   - **Trạm 4 — Trung Úy Trắng · Doanh Trại:** Up `25M SM` → gom đội theo khung màu Bang ra Rừng Bamboo M27 đi Doanh Trại hạ Trung Úy Trắng → xong NV #22 (Qua Nappa) → tự đẩy sang Trạm 5.
   - **Trạm 5 — Up Tự Do (Nâng cấp lớn `v3.2.5`):**
     - Tự nhận acc từ Trạm 4, nhập danh sách riêng hoặc bật **`☑ Gộp all acc rảnh (Tr.2–4)`** để mượn toàn bộ acc rảnh/đang ngủ từ Trạm 2–4 đi up ké mà **không làm mất mốc gốc hay lịch ĐHVT/DT**.
     - Khi mốc gốc tới giờ hoặc được bấm chạy, acc **tự nhường khỏi Trạm 5 trong `0ms`** về đúng mốc gốc và tự quay lại Trạm 5 khi mốc gốc ngủ lại.
     - Cấu hình riêng **Mua Bùa nhớ hạn bền vững `0ms`**, **Cộng Chỉ Số riêng**, **Vứt Rác theo ID riêng** (có sẵn bộ 35 ID rác chuẩn `+1755/1756` Hộp quà Cađíc), **Tự Mặc Phụ Kiện động** & **Vứt Cải Trang HSD giữ vĩnh viễn**.

4. **Tính Năng & Vá Lỗi Nổi Bật Ở `v3.2.5`:**
   - **Tự Mặc Phụ Kiện Động Gom Trùng 1 Ô:** Quét hành trang toàn bộ acc online, mỗi món phụ kiện/cải trang/ván bay/pet chỉ hiện 1 ô tích duy nhất — tích chọn là mọi acc có món đó tự mặc ngay lập tức.
   - **Chặn Tự Mở Hộp Quà Sự Kiện & Vứt Cải Trang HSD:** Khóa mở hộp tân thủ chỉ dành cho hộp `ID 963` ở Mốc 1 (`<1.5M SM && NV<=16`); vứt sạch cải trang có hạn sử dụng nhưng giữ nguyên 100% cải trang vĩnh viễn và món đang tích mặc.
   - **Vá 3 Lỗi Lõi:** Chặn gọi đúp 2x API Captcha (cache RAM ảnh trùng + gõ chuẩn Mod PC `200ms/ký tự`), làm sạch `online_accounts` khi tắt acc, chống trùng khu Bang ở Trạm 5 & tự đổi khu khi chết `2` lần liên tiếp hoặc khu đầy `2` lần (dò khu trống tới `K120+`).
   - **Bảo Trì Chuẩn Mod PC · Hết Thể Lực Tự Off · Fresh DNS Super 3 · Combat AIMD 16-Slot:** Nhận đếm ngược bảo trì tự dừng & tự vào lại, tùy chọn hết thể lực (`0/10000`) tự Offline, Fresh DNS `1.1.1.1`/`8.8.8.8` (`<=15s`) đẩy IPv4 tươi qua Proxy, Combat AIMD `415–560ms` + đón quái hồi sinh `0ms`.
