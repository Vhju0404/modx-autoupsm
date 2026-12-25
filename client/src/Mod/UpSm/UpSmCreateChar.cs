using System;
using System.Text;
using Assets.src.g;
using Mod.Core;
using ModKit;

namespace Mod.UpSm
{
    public enum CreateCharDialogAction
    {
        Ignore = 0,
        RetryName = 1,
        DataSyncReopen = 2,
        Maintenance = 3,
        FatalAuth = 4,
        IpLimitReopen = 5,
        ServerBusyRetry = 6
    }

    /// <summary>
    /// Tự tạo nhân vật mới (CreateCharScr — tên sạch <= 10 ký tự chữ+số, đổi tiền tố sau lần thử 3)
    /// và tự điền khai báo 18+ (RegisterScreen -> Service.charInfo + tín hiệu kyc_reopen cho Go QLTK).
    /// </summary>
    public sealed class UpSmCreateChar
    {
        public const long CreateCharWaitMs = 35000L;
        private static readonly string[] BlockedNameTokens =
        {
            "dm", "dkm", "dcm", "cl", "vl", "cc", "dit", "lon", "cac", "buoi", "sex", "admin", "gm", "mod"
        };

        private readonly Random rng = new Random();
        private long createCharEnteredMs;
        private long nextCreateCharAtMs;
        private int createCharAttempts;
        private long registerEnteredMs;
        private long lastRegisterSubmitMs;
        private int registerSubmitCount;
        private long kycAckAtMs;
        private long kycReopenAtMs;
        private bool registerLogged;
        private string lastPreWorldNotice = "";
        private long lastPreWorldNoticeAtMs;

        public bool HasPendingKycReopen => registerSubmitCount >= 1 || kycReopenAtMs > 0;

        public void OnEnteredWorld()
        {
            createCharEnteredMs = 0;
            nextCreateCharAtMs = 0;
            createCharAttempts = 0;
            registerEnteredMs = 0;
            lastRegisterSubmitMs = 0;
            registerSubmitCount = 0;
            kycAckAtMs = 0;
            kycReopenAtMs = 0;
            registerLogged = false;
            lastPreWorldNotice = "";
            lastPreWorldNoticeAtMs = 0;
        }

        /// <summary>
        /// Phân loại thông báo từ server khi đang ở CreateCharScr (DST-testable).
        /// Phân biệt "Tên nhân vật đã tồn tại" (RetryName) với "Nhân vật này đã tồn tại (2)" / "Đã có nhân vật" (DataSyncReopen).
        /// </summary>
        private static int ExtractParenCode(string raw)
        {
            int last = -1;
            int idx = 0;
            while (idx < raw.Length)
            {
                int open = raw.IndexOf('(', idx);
                if (open < 0) break;
                int close = raw.IndexOf(')', open + 1);
                if (close < 0) break;
                string inner = raw.Substring(open + 1, close - open - 1).Trim();
                if (inner.Length > 0 && int.TryParse(inner, out int code)) last = code;
                idx = close + 1;
            }
            return last;
        }

        public static CreateCharDialogAction ClassifyCreateCharDialog(string raw)
        {
            if (string.IsNullOrWhiteSpace(raw)) return CreateCharDialogAction.Ignore;
            string f = ModConfig.Fold(raw);
            if (f.Length == 0) return CreateCharDialogAction.Ignore;

            MaintenanceNoticeKind maint = SessionGuard.ClassifyMaintenanceNotice(raw);
            if (maint == MaintenanceNoticeKind.AdvanceWarning) return CreateCharDialogAction.Ignore;
            if (maint == MaintenanceNoticeKind.Active || maint == MaintenanceNoticeKind.Imminent)
                return CreateCharDialogAction.Maintenance;
            if (f.Contains("saitaikhoan") || f.Contains("saimatkhau") || f.Contains("khongchinhxac")
                || f.Contains("bikhoa") || f.Contains("vinhvien"))
                return CreateCharDialogAction.FatalAuth;
            if (f.Contains("nhanvatnaydatontai") || f.Contains("datontai"))
            {
                int code = ExtractParenCode(raw);
                if (code == 6 || code == 9) return CreateCharDialogAction.IpLimitReopen;
                if (code == 2) return CreateCharDialogAction.DataSyncReopen;
                if (code >= 0) return CreateCharDialogAction.ServerBusyRetry;
            }
            if (f.Contains("daconhanvat") || f.Contains("nhanvatnaydatontai")
                || f.Contains("dongbo") || f.Contains("matketnoi") || f.Contains("xincho"))
                return CreateCharDialogAction.DataSyncReopen;
            return CreateCharDialogAction.RetryName;
        }

