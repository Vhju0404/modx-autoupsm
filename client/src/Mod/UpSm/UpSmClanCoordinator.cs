using System;
using System.Collections.Generic;
using ModKit;

namespace Mod.UpSm
{
    /// <summary>
    /// Điều phối Dây Chuyền Bang trên client .NET 10 (song song 1-1 với Rust ClanCoordinator):
    /// - Chế độ Chủ Bang (accountRole="clan_leader"): chỉ đọc Clan (-53) &amp; duyệt đơn (-51 -> joinClan(-49, action=0)), tuyệt đối không farm/quest/di chuyển.
    /// - Chế độ Clone Pipeline (pipeline_wait / wait_accept / send_only): tìm bang khớp tên tuyệt đối, báo clan_ready/clan_request_sent/clan_joined/clan_full/clan_not_found.
    /// </summary>
    public sealed class UpSmClanCoordinator
    {
        public bool IsClanLeader { get; private set; }
        public int AssignedClanId { get; private set; }
        public string AssignedClanName { get; private set; } = "";
        public string ClanJoinMode { get; private set; } = "";

        private bool leaderAcceptAll;
        private readonly HashSet<string> leaderAllowedChars = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        private readonly Dictionary<int, long> leaderAcceptedUntilMs = new Dictionary<int, long>();
        private readonly HashSet<int> leaderLoggedMsgIds = new HashSet<int>();
        private long leaderWorldEnteredMs;
        private bool leaderInfoSent;
        private long leaderLastInfoMs;
        private int leaderLastMembers = -1;
        private bool leaderErrSent;
        private long leaderLastAcceptMs;

        private long cloneLastReadyMs;
        private bool cloneReqSent;
        private long cloneLastReqMs;
        private long cloneLastSearchMs;
        private int cloneSearchAttempts;
        private bool cloneSearchedBeforeJoin;
        private long cloneSearchedAtMs;
        private bool cloneJoinedSent;
        private bool cloneSendOnlyDone;
        private bool cloneFeedbackFull;
        private bool cloneFeedbackSent;
        private string pendingFeedbackLog = "";
        private string lastLoggedFeedback = "";

        public bool IsClonePipelineActive => !IsClanLeader
            && (ClanJoinMode == "pipeline_wait" || ClanJoinMode == "wait_accept" || ClanJoinMode == "send_only");

        public void Configure(string accountRole, int assignedClanId, string assignedClanName, string clanJoinMode)
        {
            IsClanLeader = string.Equals(accountRole?.Trim(), "clan_leader", StringComparison.OrdinalIgnoreCase);
            AssignedClanId = assignedClanId;
            AssignedClanName = (assignedClanName ?? "").Trim();
            ClanJoinMode = (clanJoinMode ?? "").Trim();
        }

        /// <summary>Chuyển clone Founder vừa tự tạo Bang SLL thành Chủ Bang trực duyệt các clone còn lại trong pool.</summary>
        public void PromoteToAutoLeader()
        {
            IsClanLeader = true;
            ClanJoinMode = "";
            AssignedClanId = 0;
            AssignedClanName = "";
            leaderWorldEnteredMs = 0;
            leaderInfoSent = false;
            leaderErrSent = false;
        }

        public void ReleaseAutoLeader()
        {
            IsClanLeader = false;
            leaderAcceptAll = false;
            leaderAllowedChars.Clear();
            leaderAcceptedUntilMs.Clear();
            leaderLoggedMsgIds.Clear();
        }

        public bool IsClonePipelineDone(Char me)
        {
            if (!IsClonePipelineActive) return true;
            if (me?.clan != null) return true;
            return ClanJoinMode == "send_only" && cloneSendOnlyDone;
        }

        public void OnReconnect()
        {
            leaderWorldEnteredMs = 0;
            leaderInfoSent = false;
            leaderLastInfoMs = 0;
            leaderErrSent = false;
            cloneLastReadyMs = 0;
            cloneLastSearchMs = 0;
            cloneLastReqMs = 0;
            cloneSearchedBeforeJoin = false;
            cloneSearchedAtMs = 0;
            cloneFeedbackFull = false;
            cloneFeedbackSent = false;
        }

