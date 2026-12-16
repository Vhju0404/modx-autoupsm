using System;
using System.Collections.Generic;
using Mod.Core;
using ModKit;

namespace Mod.UpSm
{
    /// <summary>
    /// Bộ thuật toán chiến đấu thuần chuẩn TeaMobi v250 (1-1 với Rust combat_helper.rs, test được bằng DST):
    /// - EffectiveSkillRange trừ biên an toàn server (melee ry <= 42 < 48px triệt lỗi đứng treo bậc thềm 48px)
    /// - Phân biệt quái bay (TYPE_BAY / TYPE_BAY_DAU) vs quái đất (ép đáp sàn, không treo không trung)
    /// - Tính tâm cụm quái (không lệch ±24px khỏi anchor server xFirst/yFirst)
    /// - Tách rạch ròi readySkill vs rangeSkill, lọc sạch SupportSkillIds, chống spam selectSkill (cmd=34)
    /// - Kiểm tra khu đông (>=) và chọn khu trống chống ping-pong.
    /// </summary>
    public static class UpSmCombatHelper
    {
        public static readonly HashSet<int> SupportSkillIds = new HashSet<int> { 6, 7, 8, 12, 13, 14, 19, 21 };
        public static readonly HashSet<int> PunchSkillIds = new HashSet<int> { 0, 2, 4 };
        public static readonly HashSet<int> MeleeSkillIds = new HashSet<int> { 0, 2, 4, 17, 9 };
        public static readonly int[] PunchPriority = { 0, 2, 4 };
        public static readonly int[] MeleePriority = { 17, 0, 2, 4, 9 };
        public static readonly int[] AllSkillPriority = { 17, 0, 2, 4, 1, 3, 5, 9 };

        public const long SkillSwitchCooldownMs = 700L;

        public static bool IsFlyMobType(int mobType)
            => mobType == Mob.TYPE_BAY || mobType == Mob.TYPE_BAY_DAU;

        public static bool IsFlyMob(Mob m)
        {
            MobTemplate tpl = m?.getTemplate();
            return tpl != null && IsFlyMobType(tpl.type);
        }

        /// <summary>
        /// Controller.cs:4144 (case -13 respawn) đôi khi set status = 5 mà chưa xóa isDie ->
        /// chỉ coi quái chết khi hp <= 0 hoặc (isDie && status != 5).
        /// </summary>
        public static bool IsMobAliveForCombat(bool isDie, long hp, int status, bool isMobMe)
            => !isMobMe && hp > 0 && status != 0 && status != 1 && !(isDie && status != 5);

        public static bool IsMobAliveForCombat(Mob m)
            => m != null && IsMobAliveForCombat(m.isDie, m.hp, m.status, m.isMobMe);

        /// <summary>Bỏ qua Siêu Quái (levelBoss &gt; 0, 10x HP/DMG) làm mục tiêu chính với acc HP thấp (&lt; 15k).</summary>
        public static bool ShouldSkipSuperMob(sbyte levelBoss, long myHpFull)
            => levelBoss > 0 && myHpFull > 0L && myHpFull < 15_000L;

        public static int EffectiveLowHpThresholdPct(int basePct, long hpFull)
            => SurvivalGuard.EffectiveLowHpThresholdPct(basePct, hpFull);

        /// <summary>Thoát KS trên NV đánh/nhặt solo: có người khác trong khu và tiến độ NV không nhúc nhích >= 75s -> ép đổi khu.</summary>
        public static bool ShouldSwitchZoneForQuestKillStall(bool groupFarmEnabled, string zoneMode, bool inQuestCombat, int otherPlayers, long stallMs)
            => !groupFarmEnabled && zoneMode != "fixed" && inQuestCombat && otherPlayers > 0 && stallMs >= 75_000L;

        /// <summary>Fallback đổi khu khi danh sách khu timeout: bỏ qua khu đang bị khóa Broly/PKer.</summary>
        public static int PickFallbackUnblacklistedZone(int currentZone, Func<int, bool> isBlacklisted)
        {
            int cur = System.Math.Max(0, currentZone);
            for (int step = 1; step <= 15; step++)
            {
                int z = (cur + step) % 15;
                if (z != cur && (isBlacklisted == null || !isBlacklisted(z)))
                    return z;
            }
            return (cur + 1) % 15;
        }

        /// <summary>Trước khi Xayda gồng TTNL: nếu có quái sống trong 180px, chọn điểm an toàn xa quái nhất để không bị vả mất gồng.</summary>
        public static int PickSafeTtnlSpotPure(int cx, int mapW, IReadOnlyList<int> aliveMobXs)
        {
            if (aliveMobXs == null || aliveMobXs.Count == 0 || mapW < 300) return -1;
            int MinDistAt(int x)
            {
                int mn = int.MaxValue;
                for (int i = 0; i < aliveMobXs.Count; i++)
                {
                    int d = System.Math.Abs(x - aliveMobXs[i]);
                    if (d < mn) mn = d;
                }
                return mn;
            }
            int curMin = MinDistAt(cx);
            if (curMin > 180) return -1;
            int lo = 84;
            int hi = System.Math.Max(lo + 16, mapW - 84);
            int[] cands = { lo, hi, System.Math.Clamp(cx - 260, lo, hi), System.Math.Clamp(cx + 260, lo, hi), mapW / 2 };
            int bestX = cx, bestD = curMin;
            for (int i = 0; i < cands.Length; i++)
            {
                int d = MinDistAt(cands[i]);
                if (d > bestD) { bestD = d; bestX = cands[i]; }
            }
            return (bestD >= curMin + 60 && System.Math.Abs(bestX - cx) > 36) ? bestX : -1;
        }

