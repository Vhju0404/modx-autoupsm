using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Text.Json;

namespace Mod.UpSm
{
    /// <summary>
    /// Cấu hình Profile Cày Sức Mạnh &amp; Nhiệm Vụ Theo Mốc (100% NativeAOT-safe dùng System.Text.Json).
    /// Khớp 1-1 khóa JSON với Go QLTK (internal/model/types.go FarmProfile).
    /// </summary>
    public sealed class SkillLearnRule
    {
        public int SkillId;
        public int TargetLevel;
    }

    public sealed class UpSmProfile
    {
        public string Id = "default";
        public string Name = "Mặc định";
        public string FarmMode = "sp_normal";

        public string MilestoneMode = "moc_1_karin";
        public long TargetPower = 340000L;
        public int TargetTaskID = 10;
        public bool DoMainQuest = true;
        public bool DynamicPowerMap = true;
        public string OnMilestoneDone = "stop_rotate";

        public int PreferredGender = -1;
        public string CharNamePrefix = "";
        public bool AutoEquipGear = true;
        public bool AutoHarvestPea = true;
        public bool AutoUpgradePunchLv2 = false;
        public bool AutoUpgradePeaLv2 = false;
        public bool AutoJoinClan = false;
        public string TargetClanName = "";
        public int MaxClonesPerClan = 3;

        public int FarmMapID = -1;
        public int PostQuestMapID = 10; // Mốc 3: Map dồn up SM sau NV #16 (mặc định 10 = Thung lũng Namếc)
        public int FarmZoneID = -1;
        public bool GroupFarmEnabled = false;
        public bool GroupByClan = true;
        public string GroupQuestMode = "quest_first";
        public bool GroupFarmTargetPowerEnabled = false;
        public long GroupFarmTargetPower = 0L;
        public bool AutoSatellite = false;
        public int SatelliteItemID = 343;
        public int SatelliteTargetCount = 3;
        public int DefaultMapTD = 1;
        public int DefaultMapNM = 8;
        public int DefaultMapXD = 15;
        public string ZoneStrategy = "empty";
        public int FixedZoneID = 0;
        public int MaxPlayersInZone = 3;
        public int NoExpSwitchSec = 35;
        public int NoExpRestartSec = 95;

        public bool AutoBuyTDLT = true;
        public int TDLTItemID = 521;
        public int TDLTMinMinutes = 60;
        public int MinGemKeep = 0;
        public bool AutoBuyCharm = false;
        public string CharmDuration = "1h";
        public List<int> CharmIDs = new List<int>();
        public int AutoBeanHP = 30;
        public int AutoBeanMP = 20;
        public int AutoPurpleGrape = 10;
        public bool AutoAskClanBean = true;
        public bool AutoDonateClanBean = true;
        public int AutoFlagType = 0; // 0=Tắt, 1..7=Cờ màu (+5% TNSM), 8=Cờ Đen (+10% TNSM)

        // Tách riêng Bang chuỗi NV & NV Hằng Ngày Bò Mộng trong Profile
        public string ProfileClanMode = "join_list"; // "join_list" | "auto_create_gold_mule" | "auto_create_daily" | "auto_create_farm"
        public bool AutoDailyQuest = false;
        public int DailyLevel = 0;       // 0=Dễ, 1=Khó, 2=Siêu khó
        public bool DailyDoMob = true;
        public bool DailyDoGold = false;
        public bool DailyDoKill = true;
        public bool DailyDoThief = false;
        public long DailyGoldTarget = 0; // 0 = làm hết lượt ngày; >0 = làm tới khi xu >= mục tiêu
        public string ChallengeQuestMode = "auto_guest_user"; // "auto_guest_user" | "custom_helper" | "self_spar" | "off"
        public List<string> ChallengeHelperAccounts = new List<string>();

        public bool AutoUpPotential = true;
        public string PotentialMode = "default_400_sd";
        public int TargetHP = 0;
        public int TargetKI = 0;
        public int TargetSD = 0;

        public bool KeepAllSKH = true;
        public List<string> KeepSKHSets = new List<string>();
        public int MinKeepStars = 3;
        public bool AutoStoreHouse = true;
        public string OnBoxFull = "keep_farming";
        public bool AutoSellTrash = true;
        public bool AutoShopGearEnabled = false;
        public List<long> AutoShopGearMilestones = new List<long>();
        public long AutoShopGearMinPower = 0L;
        public long AutoShopGearMaxPower = 0L;
        public List<int> AutoShopGearSlotOrder = new List<int> { 2, 0, 1, 3, 4 };
        public bool AutoDropItems = false;
        public int DropSpeedMs = 1000;
        public bool PickAll = false;
        public List<int> PickItemIDs = new List<int> { 73, 74, 77, 78, 85, 190, 861 };
        public List<int> SellItemIDs = new List<int>();
        public List<int> DropItemIDs = new List<int>();

