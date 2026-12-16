using System;
using System.Collections.Generic;
using System.Text.Json;
using Mod.Core;
using ModKit;

namespace Mod.UpSm
{
    /// <summary>
    /// Engine clean-room cho Nhiệm Vụ Thách Đấu (NV #16.0 — Thách đấu thắng 10 người):
    /// - Hỗ trợ 3 mốc (auto_guest_user / custom_helper / self_spar) đồng bộ với Go QLTK.
    /// - Target bật Cờ Đen (cFlag=8) ở Làng khu vắng, TẮT ăn đậu &amp; đùi gà ở nhà để hồi sinh 1 HP chạy thẳng 1 cổng ra Làng.
    /// - Hunter dùng cờ != 0 (mặc định Cờ Xanh = 1 tránh đánh nhầm nhau nếu đang tắt cờ, giữ nguyên cờ hiện tại nếu đã bật) và chỉ đánh đúng tên Target.
    /// </summary>
    public sealed class UpSmChallenge
    {
        public string Role { get; private set; } = ""; // "" | "hunter" | "target"
        public bool NoHomeBean { get; private set; }
        public bool IsTargetRole => Role == "target";
        public bool IsHunterRole => Role == "hunter";
        public bool IsActive => Role == "hunter" || Role == "target";
        public bool NoHomeBeanActive => NoHomeBean && IsActive;

        private const long ChallengeZoneSettleMs = 1_800L;
        private const long ChallengeStandSettleMs = 450L;
        private const long ChallengePosHeartbeatMs = 4_000L;
        private const long ChallengeGhostResyncMs = 18_000L;
        private const long ChallengeGhostBounceMs = 28_000L;

        private int assignedMapId = -1;
        private int assignedZoneId = -1;
        private int pickedTargetZone = -1;
        private readonly HashSet<string> targetChars = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

        private bool wasInChallengeStep;
        private long lastNeedSentMs;
        private long lastReadySentMs;
        private int lastReadyMap = -1;
        private int lastReadyZone = -1;
        private int observedMapId = -1;
        private long mapEnteredMs;
        private long lastZoneReqMs;
        private long lastFlagReqMs;
        private long lastMoveMs;
        private long lastStandMoveMs;
        private long lastPosHeartbeatMs;
        private bool standNudgeBit;
        private long emptyZoneSinceMs;
        private bool ghostResyncSent;
        private long lastAttackMs;
        private long lastSkillSwitchMs;
        private long deadAtMs;
        private int lastSentSkillId = -1;
        private int lastAttackMapId = -1;
        private int lastAttackZoneId = -1;
        private int lastReportedCount = -1;
        private int lastWhiffCharId = -1;
        private long lastWhiffHp = -1;
        private int lastWhiffCount = -1;
        private int whiffStreak;
        private int whiffResyncCycles;
        private bool useAlternateSkill;
        private readonly MyVector emptyVec = new MyVector();
        private readonly MyVector targetVec = new MyVector();

        public static bool ShouldWaitChallengeZoneSettle(long nowMs, long enteredMs)
            => enteredMs > 0L && (nowMs - enteredMs) < ChallengeZoneSettleMs;

        public static bool IsDummySettledAtStandX(int cx, int standX, long lastStandMoveMs, long nowMs)
            => System.Math.Abs(cx - standX) <= 48 && (lastStandMoveMs == 0L || (nowMs - lastStandMoveMs) >= ChallengeStandSettleMs);

        /// <summary>0 = wait, 1 = finishLoadMap (18s zp=0), 2 = zone bounce (28s zp=0).</summary>
        public static int ClassifyChallengeGhostRecovery(long emptySinceMs, bool resyncSent, long nowMs)
        {
            if (emptySinceMs <= 0L) return 0;
            long elapsed = nowMs - emptySinceMs;
            if (elapsed >= ChallengeGhostBounceMs) return 2;
            if (!resyncSent && elapsed >= ChallengeGhostResyncMs) return 1;
            return 0;
        }