        /// <summary>
        /// Tầm đánh hiệu dụng chuẩn server TeaMobi v250:
        /// - Cận chiến / đấm (dx <= 64 hoặc id thuộc 0/2/4/17/9): rx = [44..52], ry = [36..42] (luôn < 48px để bậc 2 tile buộc đáp sàn!).
        /// - Tầm xa (chưởng dx > 64): rx = [64..215], ry = [42..84].
        /// </summary>
        public static (int rx, int ry) EffectiveSkillRangePure(int tplId, int dx, int dy)
        {
            bool isMelee = MeleeSkillIds.Contains(tplId) || dx <= 64;
            if (isMelee)
            {
                int rx = dx > 0 ? System.Math.Clamp(dx - 8, 44, 52) : 48;
                int ry = dy > 0 ? System.Math.Clamp(dy - 14, 36, 42) : 40;
                return (rx, ry);
            }
            int rrx = System.Math.Clamp(dx - 14, 64, 215);
            int rry = dy > 0 ? System.Math.Clamp(dy - 12, 42, 84) : 48;
            return (rrx, rry);
        }

        public const int AirGlideStepPx = 30;
        public const long AirGlideGapMs = 200L;
        public const int FlyMeleeRangeY = 18;
        public const int FlyBesidePx = 20;
        public const long HoverKeepMs = 2500L;
        public const int HoverKeepPx = 4;

        /// <summary>Đứng cách quái bay ±20px bên cạnh (khớp ModTrain BESIDE_PX=20), không đè dx=0 lên đầu quái; flipSide=true đổi bên để ép gửi charMove thật khi resync.</summary>
        public static int ComputeFlyingStandX(int curX, int anchorX, int mapWidth, bool flipSide = false)
        {
            int maxW = mapWidth > 48 ? mapWidth - 24 : 2000;
            int side = curX > anchorX ? 1 : -1;
            if (flipSide) side = -side;
            int cand = anchorX + side * FlyBesidePx;
            if (cand < 24 || cand > maxW) cand = anchorX - side * FlyBesidePx;
            return System.Math.Clamp(cand, 24, maxW);
        }

        public static (int rx, int ry) EffectiveSkillRange(Skill s)
            => s == null
                ? (48, 40)
                : EffectiveSkillRangePure(s.template?.id ?? 0, s.dx, s.dy);

        /// <summary>Quái bay buộc lên ngang tầm dọc <= 18px (khớp ModTrain AIR_RY=18 / GameScr melee dy), không dừng cách 40px đấm gió.</summary>
        public static int ComputeEffectiveVerticalRange(int baseRangeY, bool isFly)
            => isFly ? System.Math.Min(baseRangeY, FlyMeleeRangeY) : baseRangeY;

        /// <summary>Kiểm tra có cần nhích ngang ±4px giữ độ cao trên không (chống TeaMobi bắn RESET_POINT khi đứng im > 3.5s giữa trời).</summary>
        public static bool ShouldHoverKeepNudge(bool airborne, int cx, int cy, int lastX, int lastY, long lastAirMoveMs, long nowMs)
            => airborne && lastAirMoveMs > 0 && cx == lastX && cy == lastY && nowMs - lastAirMoveMs >= HoverKeepMs;

        /// <summary>
        /// Quái đất luôn đáp thẳng mặt sàn floorY (tránh lơ lửng trên đầu); quái bay bám đúng độ cao targetY.
        /// </summary>
        public static int ComputeCombatStandY(int targetY, int floorY, bool isFly)
        {
            if (isFly) return targetY;
            if (floorY > 0 && System.Math.Abs(floorY - targetY) <= 48)
                return floorY;
            return targetY;
        }

        /// <summary>Chỉ khóa vật lý trên không khi đánh quái bay hoặc quái nằm cao hơn mặt sàn &gt; 36px.</summary>
        public static bool ShouldSuspendCombatPhysics(bool isFly, int targetY, int floorY)
            => isFly || (floorY > 0 && targetY < floorY - 36);