        public double GameSpeed = 2.0;
        public int CharSpeed = 7;
        public int TargetFPS = 15;
        public bool BlackScreenVPS = false;
        public bool ShowMobGraphics = true;
        public bool ShowCharGraphics = true;
        public bool FastAttackNoAnim = true;
        public string AttackSkillMode = "auto_all";
        public List<int> AttackSkillSlots = new List<int> { 1 };
        public List<int> AttackSkillIDs = new List<int> { 0, 2, 4, 17 };
        public bool AutoUsePunchBook = false;
        public bool AutoUseBlastBook = false;
        public bool AutoSkill3 = true;
        public int Skill3HpKiPct = 30;
        public bool NmHealTeam = true;
        public int NmHealTeamPct = 55;
        public bool AutoLearnSkills = false;
        public string LearnSkillMode = "excess_tn";
        public List<SkillLearnRule> LearnSkillPlan = new List<SkillLearnRule>();
        public bool TeleToMobTDLT = false;
        public bool FreezeMobs = true;
        public bool HeadlessMode = false;

        public bool IsTDLTMode => FarmMode == "sp_tdlt" || FarmMode == "private_ticket";
        public bool IsPetMode => FarmMode == "up_pet";
        public bool IsMap12kPipeline => MilestoneMode == "moc_3_map12k" || (MilestoneMode == "custom" && TargetTaskID == 17);
        public int GetEffectivePostQuestMapId() => PostQuestMapID > 0 ? PostQuestMapID : 10;
        public (int hp, int ki, int sd) GetEffectivePreBulonStats()
            => (TargetHP > 0 ? TargetHP : 10_000, TargetKI > 0 ? TargetKI : 1_000, TargetSD > 0 ? TargetSD : 300);

        public bool IsReadyForBulon(long power, int hpGoc, int mpGoc, int sdGoc)
        {
            if (GroupFarmTargetPowerEnabled && GroupFarmTargetPower > 0L)
                return power >= GroupFarmTargetPower;
            var (hp, ki, sd) = GetEffectivePreBulonStats();
            return hpGoc >= hp && mpGoc >= ki && sdGoc >= sd;
        }

        public long GetEffectiveTargetPower()
        {
            if (IsMap12kPipeline)
                return TargetPower > 0 ? TargetPower : 20_000_000L;
            if (MilestoneMode == "moc_1_karin" || MilestoneMode == "moc_2_clan" || MilestoneMode == "moc_nappa")
                return TargetPower > 0 ? TargetPower : 0L;
            return TargetPower > 0 ? TargetPower : 1500000L;
        }

        public int GetEffectiveTargetTaskId()
        {
            if (MilestoneMode == "moc_1_karin") return TargetTaskID > 0 ? TargetTaskID : 10;
            if (MilestoneMode == "moc_2_clan") return TargetTaskID > 0 ? TargetTaskID : 12;
            if (IsMap12kPipeline) return 17;
            if (MilestoneMode == "moc_nappa") return TargetTaskID > 0 ? TargetTaskID : 22;
            return DoMainQuest && TargetTaskID > 0 ? TargetTaskID : 0;
        }

        public string GetMilestoneShortLabel()
        {
            long effPow = GetEffectiveTargetPower();
            if (MilestoneMode == "moc_1_karin")
                return effPow > 0 ? $"Moc 1: NV Than Meo / {FormatNumber(effPow)}" : "Moc 1: NV Than Meo";
            if (MilestoneMode == "moc_2_clan")
                return effPow > 0 ? $"Moc 2: NV Vao Bang / {FormatNumber(effPow)}" : "Moc 2: NV Vao Bang";
            if (IsMap12kPipeline)
                return $"Moc 3: Map 12K -> {FormatNumber(effPow)} SM";
            if (MilestoneMode == "moc_nappa")
                return effPow > 0 ? $"Moc Nappa: NV#{GetEffectiveTargetTaskId()} / {FormatNumber(effPow)}" : $"Moc Nappa: NV#{GetEffectiveTargetTaskId()}";
            if (MilestoneMode == "moc_3_1m5")
                return $"Moc 3: Train {FormatNumber(effPow)} SM";
            return $"Moc: {FormatNumber(effPow)} SM";
        }

