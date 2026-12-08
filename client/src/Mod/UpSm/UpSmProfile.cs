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
        public int AutoBeanHP = 30;
        public int AutoBeanMP = 20;
        public int AutoPurpleGrape = 10;
        public bool AutoAskClanBean = true;
        public int AutoFlagType = 0; // 0=Tắt, 1..7=Cờ màu (+5% TNSM), 8=Cờ Đen (+10% TNSM)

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
        public bool TeleToMobTDLT = false;
        public bool FreezeMobs = true;
        public bool HeadlessMode = false;

        public bool IsTDLTMode => FarmMode == "sp_tdlt" || FarmMode == "private_ticket";
        public bool IsPetMode => FarmMode == "up_pet";

        public long GetEffectiveTargetPower()
        {
            if (MilestoneMode == "moc_1_karin" || MilestoneMode == "moc_2_clan" || MilestoneMode == "moc_nappa")
                return TargetPower > 0 ? TargetPower : 0L;
            return TargetPower > 0 ? TargetPower : 1500000L;
        }

        public int GetEffectiveTargetTaskId()
        {
            if (MilestoneMode == "moc_1_karin") return TargetTaskID > 0 ? TargetTaskID : 10;
            if (MilestoneMode == "moc_2_clan") return TargetTaskID > 0 ? TargetTaskID : 12;
            if (MilestoneMode == "moc_nappa") return TargetTaskID > 0 ? TargetTaskID : 22;
            return DoMainQuest && TargetTaskID > 0 ? TargetTaskID : 0;
        }

        public string GetMilestoneShortLabel()
        {
            long effPow = GetEffectiveTargetPower();
            if (MilestoneMode == "moc_1_karin")
                return effPow > 0 ? $"Moc 1: NV Than Meo / {FormatNumber(effPow)}" : "Moc 1: NV Than Meo";
            if (MilestoneMode == "moc_2_clan")
                return effPow > 0 ? $"Moc 2: Vao 1 Bang / {FormatNumber(effPow)}" : "Moc 2: NV Vao 1 Bang";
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
            p.AutoBeanHP = GetInt(el, "auto_bean_hp", p.AutoBeanHP);
            p.AutoBeanMP = GetInt(el, "auto_bean_mp", p.AutoBeanMP);
            p.AutoPurpleGrape = GetInt(el, "auto_purple_grape", p.AutoPurpleGrape);
            p.AutoAskClanBean = GetBool(el, "auto_ask_clan_bean", p.AutoAskClanBean);
            p.AutoFlagType = System.Math.Clamp(GetInt(el, "auto_flag_type", p.AutoFlagType), 0, 8);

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
            p.TeleToMobTDLT = GetBool(el, "tele_to_mob_tdlt", p.TeleToMobTDLT);
            p.FreezeMobs = GetBool(el, "freeze_mobs", p.FreezeMobs);
            p.HeadlessMode = GetBool(el, "headless_mode", p.HeadlessMode);
            return p;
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