        public void ApplyAssign(int clanId, string clanName, string mode)
        {
            AssignedClanId = clanId;
            AssignedClanName = (clanName ?? "").Trim();
            if (!string.IsNullOrWhiteSpace(mode)) ClanJoinMode = mode.Trim();
            cloneReqSent = false;
            cloneLastReqMs = 0;
            cloneLastSearchMs = 0;
            cloneSearchAttempts = 0;
            cloneSearchedBeforeJoin = false;
            cloneSearchedAtMs = 0;
            cloneSendOnlyDone = false;
            cloneFeedbackFull = false;
            cloneFeedbackSent = false;
        }

        public void ApplyPipelineSync(int clanId, string clanName, string mode)
        {
            string m = (mode ?? "").Trim();
            ClanJoinMode = m;
            if (m.Length == 0 || m == "pipeline_wait")
            {
                AssignedClanId = 0;
                AssignedClanName = "";
            }
            else
            {
                AssignedClanId = clanId;
                AssignedClanName = (clanName ?? "").Trim();
            }
            cloneLastReadyMs = 0;
            cloneReqSent = false;
            cloneLastReqMs = 0;
            cloneLastSearchMs = 0;
            cloneSearchAttempts = 0;
            cloneSearchedBeforeJoin = false;
            cloneSearchedAtMs = 0;
            cloneSendOnlyDone = false;
            cloneFeedbackFull = false;
            cloneFeedbackSent = false;
        }

        public void ApplyLeaderConfig(bool acceptAll, IEnumerable<string> allowed, bool promote = false)
        {
            if (promote && !IsClanLeader)
            {
                PromoteToAutoLeader();
                Mod.Core.MapRouter.Instance.Cancel();
            }
            leaderAcceptAll = acceptAll;
            leaderAllowedChars.Clear();
            if (allowed == null) return;
            foreach (string ch in allowed)
            {
                string t = (ch ?? "").Trim();
                if (t.Length > 0) leaderAllowedChars.Add(t);
            }
        }

        public bool IsCharAllowed(string playerName)
        {
            if (leaderAcceptAll) return true;
            string t = (playerName ?? "").Trim().TrimStart('$');
            if (t.Length == 0) return false;
            if (leaderAllowedChars.Contains(t)) return true;
            int sp = t.IndexOf(' ');
            return sp > 0 && leaderAllowedChars.Contains(t.Substring(0, sp));
        }

        public void OnServerFeedback(string text)
        {
            if (!IsClonePipelineActive || string.IsNullOrWhiteSpace(text)) return;
            string f = ModConfig.Fold(text);
            if (cloneReqSent && UpSmI18n.ContainsAny(f, "bang", "duyet", "yeucau", "day", "clan", "klan", "guild", "full", "request", "penuh", "permintaan")
                && !string.Equals(text, lastLoggedFeedback, StringComparison.Ordinal))
                pendingFeedbackLog = text;
            bool searching = AssignedClanId <= 0 && !string.IsNullOrEmpty(AssignedClanName) && cloneSearchAttempts > 0;
            if (!cloneReqSent && !searching) return;
            if (cloneReqSent && UpSmI18n.ContainsAny(f, "banghoidaday", "bangday", "thanhvienday", "daduthanhvien", "banghoidadu", "sothanhvientoida",
                "clanisfull", "clanfull", "maxmember", "memberfull", "klanpenuh", "clanpenuh", "anggotapenuh", "maksimalanggota"))
            {
                cloneFeedbackFull = true;
            }
            else if (cloneReqSent && UpSmI18n.ContainsAny(f, "daguiyeucau", "daxinvao", "chobangchu", "xinvaobang",
                "requestsent", "sentrequest", "waitingleader", "pendingapproval", "permintaandikirim", "menungguketua"))
            {
                cloneFeedbackSent = true;
            }
            else if (searching && UpSmI18n.ContainsAny(f, "khongtimthaybang", "bangkhongtontai", "clannotfound", "notfound", "doesnotexist", "tidakditemukan", "tidakada"))
            {
                cloneSearchAttempts = 99;
            }
        }

