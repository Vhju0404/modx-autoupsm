using System;
using System.Collections.Generic;
using Mod.Core;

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

        public static (int rx, int ry) EffectiveSkillRange(Skill s)
            => s == null
                ? (48, 40)
                : EffectiveSkillRangePure(s.template?.id ?? 0, s.dx, s.dy);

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
        /// TĐLT chỉ đứng im khi mục tiêu thực sự nằm trong tầm hiệu dụng (rangeX, rangeY) của chiêu đang dùng;
        /// ngoài tầm thì KHÔNG đấm gió từ xa mà dùng TĐLT Zero-Chase + InstantBlinkTo 1 gói vào tâm quái/cụm.
        /// </summary>
        public static bool CanTdltStandStill(bool canAutoPlay, bool teleToMobTdlt, int mobTemplateId,
            int whiffHits, int dx, int dy, int rangeX, int rangeY)
            => canAutoPlay && !teleToMobTdlt && mobTemplateId != 0 && whiffHits < 2
                && dx <= rangeX && dy <= rangeY;

        /// <summary>maxPlayersInZone = 1 nghĩa là tối đa 1 người trong khu (chính mình) -> có >= 1 người khác là đổi khu.</summary>
        public static bool ShouldCrowdSwitchZone(int maxPlayersInZone, int otherPlayers)
            => maxPlayersInZone > 0 && otherPlayers >= maxPlayersInZone;

        public static int PickSafeBestZonePure(int currentZone, int maxPlayers, int curOtherPlayers, bool forcedSwitch,
            IReadOnlyList<(int zoneId, int numPlayers, int cap, bool blacklisted)> zones)
        {
            if (zones == null || zones.Count == 0) return -1;
            int best = -1, bestCnt = int.MaxValue;
            int fallback = -1, fallbackCnt = int.MaxValue;
            for (int i = 0; i < zones.Count; i++)
            {
                var z = zones[i];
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
                && (s.template.type == 1 || s.template.type == 4)
                && !SupportSkillIds.Contains(s.template.id);

        public static bool HasEnoughMp(Char me, Skill s)
        {
            if (me == null || s?.template == null) return false;
            long needMp = s.template.manaUseType == 2
                ? 1L
                : (s.template.manaUseType == 1 ? (me.cMPFull * s.manaUse) / 100L : s.manaUse);
            return me.cMP >= needMp;
        }

        public static bool IsSkillReadyFast(Char me, Skill s, long gameNowMs, int staleHits = 0)
        {
            if (me == null || !IsOffensiveSkill(s) || s.paintCanNotUseSkill) return false;
            if (s.template.id == 9 && GameOps.HpPercent <= 35) return false;
            if (!HasEnoughMp(me, s)) return false;
            long effCd = GameOps.ComputeEffectiveSkillCooldownMs(s.coolDown, s.template.type, s.template.id, staleHits);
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
            int currentSelectedId, bool allowSwitch, out Skill rangeSkill, out bool anyHasMp)
        {
            rangeSkill = null;
            anyHasMp = true;
            if (me?.vSkill == null) { rangeSkill = me?.myskill; return null; }

            string mode = (prof?.AttackSkillMode ?? "auto_all").Trim().ToLowerInvariant();
            bool sawOffensive = false;
            bool foundMp = false;

            if (mode == "slots" && prof?.AttackSkillSlots != null && prof.AttackSkillSlots.Count > 0)
            {
                Skill curReady = null, bestReady = null;
                for (int i = 0; i < prof.AttackSkillSlots.Count; i++)
                {
                    Skill s = ResolveOneBasedSlot(me, prof.AttackSkillSlots[i]);
                    if (!IsOffensiveSkill(s)) continue;
                    sawOffensive = true;
                    if (rangeSkill == null || s.coolDown < rangeSkill.coolDown) rangeSkill = s;
                    if (HasEnoughMp(me, s)) foundMp = true;
                    if (IsSkillReadyFast(me, s, gameNowMs, staleHits))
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
                if (!IsSkillReadyFast(me, s, gameNowMs, staleHits)) continue;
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
                    if (!IsSkillReadyFast(me, s, gameNowMs, staleHits)) continue;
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
    }
}
