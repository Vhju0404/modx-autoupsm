using System;

namespace Mod.UpSm
{
    public static partial class UpSmSelfTest
    {
        private static void RunV265Checks(Action<string, bool> check)
        {
            // 41. Hoi quy v265: PromoteToAutoLeader xoa ClanJoinMode + PickSafeBounceZonePure + Store/Sell session latch
            var ccFounder = new UpSmClanCoordinator();
            ccFounder.Configure("clone", 99, "OldClan", "pipeline_wait");
            ccFounder.PromoteToAutoLeader();
            bool founderClean = ccFounder.IsClanLeader && !ccFounder.IsClonePipelineActive && ccFounder.ClanJoinMode == "";
            ccFounder.ReleaseAutoLeader();
            founderClean = founderClean && !ccFounder.IsClanLeader && !ccFounder.IsClonePipelineActive;

            bool bounceOk = UpSmCombatAndZone.PickSafeBounceZonePure(2, 10, false, z => false) == -1
                && UpSmCombatAndZone.PickSafeBounceZonePure(2, 10, true, z => z == 3) == 4
                && UpSmCombatAndZone.PickSafeBounceZonePure(0, 3, true, z => z == 1 || z == 2) == -1;

            bool sellLatchOk = UpSmCombatAndZone.ShouldKeepLatchedSession(false, false, true, true, true)
                && UpSmCombatAndZone.ShouldKeepLatchedSession(false, true, true, false, true)
                && !UpSmCombatAndZone.ShouldKeepLatchedSession(false, true, true, false, false)
                && UpSmCombatAndZone.ShouldKeepLatchedSession(true, false, false, false, true);

            check("Hoi quy v265: PromoteToAutoLeader + BounceZone + StoreSell latch", founderClean && bounceOk && sellLatchOk);

            // 42. Hoi quy v266: BuildClanName giu suffix attempt, SkillLearn chan (0,0) & UpSmProfile ton trong pick_item_ids:[]
            string longClan = UpSmClanCreate.BuildClanName("VeryLongClanNamePrefix", "", 12);
            bool clanNameOk = longClan.Length <= 15 && longClan.EndsWith("12", StringComparison.Ordinal);

            var sl = new UpSmSkillLearn();
            sl.ApplySyncedLearnState(9_999_999_999_000L, "Kame Lv2", 0, 0);
            bool skillMasterGuardOk = !UpSmSkillLearn.IsValidMasterPair(0, 0)
                && UpSmSkillLearn.IsValidMasterPair(5, 13)
                && sl.LearningMasterMap == -1 && sl.LearningMasterNpc == -1;
            var sl2 = new UpSmSkillLearn();
            sl2.ApplySyncedLearnState(9_999_999_999_000L, "Kame Lv2", 5, 13);
            skillMasterGuardOk = skillMasterGuardOk && sl2.LearningMasterMap == 5 && sl2.LearningMasterNpc == 13;

            UpSmProfile emptyPickProf = UpSmProfile.ParseFromJson("{\"id\":\"p_empty\",\"pick_item_ids\":[]}");
            bool emptyPickOk = emptyPickProf.PickItemIDs.Count == 0;
            bool bounceSingleZoneOk = UpSmCombatAndZone.PickSafeBounceZonePure(0, 1, true, _ => false) == -1;

            check("Hoi quy v266: ClanName suffix + SkillLearn master guard + empty pick_item_ids + 1-zone bounce",
                clanNameOk && skillMasterGuardOk && emptyPickOk && bounceSingleZoneOk);
        }
    }
}
