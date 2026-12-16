<p align="center">
  <img src="build/promo_banner.png" alt="MOD X · H TEAM — Auto Up Sức Mạnh 1-Click Tự Tạo NV Cày 150Tr SM Win Doanh Trại v2.6.2" width="100%" />
</p>

# MOD X · H TEAM — Auto Up Sức Mạnh · 1-Click Cày Clone Tới `150Tr SM` Win Doanh Trại · Auto-Reg User (`-101`) · Dây Chuyền Bang `v2.6.2`

Bộ công cụ cày dàn Clone **Ngọc Rồng Online (Teamobi)** toàn diện 24/7 — từ **acc trắng 0 SM đến thẳng chỉ số Win Doanh Trại (`20.000.000 SM` · `HP 10K / KI 1K / SĐ 300`) chỉ với 1 Click**, tích hợp **3 Mốc Chuẩn**, **Tự Tạo Acc User (`-101`)**, **Tự Lập Bang 10K Vàng + Làm NV Bò Mộng + Up Nhóm Cắm Vệ Tinh `3/3` Luân Phiên**, **Auto Học Kỹ Năng Tuần Tự 0 Ngọc**, **Auto NV Thách Đấu 3 Chế Độ**, **Auto Mua Đồ Vàng Cửa Hàng Làng** và **Dây Chuyền Bơm Bang**, xây dựng sạch **100% Clean-Room mã nguồn mở (Go + Rust IOCP + .NET 10)** bởi **H TEAM**, tương thích **Windows Server 2012 R2 → Windows 11**.

---

## 🔥 Bản Cập Nhật `v2.6.2` (Đa Ngôn Ngữ VN/EN/ID · Lọc 15 SKH & Sao · Chống Mất Acc Reg · Chống Tụm Khu & Bảo Vệ IP)
- **Đa ngôn ngữ VN / EN (`Universe 1`) / ID (`Naga`) đồng bộ 1-1 giữa C# & Rust:** Nhận diện nhiệm vụ, hội thoại NPC, Bò Mộng và thông báo hệ thống trên cả 3 cụm ngôn ngữ Việt / Anh / Indonesia (`UpSmI18n.cs` ↔ `swarm-rs/src/bot/i18n.rs`).
- **Bảng Lọc Đồ & 15 Bộ SKH trực tiếp trong Profile (`profile_loot_ui.js`):** Chọn nhanh 15 bộ SKH theo hành tinh, giữ đồ theo số sao tối thiểu (`0–7`), tùy chọn xử lý khi đầy rương (`Tiếp tục farm` / `Chốt DONE xoay vòng` / `Về nhà dừng`), nhặt tất cả / lọc ID nhặt & ID bán, cùng ô tự nhập số NV hiển thị sẵn.
- **Chống mất acc Auto-Reg (`-101`) sau crash & Ghi nguyên tử:** Tự đồng bộ khôi phục User từ `reg_backup/registered_users.txt` khi khởi động lại, khóa ghi nguyên tử `MutateAccounts` / `MutateClans` tránh rớt dữ liệu khi chạy nhiều luồng.
- **Chống tụm đông khu & Né Boss chủ động:** Tự giãn khu solo tối đa 3 acc nhà/khu, chặn NV Bò Mộng PvP cướp mất acc đang chạy cốt truyện, tự bật khu né Boss mượt cả bên Rust IOCP lẫn C#.
- **Chặn rò rỉ IP thật & Tối ưu treo 24/7:** Chặn dò cổng trực tiếp khi đã cài Proxy, acc phụ `NV #16` dùng chung Proxy acc chính, chống gửi trùng Captcha đang xử lý, dọn RAM định kỳ mỗi 5 phút, chống lặp vô hạn khi bán rác/cất rương & vá guard tọa độ `(0,0)` lúc học kỹ năng.

