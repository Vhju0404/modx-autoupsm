<p align="center">
  <img src="build/promo_banner.png" alt="MOD X · H TEAM — Auto Up Sức Mạnh 1-Click Tới Thẳng Chỉ Số Win Doanh Trại v3.1.0 Full Rust" width="100%" />
</p>

# MOD X · H TEAM — Auto Up Sức Mạnh Theo Mốc · 100% Full Rust · 3 Khu Vực Tách Biệt (`Dàn Clone` · `Tự Tham Gia Bang` · `Setup Tới Win DT`) `v3.2.0-beta`

Bộ công cụ cày dàn Clone **Ngọc Rồng Online (Teamobi)** toàn diện 24/7 — từ **acc trắng 0 SM đến thẳng chỉ số Win Doanh Trại (`20.000.000 SM` · `HP 10K / KI 1K / SĐ 300`) chỉ với 1 Click**, tích hợp **3 Mốc Chuẩn**, **Tự Tạo Acc User (`-101`)**, **Tự Lập Bang 10K Vàng + Làm NV Bò Mộng + Up Nhóm Cắm Vệ Tinh `3/3` Luân Phiên**, **Auto Học Kỹ Năng Tuần Tự 0 Ngọc**, **Pool Đa Bia NV Thách Đấu (`NV #16`) Song Song**, **Auto Mua Đồ Vàng Cửa Hàng Làng** và **Dây Chuyền Bơm Bang**, viết lại **100% Pure Rust Clean-Room (`qltk-rs` + `client-rs` + `swarm-rs`)** bởi **H TEAM** — giải nén chạy thẳng từ **Windows Server 2012 R2 → Windows 11**, **0 `.NET` · 0 Go · 0 Edge WebView2**.

---

## 🔥 Nâng Cấp Mới Ở `v3.2.0-beta Full Rust` — 3 Khu Vực Data Độc Lập · Map Lưới Siêu Nhẹ · Bắt Nhịp Dame Chuẩn Server
- **3 Khu vực tách biệt hoàn toàn 100% data (chỉ dùng chung Server & Proxy):**
  1. **📋 Dàn Clone + 🎯 Profile Theo Mốc:** Cộng tiềm năng 3 giai đoạn cố định (`NV#0..12` HP `200`→SĐ · `NV#13..14` `1K/400/300` · `NV#15+` `10K/1K/300`), hoàn thành **NV #16 (Thách Đấu thắng 10 người)** là ngưng sạch và tự động nạp acc sang Tab **🏆 Setup Tới Win DT**.
  2. **🏰 Tự Tham Gia Bang:** Tool mini độc lập nhập Chủ Bang (chỉ tiêu từng bang) + Acc Cần Vào Bang, tùy chọn rời bang cũ an toàn, nhận đủ chỉ tiêu tự báo xong & đóng tab.
  3. **🏆 Setup Tới Win DT (dưới cùng sidebar):** Áp dụng riêng cho acc đã xong NV #16, bảng bãi up theo Bang tách riêng, chứa đầy đủ bộ **Cộng Tiềm Năng tùy chỉnh (mặc định `10K HP / 1K KI / 300 SĐ`)** + **Tự Học Kỹ Năng Tuần Tự 0 Ngọc**, hoàn thành **NV #19 (Tambourine · Drum · Akkuman → lên NV #20)**.
- **Đồ họa & Lõi Engine `v3.2.0`:** Nhập acc `User` chuẩn Mod PC ở cả 3 khu vực (`User||sv`, `User|sv`, `User`), Map Lưới mặc định tắt cây cối/tuyết rơi/hào quang, hiện rõ Cờ PK cả tab `[SOI]` lẫn QLTK, lướt TĐLT 1 nhịp êm mượt & skip tàu vũ trụ tức thì, bắt nhịp đánh theo ACK server, auto vứt đồ xác nhận 2 bước, mua đồ shop làng có cache giá vàng + kiểm tra đồ mặc, tự đeo ván bay ô 10, hỗ trợ Hồng Ngọc mua Bùa/TĐLT.