        /// <summary>
        /// Đứng tại tâm cụm 2 quái cùng tầng (luôn giữ anchorX của mục tiêu chính chặt trong tầm rx - 8),
        /// tuyệt đối KHÔNG lùi ±24px gây hụt khi quái TYPE_DI đi bộ ±35px.
        /// </summary>
        public static int ComputeClusterStandX(int anchorX, int anchorY, int rx, int ry, IReadOnlyList<(int x, int y)> otherAnchors)
        {
            if (otherAnchors == null || otherAnchors.Count == 0 || rx < 24) return anchorX;
            int maxSpan = System.Math.Max(24, rx * 2 - 12);
            int yTol = System.Math.Min(32, ry);
            int bestDx = int.MaxValue;
            int bestOx = anchorX;
            bool found = false;
            for (int i = 0; i < otherAnchors.Count; i++)
            {
                int ox = otherAnchors[i].x;
                int oy = otherAnchors[i].y;
                if (System.Math.Abs(oy - anchorY) > yTol) continue;
                int d = System.Math.Abs(ox - anchorX);
                if (d < 12 || d > maxSpan) continue;
                if (d < bestDx)
                {
                    bestDx = d;
                    bestOx = ox;
                    found = true;
                }
            }
            if (!found) return anchorX;
            int mid = (anchorX + bestOx) / 2;
            int maxShift = System.Math.Min(System.Math.Max(0, rx - 8), 44);
            return System.Math.Clamp(mid, anchorX - maxShift, anchorX + maxShift);
        }

        /// <summary>
        /// TĐLT đứng 1 chỗ xóa anim đánh toàn map chuẩn Mod PC + Up SM Pro:
        /// hễ có TĐLT &amp;&amp; !TeleToMobTDLT &amp;&amp; không phải Mộc nhân (tpl 0) thì đứng im xả đòn toàn map,
        /// tuyệt đối KHÔNG tele đuổi theo quái (chỉ resync nếu whiff liên tiếp >= 6 phát khớp HitWatchdog::ResyncWhiffThreshold).
        /// </summary>
        public static bool CanTdltStandStill(bool canAutoPlay, bool teleToMobTdlt, int mobTemplateId,
            int whiffHits, int dx, int dy, int rangeX, int rangeY)
            => canAutoPlay && !teleToMobTdlt && mobTemplateId != 0 && whiffHits < 6;

        /// <summary>
        /// Quái bay nằm ngoài tầm đánh (vd y=168 khi nhân vật đang đứng sàn y=360) TUYỆT ĐỐI không đứng im đấm gió 6 phát dưới đất;
        /// quái đất giữ nguyên hành vi TĐLT Đứng im của profile.
        /// </summary>
        public static bool CanTdltStandStillForMob(bool canAutoPlay, bool teleToMobTdlt, int mobTemplateId, bool isFly,
            int whiffHits, int dx, int dy, int rangeX, int rangeY)
        {
            if (isFly && (dx > rangeX || dy > ComputeEffectiveVerticalRange(rangeY, true)))
                return false;
            return CanTdltStandStill(canAutoPlay, teleToMobTdlt, mobTemplateId, whiffHits, dx, dy, rangeX, rangeY);
        }

        /// <summary>Đếm số quái lân cận trong tầm đánh quanh tâm (cx, cy) — bốc từ UpSmProCombatHelper.PickBestMob.</summary>
        public static int CountMobNeighbors(int cx, int cy, int rx, int ry, IReadOnlyList<(int x, int y)> anchors)
        {
            if (anchors == null || anchors.Count == 0) return 0;
            int count = 0;
            for (int i = 0; i < anchors.Count; i++)
                if (System.Math.Abs(anchors[i].x - cx) <= rx && System.Math.Abs(anchors[i].y - cy) <= ry)
                    count++;
            return count;
        }

        /// <summary>
        /// Kết hợp không xung đột giữa Tìm khu vắng (né tool phá) và Up cùng nhau theo Bang:
        /// - Trước khi vào Bang (khi bật GroupByClan): LUÔN tìm khu vắng ("empty", -1, false), bỏ qua Khu Up cố định.
        /// - Đã vào Bang nhưng đang ở map NV sơ sinh / map khác ngoài bãi chung: tự tìm khu vắng ("empty", -1, false).
        /// - Đã vào Bang VÀ vào đúng bãi chung của Bang: khóa đúng khu chung ("fixed", z, true).
        /// </summary>
        public static (string zoneMode, int zoneId, bool isGroupFarm) ResolveEffectiveZoneConfigPure(
            bool groupFarmEnabled, bool groupByClan, bool hasClan,
            bool groupSyncEnabled, int groupMapId, int groupZoneId,
            int farmMapId, int farmZoneId, int currentMapId,
            string overrideZoneMode, int overrideZoneId)
        {
            if (groupFarmEnabled && groupByClan && !hasClan)
                return ("empty", -1, false);

            if (groupFarmEnabled || groupSyncEnabled)
            {
                int targetGroupMap = (groupSyncEnabled && groupMapId >= 0) ? groupMapId : farmMapId;
                if (targetGroupMap >= 0 && currentMapId != targetGroupMap)
                    return ("empty", -1, false);
                int z = (groupSyncEnabled && groupZoneId >= 0) ? groupZoneId : farmZoneId;
                return (z >= 0 ? "fixed" : "empty", z, true);
            }

            if (overrideZoneMode == "fixed" && overrideZoneId >= 0)
                return ("fixed", overrideZoneId, false);
            if (farmZoneId >= 0)
            {
                if (farmMapId >= 0 && currentMapId != farmMapId)
                    return ("empty", -1, false);
                return ("fixed", farmZoneId, false);
            }
            return (string.IsNullOrEmpty(overrideZoneMode) ? "empty" : overrideZoneMode, overrideZoneId, false);
        }

