using System;
using System.Collections.Generic;
using Mod.Core;
using ModKit;

namespace Mod.UpSm
{
    /// <summary>
    /// Sinh tồn 0 tốn ngọc (Đùi gà nhà 74 + hái đậu + rút đậu rương + tự sát về nhà siêu tốc),
    /// né Boss dã ngoại (khóa khu 5 phút) và Thang bãi quái động theo sức mạnh (Dynamic Power Ladder).
    /// </summary>
    public sealed class UpSmSurvival
    {
        private const string LeaseName = "upsm.survival";

        private bool needHomeRecovery;
        private long homeRecoveryStartMs;
        private long homeArrivedAtMs;
        private long lastPeaHarvestMs;
        private long lastBoxWithdrawMs;
        private long lastChickenPickMs;
        private long lastGrapeMs;

        private bool wasDeadLastTick;
        private long lastDeathAtMs;
        private int recentFieldDeaths;
        private int mapTierPenalty;
        private long mapPenaltyResetMs;
        private long bossPowerGate;
        private int bossFailCount;

        private readonly Dictionary<int, long> bossBlacklistedZones = new Dictionary<int, long>();
        private readonly Dictionary<int, int> lockedMapsUntilTask = new Dictionary<int, int>();
        private long lastBossLogMs;
        private long lastBossSwitchMs;

        public long BossPowerGate => bossPowerGate;
        public int MapTierPenalty => mapTierPenalty;
        public bool IsRecoveringHome => needHomeRecovery;

        public void Reset()
        {
            needHomeRecovery = false;
            homeRecoveryStartMs = 0;
            homeArrivedAtMs = 0;
            mapTierPenalty = 0;
            bossPowerGate = 0;
            bossFailCount = 0;
            bossBlacklistedZones.Clear();
        }

        public void MarkMapLocked(int mapId, int unlockTaskId)
        {
            if (mapId >= 0) lockedMapsUntilTask[mapId] = unlockTaskId;
        }

        public bool IsMapLocked(int mapId, int currentTaskId)
        {
            if (!lockedMapsUntilTask.TryGetValue(mapId, out int unlock)) return false;
            if (currentTaskId < unlock) return true;
            lockedMapsUntilTask.Remove(mapId);
            return false;
        }

        public void MarkBossZone(int mapId, int zoneId, long untilMs)
        {
            if (mapId < 0 || zoneId < 0) return;
            if (bossBlacklistedZones.Count > 128) bossBlacklistedZones.Clear();
            bossBlacklistedZones[mapId * 1000 + zoneId] = untilMs;
        }

        public bool IsZoneBlacklisted(int mapId, int zoneId, long nowMs)
        {
            if (mapId < 0 || zoneId < 0) return false;
            int key = mapId * 1000 + zoneId;
            if (!bossBlacklistedZones.TryGetValue(key, out long until)) return false;
            if (nowMs < until) return true;
            bossBlacklistedZones.Remove(key);
            return false;
        }

        /// <summary>Thang bãi train Sức Mạnh động 3 hành tinh x 9 bậc (từ Mộc nhân tới 20K HP &amp; Nappa 68).</summary>
        public static int SelectDynamicPowerMap(int gender, long power, int taskId, int tierPenalty,
            Func<int, bool> isMapLocked = null)
        {
            int[] ladder = gender == 1
                ? new[] { 7, 8, 9, 11, 12, 33, 34, 10, 68 }
                : (gender == 2 ? new[] { 14, 15, 16, 17, 18, 37, 38, 19, 68 } : new[] { 0, 1, 2, 3, 4, 29, 30, 6, 68 });
            int[] minTask = { 0, 2, 4, 7, 8, 9, 15, 17, 21 };

            int tier = power < 1600L ? 0
                : power < 12000L ? 1
                : power < 45000L ? 2
                : power < 135000L ? 3
                : power < 290000L ? 4
                : power < 950000L ? 5
                : power < 2500000L ? 6
                : power < 7000000L ? 7 : 8;

            tier = System.Math.Max(0, tier - System.Math.Max(0, tierPenalty));
            if (power >= 1600L && tier == 0 && taskId >= 2) tier = 1;

            for (int i = tier; i >= 0; i--)
            {
                if (taskId >= minTask[i] && (isMapLocked == null || !isMapLocked(ladder[i])))
                    return ladder[i];
            }
            return ladder[0];
        }

