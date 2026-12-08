<p align="center">
  <img src="build/promo_banner.png" alt="MOD X · H TEAM — Auto Up Sức Mạnh &amp; Auto-Reg User + Dây Chuyền Bang v2.5.8" width="100%" />
</p>

# MOD X · H TEAM — Auto Up Sức Mạnh · Tự Reg Acc User (-101) · Dây Chuyền Bơm Bang v2.5.8

Bộ công cụ cày dàn Clone **Ngọc Rồng Online (Teamobi)** toàn diện 24/7 — tích hợp **Tự Tạo Acc User (`-101`)**, **Xuất User Chuẩn cho tool khác**, **Dây Chuyền Bơm Bang 2 Chế Độ (Chủ Bang Tự Duyệt / List Tên Bang)** và **3 Mốc Cày Sức Mạnh**, xây dựng sạch **100% Clean-Room mã nguồn mở (Go + Rust IOCP + .NET 10)** bởi **H TEAM**, tương thích **Windows Server 2012 R2 → Windows 11**.

---

## 🔥 Nâng Cấp Lớn Ở v2.5.8 (Đồng Bộ C# & Rust 1-1)
- **Lõi Chiến Đấu Mượt & Không Bỏ Sót Quái 1 Máu (Lock-Until-Dead):** Bỏ hoàn toàn lỗi đứng treo bậc thềm `48px` trên đầu quái đất; bám chuẩn tâm server (`xFirst/yFirst`) & tâm cụm quái, khóa chặt mục tiêu tới khi server xác nhận chết (`cmd=-12`), ưu tiên quét quái `1 HP → mất máu → gần nhất`.
- **TĐLT `InstantBlinkTo` + Zero-Chase & Tự Mua TĐLT Cửa Hàng Làng:** Khi bật TĐLT, đang hồi chiêu đứng im không rượt, hết hồi chiêu nháy 1 gói thẳng tâm cụm + xả đòn cùng tick (tự lùi hop 108px nếu dính `RESET_POINT`). Tự mua TĐLT tại cửa hàng làng sau NV#7.1 (dùng cả ngọc xanh + hồng ngọc), tự bật Cờ PK (+TNSM) kèm cầu chì tự tắt cờ 10p nếu chết 5 lần/phút.
- **Nhịp Đánh Sát Trần Server & Fix Chiêu Khởi Đầu Rust (`cmd=-30 sub=23`):** Cooldown chuẩn `max(320ms, cd + 15ms)`, lọc sạch chiêu hỗ trợ, chống spam `selectSkill`, hạ tick FSM Rust xuống `80ms`, nhận chiêu khởi đầu/sách kỹ năng tức thì không cần reconnect, tự đổi khu né KS chuẩn `>= max_players_zone`.
- **Chống Kẹt Tháp Karin (46→47), Lòng Đất Map 47 & Dẫn Đường BFS:** Rơi đúng cột tâm Tháp Karin (`|cx - 100| <= 96`), leo thuần dọc thoát lòng đất Map 47, TilePathfinder BFS vượt vách núi, watchdog tự gỡ kẹt bước NV phi-combat, RAM cache `MapTemplate` + chế độ hình siêu nhẹ **Eco Grid**.

---

## ⚡ Tính Năng Chủ Lực (Auto-Reg User & Bơm Bang)

### 1. ⚡ Tự Đăng Ký Hàng Loạt Acc User (`-101`) & Xuất File Chuẩn
- **1-Click tạo 1 – 500 acc User trắng (`⚡ Tạo Acc User`):** Tự gửi gói `-101`, nhận tên `User...` thật từ server NRO (không cần mật khẩu, tự đăng nhập `type = 1`), tự tạo nhân vật + tự qua xác nhận 18+ + tự nhập mã tân thủ.
- **Tùy chọn mục tiêu linh hoạt:** Mặc định **`Theo Profile Mốc đã chọn`** (`NV = 0`), hoặc ghi đè dừng chính xác tại bất kỳ nhiệm vụ nào (`NV #10 Thần Mèo`, `NV #12 Vào Bang`, hoặc nhập số NV + SM riêng).
- **Chống mất acc tuyệt đối:** Tự lưu atomic vào `data/accounts.json` + tự backup tức thì ra `data/registered_users.txt` và `reg_backup/registered_users.txt` (khóa Mutex đa tiến trình, retry ACK tới khi lưu xong).
- **Nút `⤓ Xuất User Chuẩn` cho tool khác:** Hỗ trợ đủ 4 định dạng chuẩn công nghiệp (`User||SV`, `User||SV|TenNV|HanhTinh|NV|SM|TrangThai`, `Chỉ tên User`, và `JSON` kèm `login_type: 1, host, port`), lưu thẳng ra `data/exports/`, tải file hoặc Copy Clipboard; nhập ngược lại vào tool bình thường.