        private void TrackObservedMap(long nowMs)
        {
            if (TileMap.mapID != observedMapId)
            {
                observedMapId = TileMap.mapID;
                mapEnteredMs = nowMs;
            }
        }

        /// <summary>Hàm thuần xác định acc đang ở đúng bước NV #16.0 (Thách đấu thắng 10 người).</summary>
        public static bool IsChallengeQuestStepPure(int taskId, int taskIndex, string subFold)
        {
            if (taskId == 16 && taskIndex == 0) return true;
            if (string.IsNullOrEmpty(subFold)) return false;
            if (UpSmI18n.ContainsAny(subFold, "thanmeo", "karin", "korin", "pay", "taopaipai")) return false;
            return (subFold.Contains("thachdau") && (subFold.Contains("nguoi") || subFold.Contains("thang")))
                || (UpSmI18n.ContainsAny(subFold, "challenge", "tantang", "duel") && UpSmI18n.ContainsAny(subFold, "player", "people", "win", "pemain", "orang", "menang"));
        }

        public static bool IsChallengeQuestStep(Char me)
        {
            if (me?.taskMaint == null) return false;
            string subFold = ModConfig.Fold(UpSmQuestCatalog.GetCurrentSubNameLower(me));
            return IsChallengeQuestStepPure(me.taskMaint.taskId, me.taskMaint.index, subFold);
        }

        /// <summary>Chuẩn hóa tên nhân vật (gỡ tiền tố bang "[abc] " và dấu "$") để khớp chính xác Target.</summary>
        public static string CleanCharName(string raw)
        {
            if (string.IsNullOrWhiteSpace(raw)) return "";
            string s = raw.Trim().TrimStart('$').Trim();
            if (s.StartsWith("[", StringComparison.Ordinal))
            {
                int close = s.IndexOf(']');
                if (close > 0 && close + 1 < s.Length) s = s.Substring(close + 1).Trim();
            }
            return s.TrimStart('$').Trim();
        }

        public static int PickEmptyVillageZonePure(int[] zones, int[] numPlayers, int[] maxPlayers)
        {
            if (zones == null || numPlayers == null) return -1;
            int len = System.Math.Min(zones.Length, numPlayers.Length);
            if (len <= 0) return -1;
            // Ưu tiên khu 0 người ở dải cao (>= 2) để tránh người qua lại
            for (int i = len - 1; i >= 0; i--)
            {
                int z = zones[i];
                if (z >= 2 && numPlayers[i] == 0) return z;
            }
            for (int i = len - 1; i >= 0; i--)
                if (numPlayers[i] == 0) return zones[i];
            int bestZ = -1, bestNum = int.MaxValue;
            for (int i = len - 1; i >= 0; i--)
            {
                int maxP = (maxPlayers != null && i < maxPlayers.Length && maxPlayers[i] > 0) ? maxPlayers[i] : 15;
                if (numPlayers[i] < maxP && numPlayers[i] < bestNum)
                {
                    bestNum = numPlayers[i];
                    bestZ = zones[i];
                }
            }
            return bestZ;
        }