        /// <summary>
        /// Map Làng / Sư Phụ / Bà Hạt Mít / Trạm tàu / Siêu thị an toàn (không có bãi train, trừ NV#1 Mộc nhân ở 0/7/14):
        /// KHÔNG BAO GIỜ mở danh sách đổi khu, né boss đổi khu, hay bật TĐLT lãng phí trên các map này.
        /// </summary>
        public static bool IsSafeTownOrNpcMap(int mapId)
            => mapId == 0 || mapId == 5 || mapId == 7 || mapId == 13 || mapId == 14 || mapId == 20
                || (mapId >= 21 && mapId <= 26)
                || (mapId >= 42 && mapId <= 48)
                || mapId == 84;

        /// <summary>maxPlayersInZone = 1 nghĩa là tối đa 1 người trong khu (chính mình) -> có >= 1 người khác là đổi khu.</summary>
        public static bool ShouldCrowdSwitchZone(int maxPlayersInZone, int otherPlayers)
            => maxPlayersInZone > 0 && otherPlayers >= maxPlayersInZone;

        public static int PickSafeBestZonePure(int currentZone, int maxPlayers, int curOtherPlayers, bool forcedSwitch,
            IReadOnlyList<(int zoneId, int numPlayers, int cap, bool blacklisted)> zones)
            => PickSafeBestZoneSeededPure(currentZone, maxPlayers, curOtherPlayers, forcedSwitch, zones, 0);

        public static int PickSafeBestZoneSeededPure(int currentZone, int maxPlayers, int curOtherPlayers, bool forcedSwitch,
            IReadOnlyList<(int zoneId, int numPlayers, int cap, bool blacklisted)> zones, int seed)
        {
            if (zones == null || zones.Count == 0) return -1;
            int len = zones.Count;
            int start = ((seed % len) + len) % len;
            int best = -1, bestCnt = int.MaxValue;
            int fallback = -1, fallbackCnt = int.MaxValue;
            for (int s = 0; s < len; s++)
            {
                var z = zones[(start + s) % len];
                if (z.zoneId == currentZone || z.blacklisted) continue;
                int cap = z.cap > 0 ? z.cap : 15;
                if (z.numPlayers >= cap) continue;
                if (z.numPlayers < fallbackCnt) { fallbackCnt = z.numPlayers; fallback = z.zoneId; }
                bool underMax = maxPlayers <= 0 || z.numPlayers < maxPlayers;
                bool strictlyQuieter = forcedSwitch || z.numPlayers < curOtherPlayers;
                if (underMax && strictlyQuieter && z.numPlayers < bestCnt)
                {
                    bestCnt = z.numPlayers;
                    best = z.zoneId;
                }
            }
            if (best >= 0) return best;
            return forcedSwitch ? fallback : -1;
        }

        public static bool IsOffensiveSkill(Skill s)
            => s?.template != null
                && (s.template.type == 1 || s.template.type == 4 || s.template.id == 10 || s.template.id == 11)
                && !SupportSkillIds.Contains(s.template.id);

        public static bool HasEnoughMp(Char me, Skill s)
        {
            if (me == null || s?.template == null) return false;
            long needMp = s.template.manaUseType == 2
                ? 1L
                : (s.template.manaUseType == 1 ? (me.cMPFull * s.manaUse) / 100L : s.manaUse);
            return me.cMP >= needMp;
        }

        public static bool HasAnyOffensiveSkillWithMp(Char me, UpSmProfile prof)
        {
            if (me?.vSkill == null || me.vSkill.size() == 0) return true;
            string mode = (prof?.AttackSkillMode ?? "auto_all").Trim().ToLowerInvariant();
            bool filterSlots = mode == "slots" && prof?.AttackSkillIDs != null && prof.AttackSkillIDs.Count > 0;
            bool sawSelected = false, selectedHasMp = false;
            bool sawAny = false, anyHasMp = false;
            for (int i = 0; i < me.vSkill.size(); i++)
            {
                if (me.vSkill.elementAt(i) is not Skill s || !IsOffensiveSkill(s)) continue;
                sawAny = true;
                bool okMp = HasEnoughMp(me, s);
                if (okMp) anyHasMp = true;
                if (filterSlots && prof.AttackSkillIDs.Contains(s.template.id))
                {
                    sawSelected = true;
                    if (okMp) selectedHasMp = true;
                }
            }
            if (sawSelected) return selectedHasMp;
            return !sawAny || anyHasMp;
        }

