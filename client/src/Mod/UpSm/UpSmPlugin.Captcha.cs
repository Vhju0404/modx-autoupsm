using System;
using Mod.Core;

namespace Mod.UpSm
{
    public sealed partial class UpSmPlugin
    {
        private const long CaptchaMaxNoExpGraceMs = 55_000L;
        private const long CaptchaRetryAfterAnswerMs = 4_500L;
        private const long CaptchaRetryNoAnswerMs = 7_000L;
        private const long CaptchaPostClearSettleMs = 450L;
        private const int CaptchaMaxRetries = 4;

        private byte[] lastCaptchaPng;
        private string lastCaptchaChallenge = "";
        private long captchaActiveSinceMs;
        private long captchaLastSentAtMs;
        private long captchaAnswerReceivedAtMs;
        private long captchaJustClearedUntilMs;
        private long captchaFatalErrorUntilMs;
        private int captchaRetryCount;

        /// <summary>
        /// Pure gate quyết định có gửi lại ảnh Captcha khi mobCapcha vẫn treo trên màn hình (chống kẹt vĩnh viễn 95s).
        /// </summary>
        public static bool ShouldRetryCaptcha(
            bool hasMobCaptcha,
            int pendingChars,
            bool hasCachedImage,
            int retryCount,
            long nowMs,
            long lastSentMs,
            long answerRecvMs,
            long fatalUntilMs)
        {
            if (!hasMobCaptcha || pendingChars > 0 || !hasCachedImage || retryCount >= CaptchaMaxRetries)
                return false;
            if (fatalUntilMs > 0 && nowMs < fatalUntilMs)
                return false;
            if (answerRecvMs > 0)
                return nowMs - answerRecvMs >= CaptchaRetryAfterAnswerMs;
            return lastSentMs > 0 && nowMs - lastSentMs >= CaptchaRetryNoAnswerMs;
        }

        private void ResetCaptchaTracking()
        {
            lastCaptchaPng = null;
            lastCaptchaChallenge = "";
            captchaActiveSinceMs = 0;
            captchaLastSentAtMs = 0;
            captchaAnswerReceivedAtMs = 0;
            captchaRetryCount = 0;
        }

        private void HandleCaptchaImageReceived(byte[] pngBytes, string challenge, long nowMs)
        {
            if (!active || pngBytes == null || pngBytes.Length == 0) return;
            lastCaptchaPng = pngBytes;
            lastCaptchaChallenge = challenge ?? "";
            if (captchaActiveSinceMs == 0) captchaActiveSinceMs = nowMs;
            captchaLastSentAtMs = nowMs;
            captchaAnswerReceivedAtMs = 0;
            captchaRetryCount = 0;
            bridge.SendCaptcha(pngBytes, lastCaptchaChallenge);
            SetState("BUFF", "Đang chờ QLTK giải Captcha...");
        }

        private void HandleCaptchaExploded(long nowMs)
        {
            ResetCaptchaTracking();
            captchaJustClearedUntilMs = nowMs + CaptchaPostClearSettleMs;
            if (active) bridge.SendEvent("quest_info", "Captcha đã giải thành công");
        }

        private void HandleCaptchaAnswerCmd(string rawDataJson, long nowMs)
        {
            string ans = ReadStringField(rawDataJson, "answer");
            if (!string.IsNullOrWhiteSpace(ans))
            {
                if (CaptchaSender.Instance.EnqueueAnswer(ans, requireActiveCaptcha: true))
                    captchaAnswerReceivedAtMs = nowMs;
                return;
            }
            string err = ReadStringField(rawDataJson, "error");
            if (!string.IsNullOrWhiteSpace(err))
            {
                string low = err.ToLowerInvariant();
                if (low.Contains("403", StringComparison.Ordinal)
                    || low.Contains("key", StringComparison.Ordinal)
                    || low.Contains("hết lượt", StringComparison.Ordinal))
                {
                    captchaFatalErrorUntilMs = nowMs + 15_000L;
                }
                captchaAnswerReceivedAtMs = 0;
            }
        }

        /// <summary>
        /// Khóa cứng toàn bộ hành động đổi khu / đánh quái / gồng skill / cộng tiềm năng trong lúc đang giải hoặc xả đáp án Captcha.
        /// Tránh tuyệt đối xung đột đổi khu giữa chừng làm TeaMobi cấp ảnh mới đè lên ảnh cũ.
        /// </summary>
        private bool TickCaptchaGuard(Char me, long nowMs)
        {
            bool hasMob = GameScr.instance != null && GameScr.instance.mobCapcha != null;
            int pending = CaptchaSender.Instance.PendingCount;
            if (hasMob || pending > 0)
            {
                if (captchaActiveSinceMs == 0) captchaActiveSinceMs = nowMs;
                skill3.AbortCharge(me);
                if (nowMs - captchaActiveSinceMs < CaptchaMaxNoExpGraceMs)
                    combat.ResetNoExpTimer(nowMs);

                if (ShouldRetryCaptcha(
                    hasMob,
                    pending,
                    lastCaptchaPng != null && lastCaptchaPng.Length > 0,
                    captchaRetryCount,
                    nowMs,
                    captchaLastSentAtMs,
                    captchaAnswerReceivedAtMs,
                    captchaFatalErrorUntilMs))
                {
                    captchaRetryCount++;
                    captchaLastSentAtMs = nowMs;
                    captchaAnswerReceivedAtMs = 0;
                    bridge.SendCaptcha(lastCaptchaPng, lastCaptchaChallenge);
                }

                string label = pending > 0
                    ? "Đang nhập đáp án Captcha..."
                    : (captchaRetryCount > 0 ? $"Đang giải lại Captcha (lần {captchaRetryCount + 1})..." : "Đang chờ QLTK giải Captcha...");
                SetState("BUFF", label);
                return true;
            }

            if (captchaActiveSinceMs > 0)
                ResetCaptchaTracking();

            if (captchaJustClearedUntilMs > 0 && nowMs < captchaJustClearedUntilMs)
            {
                SetState("BUFF", "Captcha đã giải -> ổn định...");
                return true;
            }
            captchaJustClearedUntilMs = 0;
            return false;
        }
    }
}
