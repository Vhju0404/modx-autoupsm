using System;
using System.Collections.Generic;
using Mod.Core;
using ModKit;

namespace Mod.UpSm
{
    /// <summary>
    /// Động cơ Tự Tạo Bang (-46) + Acc Nhả Vàng (gold_mule) + Acc Nhận Vàng (nhặt thủ công 2s/lần tới khi được):
    /// - Acc Nhả Vàng: chọn map vắng + khu trống 0 người -> chờ acc nhận vào & 0 người lạ -> bật cờ đen tự đánh chết
    ///   bản thân -> bấm về nhà đứng chờ tới khi acc nhận báo gold_picked (hoặc 65s timeout).
    /// - Acc Nhận Vàng: chạy tới map + khu hẹn -> đáp sát tọa độ bãi vàng -> bấm nhặt thủ công mỗi 2000ms tới khi xu tăng.
    /// - Tạo Bang: đủ vàng -> getClan(1) tải phù hiệu -> chọn phù hiệu 10k (luong==0) -> getClan(2, emblemId, name).
    /// </summary>
    public sealed class UpSmClanCreate
    {
        public const long ManualPickIntervalMs = 2000L;
        public const long MuleHomeAckTimeoutMs = 65_000L;

        private readonly UpSmLootPick recLoot = new UpSmLootPick();
        public bool IsGoldMule { get; private set; }

        // Trạng thái Acc Nhả Vàng (gold_mule)
        private string muleReceiverId = "";
        private string muleReceiverChar = "";
        private int muleSpotMap = -1;
        private int muleSpotZone = -1;
        private readonly HashSet<string> muleAllowedChars = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        private bool muleReceiverReady;
        private bool muleSpotAnnounced;
        private bool muleWaitingAck;
        private long muleDroppedAtMs;
        private long muleZoneAskAtMs;
        private long muleFlagAtMs;
        private long muleHitAtMs;
        private long muleDeadAtMs;
        private int muleDropX;
        private int muleDropY;
        private bool muleSentDropEvent;
        private int lastMuleSkillId = -1;
        private readonly MyVector emptyVec = new MyVector();
        private readonly MyVector targetVec = new MyVector();

        // Trạng thái Tự Tạo Bang (Founder SLL hoặc Profile NV #12)
        public bool AutoCreateActive { get; private set; }
        public string CreateMethod { get; private set; } = ""; // "gold_mule" | "daily_quest" | "farm"
        public long CreateGoldNeed { get; private set; } = 10_000L;
        public string CreateNamePrefix { get; private set; } = "";
        public bool IsSllPipelineCreate { get; private set; }
        public bool IsSquadLeaderCreate { get; private set; }
        public bool CreateDailyOverride { get; private set; }
        public int CreateDailyLevel { get; private set; }
        public bool CreateDailyMob { get; private set; } = true;
        public bool CreateDailyGold { get; private set; }
        public bool CreateDailyKill { get; private set; } = true;
        public bool CreateDailyThief { get; private set; }

        private int nameSuffix;
        private long lastEmblemReqMs;
        private long lastCreateSendMs;
        private bool createdEventSent;

        // Trạng thái Acc Nhận Vàng (nhặt thủ công 2s/lần)
        private bool recPaired;
        private long recPairedAtMs;
        private int recSpotMap = -1;
        private int recSpotZone = -1;
        private bool recDropped;
        private int recDropX;
        private int recDropY;
        private long recLastNeedMs;
        private long recLastReadyMs;
        private long recGoldBeforePick = -1;
        private long recZoneSwitchMs;
        private long recMoveMs;
        private int obsZoneMapId = -1;
        private long obsMapEnteredMs;

        private void TrackObservedMap(long nowMs) { if (TileMap.mapID != obsZoneMapId) { obsZoneMapId = TileMap.mapID; obsMapEnteredMs = nowMs; } }

        public bool SuppressSurvivalHeal => IsGoldMule && !muleWaitingAck && !string.IsNullOrEmpty(muleReceiverId);

        public void ConfigureRole(string accountRole)
        {
            IsGoldMule = string.Equals(accountRole?.Trim(), "gold_mule", StringComparison.OrdinalIgnoreCase);
        }