        public void TrackDeathAndPenalty(Char me, long nowMs, bool wasFightingQuestBoss, Action<string> logEvent)
        {
            bool deadNow = GameOps.IsDead;
            if (deadNow && !wasDeadLastTick)
            {
                Char wildBoss = FindDangerousWildBoss(me);
                if (wildBoss != null && TileMap.zoneID >= 0)
                {
                    MarkBossZone(TileMap.mapID, TileMap.zoneID, nowMs + 300000L);
                    logEvent?.Invoke($"Bị {wildBoss.cName} hạ tại K{TileMap.zoneID} -> khóa khu 5 phút");
                }
                else if (wasFightingQuestBoss || TileMap.mapID == 46 || TileMap.mapID == 47)
                {
                    bossFailCount++;
                    long bump = System.Math.Max((me?.cPower ?? 0) + 45000L, bossFailCount == 1 ? 260000L : 320000L);
                    if (bump > bossPowerGate) bossPowerGate = bump;
                    logEvent?.Invoke($"Chưa đủ lực hạ Boss NV -> tự ra bãi up lên {UpSmProfile.FormatNumber(bossPowerGate)} SM");
                }
                else if (!needHomeRecovery)
                {
                    recentFieldDeaths = (nowMs - lastDeathAtMs <= 90000L) ? recentFieldDeaths + 1 : 1;
                    lastDeathAtMs = nowMs;
                    if (recentFieldDeaths >= 2)
                    {
                        recentFieldDeaths = 0;
                        mapTierPenalty = System.Math.Min(3, mapTierPenalty + 1);
                        mapPenaltyResetMs = nowMs + 300000L;
                    }
                }
            }
            wasDeadLastTick = deadNow;

            if (mapTierPenalty > 0 && nowMs >= mapPenaltyResetMs) mapTierPenalty = 0;
            if (bossPowerGate > 0 && me != null && (UpSmQuest.GetCurrentTaskId(me) >= 11 || me.cPower >= bossPowerGate))
                bossPowerGate = 0;
        }

        public void SetBossPowerGate(long targetPower)
        {
            if (targetPower > bossPowerGate) bossPowerGate = targetPower;
        }

        public void TrySilentHarvestHomePea(Char me, UpSmProfile prof, long nowMs)
        {
            if (me == null || TileMap.mapID != me.cgender + 21) return;
            if (prof != null && !prof.AutoHarvestPea) return;
            if (UpSmQuest.GetCurrentTaskId(me) < 1 || GameOps.FreeBagSlots() <= 0) return;
            if ((GameCanvas.menu != null && GameCanvas.menu.showMenu)
                || ChatPopup.currChatPopup != null || ChatPopup.serverChatPopUp != null) return;

            MagicTree tree = GameScr.instance?.magicTree;
            bool needBeans = !GameOps.HasBeanInBag() || (tree != null && tree.maxPeas > 0 && tree.currPeas >= tree.maxPeas);
            if (tree != null && tree.currPeas > 0 && needBeans && !tree.isUpdate && !tree.isPeasEffect
                && nowMs - lastPeaHarvestMs >= 3500L && ActionGate.TryPass(ActionChannel.Item, nowMs))
            {
                lastPeaHarvestMs = nowMs;
                Service.gI().magicTree(1);
            }
        }

        public void TryEatGrapeIfLowStamina(Char me, UpSmProfile prof, long nowMs)
        {
            if (me == null || prof == null || prof.AutoPurpleGrape <= 0 || me.cMaxStamina <= 0) return;
            if (nowMs - lastGrapeMs < 3000L) return;
            int pct = me.cStamina * 100 / System.Math.Max(1, (int)me.cMaxStamina);
            if (pct > prof.AutoPurpleGrape) return;
            int idx = GameOps.FindBagIndexByTemplate(212);
            if (idx < 0) idx = GameOps.FindBagIndexByTemplate(211);
            if (idx >= 0 && GameOps.UseBagItem(idx)) lastGrapeMs = nowMs;
        }