## 🔥 Đột Phá Lớn Ở `v3.1.0 Full Rust` — Client Full v250 Thuần Rust + Swarm SLL · Giải Nén Chạy Thẳng 2012 R2+
- **100% Pure Rust (`rustc 1.77.2` · `msvcrt.dll` clean):**
  - **`ModX_HTeam_AutoUpSM.exe` (`qltk-rs`):** Giao diện Win32 thuần siêu nhẹ (`~10 MB` RAM) + Web Cài Đặt cục bộ `http://127.0.0.1:20279`, chia shard tự động (`40` acc/tiến trình) chống sập dây chuyền khi treo SLL `100–1.000+` acc.
  - **`game\nro-client.exe` (`client-rs`):** Client NRO v250 thuần Rust **đầy đủ 1-to-1 bản gốc** (Thanh Skill `1..10`, Panel `5` tab, Hành Trang, Nhiệm Vụ, Kỹ Năng, Bang Hội, Khu Vực, Shop, Chat, cầm tay phím/chuột mượt `30 FPS`, phím tắt `F2` HUD · `F3` Tạm dừng cầm tay · `F4` Eco) chạy chung đúng 1 bộ não `BotFsm` với `nro-swarm`.
  - **`game\nro-swarm.exe` (`swarm-rs`):** Bộ não Tokio IOCP siêu nhẹ cho chế độ **Treo Ngầm SLL** (`~0.6 MB` RAM/acc, `0%` GPU), dùng chung 100% SSOT `BotFsm` cho chiến đấu, XMap, cốt truyện, Bò Mộng, bang hội, thách đấu, nhặt đồ và giải Captcha.
- **3 Mốc Chuẩn Gọn Sạch (1 Chọn Chạy Thẳng):**
  1. **🥇 Mốc 1 (`moc_1_thanmeo`):** Cày từ acc trắng tới hạ **Thần Mèo Karin (`NV #10`)** — Mở Giao Dịch nhanh gọn.
  2. **🥈 Mốc 2 (`moc_2_vaobang`):** Gặp Sư Phụ nhận **`NV #12` (Vào 1 Bang Hội)** rồi dừng sạch (không ép tự lập bang — dùng hoàn hảo để bơm vào Dây Chuyền Bang có sẵn).
  3. **🏆 Mốc 3 (`moc_3_map12k` — 1-Click Tới Chỉ Số Win Doanh Trại `20M SM`):** Khép kín 100% từ lúc tạo acc tới khi đạt đủ chỉ số đi Doanh Trại không cần đụng tay:
     - **Giai đoạn 1 (Khởi động & Bang Hội):** Tự tạo acc User / làm cốt truyện đầu game (`NV #0 → #12`) chuẩn đủ 3 hành tinh (**Xayda / Trái Đất / Namếc**), qua mượt Thằn lằn/Phi long/Quỷ bay mẹ (`NV #8.1`), Tàu Pảy Pảy (`NV #10.1` kể cả retry), tự xoay vòng làm NV Bò Mộng kiếm 10K vàng để **tự lập Bang** rồi kéo cả đội vào chung 1 Bang (`-49` có tự resync), tự cho & xin đậu bang.
     - **Giai đoạn 2 (NV Bang 1 & Up Chỉ Số Tiền Bulon):** Xong Heo Rừng (`NV #13`) → đạt `1M SM` lấy Truyện Đôrêmon (`NV #14`) → trước khi đụng **50 Bulon / Ukulele / Quỷ Mập (`NV #15`)**, cả bang tự gom lại mỗi bang 1 khu riêng, cắm đủ `3/3` Vệ Tinh luân phiên và **tự cộng tiềm năng cân bằng tới mốc chuẩn `HP 10.000 / KI 1.000 / SĐ 300`** (hoặc mốc SM người dùng tự đặt) rồi mới đồng loạt đi đánh Bulon.
     - **Giai đoạn 3 (Pool Đa Bia `NV #16` Song Song & Mua Đồ Vàng):** Xong Bulon tự qua **`NV #16` (Thách Đấu Thắng 10 Người)** với cơ chế **Pool Đa Bia song song** (`1 bia / 2 thợ săn`, tối đa `12` bia/server, phân bổ theo hành tinh, tự tách khu không đụng nhau, tự thừa kế proxy Fail-Closed từ thợ săn với sticky session riêng và tự hủy sạch khi xong); đủ vàng tự ghé **Appule / Bunma / Dende** bán rác & mặc dần đủ 5 món (Găng → Áo → Quần → Giày → Rada) 0 tốn ngọc.
     - **Giai đoạn 4 (Map `12K` Thung Lũng Namếc → `20M SM` DONE):** Xong `NV #16` cả bang tự dồn qua **Thung Lũng Namếc (`Map 10` — quái 12K HP, hoặc TP Vegeta / Đông Nam Guru / Đông Karin / Đông Nam Karin tùy chọn)**, giữ chặt khu đang cắm `3/3` Vệ Tinh, tự mua Bùa Hạt Mít + TĐLT nếu có ngọc, né Boss nhóm riêng biệt (`|p16`), **up 1 mạch tới `20.000.000 SM` tự chốt `DONE`**!