        public void ApplyCreateAssign(string method, long goldNeed, string prefix, bool sll,
            int dLvl, bool dMob, bool dGold, bool dKill, bool dThief, bool squadLeader = false)
        {
            AutoCreateActive = true;
            CreateMethod = string.IsNullOrWhiteSpace(method) ? "gold_mule" : method.Trim().ToLowerInvariant();
            CreateGoldNeed = goldNeed > 0 ? goldNeed : 10_000L;
            CreateNamePrefix = (prefix ?? "").Trim();
            IsSllPipelineCreate = sll;
            IsSquadLeaderCreate = squadLeader;
            CreateDailyOverride = CreateMethod == "daily_quest";
            CreateDailyLevel = System.Math.Clamp(dLvl, 0, 2);
            CreateDailyMob = dMob;
            CreateDailyGold = dGold;
            CreateDailyKill = dKill;
            CreateDailyThief = dThief;
            createdEventSent = false;
            lastEmblemReqMs = 0;
            lastCreateSendMs = 0;
            ResetReceiverPump();
        }

        public void ClearCreateAssign()
        {
            AutoCreateActive = false;
            IsSllPipelineCreate = false;
            IsSquadLeaderCreate = false;
            CreateDailyOverride = false;
            ResetReceiverPump();
        }

        public void ApplyGoldPumpAssignMule(string recId, string recChar, int spotMap, int spotZone, IEnumerable<string> allowed)
        {
            muleReceiverId = (recId ?? "").Trim();
            muleReceiverChar = (recChar ?? "").Trim();
            muleSpotMap = spotMap;
            muleSpotZone = spotZone;
            muleAllowedChars.Clear();
            if (allowed != null)
            {
                foreach (string s in allowed)
                    if (!string.IsNullOrWhiteSpace(s)) muleAllowedChars.Add(s.Trim());
            }
            if (!string.IsNullOrEmpty(muleReceiverChar)) muleAllowedChars.Add(muleReceiverChar);
            muleReceiverReady = false;
            muleSpotAnnounced = false;
            muleWaitingAck = false;
            muleSentDropEvent = false;
            muleDeadAtMs = 0;
        }

        public void ApplyGoldReceiverReady(string recId, string recChar)
        {
            if (string.IsNullOrEmpty(muleReceiverId) || string.Equals(muleReceiverId, recId, StringComparison.Ordinal))
            {
                muleReceiverReady = true;
                if (!string.IsNullOrWhiteSpace(recChar))
                {
                    muleReceiverChar = recChar.Trim();
                    muleAllowedChars.Add(muleReceiverChar);
                }
            }
        }

        public void OnDisconnected()
        {
            recLoot.Clear();
            muleDeadAtMs = 0;
            lastEmblemReqMs = 0;
            lastCreateSendMs = 0;
            recLastReadyMs = 0;
            recLastNeedMs = 0;
        }

        public void ApplyGoldPumpCancel()
        {
            if (IsGoldMule) ApplyGoldPumpAck();
            else ResetReceiverPump();
        }

        public void ApplyGoldPumpAck()
        {
            muleWaitingAck = false;
            muleReceiverId = "";
            muleReceiverChar = "";
            muleReceiverReady = false;
            muleSpotAnnounced = false;
            muleSentDropEvent = false;
            muleDeadAtMs = 0;
        }

        public void ApplyGoldPumpAssignReceiver(int spotMap, int spotZone, long goldNeed)
        {
            recPaired = true;
            recPairedAtMs = 0;
            recSpotMap = spotMap;
            recSpotZone = spotZone;
            if (goldNeed > 0) CreateGoldNeed = goldNeed;
            recDropped = false;
            recLastReadyMs = 0;
        }

        public void ApplyGoldPumpDropped(int spotMap, int spotZone, int dropX, int dropY)
        {
            recPaired = true;
            if (spotMap >= 0) recSpotMap = spotMap;
            if (spotZone >= 0) recSpotZone = spotZone;
            recDropped = true;
            recDropX = dropX;
            recDropY = dropY;
        }

        public void OnServerFeedback(string text)
        {
            if (string.IsNullOrWhiteSpace(text)) return;
            string f = ModConfig.Fold(text);
            if (AutoCreateActive && UpSmI18n.ContainsAny(f, "datontai", "trungten", "tenbangkhonghople",
                "alreadyexist", "nametaken", "invalidname", "sudahada", "sudahdigunakan", "namatidakvalid"))
            {
                nameSuffix++;
                lastCreateSendMs = 0;
            }
        }