        public static bool IsSkillReadyFast(Char me, Skill s, long gameNowMs, int staleHits = 0, UpSmAutoTuner tuner = null)
        {
            if (me == null || !IsOffensiveSkill(s) || s.paintCanNotUseSkill) return false;
            if (s.template.id == 9 && GameOps.HpPercent <= 35) return false;
            if (!HasEnoughMp(me, s)) return false;
            long effCd = tuner != null
                ? tuner.ComputeCooldownMs(s.template.id, s.template.type, s.coolDown)
                : GameOps.ComputeEffectiveSkillCooldownMs(s.coolDown, s.template.type, s.template.id, staleHits);
            return gameNowMs - s.lastTimeUseThisSkill >= effCd;
        }

        private static Skill FindLearnedByTemplateId(Char me, int tplId)
        {
            if (me?.vSkill == null) return null;
            for (int i = 0; i < me.vSkill.size(); i++)
                if (me.vSkill.elementAt(i) is Skill s && s.template != null && s.template.id == tplId)
                    return s;
            return null;
        }

        private static Skill ResolveOneBasedSlot(Char me, int oneBasedSlot)
        {
            int idx = oneBasedSlot - 1;
            if (idx < 0) return null;
            if (me?.vSkill != null && idx < me.vSkill.size() && me.vSkill.elementAt(idx) is Skill sk && sk.template != null)
                return sk;
            Skill[] ks = GameScr.keySkill;
            if (ks != null && idx < ks.Length && ks[idx]?.template != null)
                return ks[idx];
            return null;
        }

        /// <summary>
        /// Chọn chiêu tấn công ổn định:
        /// - Trả về `null` khi tất cả chiêu hợp lệ đang hồi chiêu (không bao giờ xả gói đòn đè cooldown).
        /// - `rangeSkill` luôn giữ chiêu đại diện để căn tầm áp sát & hiển thị tên chiêu telemetry.
        /// - Ưu tiên đấm nhanh / cận chiến ở gần để ổn định nhịp 320-415ms và chống spam selectSkill (cmd=34).
        /// </summary>
        public static Skill ChooseCombatSkill(
            Char me, UpSmProfile prof, Mob target, long gameNowMs, int staleHits,
            int currentSelectedId, bool allowSwitch, out Skill rangeSkill, out bool anyHasMp, UpSmAutoTuner tuner = null)
        {
            rangeSkill = null;
            anyHasMp = true;
            if (me?.vSkill == null) { rangeSkill = me?.myskill; return null; }

            string mode = (prof?.AttackSkillMode ?? "auto_all").Trim().ToLowerInvariant();
            bool sawOffensive = false;
            bool foundMp = false;

            if (mode == "slots" && prof?.AttackSkillIDs != null && prof.AttackSkillIDs.Count > 0)
            {
                Skill curReady = null, bestReady = null;
                for (int i = 0; i < me.vSkill.size(); i++)
                {
                    if (me.vSkill.elementAt(i) is not Skill s || !IsOffensiveSkill(s)) continue;
                    if (!prof.AttackSkillIDs.Contains(s.template.id)) continue;
                    sawOffensive = true;
                    if (rangeSkill == null || s.coolDown < rangeSkill.coolDown) rangeSkill = s;
                    if (HasEnoughMp(me, s)) foundMp = true;
                    if (IsSkillReadyFast(me, s, gameNowMs, staleHits, tuner))
                    {
                        if (s.template.id == currentSelectedId) curReady = s;
                        if (bestReady == null || s.lastTimeUseThisSkill < bestReady.lastTimeUseThisSkill) bestReady = s;
                    }
                }
                if (sawOffensive)
                {
                    anyHasMp = foundMp;
                    Skill pick = (!allowSwitch && curReady != null) ? curReady : bestReady;
                    if (pick != null) rangeSkill = pick;
                    return pick;
                }
                mode = "punch_only";
            }
            else if (mode == "slots" && prof?.AttackSkillSlots != null && prof.AttackSkillSlots.Count > 0)
            {
                Skill curReady = null, bestReady = null;
                for (int i = 0; i < prof.AttackSkillSlots.Count; i++)
                {
                    Skill s = ResolveOneBasedSlot(me, prof.AttackSkillSlots[i]);
                    if (!IsOffensiveSkill(s)) continue;
                    sawOffensive = true;
                    if (rangeSkill == null || s.coolDown < rangeSkill.coolDown) rangeSkill = s;
                    if (HasEnoughMp(me, s)) foundMp = true;
                    if (IsSkillReadyFast(me, s, gameNowMs, staleHits, tuner))
                    {
                        if (s.template.id == currentSelectedId) curReady = s;
                        if (bestReady == null || s.lastTimeUseThisSkill < bestReady.lastTimeUseThisSkill) bestReady = s;
                    }
                }
                if (sawOffensive)
                {
                    anyHasMp = foundMp;
                    Skill pick = (!allowSwitch && curReady != null) ? curReady : bestReady;
                    if (pick != null) rangeSkill = pick;
                    return pick;
                }
                mode = "punch_only";
            }

            int[] prio = mode == "punch_only" ? PunchPriority
                : (mode == "melee_only" ? MeleePriority : AllSkillPriority);

            Skill curSelectedReady = null;
            Skill firstReady = null;
            Skill punchReady = null;

            for (int p = 0; p < prio.Length; p++)
            {
                Skill s = FindLearnedByTemplateId(me, prio[p]);
                if (!IsOffensiveSkill(s)) continue;
                if (mode == "melee_only" && s.dx > 120 && !MeleeSkillIds.Contains(s.template.id)) continue;
                sawOffensive = true;
                if (rangeSkill == null) rangeSkill = s;
                if (HasEnoughMp(me, s)) foundMp = true;
                if (!IsSkillReadyFast(me, s, gameNowMs, staleHits, tuner)) continue;
                if (PunchSkillIds.Contains(s.template.id) && punchReady == null) punchReady = s;
                if (s.template.id == currentSelectedId && curSelectedReady == null) curSelectedReady = s;
                if (firstReady == null) firstReady = s;
            }

            if (mode != "punch_only" && mode != "melee_only")
            {
                for (int i = 0; i < me.vSkill.size(); i++)
                {
                    if (me.vSkill.elementAt(i) is not Skill s || !IsOffensiveSkill(s)) continue;
                    sawOffensive = true;
                    if (rangeSkill == null) rangeSkill = s;
                    if (HasEnoughMp(me, s)) foundMp = true;
                    if (!IsSkillReadyFast(me, s, gameNowMs, staleHits, tuner)) continue;
                    if (s.template.id == currentSelectedId && curSelectedReady == null) curSelectedReady = s;
                    if (firstReady == null) firstReady = s;
                }
            }

            if (sawOffensive) anyHasMp = foundMp;
            if (!anyHasMp) return null;

            // Tiết kiệm KI & dứt điểm mượt: quái <= 1 HP hoặc <= 55% sức đánh thực tế -> đấm cơ bản kết liễu
            if (punchReady != null && target != null && target.templateId != 0 && me.cDamFull > 0)
            {
                (int prx, int pry) = EffectiveSkillRange(punchReady);
                long punchEst = UpSmCombatAndZone.EstimateConservativeHitDamage(me.cDamFull, punchReady.damage);
                int tx = target.xFirst > 0 ? target.xFirst : target.x;
                int ty = target.yFirst > 0 ? target.yFirst : target.y;
                if (System.Math.Abs(me.cx - tx) <= prx && System.Math.Abs(me.cy - ty) <= pry
                    && (target.hp <= 1 || target.hp <= punchEst))
                {
                    rangeSkill = punchReady;
                    return punchReady;
                }
            }

            Skill chosen = (!allowSwitch && curSelectedReady != null) ? curSelectedReady : firstReady;
            if (chosen != null) rangeSkill = chosen;
            return chosen;
        }