        public void HandleServerCommand(string cmdName, string rawJson)
        {
            if (cmdName == "challenge_clear")
            {
                Clear();
                return;
            }
            if (cmdName != "challenge_assign" || string.IsNullOrWhiteSpace(rawJson)) return;
            try
            {
                using JsonDocument doc = JsonDocument.Parse(rawJson);
                JsonElement root = doc.RootElement;
                string newRole = root.TryGetProperty("role", out JsonElement rEl) && rEl.ValueKind == JsonValueKind.String
                    ? (rEl.GetString() ?? "").Trim().ToLowerInvariant() : "";
                int newMap = root.TryGetProperty("map_id", out JsonElement mEl) && mEl.TryGetInt32(out int mv) ? mv : -1;
                int newZone = root.TryGetProperty("zone_id", out JsonElement zEl) && zEl.TryGetInt32(out int zv) ? zv : -1;
                bool noBean = !root.TryGetProperty("no_home_bean", out JsonElement bEl) || bEl.ValueKind != JsonValueKind.False;

                var newTargets = new List<string>();
                if (root.TryGetProperty("target_chars", out JsonElement tEl) && tEl.ValueKind == JsonValueKind.Array)
                {
                    foreach (JsonElement it in tEl.EnumerateArray())
                    {
                        if (it.ValueKind == JsonValueKind.String)
                        {
                            string cl = CleanCharName(it.GetString());
                            if (!string.IsNullOrEmpty(cl)) newTargets.Add(cl);
                        }
                    }
                }

                bool routeChanged = !string.Equals(Role, newRole, StringComparison.Ordinal)
                    || assignedMapId != newMap || (newZone >= 0 && assignedZoneId != newZone);
                Role = newRole;
                assignedMapId = newMap;
                assignedZoneId = newZone;
                NoHomeBean = noBean;
                targetChars.Clear();
                foreach (string t in newTargets) targetChars.Add(t);
                if (routeChanged)
                {
                    pickedTargetZone = -1;
                    lastReadySentMs = 0;
                    lastReadyMap = -1;
                    lastReadyZone = -1;
                    deadAtMs = 0;
                    lastSentSkillId = -1;
                    lastSkillSwitchMs = 0;
                    lastStandMoveMs = 0;
                    lastPosHeartbeatMs = 0;
                    emptyZoneSinceMs = 0;
                    ghostResyncSent = false;
                    whiffStreak = 0;
                    whiffResyncCycles = 0;
                    useAlternateSkill = false;
                    if (MapRouter.Instance.IsBusy) MapRouter.Instance.Cancel();
                }
            }
            catch { }
        }

        public static sbyte ComputeChallengeFlagResyncValue(sbyte curFlag)
            => curFlag != 0 ? curFlag : (sbyte)1;

        public void OnDisconnected()
        {
            lastSentSkillId = -1;
            lastFlagReqMs = 0;
            lastZoneReqMs = 0;
            lastMoveMs = 0;
            lastSkillSwitchMs = 0;
            whiffStreak = 0;
            whiffResyncCycles = 0;
            emptyZoneSinceMs = 0;
            ghostResyncSent = false;
        }

        public void Clear()
        {
            Role = "";
            NoHomeBean = false;
            assignedMapId = -1;
            assignedZoneId = -1;
            pickedTargetZone = -1;
            targetChars.Clear();
            deadAtMs = 0;
            lastReadySentMs = 0;
            lastReadyMap = -1;
            lastReadyZone = -1;
            lastSentSkillId = -1;
            lastSkillSwitchMs = 0;
            lastStandMoveMs = 0;
            lastPosHeartbeatMs = 0;
            emptyZoneSinceMs = 0;
            ghostResyncSent = false;
            lastAttackMapId = -1;
            lastAttackZoneId = -1;
            lastReportedCount = -1;
            lastWhiffCharId = -1;
            lastWhiffHp = -1;
            lastWhiffCount = -1;
            whiffStreak = 0;
            whiffResyncCycles = 0;
            useAlternateSkill = false;
        }