        public static bool IsGoldTemplate(ItemMap it)
        {
            if (it?.template == null) return false;
            int id = it.template.id;
            return id == 76 || id == 188 || id == 189 || id == 190 || it.template.type == 9;
        }

        /// <summary>Chọn phù hiệu tạo bang bằng vàng (luong == 0, ưu tiên đúng giá 10.000 vàng hoặc rẻ nhất <= xu).</summary>
        public static ClanImage PickCheapestGoldEmblem(MyVector emblems, long xu, long preferXu)
        {
            if (emblems == null || emblems.size() == 0) return null;
            ClanImage exact = null;
            ClanImage cheapest = null;
            for (int i = 0; i < emblems.size(); i++)
            {
                ClanImage ci = emblems.elementAt(i) as ClanImage;
                if (ci == null || ci.luong > 0 || ci.xu <= 0 || ci.xu > xu) continue;
                if (ci.xu == preferXu) { exact = ci; break; }
                if (cheapest == null || ci.xu < cheapest.xu) cheapest = ci;
            }
            return exact ?? cheapest;
        }

        public static string BuildClanName(string prefix, string charName, int attempt)
        {
            string baseName = !string.IsNullOrWhiteSpace(prefix) ? prefix.Trim() : (charName ?? "Clan").Trim();
            if (baseName.Length < 4) baseName += "HT";
            if (attempt <= 0) return baseName.Length > 15 ? baseName.Substring(0, 15) : baseName;
            string suffix = attempt.ToString();
            int maxBase = System.Math.Max(0, 15 - suffix.Length);
            string head = baseName.Length > maxBase ? baseName.Substring(0, maxBase) : baseName;
            return head + suffix;
        }

        public bool ShouldActivateProfileAutoCreate(Char me, UpSmProfile prof, bool sllPipelineActive)
        {
            if (IsGoldMule || sllPipelineActive || me == null || prof == null || me.clan != null) return false;
            if (prof.MilestoneMode == "moc_2_clan" || prof.TargetTaskID == 12) return false;
            // Khi chạy dưới QLTK (IpcPort > 0), Go Supervisor bầu đúng 1 Founder/10 acc để kéo cả đội vào chung 1 Bang!
            if (ModConfig.IpcPort > 0) return false;
            string m = prof.ProfileClanMode ?? "join_list";
            if (m != "auto_create_gold_mule" && m != "auto_create_daily" && m != "auto_create_farm") return false;
            int tid = UpSmQuest.GetCurrentTaskId(me);
            string sub = UpSmQuestCatalog.GetCurrentSubNameLower(me);
            string main = UpSmQuestCatalog.GetCurrentMainNameLower(me);
            return UpSmTelemetry.IsClanQuestReached(tid, 12, sub, main);
        }

        public bool WantsDailyQuestForGold(Char me, UpSmProfile prof, bool sllPipelineActive)
        {
            if (me == null || me.clan != null || IsGoldMule) return false;
            if (AutoCreateActive && CreateMethod == "daily_quest" && me.xu < CreateGoldNeed) return true;
            if (ModConfig.IpcPort <= 0 && !sllPipelineActive && prof != null && prof.ProfileClanMode == "auto_create_daily" && me.xu < 10_000L)
            {
                int tid = UpSmQuest.GetCurrentTaskId(me);
                string sub = UpSmQuestCatalog.GetCurrentSubNameLower(me);
                string main = UpSmQuestCatalog.GetCurrentMainNameLower(me);
                return UpSmTelemetry.IsClanQuestReached(tid, 12, sub, main);
            }
            return false;
        }