        public bool HandleDialog(string text, long nowMs, UpSmBridge bridge, Action<string, string> setStatus)
            => HandlePreWorldNotice("dlg", text, nowMs, bridge, setStatus);

        public bool HandleServerInfo(string text, long nowMs, UpSmBridge bridge, Action<string, string> setStatus)
            => HandlePreWorldNotice("info", text, nowMs, bridge, setStatus);

        private bool HandlePreWorldNotice(string channel, string text, long nowMs, UpSmBridge bridge, Action<string, string> setStatus)
        {
            if (string.IsNullOrWhiteSpace(text)) return false;
            string clean = text.Trim();
            string screenName = GameCanvas.currentScreen?.GetType().Name ?? "null";
            if (!GameOps.InGame)
                CrashDiagnostics.Mark($"preworld-{channel} screen={screenName} text={clean}");

            CreateCharDialogAction action = ClassifyCreateCharDialog(clean);
            if (action == CreateCharDialogAction.Maintenance)
            {
                bridge?.SendEvent("server_maintenance", clean);
                return true;
            }
            if (action == CreateCharDialogAction.FatalAuth)
            {
                bridge?.SendEvent("fatal_error", clean);
                return true;
            }

            if (GameCanvas.currentScreen is CreateCharScr)
            {
                InfoDlg.hide();
                GameCanvas.endDlg();
                setStatus?.Invoke("LOGIN", "Tạo NV: " + clean);
                bridge?.SendEvent("login_status", "Tạo NV: " + clean);
                if (action == CreateCharDialogAction.IpLimitReopen)
                {
                    bridge?.SendEvent("create_char_ip_limit", "Tạo NV: " + clean);
                    return true;
                }
                if (action == CreateCharDialogAction.DataSyncReopen)
                {
                    bridge?.SendEvent("data_sync_reopen", "Tạo NV: " + clean);
                    return true;
                }
                if (action == CreateCharDialogAction.ServerBusyRetry)
                {
                    bridge?.SendEvent("create_char_busy", "Chờ tạo NV: " + clean);
                    nextCreateCharAtMs = nowMs + 10000L;
                    return true;
                }
                nextCreateCharAtMs = nowMs + 2500L;
                return true;
            }

            if (GameCanvas.currentScreen is RegisterScreen || registerSubmitCount >= 1)
            {
                string f = ModConfig.Fold(clean);
                if (f.Contains("xincho") || f.Contains("pleasewait")) return true;
                InfoDlg.hide();
                GameCanvas.endDlg();
                if (f.Contains("khonghople") || f.Contains("vuilongdien") || f.Contains("chuadaydu"))
                {
                    registerSubmitCount = 0;
                    kycAckAtMs = 0;
                    lastRegisterSubmitMs = 0;
                    bridge?.SendEvent("login_status", "Khai báo 18+: " + clean);
                    return true;
                }
                if (registerSubmitCount >= 1 && kycAckAtMs == 0) kycAckAtMs = nowMs;
                return true;
            }

            if (!GameOps.InGame)
            {
                if (!string.Equals(clean, lastPreWorldNotice, StringComparison.Ordinal) || nowMs - lastPreWorldNoticeAtMs >= 2500L)
                {
                    lastPreWorldNotice = clean;
                    lastPreWorldNoticeAtMs = nowMs;
                    setStatus?.Invoke("LOGIN", clean);
                    bridge?.SendEvent("login_status", clean);
                }
                return true;
            }
            return false;
        }

        public bool TickPreWorldScreens(long nowMs, UpSmProfile prof, int accountGender,
            UpSmBridge bridge, Win32Host host, Action<string, string> setStatus)
        {
            if (TickRegisterInfo(nowMs, bridge, host, setStatus)) return true;
            if (TickCreateChar(nowMs, prof, accountGender, bridge, setStatus)) return true;
            return false;
        }