        /// <summary>Vòng chạy vai Target (Mốc 3 tự đấm nhau): tắt ăn đậu/đùi gà ở nhà, ra Làng khu vắng bật Cờ Đen đứng im.</summary>
        public bool TickTarget(Char me, long nowMs, UpSmBridge bridge, Action<string, string> setState)
        {
            if (Role != "target" || me == null) return false;
            TrackObservedMap(nowMs);

            if (GameOps.IsDead)
            {
                if (deadAtMs == 0) deadAtMs = nowMs;
                if (nowMs - deadAtMs >= 650L)
                {
                    deadAtMs = nowMs;
                    Service.gI().returnTownFromDead();
                }
                setState?.Invoke("PVP", "Bia Thách Đấu: về nhà 1 HP (không ăn đậu) -> chạy ra Làng...");
                return true;
            }
            deadAtMs = 0;

            int effMap = assignedMapId >= 0 ? assignedMapId : (me.cgender * 7);
            if (TileMap.mapID != effMap)
            {
                if (!MapRouter.Instance.IsBusy || MapRouter.Instance.TargetMapId != effMap)
                    MapRouter.Instance.GoTo(effMap);
                setState?.Invoke("PVP", $"Bia Thách Đấu: ra Làng Map {effMap} (không ăn đậu)...");
                return true;
            }

            int effZone = assignedZoneId >= 0 ? assignedZoneId : pickedTargetZone;
            if (effZone < 0)
            {
                GameScr gs = GameScr.gI();
                int z = PickEmptyVillageZonePure(gs?.zones, gs?.numPlayer, gs?.maxPlayer);
                if (z >= 0)
                {
                    pickedTargetZone = z;
                    effZone = z;
                }
                else
                {
                    if (nowMs - lastZoneReqMs >= 1600L)
                    {
                        lastZoneReqMs = nowMs;
                        Service.gI().openUIZone();
                    }
                    setState?.Invoke("PVP", $"Bia Thách Đấu: tìm khu vắng tại Làng Map {effMap}...");
                    return true;
                }
            }

            if (TileMap.zoneID != effZone)
            {
                if (ShouldWaitChallengeZoneSettle(nowMs, mapEnteredMs))
                {
                    setState?.Invoke("PVP", $"Bia Thách Đấu: ổn định map trước khi sang K{effZone}...");
                    return true;
                }
                if (nowMs - lastZoneReqMs >= 2500L)
                {
                    lastZoneReqMs = nowMs;
                    Service.gI().requestChangeZone(effZone, -1);
                }
                setState?.Invoke("PVP", $"Bia Thách Đấu: vào khu vắng K{effZone}...");
                return true;
            }

            if (me.cFlag != 8)
            {
                if (nowMs - lastFlagReqMs >= 2500L)
                {
                    lastFlagReqMs = nowMs;
                    Service.gI().getFlag(1, 8);
                }
                setState?.Invoke("PVP", $"Bia Thách Đấu: bật Cờ Đen tại K{effZone}...");
                return true;
            }

            int standX = System.Math.Clamp(420, 120, System.Math.Max(200, TileMap.pxw - 160));
            int standY = GameOps.FindFloorY(standX, me.cy);
            if (System.Math.Abs(me.cx - standX) > 48)
            {
                lastStandMoveMs = nowMs;
                if (nowMs - lastMoveMs >= 220L)
                {
                    lastMoveMs = nowMs;
                    GameOps.MoveToward(standX, standY, 120, snapFloor: true);
                }
                setState?.Invoke("PVP", $"Bia Thách Đấu: di chuyển vào vị trí K{TileMap.zoneID}...");
                return true;
            }
            if (!IsDummySettledAtStandX(me.cx, standX, lastStandMoveMs, nowMs))
            {
                setState?.Invoke("PVP", $"Bia Thách Đấu: ổn định tọa độ K{TileMap.zoneID}...");
                return true;
            }
            if (lastPosHeartbeatMs == 0L)
            {
                lastPosHeartbeatMs = nowMs;
            }
            else if (nowMs - lastPosHeartbeatMs >= ChallengePosHeartbeatMs)
            {
                lastPosHeartbeatMs = nowMs;
                standNudgeBit = !standNudgeBit;
                int hbX = standNudgeBit ? standX + 4 : standX;
                me.cx = hbX;
                me.cy = standY;
                me.cxSend = hbX - 1;
                Service.gI().charMove();
            }

            if (lastReadyMap != TileMap.mapID || lastReadyZone != TileMap.zoneID || nowMs - lastReadySentMs >= 18_000L)
            {
                lastReadyMap = TileMap.mapID;
                lastReadyZone = TileMap.zoneID;
                lastReadySentMs = nowMs;
                bridge?.SendEvent("challenge_dummy_ready", $"{TileMap.mapID}|{TileMap.zoneID}|{CleanCharName(me.cName)}");
            }
            setState?.Invoke("PVP", $"Bia Thách Đấu (Cờ Đen): đứng im K{TileMap.zoneID} cho đồng đội đấm...");
            return true;
        }

