<p align="center">
  <img src="build/promo_banner.png" alt="MOD X · H TEAM — Auto Up Sức Mạnh &amp; Auto-Reg User + Dây Chuyền Bang v2.5.10" width="100%" />
</p>

# MOD X · H TEAM — Auto Up Sức Mạnh · Tự Reg Acc User (-101) · Dây Chuyền Bơm Bang v2.5.10

Bộ công cụ cày dàn Clone **Ngọc Rồng Online (Teamobi)** toàn diện 24/7 — tích hợp **Tự Tạo Acc User (`-101`)**, **Xuất User Chuẩn cho tool khác**, **Tự Lập Bang 10K Vàng + Làm NV Bò Mộng + Up Nhóm Cắm Vệ Tinh Luân Phiên**, **Auto Học Kỹ Năng Tuần Tự 0 Ngọc**, **Auto NV Thách Đấu 3 Chế Độ** và **Dây Chuyền Bơm Bang**, xây dựng sạch **100% Clean-Room mã nguồn mở (Go + Rust IOCP + .NET 10)** bởi **H TEAM**, tương thích **Windows Server 2012 R2 → Windows 11**.

---

## 🔥 Nâng Cấp Lớn Ở v2.5.10 (Vá Sạch NV#8.1 Rust + Bò Mộng + Quái Bay · Đã Test Sống 9/9 Acc Super 2)
- **Vá Dứt Điểm Treo `NV#8.1` (Ngọc Rồng 7 Sao) & Nhặt Đồ Bên Rust IOCP:** Bổ sung gói `cmd 74` (`NPC_CHANGE` quái chết hóa vật phẩm rơi `playerId=0`) & `cmd -14`, sửa `cmd -12` đọc signed `i8` + dedup, cộng vàng/ngọc chuẩn trên `cmd -20`, cho phép nhận vật phẩm `player_id=0` và snap sàn tầm `44px` đồng bộ 1-1 với C# (test sống `Super 2`: `9/9` acc Rust qua sạch `NV#8.1` trong < 3 phút).
- **Chống Bấm Nhầm `"Hoàn Thành Nhanh (200 Ngọc)"` Tại Bò Mộng (C# & Rust):** Luôn đi vào tầng 1 `"Nhiệm vụ hằng ngày"` trước mọi mục tiêu và chặn tuyệt đối các lựa chọn/hộp thoại có `"hoanthanhnhanh"` / `"200 ngọc xanh"` / `"nhiệm vụ thành tích"`.
- **Gỡ Xung Đột `TĐLT Đứng Im` vs Ghost-Mob Guard Trên Quái Bay:** Chỉ tính miss & bỏ quái ảo khi đứng sát `<= 48px` (reset `same_mob_miss_count` khi blink áp sát), hết lỗi tự xóa sống quái bay (`Thằn lằn mẹ` / `Phi long mẹ` / `Quỷ bay mẹ`) rồi đổi khu liên tục.
- **Giữ Trọn Toàn Bộ Tính Năng v2.5.9:**
- **Tự Lập Bang 10K Vàng + NV Hàng Ngày Bò Mộng + Up Chung Khu Theo Bang & Cắm Vệ Tinh Luân Phiên:** Gom 10 acc vào 1 bang, tự xoay vòng 1 acc làm NV Bò Mộng kiếm 10K vàng lập bang → kéo cả bang vào khu riêng (tách khu từng bang, tự né khu đông trước khi vào bang) → luân phiên từng acc cắm đủ `3/3` Vệ Tinh (né chồng vị trí) + 2 chế độ ưu tiên (`Ưu tiên NV` / `Ưu tiên Up tới mốc SM`).
- **Auto Học Kỹ Năng Tuần Tự Tại Sư Phụ (0 Tốn Ngọc) + Combo 27 Skill 3 Hành Tinh + Skill 3 Thông Minh:** Tự chạy Sư Phụ gần nhất (Quy Lão / Guru / Vua Vegeta) đặt học bằng Tiềm Năng (chặn tuyệt đối Cấp tốc ngọc), hiện đồng hồ đếm ngược trên màn hình & tự quay lại nhận khi hết giờ; tự học/gắn Skill 3 đúng cấp kế tiếp (XD tự gồng TTNL `<30%`, NM tự buff & hồi sinh đồng đội cùng khu, TĐ bỏ qua TĐHS); tự bật/tắt dùng sách đấm/chưởng.
- **Auto NV Thách Đấu (`NV#16.0`) 3 Chế Độ:** (1) Tự sinh acc User cờ đen dùng 1 lần ra khu vắng cho dàn acc vào đánh xong tự hủy, (2) Nhập acc phụ mục tiêu cố định, (3) Các acc tự thách đấu nhau; tự tắt ăn đậu nhà trong lúc thách đấu, chuẩn cooldown + áp sát + watchdog tự hồi phục dummy treo.
- **Auto Mua Đồ Cửa Hàng Nhà Theo Mốc SM + Auto Vứt Rác Theo ID + Hành Trang Dọc/Ngang Hiện ID:** Tự bán rác & ghé Appule / Bunma / Dende mua đồ mặc theo thứ tự ưu tiên món khi chạm mốc SM; tự vứt rác theo danh sách ID & tốc độ tùy chỉnh (ms) có bảo vệ đồ SKH/Sao/Đậu/Vệ tinh/TĐLT; nút chuyển Hành trang Dọc/Ngang hiện sẵn ID vật phẩm; hiện thời gian Bùa Hạt Mít, xóa cây cỏ & tắt chat thế giới siêu gọn.
- **Giữ Trọn Lõi Combat v2.5.8:** Khóa mục tiêu tới khi server xác nhận chết (`0` sót quái `1 HP`), TĐLT `InstantBlinkTo`, tự mua TĐLT cửa hàng làng (ngọc xanh + hồng ngọc), tự ăn đùi gà / thu & nâng cây đậu / xin & cho đậu bang không spam, chống kẹt Tháp Karin `46→47` & lòng đất Map 47.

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
