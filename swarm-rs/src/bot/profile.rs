use std::collections::HashMap;
use serde::{Deserialize, Deserializer, Serialize};

use crate::text::fold_vi;

fn null_to_default<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SkillLearnRule {
    pub skill_id: i32,
    pub target_level: i32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct FarmProfile {
    pub id: String,
    pub name: String,
    pub farm_mode: String,      // "sp_normal" | "sp_tdlt" | "private_ticket"
    pub milestone_mode: String, // "moc_1_karin" | "moc_2_clan" | "moc_3_1m5" | "custom"
    pub target_power: i64,
    pub target_task_id: i32,
    pub do_main_quest: bool,
    pub dynamic_power_map: bool,
    pub on_milestone_done: String, // "stop_rotate" | "stand_home" | "keep_farming"
    pub preferred_gender: i8,
    pub char_name_prefix: String,
    pub auto_equip_gear: bool,
    pub auto_equip_accessories: bool,
    #[serde(default, deserialize_with = "null_to_default")]
    pub equip_accessory_ids: Vec<i32>,
    pub auto_drop_timed_disguise: bool,
    pub auto_harvest_pea: bool,
    pub auto_upgrade_punch_lv2: bool,
    pub auto_upgrade_pea_lv2: bool,
    pub pea_upgrade_target_level: i32,
    pub auto_join_clan: bool,
    pub target_clan_name: String,
    pub max_clones_per_clan: i32,

    pub farm_map_id: i32,
    pub post_quest_map_id: i32,
    pub farm_zone_id: i32,
    pub group_farm_enabled: bool,
    pub group_by_clan: bool,
    pub group_quest_mode: String,
    pub group_farm_target_power_enabled: bool,
    pub group_farm_target_power: i64,
    pub auto_satellite: bool,
    pub satellite_item_id: i32,
    pub satellite_target_count: i32,
    pub default_map_td: i32,
    pub default_map_nm: i32,
    pub default_map_xd: i32,
    pub zone_strategy: String, // "empty" | "fixed"
    pub fixed_zone_id: i32,
    #[serde(rename = "max_players_zone")]
    pub max_players_in_zone: i32,
    pub no_exp_switch_sec: i32,
    pub no_exp_restart_sec: i32,

    pub auto_bean_hp: i32,
    pub auto_bean_mp: i32,
    pub auto_ask_clan_bean: bool,
    pub auto_donate_clan_bean: bool,
    pub auto_buy_tdlt: bool,
    pub tdlt_item_id: i32,
    pub tdlt_min_minutes: i32,
    pub min_gem_keep: i32,
    pub auto_buy_charm: bool,
    pub charm_duration: String,
    #[serde(default, deserialize_with = "null_to_default")]
    pub charm_ids: Vec<i32>,
    pub auto_flag_type: i32, // 0=Tắt, 1..7=Cờ màu, 8=Cờ Đen (+10% TNSM)
    pub profile_clan_mode: String, // "join_list" | "auto_create_gold_mule" | "auto_create_daily" | "auto_create_farm"
    pub auto_daily_quest: bool,
    pub auto_claim_bo_mong_gems: bool,
    pub daily_level: i32, // 0=Dễ, 1=Khó, 2=Siêu khó
    pub daily_do_mob: bool,
    pub daily_do_gold: bool,
    pub daily_do_kill: bool,
    pub daily_do_thief: bool,
    pub daily_gold_target: i64,
    pub challenge_quest_mode: String, // "auto_guest_user" | "custom_helper" | "self_spar" | "off"
    #[serde(default, deserialize_with = "null_to_default")]
    pub challenge_helper_accounts: Vec<String>,
    pub auto_up_potential: bool,
    pub potential_mode: String,
    pub target_hp: i32,
    pub target_ki: i32,
    pub target_sd: i32,

    pub keep_all_skh: bool,
    #[serde(default, deserialize_with = "null_to_default")]
    pub keep_skh_sets: Vec<String>,
    pub min_keep_stars: i32,
    pub auto_store_house: bool,
    pub auto_sell_trash: bool,
    pub auto_shop_gear_enabled: bool,
    #[serde(default, deserialize_with = "null_to_default")]
    pub auto_shop_gear_milestones: Vec<i64>,
    pub auto_shop_gear_min_power: i64,
    pub auto_shop_gear_max_power: i64,
    #[serde(default, deserialize_with = "null_to_default")]
    pub auto_shop_gear_slot_order: Vec<i32>,
    pub auto_drop_items: bool,
    pub drop_speed_ms: i32,
    pub pick_all: bool,
    #[serde(default, deserialize_with = "null_to_default")]
    pub pick_item_ids: Vec<i32>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub sell_item_ids: Vec<i32>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub drop_item_ids: Vec<i32>,

    pub game_speed: f64,
    pub char_speed: i32,
    pub target_fps: i32,
    pub black_screen_vps: bool,
    pub show_mob_graphics: bool,
    pub show_char_graphics: bool,
    pub fast_attack_no_anim: bool,

    pub attack_skill_mode: String, // "auto_all" | "punch_only" | "melee_only" | "slots"
    #[serde(default, deserialize_with = "null_to_default")]
    pub attack_skill_slots: Vec<i32>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub attack_skill_ids: Vec<i32>,
    pub auto_use_punch_book: bool,
    pub auto_use_blast_book: bool,
    pub auto_skill3: bool,
    pub skill3_hp_ki_pct: i32,
    pub nm_heal_team: bool,
    pub nm_heal_team_pct: i32,
    pub auto_learn_skills: bool,
    pub learn_skill_mode: String,
    #[serde(default, deserialize_with = "null_to_default")]
    pub learn_skill_plan: Vec<SkillLearnRule>,
    pub tele_to_mob_tdlt: bool,
    pub freeze_mobs: bool,

    // Integrated Win DT Stage 3/4 ĐHVT settings (NV #20.1 -> NV #20.2 -> NV #21)
    #[serde(default, deserialize_with = "null_to_default")]
    pub dhvt_tournament_types: Vec<u8>,
    pub dhvt_wait_mode: String, // "sleep" | "map52" | "farm"
    pub dhvt_wake_before_min: u8,
    #[serde(default, deserialize_with = "null_to_default")]
    pub dhvt_support_skills: Vec<i8>,
    pub dhvt_role: String, // "fighter" | "feeder"
    pub dhvt_registered_slot: String,
    #[serde(default, deserialize_with = "null_to_default")]
    pub dhvt_champion_days: HashMap<String, String>,

    // Win DT Stage 2 (NV #20.0: 6M -> 15M SM) optional dedicated farm map & stats
    pub stage2_use_stage1: bool,
    pub stage2_farm_map_id: i32,
    pub stage2_farm_zone_id: i32,
    pub stage2_target_hp: i32,
    pub stage2_target_ki: i32,
    pub stage2_target_sd: i32,

    // Win DT Stage 4 (NV #21 Trung Úy Trắng · Doanh Trại -> NV #22)
    pub stage4_up25_map_id: i32,
    pub stage4_up25_zone_id: i32,
    pub stage4_up25_hp: i32,
    pub stage4_up25_ki: i32,
    pub stage4_up25_sd: i32,
    pub stage4_zone27: i32,
    pub stage4_min_party: i32,
    pub stage4_wait_party_sec: i32,
    pub stage4_allow_gems: bool,
    pub stop_on_zero_stamina: bool,
}

impl Default for FarmProfile {
    fn default() -> Self {
        Self {
            id: "default".into(),
            name: "Mốc 1 Karin".into(),
            farm_mode: "sp_normal".into(),
            milestone_mode: "moc_1_karin".into(),
            target_power: 340_000,
            target_task_id: 10,
            do_main_quest: true,
            dynamic_power_map: true,
            on_milestone_done: "stop_rotate".into(),
            preferred_gender: -1,
            char_name_prefix: String::new(),
            auto_equip_gear: true,
            auto_equip_accessories: false,
            equip_accessory_ids: Vec::new(),
            auto_drop_timed_disguise: false,
            auto_harvest_pea: true,
            auto_upgrade_punch_lv2: false,
            auto_upgrade_pea_lv2: false,
            pea_upgrade_target_level: 0,
            auto_join_clan: false,
            target_clan_name: String::new(),
            max_clones_per_clan: 3,
            farm_map_id: -1,
            post_quest_map_id: 10,
            farm_zone_id: -1,
            group_farm_enabled: false,
            group_by_clan: true,
            group_quest_mode: "quest_first".into(),
            group_farm_target_power_enabled: false,
            group_farm_target_power: 0,
            auto_satellite: false,
            satellite_item_id: 343,
            satellite_target_count: 3,
            default_map_td: 1,
            default_map_nm: 8,
            default_map_xd: 15,
            zone_strategy: "empty".into(),
            fixed_zone_id: 0,
            max_players_in_zone: 2,
            no_exp_switch_sec: 35,
            no_exp_restart_sec: 180,
            auto_bean_hp: 35,
            auto_bean_mp: 20,
            auto_ask_clan_bean: true,
            auto_donate_clan_bean: true,
            auto_buy_tdlt: false,
            tdlt_item_id: 521,
            tdlt_min_minutes: 60,
            min_gem_keep: 0,
            auto_buy_charm: false,
            charm_duration: "1h".into(),
            charm_ids: Vec::new(),
            auto_flag_type: 0,
            profile_clan_mode: "join_list".into(),
            auto_daily_quest: false,
            auto_claim_bo_mong_gems: false,
            daily_level: 0,
            daily_do_mob: true,
            daily_do_gold: false,
            daily_do_kill: true,
            daily_do_thief: false,
            daily_gold_target: 0,
            challenge_quest_mode: "auto_guest_user".into(),
            challenge_helper_accounts: Vec::new(),
            auto_up_potential: true,
            potential_mode: "default_400_sd".into(),
            target_hp: 400,
            target_ki: 400,
            target_sd: 0,
            keep_all_skh: true,
            keep_skh_sets: Vec::new(),
            min_keep_stars: 3,
            auto_store_house: true,
            auto_sell_trash: true,
            auto_shop_gear_enabled: false,
            auto_shop_gear_milestones: Vec::new(),
            auto_shop_gear_min_power: 0,
            auto_shop_gear_max_power: 0,
            auto_shop_gear_slot_order: vec![2, 0, 1, 3, 4],
            auto_drop_items: false,
            drop_speed_ms: 1000,
            pick_all: false,
            pick_item_ids: Vec::new(),
            sell_item_ids: Vec::new(),
            drop_item_ids: Vec::new(),
            game_speed: 1.0,
            char_speed: 7,
            target_fps: 30,
            black_screen_vps: false,
            show_mob_graphics: true,
            show_char_graphics: true,
            fast_attack_no_anim: true,
            attack_skill_mode: "auto_all".into(),
            attack_skill_slots: Vec::new(),
            attack_skill_ids: vec![0, 2, 4, 17],
            auto_use_punch_book: false,
            auto_use_blast_book: false,
            auto_skill3: true,
            skill3_hp_ki_pct: 30,
            nm_heal_team: true,
            nm_heal_team_pct: 55,
            auto_learn_skills: false,
            learn_skill_mode: "excess_tn".into(),
            learn_skill_plan: Vec::new(),
            tele_to_mob_tdlt: false,
            freeze_mobs: true,
            dhvt_tournament_types: vec![2, 3, 4],
            dhvt_wait_mode: "sleep".into(),
            dhvt_wake_before_min: 2,
            dhvt_support_skills: vec![6, 8, 12, 13, 19, 20, 21, 22, 23],
            dhvt_role: "fighter".into(),
            dhvt_registered_slot: String::new(),
            dhvt_champion_days: HashMap::new(),
            stage2_use_stage1: true,
            stage2_farm_map_id: 19,
            stage2_farm_zone_id: -1,
            stage2_target_hp: 20_000,
            stage2_target_ki: 2_000,
            stage2_target_sd: 500,
            stage4_up25_map_id: -1,
            stage4_up25_zone_id: -1,
            stage4_up25_hp: 0,
            stage4_up25_ki: 0,
            stage4_up25_sd: 0,
            stage4_zone27: -1,
            stage4_min_party: 2,
            stage4_wait_party_sec: 25,
            stage4_allow_gems: false,
            stop_on_zero_stamina: false,
        }
    }
}

impl FarmProfile {
    pub fn is_windt_stage4_up25_phase(&self, task_id: i32, task_index: i32, power: i64) -> bool {
        self.is_windt_pipeline() && task_id == 21 && task_index == 0 && power < 25_000_000
    }

    pub fn is_tdlt_mode(&self) -> bool {
        self.farm_mode == "sp_tdlt" || self.farm_mode == "private_ticket"
    }
    pub fn is_map12k_pipeline(&self) -> bool {
        self.milestone_mode == "moc_3_map12k" || (self.milestone_mode == "custom" && self.target_task_id == 17)
    }
    pub fn is_windt_pipeline(&self) -> bool {
        matches!(self.milestone_mode.as_str(), "windt_nv17" | "windt_nv19")
    }
    pub fn is_windt_dhvt_enabled(&self) -> bool {
        self.is_windt_pipeline() && self.effective_target_task_id() >= 21
    }
    pub fn is_windt_stage4_enabled(&self) -> bool {
        self.is_windt_pipeline() && self.effective_target_task_id() >= 22
    }
    pub fn is_dhvt_feeder(&self) -> bool {
        self.dhvt_role.trim().eq_ignore_ascii_case("feeder")
    }
    pub fn is_skill_learn_standalone(&self) -> bool {
        self.milestone_mode == "skill_learn_standalone"
    }
    pub fn effective_post_quest_map_id(&self) -> u16 {
        if self.post_quest_map_id > 0 { self.post_quest_map_id as u16 } else { 10 }
    }
    pub fn effective_pre_bulon_stats(&self) -> (i32, i32, i32) {
        (
            if self.target_hp > 0 { self.target_hp } else { 10_000 },
            if self.target_ki > 0 { self.target_ki } else { 1_000 },
            if self.target_sd > 0 { self.target_sd } else { 300 },
        )
    }
    pub fn is_ready_for_bulon(&self, power: i64, hp_goc: i32, mp_goc: i32, sd_goc: i32) -> bool {
        if !self.is_map12k_pipeline()
            && self.group_farm_target_power_enabled
            && self.group_farm_target_power > 0
        {
            return power >= self.group_farm_target_power;
        }
        let (hp, ki, sd) = self.effective_pre_bulon_stats();
        hp_goc >= hp && mp_goc >= ki && sd_goc >= sd
    }
    pub fn effective_target_power(&self) -> i64 {
        if self.is_map12k_pipeline() || self.is_windt_pipeline() {
            return self.target_power.max(0);
        }
        match self.milestone_mode.as_str() {
            "moc_1_karin" | "moc_2_clan" | "moc_nappa" => self.target_power.max(0),
            "moc_3_1m5" => if self.target_power > 0 { self.target_power } else { 1_500_000 },
            _ => self.target_power.max(0),
        }
    }

    pub fn effective_target_task_id(&self) -> i32 {
        if self.is_map12k_pipeline() {
            return 17;
        }
        if self.is_windt_pipeline() {
            // TeaMobi NRO v250 ground truth: Tambourine/Drum/Akkuman is NV #19 -> completes on NV #20 (Nappa).
            return self.target_task_id.max(20);
        }
        match self.milestone_mode.as_str() {
            "moc_1_karin" => if self.target_task_id > 0 { self.target_task_id } else { 10 },
            "moc_2_clan" => if self.target_task_id > 0 { self.target_task_id } else { 12 },
            "moc_nappa" => if self.target_task_id > 0 { self.target_task_id } else { 22 },
            _ => self.target_task_id.max(0),
        }
    }
}

pub fn is_karin_quest_reached(cur_task: i32, need_task: i32, sub_low: &str, main_low: &str) -> bool {
    let goal = if need_task > 0 { need_task } else { 10 };
    if cur_task >= goal {
        return true;
    }
    if cur_task < 9 {
        return false;
    }
    let sf = fold_vi(sub_low);
    let mf = fold_vi(main_low);
    mf.contains("thanmeo") || sf.contains("tapluyenvoithanmeo") || sf.contains("thachdauthanmeo")
}

pub fn is_clan_quest_reached(cur_task: i32, need_task: i32, sub_low: &str, main_low: &str) -> bool {
    if need_task > 0 && cur_task >= need_task {
        return true;
    }
    if cur_task < 10 {
        return false;
    }
    let sf = fold_vi(sub_low);
    let mf = fold_vi(main_low);
    if sf.contains("truyen") || sf.contains("doremon") || sf.contains("thanmeo") || sf.contains("pay") {
        return false;
    }
    sf.contains("vao1bang") || sf.contains("gianhapbang") || sf.contains("banghoi") || mf.contains("banghoi")
}

/// TeaMobi NRO v250 ground truth (verified live on Super 3):
/// NV #21.0 = 25M SM, NV #21.1 = Diệt Trung Úy Trắng, NV #21.2 = Báo cáo Sư Phụ,
/// NV #21.3 = "Đạt 30 Tr sức mạnh" -> Trung Úy Trắng & Báo cáo ALREADY COMPLETE!
pub fn is_stage4_trung_uy_done(cur_task: i32, cur_task_index: i32) -> bool {
    cur_task >= 22 || (cur_task == 21 && cur_task_index >= 3)
}

pub fn is_milestone_task_reached(cur_task: i32, need_task: i32, sub_low: &str, main_low: &str) -> bool {
    if need_task <= 0 {
        return true;
    }
    if need_task == 10 {
        return is_karin_quest_reached(cur_task, 10, sub_low, main_low);
    }
    if need_task == 12 {
        return is_clan_quest_reached(cur_task, 12, sub_low, main_low);
    }
    if cur_task >= need_task {
        return true;
    }
    let sf = fold_vi(sub_low);
    let mf = fold_vi(main_low);
    if need_task == 17 && cur_task >= 16 {
        return ["akkuman", "tambourine", "drum", "danhtrum"].iter().any(|k| sf.contains(k) || mf.contains(k));
    }
    if need_task == 22 && cur_task >= 21 {
        return ["kuku", "mapdaudinh", "rambo"].iter().any(|k| sf.contains(k) || mf.contains(k));
    }
    if need_task == 23 && cur_task >= 22 {
        return ["tieudoisatthu", "so4", "so3", "so2", "so1", "tieudoitruong"].iter().any(|k| sf.contains(k) || mf.contains(k));
    }
    if need_task == 24 && cur_task >= 23 {
        return mf.contains("fide") || sf.contains("fide");
    }
    false
}

pub fn evaluate_milestone_reached(
    prof: &FarmProfile,
    power: i64,
    cur_task: i32,
    _has_clan: bool,
    sub_low: &str,
    main_low: &str,
) -> bool {
    let need_pow = prof.effective_target_power();
    let need_task = prof.effective_target_task_id();
    if prof.milestone_mode == "moc_1_karin" {
        return is_karin_quest_reached(cur_task, need_task, sub_low, main_low)
            && (need_pow <= 0 || power >= need_pow);
    }
    if prof.milestone_mode == "moc_2_clan" {
        // Mốc 2: gặp NPC nói chuyện xong tới lúc hiện NV #12 Vào Bang là ngưng ngay, KHÔNG tạo/xin bang!
        if !is_clan_quest_reached(cur_task, need_task, sub_low, main_low) {
            return false;
        }
        return need_pow <= 0 || power >= need_pow;
    }
    if need_pow > 0 && power < need_pow {
        return false;
    }
    if need_task > 0 && !is_milestone_task_reached(cur_task, need_task, sub_low, main_low) {
        return false;
    }
    need_pow > 0 || need_task > 0
}

pub fn compute_progress_pct(prof: &FarmProfile, power: i64, cur_task: i32, milestone_sent: bool) -> i32 {
    if milestone_sent {
        return 100;
    }
    let tp = prof.effective_target_power();
    let tt = prof.effective_target_task_id();
    if prof.milestone_mode == "moc_1_karin" {
        let t_pct = ((cur_task * 100) / tt.max(1)).min(99);
        if tp > 0 {
            let p_pct = ((power * 100) / tp).clamp(0, 100) as i32;
            return (t_pct * 60 + p_pct * 40) / 100;
        }
        return t_pct;
    }
    if prof.milestone_mode == "moc_2_clan" {
        return ((cur_task * 100) / tt.max(1)).min(99);
    }
    if tp > 0 {
        return ((power * 100) / tp).clamp(0, 100) as i32;
    }
    if tt > 0 {
        return ((cur_task * 100) / tt).clamp(0, 100);
    }
    0
}

pub fn evaluate_milestone_with_overrides(
    prof: &FarmProfile,
    task_ov: i32,
    power_ov: i64,
    power: i64,
    cur_task: i32,
    has_clan: bool,
    sub_low: &str,
    main_low: &str,
) -> bool {
    if task_ov <= 0 && power_ov <= 0 {
        return evaluate_milestone_reached(prof, power, cur_task, has_clan, sub_low, main_low);
    }
    let need_task = if task_ov > 0 { task_ov } else { prof.effective_target_task_id() };
    let need_pow = if power_ov > 0 {
        power_ov
    } else if task_ov > 0 {
        0
    } else {
        prof.effective_target_power()
    };
    let task_ok = is_milestone_task_reached(cur_task, need_task, sub_low, main_low);
    let pow_ok = need_pow <= 0 || power >= need_pow;
    task_ok && pow_ok && (need_task > 0 || need_pow > 0)
}

pub fn compute_progress_pct_with_overrides(
    prof: &FarmProfile,
    task_ov: i32,
    power_ov: i64,
    power: i64,
    cur_task: i32,
    milestone_sent: bool,
) -> i32 {
    if task_ov <= 0 && power_ov <= 0 {
        return compute_progress_pct(prof, power, cur_task, milestone_sent);
    }
    if milestone_sent {
        return 100;
    }
    let tt = if task_ov > 0 { task_ov } else { prof.effective_target_task_id() };
    let tp = if power_ov > 0 {
        power_ov
    } else if task_ov > 0 {
        0
    } else {
        prof.effective_target_power()
    };
    if tt > 0 && tp > 0 {
        let t_pct = ((cur_task * 100) / tt.max(1)).clamp(0, 99);
        let p_pct = ((power * 100) / tp).clamp(0, 100) as i32;
        return ((t_pct * 60 + p_pct * 40) / 100).min(99);
    }
    if tt > 0 {
        return ((cur_task * 100) / tt.max(1)).clamp(0, 99);
    }
    if tp > 0 {
        return ((power * 100) / tp).clamp(0, 99) as i32;
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn milestone_evaluation_matches_csharp() {
        let mut p = FarmProfile::default();
        p.milestone_mode = "moc_1_karin".into();
        p.target_power = 0;
        p.target_task_id = 10;
        assert!(!evaluate_milestone_reached(&p, 200_000, 8, false, "", ""));
        assert!(evaluate_milestone_reached(&p, 200_000, 10, false, "", ""));
        p.milestone_mode = "moc_2_clan".into();
        p.target_power = 0;
        p.target_task_id = 12;
        p.profile_clan_mode = "auto_create_daily".into();
        p.auto_join_clan = true;
        p.target_clan_name = "HTEAM".into();
        assert!(!evaluate_milestone_reached(&p, 400_000, 11, false, "tim truyen doremon", ""));
        assert!(evaluate_milestone_reached(&p, 400_000, 12, false, "vào 1 bang hội", ""));
        p.milestone_mode = "moc_3_map12k".into();
        p.target_task_id = 17;
        p.target_power = 0;
        assert_eq!(p.effective_post_quest_map_id(), 10);
        // v3.2: Tab 1 stops immediately upon finishing NV #16 (task_id >= 17) when target_power == 0!
        assert!(!evaluate_milestone_reached(&p, 20_000_000, 16, true, "thách đấu thắng 10 người", ""));
        assert!(evaluate_milestone_reached(&p, 3_000_000, 17, true, "tiêu diệt tambourine", ""));
        p.target_power = 15_000_000;
        p.post_quest_map_id = 19;
        assert_eq!(p.effective_post_quest_map_id(), 19);
        assert!(!evaluate_milestone_reached(&p, 3_000_000, 17, true, "tiêu diệt tambourine", ""));
        assert!(evaluate_milestone_reached(&p, 15_000_000, 17, true, "tiêu diệt tambourine", ""));
        assert!(!p.is_ready_for_bulon(2_500_000, 6_000, 800, 250));
        assert!(p.is_ready_for_bulon(2_500_000, 10_000, 1_000, 300));
    }

    #[test]
    fn deserializes_go_null_slices_cleanly() {
        let raw = r#"{"id":"p1","keep_skh_sets":null,"pick_item_ids":null,"sell_item_ids":null,"attack_skill_slots":null,"unknown_go_field":123}"#;
        let p: FarmProfile = serde_json::from_str(raw).expect("must accept Go nil slices");
        assert_eq!(p.id, "p1");
        assert!(p.keep_skh_sets.is_empty());
        assert!(p.pick_item_ids.is_empty());
        assert!(p.sell_item_ids.is_empty());
        assert!(p.attack_skill_slots.is_empty());
    }

    #[test]
    fn nappa_milestone_and_task12_stops_without_creating_clan() {
        let mut p = FarmProfile::default();
        p.milestone_mode = "moc_2_clan".into();
        p.profile_clan_mode = "auto_create_daily".into();
        p.auto_join_clan = true;
        p.target_clan_name = "BangVip".into();
        // Mốc 2 (NV #12) dừng ngay khi tới NV vào bang, không tạo/xin bang
        assert!(!evaluate_milestone_with_overrides(&p, 12, 0, 200_000, 11, false, "nói chuyện quy lão", ""));
        assert!(evaluate_milestone_with_overrides(&p, 12, 0, 200_000, 12, false, "vào 1 bang hội", ""));

        // Mốc 3 (Map 12K = NV #17) + Nappa boss milestones
        assert!(!is_milestone_task_reached(16, 17, "thách đấu thắng 10 người", ""));
        assert!(is_milestone_task_reached(16, 17, "Tiêu diệt Akkuman", ""));
        assert!(is_milestone_task_reached(17, 17, "", ""));
        assert!(!is_milestone_task_reached(20, 22, "quái nappa", ""));
        assert!(is_milestone_task_reached(21, 22, "Tiêu diệt Kuku", ""));
    }
}