## 🔥 Bản Vá `v2.6.1` (Vá Sạch 4 Lỗi NV Hằng Ngày Bò Mộng — Test Sống C# + Rust)
- **Gỡ chặn vào Bò Mộng ở `NV #12` (Dây Chuyền Bang) & `NV #14–15` (Mốc 3):** Acc ở bước chờ vào/lập bang (`NV #12`, chưa có bang) và acc Mốc 3 đang giữ chỉ số tiền Bulon (`NV #14–15`) nay đi nhận & làm NV Bò Mộng bình thường khi bật tính năng (đã kiểm chứng sống cả C# và Rust tại `NV #15.1`).
- **Tắt chuẩn checkbox `Đánh người` / `Đánh quái` (`daily_do_kill` / `daily_do_mob`):** Gỡ `omitempty` ở Go `FarmProfile` giúp lưu đúng giá trị `false` xuống cả C# và Rust (tự hủy ngay NV bị tắt trong 0s, không tự bật lại).
- **Đọc chuẩn tiến độ Bò Mộng có dấu cách & chấm nghìn (`0 / 20`, `8.300 / 8.300`) + log đầy đủ bên Rust (`Bò Mộng giao NV ...`):** Đồng bộ 1-1 giữa C# và Rust, kèm reset timeout `95s` PvP khi nạn nhân máu cao đang tụt máu đều.

## 🔥 Đột Phá Lớn Từ `v2.6.0` — 1-Click "Cụt Tay" Từ Acc Trắng Tới Thẳng Chỉ Số Win Doanh Trại
- **3 Mốc Chuẩn Gọn Sạch (1 Chọn Chạy Thẳng):**
  1. **🥇 Mốc 1 (`moc_1_thanmeo`):** Cày từ acc trắng tới hạ **Thần Mèo Karin (`NV #10`)** — Mở Giao Dịch nhanh gọn.
  2. **🥈 Mốc 2 (`moc_2_vaobang`):** Gặp Sư Phụ nhận **`NV #12` (Vào 1 Bang Hội)** rồi dừng sạch (không ép tự lập bang — dùng hoàn hảo để bơm vào Dây Chuyền Bang có sẵn).
  3. **🏆 Mốc 3 (`moc_3_map12k` — 1-Click Tới Chỉ Số Win Doanh Trại `20M SM`):** Khép kín 100% từ lúc tạo acc tới khi đạt đủ chỉ số đi Doanh Trại không cần đụng tay:
     - **Giai đoạn 1 (Khởi động & Bang Hội):** Tự tạo acc User / làm cốt truyện đầu game (`NV #1 → #12`), tự xoay vòng 1 acc làm NV Bò Mộng kiếm 10K vàng (hoặc đánh quái / kẹp acc phụ) để **tự lập Bang** rồi tự động kéo cả dàn vào cùng 1 Bang, tự cho & xin đậu bang.
     - **Giai đoạn 2 (NV Bang 1 & Up Chỉ Số Tiền Bulon):** Xong Heo Rừng (`NV #13`) → đạt `1M SM` lấy Truyện Đôrêmon (`NV #14`) → trước khi đụng **50 Bulon / Ukulele / Quỷ Mập (`NV #15`)**, cả bang tự gom lại mỗi bang 1 khu riêng (mặc định Thung Lũng Đen `Map 37`), cắm đủ `3/3` Vệ Tinh luân phiên và **tự cộng tiềm năng cân bằng 3 bậc tới thẳng mốc chuẩn Win Doanh Trại `HP 10.000 / KI 1.000 / SĐ 300`** (kể cả khi bỏ trống ô cấu hình, hoặc theo mốc người dùng tự đặt) rồi mới đồng loạt đi đánh Bulon (chống chết oan & KS).
     - **Giai đoạn 3 (Auto Thách Đấu `NV #16` & Mua Đồ Vàng):** Xong Bulon tự qua **`NV #16` (Thách Đấu Thắng 10 Người)** với 3 chế độ (mặc định tự đẻ acc User cờ đen dùng 1 lần ra khu vắng đánh xong tự hủy trong ~2 phút); đủ `3.2M SM` + có vàng tự ghé **Appule / Bunma / Dende** bán rác & mặc dần đủ 5 món (Găng → Áo → Quần → Giày → Rada) bằng vàng 0 tốn ngọc.
     - **Giai đoạn 4 (Map `12K` Thung Lũng Namếc → `20M SM` DONE):** Xong `NV #16` cả bang tự dồn qua **Thung Lũng Namếc (`Map 10` — quái 12K HP, hoặc Thành phố Vegeta / Đông Nam Karin tùy chọn)**, vẫn giữ tự cắm `3/3` Vệ Tinh luân phiên, tự mua Bùa Hạt Mít + TĐLT nếu có ngọc, né Boss nhóm riêng biệt (`|p16`) giữ chặt khu đang còn Vệ Tinh, **up 1 mạch tới `20.000.000 SM` tự chốt `DONE`**!
- **Tối Ưu & Vá Sạch Thực Chiến `10/10` Acc Song Song (`5 C# .NET 10 + 5 Rust IOCP` trên `Super 3`):**
  - **Vá trạng thái cờ đen `cFlag = 8` sau reconnect C#:** Reset cờ khi rớt mạng + tự đồng bộ lại `getFlag` nếu đánh hụt 2 nhịp, giúp cả C# và Rust ăn trọn `10/10` `NV #16` & giữ nguyên `+10%` TNSM Cờ Đen.
  - **Né Boss nhóm chuẩn tách cụm `|p16` & khóa khu đang có Vệ Tinh:** Khi hết hạn né Boss 10 phút không bỏ ngang bãi đang còn `3/3` Vệ Tinh; tự chuyển khu mới khi gặp Boss ở Map 12K.
  - **Mẹo tháo giáp vào Tháp Karin chạy mượt cả cổng đi bộ `M1 → M47`**, tự nhả kẹt XMap sau `15s` khi có lệnh mới, tự thoát khu bị KS solo sau `75s`, khóa bảo vệ acc đang làm cốt truyện `NV <= 12` không bị kéo làm NV Bò Mộng thừa.

---

## ⚡ Trọn Bộ Chức Năng Full-Stack (Cả Ẩn Tab Rust IOCP & Hiện Tab `.NET 10`)

### 1. ⚡ Tự Đăng Ký Hàng Loạt Acc User (`-101`) & Xuất File Chuẩn
- **1-Click tạo `1 – 500` acc User trắng (`⚡ Tạo Acc User`):** Tự gửi gói `-101`, nhận `User...` thật từ server TeaMobi (đăng nhập `type = 1` không cần mật khẩu), tự tạo nhân vật + tự xác nhận 18+ + tự nhập mã tân thủ.
- **Chống mất acc tuyệt đối:** Lưu atomic vào `data/accounts.json` + tự backup tức thì ra `data/registered_users.txt` và `reg_backup/registered_users.txt`.
- **Nút `⤓ Xuất User Chuẩn` cho tool khác:** Đủ 4 định dạng (`User||SV`, `User||SV|TenNV|HanhTinh|NV|SM|TrangThai`, `Chỉ tên User`, `JSON` kèm `login_type: 1, host, port`), tương thích thẳng với **Auto Win Doanh Trại** và các tool khác của H TEAM.

### 2. 🏰 Tự Lập Bang `10K` Vàng + Up Nhóm Cắm Vệ Tinh `3/3` + Dây Chuyền Bơm Bang
- **Tự lập bang không cần đụng tay:** Tự xoay 1 acc làm NV Bò Mộng kiếm `10K` vàng (chặn tuyệt đối bấm nhầm *Hoàn thành nhanh 200 ngọc*) → lập bang → tự duyệt kéo cả đội vào bang.
- **Up chung & tách khu theo từng Bang:** Chạy nhiều bang cùng lúc tự tách mỗi bang 1 khu riêng, trước khi vào bang tự chọn khu vắng né đám đông; cắm đủ `3/3` Vệ Tinh luân phiên theo danh sách không cắm chồng.
- **Dây Chuyền Bơm Bang (2 Chế Độ):**
  - **👑 Chế Độ 1 (Acc Chủ Bang tự dò & tự duyệt `-49`):** Cách ly `clan_leader` 100% (chỉ đọc sĩ số & duyệt đơn đúng danh sách clone, không farm, không di chuyển), đủ quota tự đóng Chủ Bang xả RAM.
  - **📝 Chế Độ 2 (List Tên Bang):** Tự chia đều `K` acc/bang, khớp chính xác tên bang (`-47`), đầy tự xoay bang kế tiếp.

### 3. 📚 Tự Học Kỹ Năng Tuần Tự `0` Ngọc + Combo `27` Skill + Skill `3` Thông Minh
- Tự chạy tới Sư Phụ gần nhất (**Quy Lão / Guru / Vua Vegeta**) đặt học từng cấp tuần tự bằng Tiềm Năng (chặn tuyệt đối *Học cấp tốc bằng ngọc*), hiển thị đồng hồ đếm ngược & tự quay về nhận rồi đặt học cấp kế tiếp.
- Hỗ trợ chọn **Combo 27 Skill 3 hành tinh**, bật/tắt tự dùng sách đấm/chưởng miễn phí, và **Skill 3 thông minh**: Xayda tự gồng **Tái Tạo Năng Lượng (`<30%` HP/KI)**, Namếc tự **Trị Thương / Hồi Sinh đồng đội cùng khu**.

### 4. ⚔️ Auto NV Thách Đấu (`NV #16`) 3 Chế Độ & Mua Đồ Vàng / Vứt Rác ID
- **3 chế độ Thách Đấu:** (1) Tự sinh acc User cờ đen dùng 1 lần ra khu vắng đánh xong tự hủy, (2) Nhập acc phụ mục tiêu cố định, (3) Các acc tự thách đấu lẫn nhau; tự tắt ăn đậu ở nhà trong lúc thách đấu để đánh dứt khoát.
- **Auto bán rác & mua đồ vàng theo mốc SM:** Tự ghé **Appule / Bunma / Dende** mua dần theo thứ tự ưu tiên món do người dùng sắp xếp (Găng / Áo / Quần / Giày / Rada — khuyến nghị server VIP & Super).
- **Auto vứt rác theo ID & Hành trang Dọc/Ngang hiện ID:** Tùy chỉnh danh sách ID rác + tốc độ vứt (ms), khóa cứng bảo vệ đồ SKH, đồ có sao, đậu thần, TĐLT, vệ tinh, ngọc, thỏi vàng; cửa sổ game `.NET 10` có nút **Ngang/Dọc** hiện trực tiếp ID vật phẩm, đồng hồ Bùa Hạt Mít, xóa cây cỏ & tắt chat thế giới siêu nhẹ.

### 5. 🚀 Nhân Lai Rust IOCP Siêu Nhẹ (`~50 KB/acc`) + `.NET 10` Win32 (`0` Unity)
- **Rust IOCP (`game\nro-swarm.exe`):** Chạy `500/500` acc chỉ tốn `~26 MB` RAM (`~50 KB/acc`, `0%` GPU), chạy thẳng **Windows Server 2012 R2 → Windows 11**.
- **Chuyển nóng 1 chạm Hiện ⇄ Ẩn:** Treo ngầm cả dàn bằng Rust IOCP, muốn soi trực tiếp hình ảnh acc nào bấm **👁** mở ngay cửa sổ `.NET 10` sạch; thu gọn Web QLTK về khay hệ thống (System Tray) để xả RAM trình duyệt.
- **Lõi Combat & Nhặt Đồ chuẩn Server-Authoritative:** Khóa mục tiêu tới khi server xác nhận chết (`0` sót quái `1 HP`), TĐLT `InstantBlinkTo`, tự ăn đùi gà & thu/nâng cây đậu 0 ngọc, tự mua Bùa Hạt Mít + TĐLT, Sticky Proxy tự xoay từng acc & tích hợp sẵn giải Captcha qua `antibug.online`.

> 🔓 **100% FULL MÃ NGUỒN MỞ — CLEAN-ROOM — NÓI KHÔNG VỚI KEYLOG:**
> Toàn bộ source Go (QLTK), Rust (IOCP Swarm) và C# `.NET 10` đều công khai, không obfuscate, tự build sạch 1 click qua `build.bat`. Mật khẩu mã hóa AES-256-GCM cục bộ trong `data/`. **Cứ quăng thẳng source cho AI (ChatGPT / Gemini / Claude) soi sạch từng dòng!**

> 📖 **Xem hướng dẫn chi tiết:** **[HDSD.md](HDSD.md)** *(hoặc mở `HDSD.txt` trong bản ZIP tải về)*

## 📌 Khuyến Nghị Dàn Acc & Hỗ Trợ
- Chạy **Mốc 3 (Win Doanh Trại `20M SM`)**: Gom theo từng cụm **5 – 10 acc cùng Server / cùng Bang** để tự lập bang, cắm đủ `3/3` Vệ Tinh luân phiên và kéo SM nhanh nhất.
- Dàn lớn **500 – 1.000 acc** nên rải qua **5 – 7 server**; **1 gói Proxy xoay (Sticky)** kéo mượt **400 – 500 luồng**.
- Hỗ trợ Proxy & setup trực tiếp: **Zalo Admin (H TEAM): `0961.916.167` ([zalo.me/84961916167](https://zalo.me/84961916167))**.
- Trang tải chính thức & tra cứu 21 Server: **[antibug.online](https://antibug.online)**.

## 🚀 Cách Mở Nhanh
Giải nén ZIP ra thư mục riêng → chạy **`ModX_HTeam_AutoUpSM.exe`** → trình điều khiển Web QLTK mở tại `http://127.0.0.1:20279`.
