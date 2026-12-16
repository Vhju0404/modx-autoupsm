using System;
using System.Collections.Generic;
using Mod.Core;
using ModKit;

namespace Mod.UpSm
{
    /// <summary>
    /// Tự xin đậu Bang (cmd -51 type=1, mỗi 5 phút) và tự cho đậu Bang (cmd -54 clanDonate)
    /// CHỈ KHI trong túi thực sự còn đậu (type == 6, quantity > 0) — hết đậu dừng tuyệt đối, chống spam.
    /// </summary>
    public sealed class UpSmClanBean
    {
        public const long AskCooldownMs = 305_000L;
        public const long DonateGlobalGapMs = 5_500L;
        public const long DonatePerMsgCooldownMs = 25_000L;

        private long lastAskAtMs;
        private long lastDonateAtMs;
        private long donateBackoffUntilMs;
        private bool boxConfirmedEmpty;
        private int lastDonatedMsgId = -1;
        private int lastSeenBoxBeans;
        private readonly Dictionary<int, long> msgCooldownUntil = new Dictionary<int, long>(32);
        private readonly Dictionary<int, int> msgAttempts = new Dictionary<int, int>(32);
        private readonly Dictionary<int, int> msgLastRecieve = new Dictionary<int, int>(32);

        public static int CountBeansInBag(Char me)
        {
            Item[] bag = me?.arrItemBag;
            if (bag == null) return 0;
            int total = 0;
            for (int i = 0; i < bag.Length; i++)
            {
                Item it = bag[i];
                if (it?.template != null && it.template.type == 6 && it.quantity > 0)
                    total += it.quantity;
            }
            return total;
        }

        /// <summary>TeaMobi NRO cho đậu Bang (cmd -54) lấy đậu từ RƯƠNG NHÀ (arrItemBox), không lấy từ hành trang.</summary>
        public static int CountBeansInBox(Char me)
        {
            Item[] box = me?.arrItemBox;
            if (box == null) return 0;
            int total = 0;
            for (int i = 0; i < box.Length; i++)
            {
                Item it = box[i];
                if (it?.template != null && it.template.type == 6 && it.quantity > 0)
                    total += it.quantity;
            }
            return total;
        }

        public static bool ShouldAskClanBeanPure(bool enabled, bool hasClan, int bagBeans, long nowMs, long lastAskMs)
        {
            if (!enabled || !hasClan) return false;
            if (bagBeans >= 10) return false;
            return lastAskMs == 0 || nowMs - lastAskMs >= AskCooldownMs;
        }

        public static int PickDonateMessageIdPure(bool enabled, bool hasClan, int bagBeans, int myCharId,
            long nowMs, long lastDonateMs, long backoffUntilMs,
            IList<(int msgId, int type, int playerId, int recv, int maxCap)> messages,
            IDictionary<int, long> perMsgCooldown, IDictionary<int, int> perMsgAttempts)
        {
            if (!enabled || !hasClan || bagBeans <= 0) return -1;
            if (nowMs < backoffUntilMs) return -1;
            if (lastDonateMs > 0 && nowMs - lastDonateMs < DonateGlobalGapMs) return -1;
            if (messages == null || messages.Count == 0) return -1;

            for (int i = 0; i < messages.Count; i++)
            {
                var m = messages[i];
                if (m.type != 1 || m.playerId == myCharId) continue;
                if (m.maxCap <= 0 || m.recv >= m.maxCap) continue;
                if (perMsgCooldown != null && perMsgCooldown.TryGetValue(m.msgId, out long until) && nowMs < until)
                    continue;
                if (perMsgAttempts != null && perMsgAttempts.TryGetValue(m.msgId, out int tries) && tries >= m.maxCap)
                    continue;
                return m.msgId;
            }
            return -1;
        }

        /// <summary>Mở khóa lại cho đậu khi vừa về nhà thu đậu / rương có đậu mới.</summary>
        public void NotifyHomeBeanActivity()
        {
            boxConfirmedEmpty = false;
            donateBackoffUntilMs = 0;
            msgCooldownUntil.Clear();
            msgAttempts.Clear();
            msgLastRecieve.Clear();
        }