        /// <summary>Vòng chạy vai Hunter làm NV #16.0 (Thách đấu thắng 10 người). Trả true nếu chiếm tick.</summary>
        public bool TickHunter(Char me, UpSmProfile prof, long nowMs, UpSmBridge bridge, Action<string, string> setState)
        {
            if (me == null || prof == null) return false;
            TrackObservedMap(nowMs);
            if (Role == "target") return false;

            string mode = (prof.ChallengeQuestMode ?? "auto_guest_user").Trim().ToLowerInvariant();
            if (mode == "off")
            {
                if (Role == "hunter") { bridge?.SendEvent("challenge_done", "mode_off"); Clear(); }
                wasInChallengeStep = false;
                return false;
            }

            bool onStep = IsChallengeQuestStep(me);
            if (!onStep)
            {
                if (wasInChallengeStep || Role == "hunter")
                {
                    wasInChallengeStep = false;
                    bridge?.SendEvent("challenge_done", "completed");
                    Clear();
                }
                return false;
            }

            wasInChallengeStep = true;
            int cnt = me.taskMaint?.count ?? 0;
            bool countAdvanced = lastReportedCount >= 0 && cnt != lastReportedCount;
            long needInterval = (Role == "hunter" && assignedMapId >= 0 && assignedZoneId >= 0 && targetChars.Count > 0) ? 14_000L : 5_000L;
            if (countAdvanced || nowMs - lastNeedSentMs >= needInterval)
            {
                lastNeedSentMs = nowMs;
                lastReportedCount = cnt;
                bridge?.SendEvent("challenge_need", $"{me.cgender}|{CleanCharName(me.cName)}|{cnt}|{mode}");
            }

            if (Role != "hunter" || assignedMapId < 0 || assignedZoneId < 0 || targetChars.Count == 0)
            {
                string mLabel = mode == "custom_helper" ? "acc phụ" : (mode == "self_spar" ? "đồng đội tự đấm" : "acc User bia");
                setState?.Invoke("QUEST", $"NV #16 ({cnt}/10): chờ QLTK gọi {mLabel} ra Làng...");
                return true;
            }

            if (TileMap.mapID != assignedMapId)
            {
                if (!MapRouter.Instance.IsBusy || MapRouter.Instance.TargetMapId != assignedMapId)
                    MapRouter.Instance.GoTo(assignedMapId);
                setState?.Invoke("QUEST", $"NV #16 ({cnt}/10): chạy tới Làng Map {assignedMapId}...");
                return true;
            }

            if (TileMap.zoneID != assignedZoneId)
            {
                if (ShouldWaitChallengeZoneSettle(nowMs, mapEnteredMs))
                {
                    setState?.Invoke("QUEST", $"NV #16 ({cnt}/10): ổn định map trước khi vào K{assignedZoneId}...");
                    return true;
                }
                if (nowMs - lastZoneReqMs >= 2500L)
                {
                    lastZoneReqMs = nowMs;
                    Service.gI().requestChangeZone(assignedZoneId, -1);
                }
                setState?.Invoke("QUEST", $"NV #16 ({cnt}/10): vào khu K{assignedZoneId}...");
                return true;
            }

            // Hunter chỉ cần cFlag != 0 (nếu đang tắt cờ -> bật Cờ Xanh = 1 tránh đánh nhầm nhau; nếu đã bật cờ -> giữ nguyên khỏi chờ 60s)
            if (me.cFlag == 0)
            {
                if (nowMs - lastFlagReqMs >= 2500L)
                {
                    lastFlagReqMs = nowMs;
                    Service.gI().getFlag(1, 1);
                }
                setState?.Invoke("QUEST", $"NV #16 ({cnt}/10): bật cờ chuẩn bị thách đấu...");
                return true;
            }

            if (TileMap.mapID != lastAttackMapId || TileMap.zoneID != lastAttackZoneId)
            {
                lastAttackMapId = TileMap.mapID;
                lastAttackZoneId = TileMap.zoneID;
                lastSentSkillId = -1;
                whiffStreak = 0;
                whiffResyncCycles = 0;
                emptyZoneSinceMs = 0;
                ghostResyncSent = false;
            }

            Char victim = FindAssignedTarget(me);
            if (victim != null)
            {
                emptyZoneSinceMs = 0;
                ghostResyncSent = false;
                int floorY = GameOps.FindFloorY(victim.cx, victim.cy);
                bool needApproach = System.Math.Abs(me.cx - victim.cx) > 24 || System.Math.Abs(me.cy - floorY) > 28;
                if (needApproach)
                {
                    if (nowMs - lastMoveMs >= 160L)
                    {
                        lastMoveMs = nowMs;
                        GameOps.MoveToward(victim.cx, floorY, 120, snapFloor: true, exact: true);
                    }
                }
                else
                {
                    Skill sk = PickChallengeAttackSkill(me, useAlternateSkill);
                    long attackGap = System.Math.Max(450L, (sk != null && sk.coolDown > 0 ? sk.coolDown : 500) + 120L);
                    if (sk != null && nowMs - lastSkillSwitchMs >= 220L && nowMs - lastAttackMs >= attackGap)
                    {
                        if (victim.charID == lastWhiffCharId && victim.cHP == lastWhiffHp && cnt == lastWhiffCount)
                        {
                            if (++whiffStreak >= 2)
                            {
                                whiffStreak = 0;
                                whiffResyncCycles++;
                                useAlternateSkill = !useAlternateSkill;
                                lastSentSkillId = -1;
                                sk = PickChallengeAttackSkill(me, useAlternateSkill) ?? sk;
                                if (whiffResyncCycles >= 2)
                                {
                                    whiffResyncCycles = 0;
                                    int standX = System.Math.Clamp(420, 120, System.Math.Max(200, TileMap.pxw - 160));
                                    if (System.Math.Abs(me.cx - standX) > 36)
                                        GameOps.MoveToward(standX, GameOps.FindFloorY(standX, me.cy), 120, snapFloor: true, exact: true);
                                    if (nowMs - lastFlagReqMs >= 2500L)
                                    {
                                        lastFlagReqMs = nowMs;
                                        Service.gI().getFlag(1, ComputeChallengeFlagResyncValue(me.cFlag));
                                    }
                                    Service.gI().finishLoadMap();
                                }
                                else
                                {
                                    me.cxSend = me.cx > 2 ? me.cx - 1 : me.cx + 1;
                                    GameOps.MoveToward(victim.cx, floorY, 120, snapFloor: true, exact: true);
                                    Service.gI().charMove();
                                }
                            }
                        }
                        else
                        {
                            lastWhiffCharId = victim.charID;
                            lastWhiffHp = victim.cHP;
                            lastWhiffCount = cnt;
                            whiffStreak = 0;
                            whiffResyncCycles = 0;
                        }

                        if (me.cx != me.cxSend || me.cy != me.cySend) Service.gI().charMove();
                        me.cdir = victim.cx >= me.cx ? 1 : -1;
                        me.charFocus = victim;
                        me.mobFocus = null;
                        if (me.myskill != sk || lastSentSkillId != sk.template.id)
                        {
                            me.myskill = sk;
                            lastSentSkillId = sk.template.id;
                            lastSkillSwitchMs = nowMs;
                            Service.gI().selectSkill(sk.template.id);
                        }
                        else
                        {
                            lastAttackMs = nowMs;
                            sk.lastTimeUseThisSkill = mSystem.currentTimeMillis();
                            emptyVec.removeAllElements();
                            targetVec.removeAllElements();
                            targetVec.addElement(victim);
                            Service.gI().sendPlayerAttack(emptyVec, targetVec, 2);
                        }
                    }
                }
                setState?.Invoke("QUEST", $"NV #16 ({cnt}/10): đánh bia {CleanCharName(victim.cName)} (K{TileMap.zoneID})");
                return true;
            }
            whiffStreak = 0;
            whiffResyncCycles = 0;

            bool noOthers = GameScr.vCharInMap == null || GameScr.vCharInMap.size() == 0;
            if (noOthers)
            {
                if (emptyZoneSinceMs == 0L) { emptyZoneSinceMs = nowMs; ghostResyncSent = false; }
                int gAct = ClassifyChallengeGhostRecovery(emptyZoneSinceMs, ghostResyncSent, nowMs);
                if (gAct == 1)
                {
                    ghostResyncSent = true;
                    Service.gI().finishLoadMap();
                    setState?.Invoke("QUEST", $"NV #16 ({cnt}/10): đồng bộ lại khu K{TileMap.zoneID} (zp=0)...");
                    return true;
                }
                if (gAct == 2)
                {
                    emptyZoneSinceMs = 0L;
                    ghostResyncSent = false;
                    lastZoneReqMs = nowMs;
                    Service.gI().requestChangeZone(assignedZoneId == 0 ? 1 : 0, -1);
                    setState?.Invoke("QUEST", $"NV #16 ({cnt}/10): thoát ghost-zone K{TileMap.zoneID} -> vào lại...");
                    return true;
                }
            }
            else
            {
                emptyZoneSinceMs = 0L;
                ghostResyncSent = false;
            }

            setState?.Invoke("QUEST", $"NV #16 ({cnt}/10): chờ bia chạy ra K{TileMap.zoneID}...");
            return true;
        }