        /// <summary>Vòng lặp độc lập của Acc Nhả Vàng (AccountRole="gold_mule").</summary>
        public void TickGoldMule(Char me, long nowMs, UpSmBridge bridge, Action<string, string> setState)
        {
            if (me == null) return;
            int homeMap = 21 + System.Math.Clamp(me.cgender, 0, 2);

            if (GameOps.IsDead)
            {
                if (!muleSentDropEvent && !string.IsNullOrEmpty(muleReceiverId))
                {
                    muleSentDropEvent = true;
                    muleWaitingAck = true;
                    muleDroppedAtMs = nowMs;
                    bridge?.SendEvent("gold_dropped",
                        $"{muleReceiverId}|{TileMap.mapID}|{TileMap.zoneID}|{muleDropX}|{muleDropY}|{me.charID}");
                }
                if (muleDeadAtMs == 0) muleDeadAtMs = nowMs;
                if (nowMs - muleDeadAtMs >= 1200L)
                {
                    muleDeadAtMs = nowMs;
                    Service.gI().returnTownFromDead();
                }
                setState?.Invoke("GOLD_MULE", "Nhả vàng: đã chết -> bấm về nhà chờ acc kia nhặt...");
                return;
            }
            muleDeadAtMs = 0;

            if (muleWaitingAck)
            {
                if (nowMs - muleDroppedAtMs >= MuleHomeAckTimeoutMs)
                {
                    ApplyGoldPumpAck();
                    setState?.Invoke("GOLD_MULE", "Nhả vàng: hết timeout chờ nhặt -> sẵn sàng lượt mới");
                    return;
                }
                if (TileMap.mapID != homeMap)
                {
                    if (!MapRouter.Instance.IsBusy || MapRouter.Instance.TargetMapId != homeMap)
                        MapRouter.Instance.GoTo(homeMap);
                    setState?.Invoke("GOLD_MULE", "Nhả vàng: về nhà đứng chờ acc kia nhặt...");
                    return;
                }
                if (me.cFlag != 0 && nowMs - muleFlagAtMs >= 3000L)
                {
                    muleFlagAtMs = nowMs;
                    Service.gI().getFlag(1, 0);
                }
                long remSec = System.Math.Max(0L, (MuleHomeAckTimeoutMs - (nowMs - muleDroppedAtMs)) / 1000L);
                setState?.Invoke("GOLD_MULE", $"Nhả vàng: đang ở nhà chờ {muleReceiverChar} nhặt ({remSec}s)...");
                return;
            }

            if (string.IsNullOrEmpty(muleReceiverId))
            {
                if (TileMap.mapID != homeMap)
                {
                    if (!MapRouter.Instance.IsBusy || MapRouter.Instance.TargetMapId != homeMap)
                        MapRouter.Instance.GoTo(homeMap);
                }
                setState?.Invoke("GOLD_MULE", $"Nhả vàng ({me.xu:#,0} vàng): đang trực chờ yêu cầu...");
                return;
            }

            int dstMap = muleSpotMap >= 0 ? muleSpotMap : (42 + System.Math.Clamp(me.cgender, 0, 2));
            if (TileMap.mapID != dstMap)
            {
                muleSpotAnnounced = false;
                if (!MapRouter.Instance.IsBusy || MapRouter.Instance.TargetMapId != dstMap)
                    MapRouter.Instance.GoTo(dstMap);
                setState?.Invoke("GOLD_MULE", $"Nhả vàng: đi tới Map {dstMap}...");
                return;
            }

            // Chọn khu trống 0 người (hoặc đúng muleSpotZone nếu chỉ định)
            if (HasStrangerInZone(me))
            {
                TrackObservedMap(nowMs);
                muleSpotAnnounced = false;
                if (TrySwitchEmptyZone(nowMs, preferredZone: -1))
                {
                    setState?.Invoke("GOLD_MULE", "Nhả vàng: có người lạ -> đổi khu trống khác...");
                    return;
                }
            }
            else if (muleSpotZone >= 0 && TileMap.zoneID != muleSpotZone)
            {
                TrackObservedMap(nowMs);
                if (!UpSmChallenge.ShouldWaitChallengeZoneSettle(nowMs, obsMapEnteredMs) && nowMs - muleZoneAskAtMs >= 3000L)
                {
                    muleZoneAskAtMs = nowMs;
                    Service.gI().requestChangeZone(muleSpotZone, -1);
                }
                setState?.Invoke("GOLD_MULE", $"Nhả vàng: sang khu K{muleSpotZone}...");
                return;
            }
            else if (muleSpotZone < 0 && !muleSpotAnnounced && TileMap.zoneID <= 1)
            {
                TrackObservedMap(nowMs);
                if (TrySwitchEmptyZone(nowMs, preferredZone: -1))
                {
                    setState?.Invoke("GOLD_MULE", "Nhả vàng: tìm khu vắng 0 người...");
                    return;
                }
            }

            if (!muleSpotAnnounced)
            {
                muleSpotAnnounced = true;
                muleSpotZone = TileMap.zoneID;
                bridge?.SendEvent("gold_mule_spot", $"{muleReceiverId}|{TileMap.mapID}|{TileMap.zoneID}");
            }

            bool recVisible = IsReceiverInMap();
            if (!muleReceiverReady && !recVisible)
            {
                setState?.Invoke("GOLD_MULE", $"Nhả vàng: đứng K{TileMap.zoneID} chờ {muleReceiverChar} tới...");
                return;
            }

            // Bật cờ đen tự đánh chết bản thân để rơi vàng tại chỗ
            if (me.cFlag != 8)
            {
                if (nowMs - muleFlagAtMs >= 3000L)
                {
                    muleFlagAtMs = nowMs;
                    Service.gI().getFlag(1, 8);
                }
                setState?.Invoke("GOLD_MULE", "Nhả vàng: bật cờ đen chuẩn bị tự sát...");
                return;
            }

            if (nowMs - muleHitAtMs >= 950L)
            {
                Skill sk = PickAnyAttackSkill(me);
                if (sk != null)
                {
                    muleHitAtMs = nowMs;
                    muleDropX = me.cx;
                    muleDropY = me.cy;
                    if (me.myskill != sk || lastMuleSkillId != sk.template.id) { me.myskill = sk; lastMuleSkillId = sk.template.id; Service.gI().selectSkill(sk.template.id); }
                    sk.lastTimeUseThisSkill = mSystem.currentTimeMillis();
                    emptyVec.removeAllElements();
                    targetVec.removeAllElements();
                    targetVec.addElement(me);
                    Service.gI().sendPlayerAttack(emptyVec, targetVec, 2);
                }
            }
            setState?.Invoke("GOLD_MULE", $"Nhả vàng: đang tự đánh chết bản thân cho {muleReceiverChar}...");
        }