        public static string FormatNumber(long n) => n.ToString("#,0", CultureInfo.InvariantCulture);

        public static UpSmProfile LoadFromFile(string path)
        {
            if (string.IsNullOrWhiteSpace(path) || !File.Exists(path)) return new UpSmProfile();
            try { return ParseFromJson(File.ReadAllText(path)); }
            catch { return new UpSmProfile(); }
        }

        public static UpSmProfile ParseFromJson(string json)
        {
            if (string.IsNullOrWhiteSpace(json)) return new UpSmProfile();
            using JsonDocument doc = JsonDocument.Parse(json);
            return ParseFromElement(doc.RootElement);
        }

        public static UpSmProfile ParseFromElement(JsonElement el)
        {
            var p = new UpSmProfile();
            if (el.ValueKind != JsonValueKind.Object) return p;

            p.Id = GetStr(el, "id", p.Id);
            p.Name = GetStr(el, "name", p.Name);
            p.FarmMode = GetStr(el, "farm_mode", p.FarmMode);

            p.MilestoneMode = GetStr(el, "milestone_mode", p.MilestoneMode);
            p.TargetPower = GetLong(el, "target_power", p.TargetPower);
            p.TargetTaskID = GetInt(el, "target_task_id", p.TargetTaskID);
            p.DoMainQuest = GetBool(el, "do_main_quest", p.DoMainQuest);
            p.DynamicPowerMap = GetBool(el, "dynamic_power_map", p.DynamicPowerMap);
            p.OnMilestoneDone = GetStr(el, "on_milestone_done", p.OnMilestoneDone);

            p.PreferredGender = GetInt(el, "preferred_gender", p.PreferredGender);
            p.CharNamePrefix = GetStr(el, "char_name_prefix", p.CharNamePrefix);
            p.AutoEquipGear = GetBool(el, "auto_equip_gear", p.AutoEquipGear);
            p.AutoHarvestPea = GetBool(el, "auto_harvest_pea", p.AutoHarvestPea);
            p.AutoUpgradePunchLv2 = GetBool(el, "auto_upgrade_punch_lv2", p.AutoUpgradePunchLv2);
            p.AutoUpgradePeaLv2 = GetBool(el, "auto_upgrade_pea_lv2", p.AutoUpgradePeaLv2);
            p.AutoJoinClan = GetBool(el, "auto_join_clan", p.AutoJoinClan);
            p.TargetClanName = GetStr(el, "target_clan_name", p.TargetClanName);
            p.MaxClonesPerClan = System.Math.Clamp(GetInt(el, "max_clones_per_clan", p.MaxClonesPerClan), 1, 20);

            p.FarmMapID = GetInt(el, "farm_map_id", p.FarmMapID);
            int pm = GetInt(el, "post_quest_map_id", p.PostQuestMapID);
            p.PostQuestMapID = pm > 0 ? pm : 10;
            p.FarmZoneID = GetInt(el, "farm_zone_id", p.FarmZoneID);
            p.GroupFarmEnabled = GetBool(el, "group_farm_enabled", p.GroupFarmEnabled);
            p.GroupByClan = GetBool(el, "group_by_clan", p.GroupByClan);
            string gqm = GetStr(el, "group_quest_mode", p.GroupQuestMode).Trim().ToLowerInvariant();
            p.GroupQuestMode = gqm == "farm_first_sync" ? "farm_first_sync" : "quest_first";
            p.GroupFarmTargetPowerEnabled = GetBool(el, "group_farm_target_power_enabled", p.GroupFarmTargetPowerEnabled);
            p.GroupFarmTargetPower = System.Math.Max(0L, GetLong(el, "group_farm_target_power", p.GroupFarmTargetPower));
            p.AutoSatellite = GetBool(el, "auto_satellite", p.AutoSatellite);
            int satId = GetInt(el, "satellite_item_id", p.SatelliteItemID);
            p.SatelliteItemID = satId > 0 ? satId : 343;
            p.SatelliteTargetCount = System.Math.Clamp(GetInt(el, "satellite_target_count", p.SatelliteTargetCount), 1, 3);
            p.DefaultMapTD = GetInt(el, "default_map_td", p.DefaultMapTD);
            p.DefaultMapNM = GetInt(el, "default_map_nm", p.DefaultMapNM);
            p.DefaultMapXD = GetInt(el, "default_map_xd", p.DefaultMapXD);
            p.ZoneStrategy = GetStr(el, "zone_strategy", p.ZoneStrategy);
            p.FixedZoneID = GetInt(el, "fixed_zone_id", p.FixedZoneID);
            p.MaxPlayersInZone = GetInt(el, "max_players_zone", p.MaxPlayersInZone);
            p.NoExpSwitchSec = GetInt(el, "no_exp_switch_sec", p.NoExpSwitchSec);
            p.NoExpRestartSec = GetInt(el, "no_exp_restart_sec", p.NoExpRestartSec);

            p.AutoBuyTDLT = GetBool(el, "auto_buy_tdlt", p.AutoBuyTDLT);
            p.TDLTItemID = GetInt(el, "tdlt_item_id", p.TDLTItemID);
            p.TDLTMinMinutes = GetInt(el, "tdlt_min_minutes", p.TDLTMinMinutes);
            p.MinGemKeep = GetInt(el, "min_gem_keep", p.MinGemKeep);
            p.AutoBuyCharm = GetBool(el, "auto_buy_charm", p.AutoBuyCharm);
            p.CharmDuration = GetStr(el, "charm_duration", p.CharmDuration).Trim().ToLowerInvariant();
            if (p.CharmDuration != "1h" && p.CharmDuration != "8h" && p.CharmDuration != "1m") p.CharmDuration = "1h";
            p.CharmIDs = GetIntList(el, "charm_ids");
            p.AutoBeanHP = GetInt(el, "auto_bean_hp", p.AutoBeanHP);
            p.AutoBeanMP = GetInt(el, "auto_bean_mp", p.AutoBeanMP);
            p.AutoPurpleGrape = GetInt(el, "auto_purple_grape", p.AutoPurpleGrape);
            p.AutoAskClanBean = GetBool(el, "auto_ask_clan_bean", p.AutoAskClanBean);
            p.AutoDonateClanBean = GetBool(el, "auto_donate_clan_bean", p.AutoDonateClanBean);
            p.AutoFlagType = System.Math.Clamp(GetInt(el, "auto_flag_type", p.AutoFlagType), 0, 8);

            p.ProfileClanMode = GetStr(el, "profile_clan_mode", p.ProfileClanMode).Trim().ToLowerInvariant();
            if (string.IsNullOrEmpty(p.ProfileClanMode)) p.ProfileClanMode = "join_list";
            p.AutoDailyQuest = GetBool(el, "auto_daily_quest", p.AutoDailyQuest);
            p.DailyLevel = System.Math.Clamp(GetInt(el, "daily_level", p.DailyLevel), 0, 2);
            p.DailyDoMob = GetBool(el, "daily_do_mob", p.DailyDoMob);
            p.DailyDoGold = GetBool(el, "daily_do_gold", p.DailyDoGold);
            p.DailyDoKill = GetBool(el, "daily_do_kill", p.DailyDoKill);
            p.DailyDoThief = GetBool(el, "daily_do_thief", p.DailyDoThief);
            p.DailyGoldTarget = System.Math.Max(0L, GetLong(el, "daily_gold_target", p.DailyGoldTarget));
            string cqm = GetStr(el, "challenge_quest_mode", p.ChallengeQuestMode).Trim().ToLowerInvariant();
            p.ChallengeQuestMode = (cqm == "custom_helper" || cqm == "self_spar" || cqm == "off") ? cqm : "auto_guest_user";
            p.ChallengeHelperAccounts = GetStrList(el, "challenge_helper_accounts");

            p.AutoUpPotential = GetBool(el, "auto_up_potential", p.AutoUpPotential);
            p.PotentialMode = GetStr(el, "potential_mode", p.PotentialMode);
            if (string.IsNullOrEmpty(p.PotentialMode)) p.PotentialMode = "default_400_sd";
            p.TargetHP = GetInt(el, "target_hp", p.TargetHP);
            p.TargetKI = GetInt(el, "target_ki", p.TargetKI);
            p.TargetSD = GetInt(el, "target_sd", p.TargetSD);

            p.KeepAllSKH = GetBool(el, "keep_all_skh", p.KeepAllSKH);
            p.KeepSKHSets = GetStrList(el, "keep_skh_sets");
            p.MinKeepStars = GetInt(el, "min_keep_stars", p.MinKeepStars);
            p.AutoStoreHouse = GetBool(el, "auto_store_house", p.AutoStoreHouse);
            p.OnBoxFull = GetStr(el, "on_box_full", p.OnBoxFull);
            p.AutoSellTrash = GetBool(el, "auto_sell_trash", p.AutoSellTrash);
            p.AutoShopGearEnabled = GetBool(el, "auto_shop_gear_enabled", p.AutoShopGearEnabled);
            p.AutoShopGearMilestones = GetLongList(el, "auto_shop_gear_milestones");
            p.AutoShopGearMinPower = System.Math.Max(0L, GetLong(el, "auto_shop_gear_min_power", p.AutoShopGearMinPower));
            p.AutoShopGearMaxPower = System.Math.Max(0L, GetLong(el, "auto_shop_gear_max_power", p.AutoShopGearMaxPower));
            var parsedSlotOrder = GetIntList(el, "auto_shop_gear_slot_order");
            if (parsedSlotOrder.Count > 0) p.AutoShopGearSlotOrder = parsedSlotOrder;
            p.AutoDropItems = GetBool(el, "auto_drop_items", p.AutoDropItems);
            p.DropSpeedMs = System.Math.Clamp(GetInt(el, "drop_speed_ms", p.DropSpeedMs), 300, 60000);
            p.PickAll = GetBool(el, "pick_all", p.PickAll);
            var parsedPick = GetIntList(el, "pick_item_ids");
            if (parsedPick.Count > 0) p.PickItemIDs = parsedPick;
            p.SellItemIDs = GetIntList(el, "sell_item_ids");
            p.DropItemIDs = GetIntList(el, "drop_item_ids");

            p.GameSpeed = System.Math.Clamp(GetDouble(el, "game_speed", p.GameSpeed), 1.0, 4.0);
            p.CharSpeed = System.Math.Clamp(GetInt(el, "char_speed", p.CharSpeed), 4, 12);
            p.TargetFPS = System.Math.Clamp(GetInt(el, "target_fps", p.TargetFPS), 6, 60);
            p.BlackScreenVPS = GetBool(el, "black_screen_vps", p.BlackScreenVPS);
            p.ShowMobGraphics = GetBool(el, "show_mob_graphics", p.ShowMobGraphics);
            p.ShowCharGraphics = GetBool(el, "show_char_graphics", p.ShowCharGraphics);
            p.FastAttackNoAnim = GetBool(el, "fast_attack_no_anim", p.FastAttackNoAnim);
            p.AttackSkillMode = GetStr(el, "attack_skill_mode", p.AttackSkillMode);
            if (string.IsNullOrEmpty(p.AttackSkillMode)) p.AttackSkillMode = "auto_all";
            var parsedSlots = GetIntList(el, "attack_skill_slots");
            if (parsedSlots.Count > 0) p.AttackSkillSlots = parsedSlots;
            var parsedSkillIds = GetIntList(el, "attack_skill_ids");
            if (parsedSkillIds.Count > 0) p.AttackSkillIDs = parsedSkillIds;
            p.AutoUsePunchBook = GetBool(el, "auto_use_punch_book", p.AutoUsePunchBook);
            p.AutoUseBlastBook = GetBool(el, "auto_use_blast_book", p.AutoUseBlastBook);
            p.AutoSkill3 = GetBool(el, "auto_skill3", p.AutoSkill3);
            int sk3Pct = GetInt(el, "skill3_hp_ki_pct", p.Skill3HpKiPct);
            p.Skill3HpKiPct = (sk3Pct >= 10 && sk3Pct <= 95) ? sk3Pct : 30;
            p.NmHealTeam = GetBool(el, "nm_heal_team", p.NmHealTeam);
            int nmTeamPct = GetInt(el, "nm_heal_team_pct", p.NmHealTeamPct);
            p.NmHealTeamPct = (nmTeamPct >= 15 && nmTeamPct <= 95) ? nmTeamPct : 55;
            p.AutoLearnSkills = GetBool(el, "auto_learn_skills", p.AutoLearnSkills);
            string lMode = GetStr(el, "learn_skill_mode", p.LearnSkillMode).Trim().ToLowerInvariant();
            p.LearnSkillMode = lMode == "prioritize_skill" ? "prioritize_skill" : "excess_tn";
            p.LearnSkillPlan = GetSkillLearnPlan(el, "learn_skill_plan");
            p.TeleToMobTDLT = GetBool(el, "tele_to_mob_tdlt", p.TeleToMobTDLT);
            p.FreezeMobs = GetBool(el, "freeze_mobs", p.FreezeMobs);
            p.HeadlessMode = GetBool(el, "headless_mode", p.HeadlessMode);
            return p;
        }