        private bool TickRegisterInfo(long nowMs, UpSmBridge bridge, Win32Host host, Action<string, string> setStatus)
        {
            if (kycReopenAtMs > 0)
            {
                if (nowMs - kycReopenAtMs >= 2500L)
                {
                    try { Session_ME.gI().close(); } catch { }
                    host?.RequestQuit();
                }
                return true;
            }

            if (registerSubmitCount >= 1)
            {
                if (GameCanvas.currentScreen is RegisterScreen) InfoDlg.hide();
                bool ready = (kycAckAtMs > 0 && nowMs - kycAckAtMs >= 6500L) || (nowMs - lastRegisterSubmitMs >= 10000L);
                if (ready)
                {
                    kycReopenAtMs = nowMs;
                    CreateCharScr.isCreateChar = false;
                    InfoDlg.hide();
                    GameCanvas.endDlg();
                    setStatus?.Invoke("LOGIN", "Đã cập nhật TT 18+ -> mở lại tab sạch...");
                    bridge?.SendEvent("kyc_reopen", "Đã cập nhật thông tin 18+ (nguyen van a | 01/01/2000)");
                }
                return true;
            }

            if (GameCanvas.currentScreen is not RegisterScreen reg)
            {
                registerEnteredMs = 0;
                return false;
            }

            CreateCharScr.isCreateChar = false;
            InfoDlg.hide();
            if (registerEnteredMs == 0) registerEnteredMs = nowMs;
            if (nowMs - registerEnteredMs < 700L) return true;

            lastRegisterSubmitMs = nowMs;
            kycAckAtMs = 0;
            registerSubmitCount++;
            GameCanvas.endDlg();

            const string phone = "0123456789";
            const string fullName = "nguyen van a";
            const string day = "01";
            const string month = "01";
            const string year = "2000";
            const string addr = "abc";
            const string cccd = "010101010101";
            const string issueDate = "01/01/2020";
            const string issuePlace = "abc";

            reg.tfSodt?.setText(phone);
            reg.tfUser?.setText(fullName);
            reg.tfNgay?.setText(day);
            reg.tfThang?.setText(month);
            reg.tfNam?.setText(year);
            reg.tfDiachi?.setText(addr);
            reg.tfCMND?.setText(cccd);
            reg.tfNgayCap?.setText(issueDate);
            reg.tfNoiCap?.setText(issuePlace);

            setStatus?.Invoke("LOGIN", "Tự điền thông tin 18+ (nguyen van a | 01/01/2000)");
            if (!registerLogged)
            {
                registerLogged = true;
                bridge?.SendEvent("create_char", $"Tự khai báo TT 18+: {fullName} | {day}/{month}/{year}");
            }
            Service.gI().charInfo(day, month, year, addr, cccd, issueDate, issuePlace, phone, fullName);
            return true;
        }

        private bool TickCreateChar(long nowMs, UpSmProfile prof, int accountGender,
            UpSmBridge bridge, Action<string, string> setStatus)
        {
            if (GameCanvas.currentScreen is not CreateCharScr)
            {
                createCharEnteredMs = 0;
                return false;
            }
            if (!Session_ME.gI().isConnected())
            {
                bridge?.SendEvent("data_sync_reopen", "Mất kết nối tại màn tạo nhân vật");
                return true;
            }
            if (createCharEnteredMs == 0)
            {
                createCharEnteredMs = nowMs;
                nextCreateCharAtMs = nowMs + 1200L;
                return true;
            }
            if (nowMs < nextCreateCharAtMs) return true;

            // Teamobi xử lý gói createChar hợp lệ mất ~22-30s; chờ đủ 35s trước khi gửi lại để tránh tự đâm giao dịch ("đã tồn tại (2)")
            nextCreateCharAtMs = nowMs + CreateCharWaitMs;
            createCharAttempts++;
            if (createCharAttempts > 8)
            {
                bridge?.SendEvent("data_sync_reopen", "Tạo nhân vật quá 8 lần chưa vào game");
                return true;
            }

            InfoDlg.hide();
            GameCanvas.endDlg();

            int gender = accountGender >= 0 && accountGender <= 2
                ? accountGender
                : (prof != null && prof.PreferredGender >= 0 && prof.PreferredGender <= 2
                    ? prof.PreferredGender
                    : (System.Math.Abs((ModConfig.Username ?? "").GetHashCode()) + createCharAttempts) % 3);

            int hairIdx = (createCharAttempts - 1) % 3;
            int hairId = CreateCharScr.hairID[gender][hairIdx];
            string charName = GenerateCleanCharName(prof?.CharNamePrefix ?? "", createCharAttempts, rng);

            CreateCharScr.indexGender = gender;
            CreateCharScr.indexHair = hairIdx;
            CreateCharScr.tAddName?.setText(charName);

            string planetName = gender == 1 ? "Namek" : (gender == 2 ? "Xayda" : "Trái Đất");
            setStatus?.Invoke("LOGIN", $"Tạo NV #{createCharAttempts}: {charName} ({planetName})");
            bridge?.SendEvent("create_char", $"Tự tạo nhân vật mới: {charName} ({planetName})");
            CrashDiagnostics.Mark($"createChar-tx #{createCharAttempts} name={charName} gender={gender} hair={hairId} host={Session_ME.ConnectedHost}:{Session_ME.ConnectedPort} conn={Session_ME.gI().isConnected()} hs={Session_ME.HandshakeComplete}");
            InfoDlg.showWait();
            Service.gI().createChar(charName, gender, hairId);
            return true;
        }