        /// <summary>Chạy trên clone tạo bang (SLL hoặc Profile NV #12). Trả true nếu đang chiếm tick.</summary>
        public bool TickFounder(Char me, UpSmProfile prof, bool sllPipelineActive, long nowMs,
            UpSmBridge bridge, UpSmClanCoordinator clanCoord, Action<string, string> setState)
        {
            if (me == null || IsGoldMule) return false;
            if (!AutoCreateActive && ShouldActivateProfileAutoCreate(me, prof, sllPipelineActive))
            {
                string method = prof.ProfileClanMode == "auto_create_gold_mule" ? "gold_mule"
                    : (prof.ProfileClanMode == "auto_create_daily" ? "daily_quest" : "farm");
                ApplyCreateAssign(method, 10_000L, "", sll: false,
                    prof.DailyLevel, prof.DailyDoMob, prof.DailyDoGold, prof.DailyDoKill, prof.DailyDoThief);
            }
            if (!AutoCreateActive) return false;

            if (me.clan != null && me.clan.ID > 0)
            {
                if (!createdEventSent)
                {
                    createdEventSent = true;
                    bridge?.SendEvent("clan_created",
                        $"{me.clan.ID}|{(me.clan.name ?? "").Trim()}|{me.clan.currMember}|{me.clan.maxMember}|{(me.cName ?? "").Trim()}");
                }
                bool promote = IsSllPipelineCreate || IsSquadLeaderCreate;
                AutoCreateActive = false;
                IsSllPipelineCreate = false;
                IsSquadLeaderCreate = false;
                ResetReceiverPump();
                if (promote)
                {
                    clanCoord?.PromoteToAutoLeader();
                    setState?.Invoke("CLAN_LEADER", $"Đã tạo Bang [{me.clan.name}] -> trực duyệt kéo cả đội vào!");
                    return true;
                }
                return false;
            }

            if (recGoldBeforePick >= 0 && me.xu > recGoldBeforePick)
            {
                recGoldBeforePick = me.xu;
                bridge?.SendEvent("gold_picked", me.xu.ToString());
                recDropped = false;
            }

            if (me.xu >= CreateGoldNeed)
            {
                ResetReceiverPump();
                if (ClanImage.vClanImage == null || ClanImage.vClanImage.size() == 0)
                {
                    if (lastEmblemReqMs == 0 || nowMs - lastEmblemReqMs >= 3500L)
                    {
                        lastEmblemReqMs = nowMs;
                        Service.gI().getClan(1, -1, null);
                    }
                    setState?.Invoke("CLAN", "Đủ vàng -> tải danh sách phù hiệu tạo Bang...");
                    return true;
                }
                ClanImage emb = PickCheapestGoldEmblem(ClanImage.vClanImage, me.xu, CreateGoldNeed);
                if (emb == null)
                {
                    if (lastEmblemReqMs == 0 || nowMs - lastEmblemReqMs >= 3500L)
                    {
                        lastEmblemReqMs = nowMs;
                        Service.gI().getClan(1, -1, null);
                    }
                    setState?.Invoke("CLAN", $"Chưa thấy phù hiệu <= {me.xu:#,0} vàng...");
                    return true;
                }
                if (nowMs - lastCreateSendMs >= 4000L)
                {
                    lastCreateSendMs = nowMs;
                    string cname = BuildClanName(CreateNamePrefix, me.cName, nameSuffix);
                    Service.gI().getClan(2, emb.ID, cname);
                    setState?.Invoke("CLAN", $"Gửi tạo Bang [{cname}] (phù hiệu {emb.xu:#,0} vàng)...");
                }
                return true;
            }

            if (CreateMethod == "gold_mule")
                return TickGoldReceiver(me, nowMs, bridge, setState);

            // daily_quest / farm: để UpSmDaily hoặc Combat kiếm vàng tiếp
            return false;
        }