---

## ⚡ Trọn Bộ Chức Năng Full Rust

### 1. ⚡ Tự Đăng Ký Hàng Loạt Acc User (`-101`) & Xuất File Chuẩn
- **1-Click tạo `1 – 500` acc User trắng (`⚡ Tạo Acc User`):** Tự gửi gói `-101`, nhận `User...` thật từ server TeaMobi (đăng nhập `type = 1` không cần mật khẩu), tự tạo nhân vật + tự xác nhận 18+ + tự nhập mã tân thủ.
- **Chống mất acc tuyệt đối:** Lưu atomic vào `data/accounts.json` + tự backup tức thì ra `data/registered_users.txt` và `reg_backup/registered_users.txt`.
- **Nút `⤓ Xuất User Chuẩn` cho tool khác:** Đủ 4 định dạng (`User||SV`, `User||SV|TenNV|HanhTinh|NV|SM|TrangThai`, `Chỉ tên User`, `JSON` kèm `login_type: 1, host, port`), tương thích thẳng với **Auto Win Doanh Trại** và các tool khác của H TEAM.

### 2. 🏰 Tự Lập Bang `10K` Vàng + Up Nhóm Cắm Vệ Tinh `3/3` + Dây Chuyền Bơm Bang
- **Tự lập bang không cần đụng tay:** Tự xoay acc làm NV Bò Mộng kiếm `10K` vàng (chặn tuyệt đối bấm nhầm *Hoàn thành nhanh 200 ngọc*) → lập bang → tự duyệt kéo cả đội vào bang.
- **Up chung & tách khu theo từng Bang:** Chạy nhiều bang cùng lúc tự tách mỗi bang 1 khu riêng, trước khi vào bang tự chọn khu vắng né đám đông; cắm đủ `3/3` Vệ Tinh luân phiên theo danh sách không cắm chồng.
- **Dây Chuyền Bơm Bang (2 Chế Độ):**
  - **👑 Chế Độ 1 (Acc Chủ Bang tự dò & tự duyệt `-49`):** Cách ly `clan_leader` 100% (chỉ đọc sĩ số & duyệt đơn đúng danh sách clone, không farm, không di chuyển), đủ quota tự đóng Chủ Bang xả RAM.
  - **📝 Chế Độ 2 (List Tên Bang):** Tự chia đều `K` acc/bang, khớp chính xác tên bang (`-47`), đầy tự xoay bang kế tiếp.

### 3. 📚 Tự Học Kỹ Năng Tuần Tự `0` Ngọc + Combo `27` Skill + Skill `3` Thông Minh
- Tự chạy tới Sư Phụ gần nhất (**Quy Lão / Guru / Vua Vegeta**) đặt học từng cấp tuần tự bằng Tiềm Năng (chặn tuyệt đối *Học cấp tốc bằng ngọc*), hiển thị đồng hồ đếm ngược & tự quay về nhận rồi đặt học cấp kế tiếp.
- Hỗ trợ chọn **Combo 27 Skill 3 hành tinh**, bật/tắt tự dùng sách đấm/chưởng miễn phí, và **Skill 3 thông minh**: Xayda tự gồng **Tái Tạo Năng Lượng (`<30%` HP/KI)**, Namếc tự **Trị Thương / Hồi Sinh đồng đội cùng khu**.