        public bool HandleZeroGemHomeRecovery(Char me, UpSmProfile prof, long nowMs, Action<string, string> setStatus)
        {
            if (me == null || prof == null) return false;
            int tid = UpSmQuest.GetCurrentTaskId(me);
            if (tid == 0 && UpSmQuest.GetCurrentTaskIndex(me) < 4) return false;

            bool lowHpMp = GameOps.HpPercent <= System.Math.Max(15, prof.AutoBeanHP)
                || GameOps.MpPercent <= System.Math.Max(12, prof.AutoBeanMP)
                || me.cMP < 15;

            if (!GameOps.HasBeanInBag() && lowHpMp)
                needHomeRecovery = true;

            if (!needHomeRecovery)
            {
                if (ControlLease.IsHeldBy(LeaseName, nowMs)) ControlLease.Release(LeaseName);
                return false;
            }
            if (homeRecoveryStartMs == 0) homeRecoveryStartMs = nowMs;
            if (nowMs - homeRecoveryStartMs > 40000L)
            {
                FinishHomeRecovery();
                return false;
            }

            int homeMap = me.cgender + 21;
            if (TileMap.mapID != homeMap)
            {
                homeArrivedAtMs = 0;
                bool inSafeTown = TileMap.mapID == 0 || TileMap.mapID == 7 || TileMap.mapID == 14
                    || TileMap.mapID == 5 || TileMap.mapID == 24 || TileMap.mapID == 25 || TileMap.mapID == 26
                    || TileMap.mapID == 42 || TileMap.mapID == 43 || TileMap.mapID == 44;

                if (!inSafeTown && nowMs - homeRecoveryStartMs < 12000L)
                {
                    Mob killer = FindClosestHostileMob(me);
                    if (killer != null)
                    {
                        MapRouter.Instance.Cancel();
                        if (ControlLease.TryAcquire(LeaseName, LeaseTier.Survival, 1500, nowMs))
                        {
                            me.mobFocus = killer;
                            GameOps.MoveToward(killer.x, GameOps.FindFloorY(killer.x, killer.y), 180, snapFloor: true);
                            setStatus?.Invoke("BUFF", "Hết đậu/KI -> tự sát về nhà cho lẹ");
                            return true;
                        }
                    }
                }
                if (ControlLease.IsHeldBy(LeaseName, nowMs)) ControlLease.Release(LeaseName);
                if (!MapRouter.Instance.IsBusy || MapRouter.Instance.TargetMapId != homeMap)
                    MapRouter.Instance.GoTo(homeMap);
                setStatus?.Invoke("BUFF", "Hết đậu/KI -> về nhà ăn Đùi gà & hái đậu");
                return true;
            }

            if (homeArrivedAtMs == 0) homeArrivedAtMs = nowMs;
            if (!ControlLease.TryAcquire(LeaseName, LeaseTier.Survival, 1500, nowMs)) return true;

            ItemMap chicken = FindHomeChickenLeg();
            if (chicken != null && (me.cHP < me.cHPFull || me.cMP < me.cMPFull))
            {
                if (GameOps.MoveToward(chicken.x, chicken.y, 180, snapFloor: false)
                    && nowMs - lastChickenPickMs >= 1000L && ActionGate.TryPass(ActionChannel.Item, nowMs))
                {
                    lastChickenPickMs = nowMs;
                    Service.gI().pickItem(chicken.itemMapID);
                }
            }

            TrySilentHarvestHomePea(me, prof, nowMs);

            int boxPea = FindPeaIndexInBox(me);
            if (!GameOps.HasBeanInBag() && boxPea >= 0 && GameOps.FreeBagSlots() > 0
                && nowMs - lastBoxWithdrawMs >= 1200L && ActionGate.TryPass(ActionChannel.Item, nowMs))
            {
                lastBoxWithdrawMs = nowMs;
                Service.gI().getItem(0, (sbyte)boxPea);
                return true;
            }

            bool recovered = (GameOps.HpPercent >= 80 && GameOps.MpPercent >= 80) || GameOps.HasBeanInBag();
            if (recovered || nowMs - homeArrivedAtMs > 6500L)
            {
                FinishHomeRecovery();
                return false;
            }
            setStatus?.Invoke("BUFF", "Đang hồi HP/KI & lấy đậu ở nhà...");
            return true;
        }

        private void FinishHomeRecovery()
        {
            needHomeRecovery = false;
            homeRecoveryStartMs = 0;
            homeArrivedAtMs = 0;
            ControlLease.Release(LeaseName);
        }