        public void TickLeader(Char me, long nowMs, UpSmBridge bridge, Action<string, string> setState)
        {
            if (leaderWorldEnteredMs == 0) leaderWorldEnteredMs = nowMs;
            Clan cl = me?.clan;
            if (cl == null || cl.ID <= 0 || string.IsNullOrWhiteSpace(cl.name))
            {
                if (nowMs - leaderWorldEnteredMs >= 9000L && !leaderErrSent)
                {
                    leaderErrSent = true;
                    bridge?.SendEvent("clan_leader_error", "no_clan");
                }
                setState?.Invoke("CLAN_LEADER", "Chủ bang: đang đọc thông tin bang...");
                return;
            }

            int curMem = cl.currMember;
            if (GameCanvas.panel?.myMember != null && GameCanvas.panel.myMember.size() > curMem)
                curMem = GameCanvas.panel.myMember.size();

            bool changed = curMem != leaderLastMembers;
            if (!leaderInfoSent || changed || nowMs - leaderLastInfoMs >= 15000L)
            {
                leaderInfoSent = true;
                leaderLastInfoMs = nowMs;
                leaderLastMembers = curMem;
                bridge?.SendEvent("clan_leader_info",
                    $"{cl.ID}|{cl.name.Trim()}|{curMem}|{cl.maxMember}|{(me.cName ?? "").Trim()}|{me.role}");
            }

            if (me.role != 0)
            {
                if (!leaderErrSent)
                {
                    leaderErrSent = true;
                    bridge?.SendEvent("clan_leader_error", $"not_leader:role={me.role}");
                }
                setState?.Invoke("CLAN_LEADER", $"Chủ bang [{cl.name}]: không phải Bang chủ (role={me.role})");
                return;
            }

            int msgCnt = ClanMessage.vMessage?.size() ?? 0;
            if (ClanMessage.vMessage != null)
            {
                for (int i = 0; i < ClanMessage.vMessage.size(); i++)
                {
                    ClanMessage cm = ClanMessage.vMessage.elementAt(i) as ClanMessage;
                    if (cm == null) continue;
                    if (leaderLoggedMsgIds.Count < 32 && leaderLoggedMsgIds.Add(cm.id))
                        bridge?.SendEvent("quest_info", $"ClanMsg type={cm.type} id={cm.id} name='{cm.playerName}' allowed={IsCharAllowed(cm.playerName)}");
                    if (cm.type != 2 || !IsCharAllowed(cm.playerName)) continue;
                    if (leaderAcceptedUntilMs.TryGetValue(cm.id, out long retryAt) && nowMs < retryAt) continue;
                    // Ground-truth TeaMobi SV7: server cooldown duyệt đơn joinClan (-49) là ~5 giây -> giãn nhịp 5.2s + retry TTL 15s!
                    if (leaderLastAcceptMs > 0 && nowMs - leaderLastAcceptMs < 5200L) continue;

                    if (leaderAcceptedUntilMs.Count >= 512) leaderAcceptedUntilMs.Clear();
                    leaderAcceptedUntilMs[cm.id] = nowMs + 15_000L;
                    leaderLastAcceptMs = nowMs;
                    Service.gI().joinClan(cm.id, 0); // cmd=-49, action=0 ACCEPT
                    bridge?.SendEvent("clan_leader_accepted",
                        $"{(cm.playerName ?? "").Trim()}|{cm.playerId}|{cl.ID}|{cl.name.Trim()}");
                    setState?.Invoke("CLAN_LEADER", $"Chủ bang [{cl.name}] ({curMem}/{cl.maxMember}) — Đã duyệt {cm.playerName}");
                    return;
                }
            }

            string scope = leaderAcceptAll ? "ALL" : $"{leaderAllowedChars.Count} clone";
            setState?.Invoke("CLAN_LEADER", $"Chủ bang [{cl.name}] ({curMem}/{cl.maxMember}, đơn={msgCnt}) — Trực duyệt ({scope})");
        }

        public static Clan FindExactClanCandidate(Clan[] clans, string exactName)
        {
            if (clans == null || string.IsNullOrWhiteSpace(exactName)) return null;
            string want = exactName.Trim();
            for (int i = 0; i < clans.Length; i++)
            {
                Clan c = clans[i];
                if (c != null && string.Equals((c.name ?? "").Trim(), want, StringComparison.OrdinalIgnoreCase))
                    return c;
            }
            return null;
        }