        private static List<SkillLearnRule> GetSkillLearnPlan(JsonElement el, string key)
        {
            var list = new List<SkillLearnRule>();
            if (!el.TryGetProperty(key, out JsonElement v) || v.ValueKind != JsonValueKind.Array) return list;
            foreach (JsonElement item in v.EnumerateArray())
            {
                if (item.ValueKind != JsonValueKind.Object) continue;
                int sid = GetInt(item, "skill_id", -1);
                int lv = System.Math.Clamp(GetInt(item, "target_level", 0), 0, 7);
                if (sid >= 0 && lv > 0)
                    list.Add(new SkillLearnRule { SkillId = sid, TargetLevel = lv });
            }
            return list;
        }

        private static string GetStr(JsonElement el, string key, string def)
            => el.TryGetProperty(key, out JsonElement v) && v.ValueKind == JsonValueKind.String ? (v.GetString() ?? def) : def;

        private static int GetInt(JsonElement el, string key, int def)
        {
            if (!el.TryGetProperty(key, out JsonElement v)) return def;
            if (v.ValueKind == JsonValueKind.Number && v.TryGetInt32(out int n)) return n;
            if (v.ValueKind == JsonValueKind.String && int.TryParse(v.GetString(), NumberStyles.Integer, CultureInfo.InvariantCulture, out int s)) return s;
            return def;
        }