### 2. 🏰 Dây Chuyền Bơm Bang Tự Động — 2 Chế Độ Thực Chiến
Hoạt động mượt trên **cả Rust IOCP treo ngầm (~50 KB/acc) lẫn `.NET 10` cửa sổ có hình**:
- **👑 Chế Độ 1 — Nạp Acc Chủ Bang (Tự Dò & Tự Duyệt Toàn Dây Chuyền):**
  - Dán danh sách acc Chủ Bang → tool tự mở dò đúng `Clan ID`, `Tên Bang`, `Sĩ số (curr/max)` (`-53`) rồi **tự đóng Chủ Bang tiết kiệm RAM**.
  - Bấm 1 nút **`⚡ Tự Sinh Đủ Acc User`**: tool tự đếm số slot thiếu của toàn bộ Bang theo từng Server, tự sinh đúng bấy nhiêu acc User cày thẳng lên `NV #12` và tự bật Dây Chuyền Bang!
  - Cứ đủ lô `K` clone (mặc định `3` acc/bang) đạt `NV #12`, tool tự gắn đích Bang, đánh thức đúng acc Chủ Bang duyệt đơn bằng gói `-49` (`action=0`) đúng danh sách tên clone của tool, đủ quota tự đóng Chủ Bang & xoay tiếp dàn mới.
  - **An toàn tuyệt đối cho acc Chủ Bang:** Chế độ `clan_leader` cách ly 100% — chỉ đọc thông tin Bang và bấm duyệt đơn, **tuyệt đối không farm, không làm NV, không di chuyển, không mua bán, không xuất lẫn vào danh sách Clone**.
- **📝 Chế Độ 2 — Nạp List Tên Bang Thủ Công:**
  - Dán danh sách `TenBang` hoặc `TenBang|sv7|3` → clone đạt `NV #12` tự chia đều `K` acc/bang, tìm **khớp tên chính xác 100%** (`-47`), gửi đơn (`-51`), bang đầy hoặc không tồn tại tự động xoay clone sang bang kế tiếp.

---

## ⚡ Giữ Trọn 100% Tinh Hoa Bản v2.5.0 Clean-Room
- **Nhân Rust IOCP Siêu Nhẹ (`game\nro-swarm.exe`):** Thực chiến **`500 / 500` acc đồng thời** chỉ ăn **`~26.2 MB` RAM Swarm (`~50 KB/acc`)** + **`~77 MB` QLTK** + **`~1.3%` CPU**, tổng tốc độ đạt **`+1.40M SM/phút`**.
- **Bấm Chạy Chọn 2 Chế Độ & Lai Hybrid 1-Click:** Bấm **▶ Bật Auto Xoay Vòng** (hoặc **▶ Chạy**) hiện hộp chọn rõ: **👁 1. Chạy hiện tab** (cửa sổ `NroClient250.exe` .NET 10 sạch, 0 Unity) hoặc **👻 2. Chạy ẩn tab** (Rust IOCP 0 cửa sổ). Đang treo ngầm muốn soi hình acc nào bấm **👁** ngay dòng đó.
- **3 Mốc Clone Chuẩn 24/7:**
  1. **🥇 Mốc 1:** `340.000 SM` & hạ **Thần Mèo Karin** (Mở Giao Dịch).
  2. **🥈 Mốc 2:** Cày thẳng tới **NV #12 Vào 1 Bang Hội** (phối hợp mượt với Dây Chuyền Bang).
  3. **🥉 Mốc 3:** Leo thang bãi quái tự động 3 hành tinh tới **`1.500.000 SM` (`1tr5 SM`)**.
- **Sinh tồn 0 tốn ngọc & tự giữ đồ SKH/Sao:** Hết đậu/KI tự về nhà ăn Đùi Gà Nướng (100% HP/KI miễn phí), hái Cây Đậu, cộng tiềm năng `x100/x10/x1` (`HP ≈ 22 × SĐ`), tự cất đồ SKH & `>= 3★`, bán rác khi đầy túi.
- **Sticky FlashProxy tự xoay từng acc + Auto Giải Captcha:** Dán 1 dòng Sticky Proxy hoặc nhiều dòng Proxy — mỗi acc tự nhận 1 session IP riêng, tự xoay session mới nếu gặp chặn tạo NV `(6)/(9)`; tích hợp sẵn giải Captcha qua `antibug.online`.

> 🔓 **100% FULL MÃ NGUỒN MỞ — CLEAN-ROOM — NÓI KHÔNG VỚI KEYLOG:**
> Toàn bộ source Go (QLTK), Rust (IOCP Swarm) và C# .NET 10 đều công khai, không obfuscate, tự build sạch 1 click qua `build.bat`. Mật khẩu mã hóa AES-256-GCM cục bộ trong `data/`. **Cứ quăng thẳng source cho AI (ChatGPT / Gemini / Claude) soi sạch từng dòng!**

> 📖 **Xem hướng dẫn chi tiết:** **[HDSD.md](HDSD.md)** *(hoặc mở `HDSD.txt` trong bản ZIP tải về)*

## 📌 Khuyến Nghị Dàn Acc & Hỗ Trợ
- **100 – 150 acc / 1 server** (chia đều 3 hành tinh TĐ / NM / XD) để khu vắng, làm nhiệm vụ nhanh nhất.
- Dàn **500 – 1.000 acc** nên rải qua **5 – 7 server** (`Vũ trụ 1..7`); **1 gói Proxy xoay (Sticky)** kéo mượt **400 – 500 luồng**.
- Hỗ trợ Proxy & setup trực tiếp: **Zalo Admin (H TEAM): `0961.916.167` ([zalo.me/84961916167](https://zalo.me/84961916167))**.
- Trang tải chính thức & tra cứu 21 Server: **[antibug.online](https://antibug.online)**.

## 🚀 Cách Mở Nhanh
Giải nén ZIP ra thư mục riêng → chạy **`ModX_HTeam_AutoUpSM.exe`** → trình điều khiển Web QLTK mở tại `http://127.0.0.1:20279`.
