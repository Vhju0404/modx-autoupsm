using System;
using System.Collections.Generic;
using Mod.Core;
using ModKit;

namespace Mod.UpSm
{
    /// <summary>
    /// Đánh giá 3 Mốc hoàn thành (Karin / Vào Bang / 1.5M SM) và đẩy gói TelemetryPayload 1-1 lên Go QLTK.
    /// </summary>
    public static class UpSmTelemetry
    {
        public static bool IsKarinQuestReached(int curTask, int needTask, string subLow, string mainLow)
        {
            int goal = needTask > 0 ? needTask : 10;
            if (curTask >= goal) return true;
            if (curTask < 9) return false;
            string sf = ModConfig.Fold(subLow), mf = ModConfig.Fold(mainLow);
            return mf.Contains("thanmeo") || sf.Contains("tapluyenvoithanmeo") || sf.Contains("thachdauthanmeo");
        }

        public static bool IsClanQuestReached(int curTask, int needTask, string subLow, string mainLow)
        {
            if (needTask > 0 && curTask >= needTask) return true;
            if (curTask < 10) return false;
            string sf = ModConfig.Fold(subLow), mf = ModConfig.Fold(mainLow);
            if (sf.Contains("truyen") || sf.Contains("doremon") || sf.Contains("thanmeo") || sf.Contains("pay")) return false;
            return sf.Contains("vao1bang") || sf.Contains("gianhapbang") || sf.Contains("banghoi") || mf.Contains("banghoi");
        }

        public static bool IsMilestoneTaskReached(int curTask, int needTask, string subLow, string mainLow)
        {
            if (needTask <= 0) return true;
            if (needTask == 10) return IsKarinQuestReached(curTask, 10, subLow, mainLow);
            if (needTask == 12) return IsClanQuestReached(curTask, 12, subLow, mainLow);
            if (curTask >= needTask) return true;
            string sf = ModConfig.Fold(subLow), mf = ModConfig.Fold(mainLow);
            if (needTask == 17 && curTask >= 16)
                return sf.Contains("akkuman") || sf.Contains("tambourine") || sf.Contains("drum") || mf.Contains("danhtrum");
            if (needTask == 22 && curTask >= 21)
                return sf.Contains("kuku") || sf.Contains("mapdaudinh") || sf.Contains("rambo") || mf.Contains("kuku");
            if (needTask == 23 && curTask >= 22)
                return sf.Contains("tieudoisatthu") || mf.Contains("tieudoisatthu") || sf.Contains("so4") || sf.Contains("so1");
            if (needTask == 24 && curTask >= 23)
                return sf.Contains("fide") || mf.Contains("fide");
            return false;
        }

        public static bool EvaluateMilestoneReached(UpSmProfile prof, long power, int curTask, bool hasClan, string subLow, string mainLow)
        {
            if (prof == null) return false;
            long needPow = prof.GetEffectiveTargetPower();
            int needTask = prof.GetEffectiveTargetTaskId();
            if (prof.MilestoneMode == "moc_1_karin")
                return IsKarinQuestReached(curTask, needTask, subLow, mainLow) && (needPow <= 0 || power >= needPow);
            if (prof.MilestoneMode == "moc_2_clan")
            {
                if (!IsClanQuestReached(curTask, needTask, subLow, mainLow)) return false;
                if (needPow > 0 && power < needPow) return false;
                bool needAutoClan = (prof.ProfileClanMode ?? "").StartsWith("auto_create_", StringComparison.Ordinal);
                if (needAutoClan && !hasClan) return false;
                return !prof.AutoJoinClan || string.IsNullOrWhiteSpace(prof.TargetClanName) || hasClan;
            }
            if (needPow > 0 && power < needPow) return false;
            if (needTask > 0 && !IsMilestoneTaskReached(curTask, needTask, subLow, mainLow)) return false;
            if (needTask == 12 && ((prof.ProfileClanMode ?? "").StartsWith("auto_create_", StringComparison.Ordinal) || (prof.AutoJoinClan && !string.IsNullOrWhiteSpace(prof.TargetClanName))) && !hasClan) return false;
            return needPow > 0 || needTask > 0;
        }