        /// <summary>Hàm thuần cho DST kiểm chứng chọn skill (lọc support, cooldown -> -1, chống switch spam).</summary>
        /// <summary>Tự xả skill hỗ trợ đã tích trong Bảng Combo 27 Skill (Khiên 19 / Khỉ 13 / Huýt sáo 21 / Đẻ trứng 12).</summary>
        public static bool TryCastSelectedComboBuff(Char me, UpSmProfile prof, long gameNowMs, long nowMs)
        {
            if (me?.vSkill == null || prof == null) return false;
            if (!string.Equals(prof.AttackSkillMode, "slots", StringComparison.OrdinalIgnoreCase)) return false;
            if (prof.AttackSkillIDs == null || prof.AttackSkillIDs.Count == 0) return false;

            for (int i = 0; i < me.vSkill.size(); i++)
            {
                if (me.vSkill.elementAt(i) is not Skill s || s.template == null || s.paintCanNotUseSkill) continue;
                int id = s.template.id;
                if (id != 19 && id != 13 && id != 21 && id != 12) continue;
                if (!prof.AttackSkillIDs.Contains(id)) continue;
                if (id == 19 && me.protectEff) continue;
                if (id == 13 && me.isMonkey != 0) continue;
                if (!HasEnoughMp(me, s)) continue;
                long cd = System.Math.Max(1500L, s.coolDown + 500L);
                if (gameNowMs - s.lastTimeUseThisSkill < cd) continue;
                if (!ActionGate.TryPass(ActionChannel.Combat, nowMs)) return false;
                if (me.myskill != s) { me.myskill = s; Service.gI().selectSkill(id); }
                s.lastTimeUseThisSkill = gameNowMs;
                sbyte notFocusCode = id == 19 ? (sbyte)9 : (id == 13 ? (sbyte)6 : (id == 12 ? (sbyte)8 : (sbyte)10));
                Service.gI().skill_not_focus(notFocusCode);
                return true;
            }
            return false;
        }