        private bool TickGoldReceiver(Char me, long nowMs, UpSmBridge bridge, Action<string, string> setState)
        {
            if (recGoldBeforePick >= 0 && me.xu > recGoldBeforePick)
            {
                recGoldBeforePick = me.xu;
                bridge?.SendEvent("gold_picked", me.xu.ToString());
                recDropped = false;
                if (me.xu >= CreateGoldNeed)
                {
                    ResetReceiverPump();
                    return true;
                }
            }

            if (recPaired)
            {
                if (recPairedAtMs == 0) recPairedAtMs = nowMs;
                else if (nowMs - recPairedAtMs >= 125_000L) ResetReceiverPump();
            }
            if (!recPaired)
            {
                if (nowMs - recLastNeedMs >= 8000L)
                {
                    recLastNeedMs = nowMs;
                    bridge?.SendEvent("gold_need", $"{CreateGoldNeed}|{me.cgender}|{(me.cName ?? "").Trim()}");
                }
                setState?.Invoke("CLAN", $"Thiếu vàng tạo Bang ({me.xu:#,0}/{CreateGoldNeed:#,0}) -> gọi Acc Nhả Vàng...");
                return true;
            }

            if (recSpotMap >= 0 && TileMap.mapID != recSpotMap)
            {
                if (!MapRouter.Instance.IsBusy || MapRouter.Instance.TargetMapId != recSpotMap)
                    MapRouter.Instance.GoTo(recSpotMap);
                setState?.Invoke("TRAVEL", $"Chạy tới Map {recSpotMap} nhận vàng tạo Bang...");
                return true;
            }

            if (recSpotZone >= 0 && TileMap.zoneID != recSpotZone)
            {
                TrackObservedMap(nowMs);
                if (!UpSmChallenge.ShouldWaitChallengeZoneSettle(nowMs, obsMapEnteredMs) && nowMs - recZoneSwitchMs >= 3000L)
                {
                    recZoneSwitchMs = nowMs;
                    Service.gI().requestChangeZone(recSpotZone, -1);
                }
                setState?.Invoke("ZONE", $"Vào K{recSpotZone} nhận vàng tạo Bang...");
                return true;
            }

            if (!recDropped && nowMs - recLastReadyMs >= 5000L)
            {
                recLastReadyMs = nowMs;
                bridge?.SendEvent("gold_spot_ready", $"{TileMap.mapID}|{TileMap.zoneID}|{(me.cName ?? "").Trim()}");
            }

            ItemMap goldItem = FindNearestGoldItem(me, recLoot, nowMs);
            if (goldItem != null)
            {
                if (recGoldBeforePick < 0) recGoldBeforePick = me.xu;
                LootStepResult lres = recLoot.StepPickItem(me, goldItem, nowMs, allowTdltBlink: false, hasThuHut: false,
                    hopPx: 120, pickGapMs: ManualPickIntervalMs, holdMs: 500L, maxTries: 12, blacklistMs: 10_000L);
                setState?.Invoke("CLAN", lres == LootStepResult.Moved
                    ? "Đáp sát bãi vàng để nhặt..."
                    : $"Đang nhặt vàng thủ công (2s/lần, hiện có {me.xu:#,0})...");
                return true;
            }

            if (recDropped && recDropX > 0 && System.Math.Abs(me.cx - recDropX) > 48 && nowMs - recMoveMs >= 350L)
            {
                recMoveMs = nowMs;
                GameOps.MoveToward(recDropX, GameOps.FindFloorY(recDropX, recDropY), 180, snapFloor: true);
            }
            setState?.Invoke("CLAN", recDropped ? "Chờ bãi vàng hiện ra để nhặt (2s/lần)..." : $"Đứng K{TileMap.zoneID} chờ Acc Nhả Vàng tự sát...");
            return true;
        }