        /// <summary>Tạo tên nhân vật sạch [a-z0-9] dài 5..10 ký tự, bắt đầu bằng chữ cái (DST-testable).</summary>
        public static string GenerateCleanCharName(string rawPrefix, int attempt, Random rand)
        {
            const string letters = "abcdefghjkmnpqrstuvwxyz";
            const string digits = "0123456789";
            const int maxLen = 10;
            rand ??= new Random(attempt * 997 + 13);

            var sb = new StringBuilder(maxLen);
            string pfx = (attempt <= 2 && !string.IsNullOrWhiteSpace(rawPrefix)) ? rawPrefix.Trim() : "";
            if (!string.IsNullOrEmpty(pfx) && !string.Equals(pfx, "mx", StringComparison.OrdinalIgnoreCase))
            {
                int maxKeep = attempt <= 2 ? 7 : 5;
                for (int i = 0; i < pfx.Length && sb.Length < maxKeep; i++)
                {
                    char c = char.ToLowerInvariant(pfx[i]);
                    if ((c >= 'a' && c <= 'z') || (c >= '0' && c <= '9')) sb.Append(c);
                }
                if (sb.Length > 0 && sb[0] >= '0' && sb[0] <= '9')
                    sb[0] = letters[rand.Next(letters.Length)];
            }

            int targetLen = sb.Length > 0 ? System.Math.Min(maxLen, System.Math.Max(6, sb.Length + 3)) : (7 + rand.Next(2));
            if (sb.Length == 0) sb.Append(letters[rand.Next(letters.Length)]);

            int remain = System.Math.Max(0, targetLen - sb.Length);
            if (remain > 0)
            {
                int dCount = System.Math.Min(remain, remain >= 3 ? 2 : 1);
                int lCount = remain - dCount;
                char[] tail = new char[remain];
                int k = 0;
                for (int i = 0; i < lCount; i++) tail[k++] = letters[rand.Next(letters.Length)];
                for (int i = 0; i < dCount; i++) tail[k++] = digits[rand.Next(digits.Length)];
                for (int i = tail.Length - 1; i > 0; i--)
                {
                    int j = rand.Next(i + 1);
                    (tail[i], tail[j]) = (tail[j], tail[i]);
                }
                sb.Append(tail);
            }
            string candidate = sb.ToString();
            if (ContainsBlockedToken(candidate))
            {
                for (int retry = 0; retry < 12; retry++)
                {
                    var alt = new StringBuilder(8);
                    alt.Append(letters[rand.Next(letters.Length)]);
                    for (int k = 0; k < 5; k++) alt.Append(letters[rand.Next(letters.Length)]);
                    alt.Append(digits[rand.Next(digits.Length)]);
                    alt.Append(digits[rand.Next(digits.Length)]);
                    string c2 = alt.ToString();
                    if (!ContainsBlockedToken(c2)) return c2;
                }
            }
            return candidate;
        }

        public static bool ContainsBlockedToken(string name)
        {
            if (string.IsNullOrEmpty(name)) return false;
            string low = name.ToLowerInvariant();
            for (int i = 0; i < BlockedNameTokens.Length; i++)
                if (low.Contains(BlockedNameTokens[i], StringComparison.Ordinal)) return true;
            return false;
        }
    }
}