        private static long GetLong(JsonElement el, string key, long def)
        {
            if (!el.TryGetProperty(key, out JsonElement v)) return def;
            if (v.ValueKind == JsonValueKind.Number && v.TryGetInt64(out long n)) return n;
            if (v.ValueKind == JsonValueKind.String && long.TryParse(v.GetString(), NumberStyles.Integer, CultureInfo.InvariantCulture, out long s)) return s;
            return def;
        }

        private static List<long> GetLongList(JsonElement el, string key)
        {
            var list = new List<long>();
            if (!el.TryGetProperty(key, out JsonElement v) || v.ValueKind != JsonValueKind.Array) return list;
            foreach (JsonElement item in v.EnumerateArray())
            {
                if (item.ValueKind == JsonValueKind.Number && item.TryGetInt64(out long n) && n > 0) list.Add(n);
                else if (item.ValueKind == JsonValueKind.String && long.TryParse(item.GetString(), NumberStyles.Integer, CultureInfo.InvariantCulture, out long s) && s > 0) list.Add(s);
            }
            list.Sort();
            return list;
        }

        private static double GetDouble(JsonElement el, string key, double def)
        {
            if (!el.TryGetProperty(key, out JsonElement v)) return def;
            if (v.ValueKind == JsonValueKind.Number && v.TryGetDouble(out double d)) return d;
            if (v.ValueKind == JsonValueKind.String && double.TryParse(v.GetString(), NumberStyles.Float, CultureInfo.InvariantCulture, out double s)) return s;
            return def;
        }