        public void OnServerFeedback(string text, long nowMs)
        {
            if (string.IsNullOrWhiteSpace(text)) return;
            string f = ModConfig.Fold(text);

            // Server báo không có đậu / không tìm thấy đậu trong rương -> dừng hẳn cho tới khi về nhà thu đậu lại (tuyệt đối không spam!)
            bool beanWord = UpSmI18n.ContainsAny(f, "dau", "bean", "senzu", "kacang");
            if (beanWord && UpSmI18n.ContainsAny(f, "khongco", "het", "khongdu", "khongtimthay", "ruong", "nobean", "outof", "notenough", "empty", "chest", "box", "tidakada", "habis", "kurang", "peti"))
            {
                boxConfirmedEmpty = true;
                donateBackoffUntilMs = nowMs + 900_000L;
                return;
            }
            // Server báo xin đậu còn cooldown
            if (UpSmI18n.ContainsAny(f, "xindau", "daunhan", "askbean", "requestbean", "mintakacang")
                && UpSmI18n.ContainsAny(f, "phut", "giay", "cho", "doi", "min", "sec", "wait", "menit", "detik", "tunggu"))
            {
                lastAskAtMs = nowMs;
                return;
            }
            // Server báo đơn xin đậu đã đủ / không thể cho / đang chờ cooldown cho đậu
            if (lastDonatedMsgId > 0 && (UpSmI18n.ContainsAny(f, "dadu", "khongthecho", "full", "cannotdonate", "cantdonate", "penuh", "tidakbisa") || (beanWord && UpSmI18n.ContainsAny(f, "du", "enough", "cukup"))))
            {
                msgCooldownUntil[lastDonatedMsgId] = nowMs + 120_000L;
                donateBackoffUntilMs = nowMs + 8_000L;
                return;
            }
            if (lastDonateAtMs > 0 && nowMs - lastDonateAtMs < 4000L && UpSmI18n.ContainsAny(f, "giay", "cho", "doi", "sec", "wait", "detik", "tunggu"))
            {
                donateBackoffUntilMs = nowMs + 10_000L;
            }
        }

        public void Tick(Char me, UpSmProfile prof, long nowMs, Action<string> logEvent)
        {
            if (me == null || prof == null || GameOps.IsDead) return;
            bool hasClan = me.clan != null && me.clan.ID > 0;
            if (!hasClan) return;

            int bagBeans = CountBeansInBag(me);
            bool boxLoaded = me.arrItemBox != null && me.arrItemBox.Length > 0;
            int boxBeans = CountBeansInBox(me);
            if (boxBeans > lastSeenBoxBeans)
            {
                boxConfirmedEmpty = false;
                donateBackoffUntilMs = 0;
                msgCooldownUntil.Clear();
                msgAttempts.Clear();
                msgLastRecieve.Clear();
            }
            lastSeenBoxBeans = boxBeans;

            // 1. Tự xin đậu Bang (cmd -51 type=1)
            if (ShouldAskClanBeanPure(prof.AutoAskClanBean, true, bagBeans, nowMs, lastAskAtMs)
                && ActionGate.TryPass(ActionChannel.Item, nowMs))
            {
                lastAskAtMs = nowMs;
                Service.gI().clanMessage(1, null, -1);
                logEvent?.Invoke("Đã gửi xin đậu Bang hội");
                return;
            }

            // 2. Tự cho đậu Bang: bấm 1 cái nếu có đậu thì cho; nếu rương đã biết rỗng hoặc server báo không có thì dừng hẳn (không spam!)
            if (!prof.AutoDonateClanBean) return;
            if (boxConfirmedEmpty || nowMs < donateBackoffUntilMs) return;
            if (boxLoaded && boxBeans <= 0) { boxConfirmedEmpty = true; return; }
            if (lastDonateAtMs > 0 && nowMs - lastDonateAtMs < DonateGlobalGapMs) return;
            if (ClanMessage.vMessage == null || ClanMessage.vMessage.size() == 0) return;

            if (msgCooldownUntil.Count > 64) { msgCooldownUntil.Clear(); msgAttempts.Clear(); msgLastRecieve.Clear(); }

            for (int i = 0; i < ClanMessage.vMessage.size(); i++)
            {
                ClanMessage cm = ClanMessage.vMessage.elementAt(i) as ClanMessage;
                if (cm == null || cm.type != 1 || cm.playerId == me.charID) continue;
                if (cm.maxCap <= 0 || cm.recieve >= cm.maxCap) continue;
                if (msgCooldownUntil.TryGetValue(cm.id, out long until) && nowMs < until) continue;
                if (msgAttempts.TryGetValue(cm.id, out int tries) && tries >= cm.maxCap) continue;
                if (tries >= 1 && msgLastRecieve.TryGetValue(cm.id, out int prevRecv) && cm.recieve <= prevRecv)
                {
                    msgCooldownUntil[cm.id] = nowMs + 180_000L;
                    continue;
                }

                if (!ActionGate.TryPass(ActionChannel.Item, nowMs)) return;
                lastDonateAtMs = nowMs;
                lastDonatedMsgId = cm.id;
                msgCooldownUntil[cm.id] = nowMs + DonatePerMsgCooldownMs;
                msgAttempts[cm.id] = tries + 1;
                msgLastRecieve[cm.id] = cm.recieve;
                Service.gI().clanDonate(cm.id);
                logEvent?.Invoke($"Đã cho đậu Bang cho {cm.playerName} ({cm.recieve + 1}/{cm.maxCap})");
                return;
            }
        }
    }
}