### 4. ⚔️ Pool Đa Bia NV Thách Đấu (`NV #16`) & Mua Đồ Vàng / Vứt Rác ID
- **Pool Đa Bia song song:** Tự scale theo số thợ săn (`1 bia / 2 thợ săn`, trần `12` bia/server), phân bổ theo hành tinh & tự tách khu (`avoid_zones`), tránh cảnh hàng trăm acc xếp hàng ăn 1 bia; tự dọn sạch bia khi hoàn thành `NV #16`. Hỗ trợ đủ 3 chế độ (Pool bia tự sinh / Acc phụ cố định / Tự thách đấu nhau).
- **Auto bán rác & mua đồ vàng theo mốc SM:** Tự ghé **Appule / Bunma / Dende** mua dần theo thứ tự ưu tiên món do người dùng sắp xếp (Găng / Áo / Quần / Giày / Rada — khuyến nghị server VIP & Super).
- **Auto vứt rác theo ID:** Tùy chỉnh danh sách ID rác + tốc độ vứt (ms), khóa cứng bảo vệ đồ SKH, đồ có sao, đậu thần, TĐLT, vệ tinh, ngọc, thỏi vàng.

### 5. 🚀 Lõi Combat Chuẩn Server-Authoritative & Proxy Fail-Closed
- **Cấm bỏ sót quái 1 HP & chống lỗi đánh không mất máu:** Khóa mục tiêu tới khi server xác nhận `MOB_DIE`, TĐLT `InstantBlinkTo`, tự ăn đùi gà & thu/nâng cây đậu 0 ngọc, tự mua Bùa Hạt Mít + TĐLT, tích hợp giải Captcha qua `antibug.online`.
- **Proxy Fail-Closed tuyệt đối:** Mọi proxy HTTP/SOCKS5 lỗi hoặc sai định dạng đều dừng an toàn, không bao giờ tự rớt sang IP máy thật.

> 🔓 **100% FULL RUST MÃ NGUỒN MỞ — CLEAN-ROOM — NÓI KHÔNG VỚI KEYLOG:**
> Toàn bộ source Rust (`qltk-rs`, `client-rs`, `swarm-rs`) đều công khai, không obfuscate, tự build sạch 1 click qua `build.bat` (kèm DLL Import Audit Win Server 2012 R2). Mật khẩu mã hóa AES-256-GCM cục bộ trong `data/`. **Cứ quăng thẳng source cho AI (ChatGPT / Gemini / Claude) soi sạch từng dòng!**

> 📖 **Xem hướng dẫn chi tiết:** **[HDSD.md](HDSD.md)** *(hoặc mở `HDSD.txt` trong bản ZIP tải về)*

## 📌 Khuyến Nghị Dàn Acc & Hỗ Trợ
- Chạy **Mốc 3 (Win Doanh Trại `20M SM`)**: Gom theo từng cụm **5 – 10 acc cùng Server / cùng Bang** để tự lập bang, cắm đủ `3/3` Vệ Tinh luân phiên và kéo SM nhanh nhất.
- Dàn lớn **500 – 1.000 acc** nên rải qua **5 – 7 server**; **1 gói Proxy xoay (Sticky)** kéo mượt **400 – 500 luồng**.
- Hỗ trợ Proxy & setup trực tiếp: **Zalo Admin (H TEAM): `0961.916.167` ([zalo.me/84961916167](https://zalo.me/84961916167))**.
- Trang tải chính thức & tra cứu 21 Server: **[antibug.online](https://antibug.online)**.

## 🚀 Cách Mở Nhanh
Giải nén ZIP ra thư mục riêng → chạy thẳng **`ModX_HTeam_AutoUpSM.exe`** → mở QLTK Win32 & Web Cài Đặt tại `http://127.0.0.1:20279`.