        public static bool EvaluateMilestoneWithOverrides(UpSmProfile prof, int taskOverride, long powerOverride,
            long power, int curTask, bool hasClan, string subLow, string mainLow)
        {
            if (taskOverride <= 0 && powerOverride <= 0)
                return EvaluateMilestoneReached(prof, power, curTask, hasClan, subLow, mainLow);
            if (prof == null) return false;
            int needTask = taskOverride > 0 ? taskOverride : prof.GetEffectiveTargetTaskId();
            long needPow = powerOverride > 0 ? powerOverride : (taskOverride > 0 ? 0L : prof.GetEffectiveTargetPower());
            bool taskOk = IsMilestoneTaskReached(curTask, needTask, subLow, mainLow);
            bool powOk = needPow <= 0 || power >= needPow;
            bool needAutoClan = (prof.ProfileClanMode ?? "").StartsWith("auto_create_", StringComparison.Ordinal);
            bool clanOk = !(needTask == 12 && (needAutoClan || (prof.AutoJoinClan && !string.IsNullOrWhiteSpace(prof.TargetClanName))) && !hasClan);
            return taskOk && powOk && clanOk && (needTask > 0 || needPow > 0);
        }

        public static int ComputeProgressPctWithOverrides(UpSmProfile profile, int taskOverride, long powerOverride, Char me, bool milestoneSent)
        {
            if (taskOverride <= 0 && powerOverride <= 0)
                return ComputeProgressPct(profile, me, milestoneSent);
            if (milestoneSent) return 100;
            if (profile == null || me == null) return 0;
            int tt = taskOverride > 0 ? taskOverride : profile.GetEffectiveTargetTaskId();
            long tp = powerOverride > 0 ? powerOverride : (taskOverride > 0 ? 0L : profile.GetEffectiveTargetPower());
            int ct = UpSmQuest.GetCurrentTaskId(me);
            if (tt > 0 && tp > 0)
            {
                int tPct = System.Math.Clamp(ct * 100 / System.Math.Max(1, tt), 0, 99);
                int pPct = (int)System.Math.Clamp(me.cPower * 100L / tp, 0, 100);
                return System.Math.Min(99, (tPct * 60 + pPct * 40) / 100);
            }
            if (tt > 0) return System.Math.Clamp(ct * 100 / System.Math.Max(1, tt), 0, 99);
            if (tp > 0) return (int)System.Math.Clamp(me.cPower * 100L / tp, 0, 99);
            return 0;
        }

        public static int ComputeProgressPct(UpSmProfile profile, Char me, bool milestoneSent)
        {
            if (milestoneSent) return 100;
            if (profile == null || me == null) return 0;
            long tp = profile.GetEffectiveTargetPower();
            int tt = profile.GetEffectiveTargetTaskId();
            int ct = UpSmQuest.GetCurrentTaskId(me);
            if (profile.MilestoneMode == "moc_1_karin")
            {
                int tPct = System.Math.Min(99, ct * 100 / System.Math.Max(1, tt));
                return tp > 0 ? (tPct * 60 + (int)System.Math.Min(100L, me.cPower * 100L / tp) * 40) / 100 : tPct;
            }
            if (profile.MilestoneMode == "moc_2_clan")
                return System.Math.Min(99, ct * 100 / System.Math.Max(1, tt));
            if (tp > 0) return (int)System.Math.Clamp(me.cPower * 100L / tp, 0, 100);
            return tt > 0 ? System.Math.Clamp(ct * 100 / tt, 0, 100) : 0;
        }

        public static string BuildSkhSignature(UpSmLootDto it)
            => $"{it.TemplateId}|{it.SetName}|{it.Stars}";

        /// <summary>
        /// So sánh danh sách đồ SKH (gộp cả bag + box để tránh báo trùng khi cất vào rương nhà).
        /// Lần đầu vào game chỉ ghi nhận baseline; các lần sau có món SKH mới tăng số lượng sẽ trả về để bắn sự kiện skh_drop.
        /// </summary>
        public static List<UpSmLootDto> CollectNewSkhDrops(List<UpSmLootDto> currentLoot,
            Dictionary<string, int> knownSkhCounts, ref bool initialized)
        {
            var newDrops = new List<UpSmLootDto>(2);
            if (knownSkhCounts == null) return newDrops;

            var curCounts = new Dictionary<string, int>(8);
            var sampleBySig = new Dictionary<string, UpSmLootDto>(8);
            if (currentLoot != null)
            {
                for (int i = 0; i < currentLoot.Count; i++)
                {
                    UpSmLootDto it = currentLoot[i];
                    if (!it.IsSkh) continue;
                    string sig = BuildSkhSignature(it);
                    curCounts.TryGetValue(sig, out int cnt);
                    curCounts[sig] = cnt + 1;
                    if (!sampleBySig.ContainsKey(sig) || it.Location == "bag")
                        sampleBySig[sig] = it;
                }
            }

            if (!initialized)
            {
                knownSkhCounts.Clear();
                foreach (var kv in curCounts) knownSkhCounts[kv.Key] = kv.Value;
                initialized = true;
                return newDrops;
            }

            foreach (var kv in curCounts)
            {
                knownSkhCounts.TryGetValue(kv.Key, out int prev);
                int delta = kv.Value - prev;
                if (delta > 0 && sampleBySig.TryGetValue(kv.Key, out UpSmLootDto sample))
                {
                    for (int k = 0; k < delta; k++) newDrops.Add(sample);
                }
            }

            knownSkhCounts.Clear();
            foreach (var kv in curCounts) knownSkhCounts[kv.Key] = kv.Value;
            return newDrops;
        }