        private static bool GetBool(JsonElement el, string key, bool def)
        {
            if (!el.TryGetProperty(key, out JsonElement v)) return def;
            if (v.ValueKind == JsonValueKind.True) return true;
            if (v.ValueKind == JsonValueKind.False) return false;
            if (v.ValueKind == JsonValueKind.String && bool.TryParse(v.GetString(), out bool b)) return b;
            return def;
        }

        private static List<int> GetIntList(JsonElement el, string key)
        {
            var list = new List<int>();
            if (!el.TryGetProperty(key, out JsonElement v) || v.ValueKind != JsonValueKind.Array) return list;
            foreach (JsonElement item in v.EnumerateArray())
            {
                if (item.ValueKind == JsonValueKind.Number && item.TryGetInt32(out int n)) list.Add(n);
                else if (item.ValueKind == JsonValueKind.String && int.TryParse(item.GetString(), out int s)) list.Add(s);
            }
            return list;
        }

        private static List<string> GetStrList(JsonElement el, string key)
        {
            var list = new List<string>();
            if (!el.TryGetProperty(key, out JsonElement v) || v.ValueKind != JsonValueKind.Array) return list;
            foreach (JsonElement item in v.EnumerateArray())
            {
                if (item.ValueKind == JsonValueKind.String)
                {
                    string s = item.GetString();
                    if (!string.IsNullOrEmpty(s)) list.Add(s);
                }
            }
            return list;
        }
    }
}