        private Char FindAssignedTarget(Char me)
        {
            if (GameScr.vCharInMap == null || targetChars.Count == 0) return null;
            for (int i = 0; i < GameScr.vCharInMap.size(); i++)
            {
                Char c = GameScr.vCharInMap.elementAt(i) as Char;
                if (c == null || c == me || c.charID <= 0 || c.cHP <= 0 || c.statusMe == 14) continue;
                if (targetChars.Contains(CleanCharName(c.cName))) return c;
            }
            return null;
        }

        private static Skill PickChallengeAttackSkill(Char me, bool preferRanged)
        {
            if (me?.vSkill == null) return me?.myskill;
            Skill melee = null;
            Skill ranged = null;
            Skill fallback = null;
            Skill anyAtk = null;
            for (int i = 0; i < me.vSkill.size(); i++)
            {
                Skill s = me.vSkill.elementAt(i) as Skill;
                if (s?.template == null || s.template.type != 1 || s.paintCanNotUseSkill) continue;
                if (s.template.maxPoint > 0 && s.point <= 0) continue;
                if (anyAtk == null) anyAtk = s;
                if (!UpSmCombatHelper.HasEnoughMp(me, s)) continue;
                int tid = s.template.id;
                if (tid == 0 || tid == 2 || tid == 4) { if (melee == null) melee = s; }
                else if (tid == 1 || tid == 3 || tid == 5) { if (ranged == null) ranged = s; }
                else if (fallback == null) fallback = s;
            }
            if (preferRanged) return ranged ?? melee ?? fallback ?? anyAtk ?? me.myskill;
            return melee ?? ranged ?? fallback ?? anyAtk ?? me.myskill;
        }
    }
}