        public static int ChooseSkillPure(string mode, IReadOnlyList<int> slots,
            IReadOnlyList<(int tplId, int type, bool ready, int dx)> learned,
            int currentSelectedId, bool allowSwitch)
        {
            string m = (mode ?? "auto_all").Trim().ToLowerInvariant();
            if (m == "slots" && slots != null && slots.Count > 0)
            {
                bool anyOff = false;
                int curReady = -1, firstReady = -1;
                for (int i = 0; i < slots.Count; i++)
                {
                    int idx = slots[i] - 1;
                    if (idx < 0 || idx >= learned.Count) continue;
                    var e = learned[idx];
                    if ((e.type != 1 && e.type != 4) || SupportSkillIds.Contains(e.tplId)) continue;
                    anyOff = true;
                    if (e.ready)
                    {
                        if (e.tplId == currentSelectedId) curReady = e.tplId;
                        if (firstReady < 0) firstReady = e.tplId;
                    }
                }
                if (anyOff) return (!allowSwitch && curReady >= 0) ? curReady : firstReady;
                m = "punch_only";
            }

            int[] prio = m == "punch_only" ? PunchPriority : (m == "melee_only" ? MeleePriority : AllSkillPriority);
            int curOk = -1, firstOk = -1;
            for (int p = 0; p < prio.Length; p++)
            {
                for (int i = 0; i < learned.Count; i++)
                {
                    var e = learned[i];
                    if (e.tplId != prio[p] || (e.type != 1 && e.type != 4) || SupportSkillIds.Contains(e.tplId)) continue;
                    if (m == "melee_only" && e.dx > 120 && !MeleeSkillIds.Contains(e.tplId)) continue;
                    if (e.ready)
                    {
                        if (e.tplId == currentSelectedId && curOk < 0) curOk = e.tplId;
                        if (firstOk < 0) firstOk = e.tplId;
                    }
                }
            }
            if (firstOk < 0 && m != "punch_only" && m != "melee_only")
            {
                for (int i = 0; i < learned.Count; i++)
                {
                    var e = learned[i];
                    if ((e.type == 1 || e.type == 4) && !SupportSkillIds.Contains(e.tplId) && e.ready)
                    {
                        if (e.tplId == currentSelectedId && curOk < 0) curOk = e.tplId;
                        if (firstOk < 0) firstOk = e.tplId;
                    }
                }
            }
            return (!allowSwitch && curOk >= 0) ? curOk : firstOk;
        }

        public static bool IsGoldTemplate(int tid, int itemType)
            => itemType == 9 || tid == 76 || tid == 188 || tid == 189 || tid == 190;

        public static bool IsCurrencyLoot(int tid, int itemType)
            => IsGoldTemplate(tid, itemType) || itemType == 10 || itemType == 34 || tid == 77 || tid == 861;

        public static bool IsLootOwnerAccessiblePure(int itemPlayerId, int myCharId, long seenDurationMs)
        {
            if (itemPlayerId == -2) return false; // Vệ tinh / vật phẩm aura đang cắm trên map
            if (itemPlayerId == -1 || itemPlayerId == 0 || itemPlayerId == myCharId || itemPlayerId == -myCharId) return true;
            return seenDurationMs >= 45_000L; // TeaMobi Super 1/2/3 giữ chủ sở hữu vàng ~35-45s
        }

        /// <summary>
        /// Chuẩn thực chiến ModNewbie.java:2048 + ModNewbiePick.java:175:
        /// đồ người khác đánh rớt KHÔNG BAO GIỜ mở khóa nhặt công khai (đặc biệt 7 sao / đồ NV / trang bị — bấm nhặt mãi vẫn xịt);
        /// chỉ cho phép nhặt vàng rơi của người khác sau >= 45s (và thử tối đa 1 lần để tránh spam pick_tx khu đông).
        /// </summary>
        public static bool IsLootOwnerAccessibleForItem(int itemPlayerId, int myCharId, long seenDurationMs, int tid, int itemType)
        {
            if (itemPlayerId == -2) return false;
            if (itemPlayerId == -1 || itemPlayerId == 0 || itemPlayerId == myCharId || itemPlayerId == -myCharId) return true;
            return IsGoldTemplate(tid, itemType) && seenDurationMs >= 45_000L;
        }

        /// <summary>
        /// Phân loại ưu tiên nhặt đồ: 0 = bỏ qua, 1 = đồ thường trong danh sách nhặt, 2 = vàng (mọi template type 9 / 76,188,189,190),
        /// 3 = đồ nhiệm vụ / Ngọc Rồng 1-7 sao / ngọc / thỏi vàng / trang bị (type 0..4). Tiền tệ không tốn ô hành trang nên vẫn nhặt khi đầy rương.
        /// </summary>
        public static int ClassifyLootPriorityPure(
            bool bagFull, bool pickAll, bool autoDrop,
            IList<int> dropIds, IList<int> pickIds,
            int tid, int itemType, int itemPlayerId)
        {
            if (itemType == 22 || itemPlayerId == -2) return 0; // Vệ tinh / aura — cấm nhặt
            bool isGold = IsGoldTemplate(tid, itemType);
            bool isGem = itemType == 10 || itemType == 34 || tid == 77 || tid == 861;
            bool isCurrency = isGold || isGem;
            if (bagFull && !isCurrency) return 0;

            bool isQuestDrop = itemType == 21 || tid == 78 || tid == 85;
            bool isDragonBall = tid >= 14 && tid <= 20;
            bool isGear = itemType >= 0 && itemType <= 4;
            bool isProtectedRare = isQuestDrop || isDragonBall || isGem || tid == 457;
            if (!isProtectedRare && autoDrop && dropIds != null && dropIds.Contains(tid)) return 0;

            bool isRareOrAuto = isProtectedRare || isGear;
            bool wantGold = isGold && (pickAll || pickIds == null || pickIds.Count == 0
                || pickIds.Contains(76) || pickIds.Contains(188) || pickIds.Contains(189) || pickIds.Contains(190));
            bool want = pickAll || isRareOrAuto || wantGold || (pickIds != null && pickIds.Contains(tid));
            if (!want) return 0;
            if (isRareOrAuto) return 3;
            return isGold ? 2 : 1;
        }

