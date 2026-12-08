using System;
using System.Collections.Generic;
using Mod.Core;

namespace Mod.UpSm
{
    /// <summary>
    /// Bộ kiểm chứng hồi quy chiến đấu sạch (v259):
    /// - EffectiveSkillRange: melee ry <= 42 (< 48px) triệt lỗi đứng treo bậc thềm 48px trên đầu quái đất
    /// - Phân biệt quái đất (ép đáp sàn, không suspend physics) vs quái bay (giữ độ cao + suspend physics)
    /// - ComputeClusterStandX giữ chặt anchorX (không lùi ±24px)
    /// - CanTdltStandStill chỉ bật khi thực sự trong tầm chiêu (rangeX, rangeY), không đấm gió ở 180px
    /// - ChooseSkillPure lọc SupportSkillIds, trả -1 khi đang hồi chiêu, chống spam selectSkill
    /// - Zone crowd check >= (max_players_zone=1 gặp 1 người khác -> đổi khu) + chống ping-pong.
    /// </summary>
    public static class UpSmCombatSelfTest
    {
        public static void Run(Action<string, bool> check)
        {
            // 1. EffectiveSkillRange: melee ry < 48px de bat buoc dap san khi chenh 2 o gach (48px)
            var (mRx, mRy) = UpSmCombatHelper.EffectiveSkillRangePure(0, 60, 60);
            var (m2Rx, m2Ry) = UpSmCombatHelper.EffectiveSkillRangePure(2, 52, 52);
            var (rRx, rRy) = UpSmCombatHelper.EffectiveSkillRangePure(1, 200, 100);
            bool rangeOk = mRx == 52 && mRy == 42 && mRy < 48
                && m2Rx == 44 && m2Ry == 38 && m2Ry < 48
                && rRx == 186 && rRy == 84;

            // 2. Ground mob (dy=48) phai ep dap san floorY=408 & KHONG suspend physics; fly mob giu do cao & suspend physics
            int groundStandY = UpSmCombatHelper.ComputeCombatStandY(targetY: 408, floorY: 408, isFly: false);
            int groundNearFloorY = UpSmCombatHelper.ComputeCombatStandY(targetY: 384, floorY: 408, isFly: false);
            int flyStandY = UpSmCombatHelper.ComputeCombatStandY(targetY: 288, floorY: 432, isFly: true);
            bool groundNoSuspend = !UpSmCombatHelper.ShouldSuspendCombatPhysics(isFly: false, targetY: 408, floorY: 408);
            bool flySuspend = UpSmCombatHelper.ShouldSuspendCombatPhysics(isFly: true, targetY: 288, floorY: 432);
            bool hoverFixOk = groundStandY == 408 && groundNearFloorY == 408 && flyStandY == 288
                && groundNoSuspend && flySuspend
                && UpSmCombatHelper.IsFlyMobType(Mob.TYPE_BAY)
                && UpSmCombatHelper.IsFlyMobType(Mob.TYPE_BAY_DAU)
                && !UpSmCombatHelper.IsFlyMobType(Mob.TYPE_DI);

            // 3. Cluster stand X: solo dung dung anchorX (khong lech +-24px), cum 2 quai dung tam giu chat anchorX trong rx-8
            int soloX = UpSmCombatHelper.ComputeClusterStandX(400, 408, 52, 42, Array.Empty<(int, int)>());
            int clusterX = UpSmCombatHelper.ComputeClusterStandX(400, 408, 52, 42, new[] { (460, 408), (900, 408) });
            int clampedX = UpSmCombatHelper.ComputeClusterStandX(400, 408, 44, 38, new[] { (474, 408) });
            bool clusterOk = soloX == 400 && clusterX == 430 && System.Math.Abs(clampedX - 400) <= 36;

            // 4. Respawn edge case (-13): isDie=true nhung status=5 & hp>0 van la quai song
            bool respawnAliveOk = UpSmCombatHelper.IsMobAliveForCombat(isDie: true, hp: 500, status: 5, isMobMe: false)
                && !UpSmCombatHelper.IsMobAliveForCombat(isDie: true, hp: 500, status: 0, isMobMe: false)
                && !UpSmCombatHelper.IsMobAliveForCombat(isDie: false, hp: 0, status: 5, isMobMe: false);

            // 5. TDLT CanTdltStandStill theo tam chieu that (rangeX, rangeY): dam 52px o 180px PHAI false; chuong 186px o 150px true
            bool tdltExactOk = !UpSmCombatHelper.CanTdltStandStill(true, false, 10, 0, 180, 120, 52, 42)
                && UpSmCombatHelper.CanTdltStandStill(true, false, 10, 0, 44, 0, 52, 42)
                && UpSmCombatHelper.CanTdltStandStill(true, false, 10, 0, 150, 48, 186, 84)
                && !UpSmCombatHelper.CanTdltStandStill(true, false, 10, 2, 40, 0, 52, 42);

            // 6. ChooseSkillPure: loc SupportSkillIds (6,7,8,12,13,14,19,21), cooldown -> -1, chong spam selectSkill
            var learned = new List<(int tplId, int type, bool ready, int dx)>
            {
                (0, 1, false, 60),  // Dam Dragon dang hoi chieu
                (1, 1, true, 200),  // Kamejoko san sang
                (7, 1, true, 200),  // Tri thuong (support -> cam chon)
                (12, 3, true, 0),   // De trung (support -> cam chon)
            };
            int punchOnCd = UpSmCombatHelper.ChooseSkillPure("punch_only", null, learned, 0, true);
            int autoPicksReady = UpSmCombatHelper.ChooseSkillPure("auto_all", null, learned, 0, true);
            var bothReady = new List<(int tplId, int type, bool ready, int dx)>
            {
                (0, 1, true, 60),
                (1, 1, true, 200),
                (7, 1, true, 200),
            };
            int autoPrefersFastPunch = UpSmCombatHelper.ChooseSkillPure("auto_all", null, bothReady, 0, true);
            int stickCurNoSpam = UpSmCombatHelper.ChooseSkillPure("auto_all", null, bothReady, 1, false);
            var onlySupport = new List<(int tplId, int type, bool ready, int dx)> { (7, 1, true, 200), (19, 2, true, 0) };
            int skipSupport = UpSmCombatHelper.ChooseSkillPure("auto_all", null, onlySupport, -1, true);
            bool skillPickOk = punchOnCd == -1 && autoPicksReady == 1 && autoPrefersFastPunch == 0
                && stickCurNoSpam == 1 && skipSupport == -1;

            // 7. Zone crowd check >= & PickSafeBestZone chong KS va chong ping-pong
            bool crowdSwitchOk = UpSmCombatHelper.ShouldCrowdSwitchZone(maxPlayersInZone: 1, otherPlayers: 1)
                && !UpSmCombatHelper.ShouldCrowdSwitchZone(maxPlayersInZone: 1, otherPlayers: 0)
                && UpSmCombatHelper.ShouldCrowdSwitchZone(maxPlayersInZone: 3, otherPlayers: 3)
                && !UpSmCombatHelper.ShouldCrowdSwitchZone(maxPlayersInZone: 3, otherPlayers: 2);
            var zones = new List<(int zoneId, int numPlayers, int cap, bool blacklisted)>
            {
                (0, 2, 15, false),
                (1, 0, 15, false),
                (2, 1, 15, false),
                (3, 0, 15, true), // blacklisted
            };
            int pickEmpty = UpSmCombatHelper.PickSafeBestZonePure(currentZone: 2, maxPlayers: 1, curOtherPlayers: 1, forcedSwitch: false, zones);
            var all1Zones = new List<(int zoneId, int numPlayers, int cap, bool blacklisted)>
            {
                (0, 1, 15, false),
                (1, 1, 15, false),
            };
            int noPingPong = UpSmCombatHelper.PickSafeBestZonePure(currentZone: 0, maxPlayers: 1, curOtherPlayers: 1, forcedSwitch: false, all1Zones);
            int forcedFallback = UpSmCombatHelper.PickSafeBestZonePure(currentZone: 0, maxPlayers: 1, curOtherPlayers: 1, forcedSwitch: true, all1Zones);
            bool zoneOk = crowdSwitchOk && pickEmpty == 1 && noPingPong == -1 && forcedFallback == 1;

            // 8. Adaptive cooldown: 350ms -> 365ms (stale<2), 390ms (stale>=2); 320ms floor; 360ms switch gap
            bool cdFastOk = GameOps.ComputeEffectiveSkillCooldownMs(300, 1, 0, 0) == 320L
                && GameOps.ComputeEffectiveSkillCooldownMs(350, 1, 0, 0) == 365L
                && GameOps.ComputeEffectiveSkillCooldownMs(350, 1, 0, 2) == 390L
                && GameOps.ComputeEffectiveSkillCooldownMs(400, 1, 0, 0) == 415L
                && GameOps.ComputeEffectiveSkillCooldownMs(1000, 1, 1, 0) == 1015L
                && GameOps.ComputeEffectiveSkillCooldownMs(2000, 1, 7, 0) == 2500L
                && GameOps.MinGlobalAttackGapMs == 320L
                && GameOps.MinSkillSwitchAttackGapMs == 360L;

            check("Hoi quy v259: Chong treo 48px + tam chieu that + cluster anchor + TDLT blink + loc skill + khu >=1",
                rangeOk && hoverFixOk && clusterOk && respawnAliveOk && tdltExactOk && skillPickOk && zoneOk && cdFastOk);
        }
    }
}