        private void ResetReceiverPump()
        {
            recPaired = false;
            recPairedAtMs = 0;
            recSpotMap = -1;
            recSpotZone = -1;
            recDropped = false;
            recDropX = 0;
            recDropY = 0;
            recGoldBeforePick = -1;
            recLastNeedMs = 0;
            recLastReadyMs = 0;
            recLoot.Clear();
        }

        private bool HasStrangerInZone(Char me)
        {
            if (GameScr.vCharInMap == null) return false;
            for (int i = 0; i < GameScr.vCharInMap.size(); i++)
            {
                Char c = GameScr.vCharInMap.elementAt(i) as Char;
                if (c == null || c == me || c.charID <= 0) continue;
                string cn = (c.cName ?? "").Trim();
                if (cn.Length == 0 || !muleAllowedChars.Contains(cn)) return true;
            }
            return false;
        }

        private bool IsReceiverInMap()
        {
            if (string.IsNullOrEmpty(muleReceiverChar) || GameScr.vCharInMap == null) return false;
            for (int i = 0; i < GameScr.vCharInMap.size(); i++)
            {
                Char c = GameScr.vCharInMap.elementAt(i) as Char;
                if (c != null && string.Equals((c.cName ?? "").Trim(), muleReceiverChar, StringComparison.OrdinalIgnoreCase))
                    return true;
            }
            return false;
        }

        private bool TrySwitchEmptyZone(long nowMs, int preferredZone)
        {
            if (UpSmChallenge.ShouldWaitChallengeZoneSettle(nowMs, obsMapEnteredMs) || nowMs - muleZoneAskAtMs < 3500L) return true;
            muleZoneAskAtMs = nowMs;
            if (preferredZone >= 0)
            {
                Service.gI().requestChangeZone(preferredZone, -1);
                return true;
            }
            int[] zones = GameScr.gI()?.zones;
            int[] numPlayer = GameScr.gI()?.numPlayer;
            if (zones != null && numPlayer != null && nowMs - ModHost.LastZoneListAt <= 5000L)
            {
                int n = System.Math.Min(zones.Length, numPlayer.Length);
                for (int i = n - 1; i >= 0; i--)
                {
                    int zId = zones[i];
                    if (zId >= 2 && zId != TileMap.zoneID && numPlayer[i] == 0)
                    {
                        Service.gI().requestChangeZone(zId, -1);
                        return true;
                    }
                }
            }
            Service.gI().openUIZone();
            return true;
        }

        private static ItemMap FindNearestGoldItem(Char me, UpSmLootPick loot = null, long nowMs = 0)
        {
            if (GameScr.vItemMap == null) return null;
            ItemMap best = null;
            int bestD = int.MaxValue;
            for (int i = 0; i < GameScr.vItemMap.size(); i++)
            {
                ItemMap it = GameScr.vItemMap.elementAt(i) as ItemMap;
                if (it == null || it.status == 2 || !IsGoldTemplate(it)) continue;
                if (loot != null && loot.IsSkipped(UpSmLootPick.MakeKey(it), nowMs)) continue;
                int d = System.Math.Abs(it.x - me.cx) + System.Math.Abs(it.y - me.cy);
                if (d < bestD) { bestD = d; best = it; }
            }
            return best;
        }

        private static Skill PickAnyAttackSkill(Char me)
        {
            if (me?.vSkill == null) return me?.myskill;
            for (int i = 0; i < me.vSkill.size(); i++)
            {
                Skill s = me.vSkill.elementAt(i) as Skill;
                if (s?.template != null && s.template.type == 1) return s;
            }
            return me.myskill;
        }
    }
}