        public bool HandleWildBossDodge(Char me, long nowMs, Action<string, string> setStatus, Action<string> logEvent, Action requestSwitchZone)
        {
            if (me == null || MapRouter.Instance.IsBusy) return false;
            Char boss = FindDangerousWildBoss(me);
            if (boss == null) return false;

            if (me.charFocus == boss) me.charFocus = null;
            if (me.isCharge) me.stopUseChargeSkill();

            if (UpSmQuest.GetCurrentTaskId(me) >= 2)
            {
                MarkBossZone(TileMap.mapID, TileMap.zoneID, nowMs + 300000L);
                if (nowMs - lastBossLogMs >= 25000L)
                {
                    lastBossLogMs = nowMs;
                    logEvent?.Invoke($"Phát hiện {boss.cName} tại K{TileMap.zoneID} -> đổi khu (khóa 5p)");
                }
                if (nowMs - lastBossSwitchMs >= 6000L)
                {
                    lastBossSwitchMs = nowMs;
                    requestSwitchZone?.Invoke();
                }
                setStatus?.Invoke("ZONE", $"Né {boss.cName} -> đổi khu");
                return true;
            }

            int dist = System.Math.Abs(me.cx - boss.cx);
            if (dist <= 260)
            {
                int mapW = TileMap.pxw > 120 ? TileMap.pxw : 1200;
                int safeX = boss.cx > mapW / 2 ? 96 : mapW - 96;
                GameOps.MoveToward(safeX, GameOps.FindFloorY(safeX, me.cy), 180, snapFloor: true);
                setStatus?.Invoke("BUFF", $"Tránh {boss.cName}");
                return true;
            }
            return false;
        }

        public static Char FindDangerousWildBoss(Char me)
        {
            if (me == null || GameScr.vCharInMap == null) return null;
            int m = TileMap.mapID;
            if (m == 46 || m == 47 || m == 45 || (m >= 21 && m <= 26) || TileMap.isTrainingMap()) return null;

            for (int i = 0; i < GameScr.vCharInMap.size(); i++)
            {
                Char ch = GameScr.vCharInMap.elementAt(i) as Char;
                if (ch == null || ch == me || ch.charID >= 0 || ch.charID == -me.charID) continue;
                if (ch.cHP <= 0 || ch.statusMe == 14 || ch.statusMe == 15 || ch.isInvisiblez) continue;
                string raw = (ch.cName ?? "").Trim();
                if (raw.Length == 0 || UpSmQuest.IsCurrentQuestTargetBoss(ch, me)) continue;

                string fn = ModConfig.Fold(raw);
                if (raw.StartsWith("$") || raw.StartsWith("#") || fn.Contains("detu") || fn.Contains("trongtai")
                    || fn.Contains("karin") || fn.Contains("thanmeo") || fn.Contains("pay") || fn.Contains("bomong"))
                    continue;

                if (ch.cTypePk == 5 || ch.cTypePk == 3 || fn.Contains("antrom") || fn.Contains("trom")
                    || fn.Contains("odo") || fn.Contains("virut") || fn.Contains("virus")
                    || fn.Contains("broly") || fn.Contains("kuku") || fn.Contains("rambo")
                    || fn.Contains("fide") || fn.Contains("xen") || fn.Contains("android") || fn.Contains("cooler"))
                {
                    // Trên Đảo Kamê (5) / Đảo Guru (13) / Vách núi đen (20) khi làm NV#11 gặp sư phụ, chỉ né Broly áp sát <= 220px
                    if (me.ctaskId == 11 && (m == 5 || m == 13 || m == 20))
                    {
                        bool menuOpen = GameCanvas.menu != null && GameCanvas.menu.showMenu;
                        int dBoss = System.Math.Abs(me.cx - ch.cx) + System.Math.Abs(me.cy - ch.cy);
                        if (menuOpen || dBoss > 220) continue;
                    }
                    return ch;
                }
            }
            return null;
        }

        private static Mob FindClosestHostileMob(Char me)
        {
            if (me == null || GameScr.vMob == null) return null;
            Mob best = null;
            int bestDist = int.MaxValue;
            for (int i = 0; i < GameScr.vMob.size(); i++)
            {
                Mob m = GameScr.vMob.elementAt(i) as Mob;
                if (m == null || m.hp <= 0 || m.status == 0 || m.status == 1 || m.isMobMe || m.templateId == 0) continue;
                int d = System.Math.Abs(m.x - me.cx) + System.Math.Abs(m.y - me.cy);
                if (d < bestDist) { bestDist = d; best = m; }
            }
            return best;
        }

        private static ItemMap FindHomeChickenLeg()
        {
            if (GameScr.vItemMap == null) return null;
            for (int i = 0; i < GameScr.vItemMap.size(); i++)
            {
                ItemMap im = GameScr.vItemMap.elementAt(i) as ItemMap;
                if (im?.template != null && im.template.id == 74) return im;
            }
            return null;
        }

        public static int FindPeaIndexInBox(Char me)
        {
            Item[] box = me?.arrItemBox;
            if (box == null) return -1;
            for (int i = 0; i < box.Length; i++)
                if (box[i]?.template != null && box[i].template.type == 6 && box[i].quantity > 0)
                    return box[i].indexUI;
            return -1;
        }
    }
}