        public static void Push(UpSmBridge bridge, UpSmProfile profile, UpSmCombatAndZone combat,
            long nowMs, long powerPerMin, bool milestoneSent, bool blackScreenActive, string fsmState, string statusText,
            Dictionary<string, int> knownSkhCounts = null, bool skhTrackerInit = false, Action<bool> setSkhTrackerInit = null,
            int targetTaskOverride = 0, long targetPowerOverride = 0, UpSmCharm charm = null, UpSmGroupAndDrop groupDrop = null, UpSmSkillLearn skillLearn = null)
        {
            Char me = GameOps.Me;
            bool inGame = GameOps.InGame && me != null;
            List<UpSmLootDto> loot = inGame ? UpSmPotentialAndGear.ScanLoot(me) : null;
            if (inGame && me.arrItemBag != null && knownSkhCounts != null)
            {
                bool init = skhTrackerInit;
                List<UpSmLootDto> drops = CollectNewSkhDrops(loot, knownSkhCounts, ref init);
                setSkhTrackerInit?.Invoke(init);
                for (int i = 0; i < drops.Count; i++)
                {
                    UpSmLootDto d = drops[i];
                    string label = string.IsNullOrEmpty(d.SetName) ? d.Name : $"{d.Name} ({d.SetName})";
                    bridge?.SendEvent("skh_drop", $"Nhặt được đồ SKH: {label}", d);
                }
            }
            int bagUsed = 0, bagMax = me?.arrItemBag?.Length ?? 0, boxUsed = 0, boxMax = me?.arrItemBox?.Length ?? 0;
            if (me?.arrItemBag != null) for (int i = 0; i < me.arrItemBag.Length; i++) if (me.arrItemBag[i] != null) bagUsed++;
            if (me?.arrItemBox != null) for (int i = 0; i < me.arrItemBox.Length; i++) if (me.arrItemBox[i] != null) boxUsed++;

            bridge.SendTelemetry(w =>
            {
                w.WriteString("char_name", inGame ? (me.cName ?? "") : "");
                w.WriteNumber("gender", inGame ? me.cgender : 0);
                w.WriteNumber("map_id", inGame ? TileMap.mapID : -1);
                w.WriteString("map_name", inGame ? (TileMap.mapName ?? "") : "");
                w.WriteNumber("zone_id", inGame ? TileMap.zoneID : -1);
                w.WriteNumber("zone_players", GameScr.vCharInMap?.size() ?? 0);
                w.WriteNumber("zone_max", 15);
                w.WriteNumber("cx", inGame ? me.cx : 0);
                w.WriteNumber("cy", inGame ? me.cy : 0);
                w.WriteNumber("last_exp_sec", combat.GetLastExpSec(nowMs));
                w.WriteNumber("hits_per_min", combat.GetHitsPerMin(nowMs));
                w.WriteNumber("total_hits", combat.TotalHits);
                w.WriteString("target_mob", combat.TargetMobName);
                w.WriteString("active_skill", combat.ActiveSkillName);
                w.WriteNumber("hp", inGame ? me.cHP : 0);
                w.WriteNumber("hp_max", inGame ? me.cHPFull : 0);
                w.WriteNumber("mp", inGame ? me.cMP : 0);
                w.WriteNumber("mp_max", inGame ? me.cMPFull : 0);
                w.WriteNumber("power", inGame ? me.cPower : 0);
                w.WriteNumber("potential", inGame ? me.cTiemNang : 0);
                w.WriteNumber("hp_goc", inGame ? me.cHPGoc : 0);
                w.WriteNumber("mp_goc", inGame ? me.cMPGoc : 0);
                w.WriteNumber("sd_goc", inGame ? me.cDamGoc : 0);
                w.WriteNumber("task_id", inGame ? UpSmQuest.GetCurrentTaskId(me) : 0);
                w.WriteNumber("task_index", inGame ? UpSmQuest.GetCurrentTaskIndex(me) : 0);
                w.WriteString("task_title", inGame ? UpSmQuest.GetCurrentTaskTitle(me) : "");
                w.WriteString("milestone_mode", profile.MilestoneMode);
                long effTargetPow = targetPowerOverride > 0 ? targetPowerOverride : (targetTaskOverride > 0 ? 0L : profile.GetEffectiveTargetPower());
                w.WriteNumber("target_power", effTargetPow);
                w.WriteNumber("progress_pct", inGame ? ComputeProgressPctWithOverrides(profile, targetTaskOverride, targetPowerOverride, me, milestoneSent) : 0);
                w.WriteNumber("power_per_min", powerPerMin);
                w.WriteBoolean("has_clan", inGame && me.clan != null);
                w.WriteNumber("clan_id", inGame && me.clan != null ? me.clan.ID : 0);
                w.WriteString("clan_name", inGame ? (me.clan?.name ?? "") : "");
                w.WriteNumber("clan_curr", inGame && me.clan != null ? UpSmQuest.GetEffectiveClanMembers(me) : 0);
                w.WriteNumber("clan_max", inGame && me.clan != null ? me.clan.maxMember : 0);
                w.WriteNumber("clan_role", inGame && me.clan != null ? me.role : -1);
                w.WriteNumber("gold", inGame ? me.xu : 0);
                w.WriteNumber("gem", inGame ? me.luong : 0);
                w.WriteNumber("gem_lock", inGame ? me.luongKhoa : 0);
                w.WriteNumber("tdlt_minutes", inGame ? UpSmBuffAndFlag.GetTotalTDLTMinutes(me) : 0);
                w.WriteBoolean("has_tdlt_active", inGame && UpSmBuffAndFlag.IsTDLTActive());
                w.WriteNumber("c_flag", inGame ? me.cFlag : 0);
                w.WriteNumber("bag_used", bagUsed);
                w.WriteNumber("bag_max", bagMax);
                w.WriteNumber("box_used", boxUsed);
                w.WriteNumber("box_max", boxMax);
                int satId = groupDrop != null ? groupDrop.EffectiveSatItemId(profile) : (profile.SatelliteItemID > 0 ? profile.SatelliteItemID : UpSmGroupAndDrop.SatTriTue);
                w.WriteNumber("sat_bag_count", inGame ? UpSmGroupAndDrop.CountSatellitesInBag(me, satId) : 0);
                w.WriteNumber("sat_map_count", inGame ? UpSmGroupAndDrop.CountPlantedSatellitesInMap() : 0);
                w.WriteString("fsm_state", fsmState);
                w.WriteString("status_text", statusText);
                w.WriteBoolean("paused", ModConfig.Paused);
                w.WriteBoolean("black_screen", blackScreenActive);
                w.WriteString("active_proxy", string.IsNullOrEmpty(ModConfig.ProxySpec) ? "home" : "proxy");
                w.WriteBoolean("loot_ready", inGame);
                if (inGame && charm != null)
                {
                    long nowUnix = UpSmCharm.NowUnixMs();
                    string cSum = charm.FormatCharmSummary(nowUnix);
                    if (!string.IsNullOrEmpty(cSum)) w.WriteString("charm_summary", cSum);
                    var exps = charm.GetActiveExpiriesCopy(nowUnix);
                    if (exps.Count > 0)
                    {
                        w.WritePropertyName("charm_expiries");
                        w.WriteStartObject();
                        foreach (var kv in exps) w.WriteNumber(kv.Key.ToString(), kv.Value);
                        w.WriteEndObject();
                    }
                }
                if (inGame && skillLearn != null && skillLearn.LearnReadyUnixMs > 0)
                {
                    w.WriteNumber("skill_learn_ready_at", skillLearn.LearnReadyUnixMs);
                    if (!string.IsNullOrEmpty(skillLearn.LearningSkillLabel)) w.WriteString("skill_learn_label", skillLearn.LearningSkillLabel);
                    if (skillLearn.LearningMasterMap >= 0) w.WriteNumber("skill_learn_master_map", skillLearn.LearningMasterMap);
                    if (skillLearn.LearningMasterNpc >= 0) w.WriteNumber("skill_learn_master_npc", skillLearn.LearningMasterNpc);
                }
                if (loot != null && loot.Count > 0)
                {
                    w.WritePropertyName("loot");
                    w.WriteStartArray();
                    for (int i = 0; i < loot.Count; i++) UpSmBridge.WriteLootItem(w, loot[i]);
                    w.WriteEndArray();
                }
            });
        }
    }
}