        public bool TickClone(Char me, long nowMs, UpSmBridge bridge, Action<string, string> setState)
        {
            if (!IsClonePipelineActive || me == null) return false;
            if (me.clan != null)
            {
                if (!cloneJoinedSent)
                {
                    cloneJoinedSent = true;
                    bridge?.SendEvent("clan_joined", $"{(me.clan.name ?? "").Trim()}|{me.clan.ID}|{(me.cName ?? "").Trim()}");
                }
                return false;
            }

            if (ClanJoinMode == "pipeline_wait" || (AssignedClanId <= 0 && string.IsNullOrEmpty(AssignedClanName)))
            {
                if (cloneLastReadyMs == 0 || nowMs - cloneLastReadyMs >= 10000L)
                {
                    cloneLastReadyMs = nowMs;
                    bridge?.SendEvent("clan_ready", $"{(me.cName ?? "").Trim()}|{UpSmQuest.GetCurrentTaskId(me)}");
                }
                setState?.Invoke("CLAN", "Đạt NV Bang -> chờ QLTK phân bổ Bang...");
                return true;
            }

            if (cloneFeedbackFull)
            {
                string cname = AssignedClanName;
                int cid = AssignedClanId;
                bridge?.SendEvent("clan_full", $"{cname}|{cid}");
                ResetToWait();
                setState?.Invoke("CLAN", $"Bang {cname} đã đầy -> xin phân bổ lại");
                return true;
            }

            if (AssignedClanId <= 0)
            {
                Clan hit = FindExactClanCandidate(GameCanvas.panel?.clans, AssignedClanName);
                if (hit != null)
                {
                    if (hit.maxMember > 0 && hit.currMember >= hit.maxMember)
                    {
                        bridge?.SendEvent("clan_full", $"{hit.name}|{hit.ID}");
                        ResetToWait();
                        setState?.Invoke("CLAN", $"Bang {hit.name} đầy ({hit.currMember}/{hit.maxMember}) -> xin phân bổ lại");
                        return true;
                    }
                    AssignedClanId = hit.ID;
                }
                else
                {
                    if (cloneSearchAttempts >= 4 && nowMs - cloneLastSearchMs >= 4500L)
                    {
                        string cname = AssignedClanName;
                        bridge?.SendEvent("clan_not_found", cname);
                        ResetToWait();
                        setState?.Invoke("CLAN", $"Không thấy Bang {cname} -> xin phân bổ lại");
                        return true;
                    }
                    if (cloneLastSearchMs == 0 || nowMs - cloneLastSearchMs >= 4500L)
                    {
                        cloneLastSearchMs = nowMs;
                        cloneSearchAttempts++;
                        Service.gI().searchClan(AssignedClanName);
                    }
                    setState?.Invoke("CLAN", $"Tìm Bang chính xác: {AssignedClanName} ({cloneSearchAttempts}/4)");
                    return true;
                }
            }

            if (!string.IsNullOrEmpty(pendingFeedbackLog))
            {
                lastLoggedFeedback = pendingFeedbackLog;
                pendingFeedbackLog = "";
                bridge?.SendEvent("quest_info", $"Xin Bang [{AssignedClanName}]: {lastLoggedFeedback}");
            }

            if (AssignedClanId > 0 && !cloneSearchedBeforeJoin && !string.IsNullOrEmpty(AssignedClanName))
            {
                if (cloneSearchedAtMs == 0)
                {
                    cloneSearchedAtMs = nowMs;
                    Service.gI().searchClan(AssignedClanName);
                    setState?.Invoke("CLAN", $"Nạp danh sách Bang {AssignedClanName}...");
                    return true;
                }
                if (nowMs - cloneSearchedAtMs < 1500L)
                {
                    setState?.Invoke("CLAN", $"Nạp danh sách Bang {AssignedClanName}...");
                    return true;
                }
                cloneSearchedBeforeJoin = true;
            }

            long retryGap = ClanJoinMode == "wait_accept" ? 18000L : 8000L;
            if (!cloneReqSent || nowMs - cloneLastReqMs >= retryGap)
            {
                cloneLastReqMs = nowMs;
                Service.gI().clanMessage(2, null, AssignedClanId);
                if (!cloneReqSent)
                {
                    cloneReqSent = true;
                    bridge?.SendEvent("clan_request_sent", $"{AssignedClanName}|{AssignedClanId}|{(me.cName ?? "").Trim()}");
                }
            }

            if (ClanJoinMode == "send_only" && cloneReqSent && (cloneFeedbackSent || nowMs - cloneLastReqMs >= 3500L))
            {
                cloneSendOnlyDone = true;
                return false;
            }

            setState?.Invoke("CLAN", $"Đã xin vào Bang {AssignedClanName} — chờ chủ bang duyệt...");
            return true;
        }

        private void ResetToWait()
        {
            AssignedClanId = 0;
            AssignedClanName = "";
            ClanJoinMode = "pipeline_wait";
            cloneReqSent = false;
            cloneLastReqMs = 0;
            cloneLastSearchMs = 0;
            cloneSearchAttempts = 0;
            cloneLastReadyMs = 0;
            cloneFeedbackFull = false;
            cloneFeedbackSent = false;
        }
    }
}