        public static (int pickY, bool snapFloor) ComputeLootPickY(int itemY, int floorY)
        {
            if (floorY > 0 && System.Math.Abs(floorY - itemY) <= 18)
                return (floorY, true);
            return (itemY, false);
        }

        /// <summary>
        /// Chuẩn GameScr.cs:4328 (`dx <= 40 && dy < 40`, đã đáp ngang độ cao món):
        /// chỉ hút xa khi thực sự có Bùa Thu Hút (219); tuyệt đối không hút xa giả theo TĐLT.
        /// </summary>
        public static bool ShouldTryRemoteLootPickPure(bool tdltActive, bool hasThuHut, int dx, int dy, int itemTries)
            => (dx <= 36 && dy <= 16) || hasThuHut;

        /// <summary>
        /// Tự bấm OK đóng hộp thoại thông báo 1 nút trong game (vd "Vui lòng đợi X giây để đổi khu vực", "Khu vực đã đầy"...)
        /// để tránh treo popup giữa màn hình gây lag — tuyệt đối KHÔNG đụng Yes/No dialog hoặc Wait dialog.
        /// </summary>
        public static bool ShouldAutoDismissInGameOkDialogPure(bool hasLeft, bool hasRight, bool hasCenterOk8882, bool isWait, string text)
        {
            if (hasLeft || hasRight || !hasCenterOk8882 || isWait) return false;
            return !string.IsNullOrWhiteSpace(text);
        }

        public static int FindStorableLootBagIndex(Char me, UpSmProfile prof, Func<int, int, bool> isSlotBlocked = null)
        {
            Item[] bag = me?.arrItemBag;
            if (bag == null) return -1;
            for (int i = 0; i < bag.Length; i++)
            {
                Item it = bag[i];
                if (it?.template == null) continue;
                if (isSlotBlocked != null && isSlotBlocked(it.indexUI, it.template.id)) continue;
                if (UpSmPotentialAndGear.ShouldKeepForBox(it, prof)) return i;
            }
            return -1;
        }

        public static int FindTrashBagIndex(Char me, UpSmProfile prof, Func<int, int, bool> isSlotBlocked = null)
        {
            Item[] bag = me?.arrItemBag;
            if (bag == null) return -1;
            Item[] body = me.arrItemBody;
            for (int i = 0; i < bag.Length; i++)
            {
                Item it = bag[i];
                if (it?.template == null) continue;
                if (isSlotBlocked != null && isSlotBlocked(it.indexUI, it.template.id)) continue;
                if (UpSmPotentialAndGear.ShouldKeepForBox(it, prof)) continue;
                if (UpSmGroupAndDrop.IsProtectedFromDrop(it.template.id, it.template.type, false, prof?.SatelliteItemID ?? -1)) continue;
                int tp = it.template.type;
                if (tp >= 0 && tp <= 4)
                {
                    bool canWear = (tp == 4 || it.template.gender == 3 || it.template.gender == me.cgender)
                        && UpSmPotentialAndGear.GetEffectiveStrRequire(it) <= me.cPower;
                    Item eq = (body != null && tp < body.Length) ? body[tp] : null;
                    if (canWear && (eq == null || UpSmPotentialAndGear.GetGearScore(it) > UpSmPotentialAndGear.GetGearScore(eq) + 2))
                        continue;
                    return i;
                }
                if (prof?.SellItemIDs != null && prof.SellItemIDs.Contains(it.template.id)) return i;
            }
            return -1;
        }

        public static bool ShouldRestartTravelStuckPure(bool isTrainingMap, bool hasCaptcha, int sameMapTravelSec, int noExpSec, int configuredRestartSec)
        {
            if (isTrainingMap || hasCaptcha || configuredRestartSec <= 30) return false;
            int lim = System.Math.Max(75, configuredRestartSec);
            return sameMapTravelSec >= 75 && noExpSec >= lim;
        }

        public static bool IsBoxFull(Char me)
        {
            Item[] box = me?.arrItemBox;
            if (box == null || box.Length == 0) return false;
            for (int i = 0; i < box.Length; i++) if (box[i] == null) return false;
            return true;
        }
    }
}
