//! Isolated data models for Zone 3 — Tab "🏆 Setup Tới Win DT" (NV #16+ -> NV #19 Tambourine/Drum/Akkuman -> NV #20).
//! Stored ONLY in `data/windt_accounts.json` & `data/windt_config.json`. ZERO sharing with Tab 1!

use serde::{Deserialize, Serialize};
use super::{null_default, Account, AccountRow, ClanFarmSpot, FarmProfile, SkillLearnRule};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WinDtConfig {
    pub auto_start_fed: bool,
    pub max_tabs: i32,
    pub farm_mode: String, // "sp_tdlt" | "sp_normal"
    pub target_stage: String, // "nv19_done" | "nv20_15m" | "nv20_dhvt" | "nv21_trung_uy"
    pub target_power_enabled: bool, // Mặc định tắt — tích chọn mới yêu cầu thêm mốc SM
    pub target_power: i64,
    pub on_milestone_done: String, // "stop_rotate" | "stand_home" | "keep_farming"

    // Dedicated farm spot & clan coordination (completely isolated from Tab 1!)
    pub farm_map_id: i32,
    pub farm_zone_id: i32,
    pub group_farm_enabled: bool,
    pub group_by_clan: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub clan_farm_spots: Vec<ClanFarmSpot>,
    pub group_quest_mode: String, // "quest_first" (ai đủ chỉ số trước đi làm trước) | "farm_first_sync" (chờ cả nhóm)
    pub group_farm_target_power_enabled: bool,
    pub group_farm_target_power: i64,
    pub auto_satellite: bool,
    pub satellite_item_id: i32,
    pub satellite_target_count: i32,
    pub zone_strategy: String,
    pub fixed_zone_id: i32,
    pub max_players_zone: i32,

    // Full Potential Strategy moved here from Tab 1 (defaults to HP 10k / KI 1k / SĐ 300 if untouched!)
    pub auto_up_potential: bool,
    pub potential_mode: String, // "custom" | "default_400_sd" | "sd_first" | "hp_first" | "ki_first"
    pub target_hp: i32,
    pub target_ki: i32,
    pub target_sd: i32,

    // Full Sequential Skill Learn moved here from Tab 1
    pub auto_learn_skills: bool,
    pub learn_skill_mode: String, // "excess_tn" | "prioritize_skill"
    #[serde(default, deserialize_with = "null_default")]
    pub learn_skill_plan: Vec<SkillLearnRule>,

    // Combat, survival, TĐLT, charm, PK flag, shop gear, auto-drop
    pub auto_buy_tdlt: bool,
    pub tdlt_item_id: i32,
    pub tdlt_min_minutes: i32,
    pub min_gem_keep: i32,
    pub auto_buy_charm: bool,
    pub charm_duration: String,
    #[serde(default, deserialize_with = "null_default")]
    pub charm_ids: Vec<i32>,
    pub auto_flag_type: i32,
    pub auto_bean_hp: i32,
    pub auto_bean_mp: i32,
    pub auto_ask_clan_bean: bool,
    pub auto_donate_clan_bean: bool,
    pub attack_skill_mode: String,
    #[serde(default, deserialize_with = "null_default")]
    pub attack_skill_slots: Vec<i32>,
    #[serde(default, deserialize_with = "null_default")]
    pub attack_skill_ids: Vec<i32>,
    pub auto_skill3: bool,
    pub skill3_hp_ki_pct: i32,
    pub nm_heal_team: bool,
    pub nm_heal_team_pct: i32,
    pub auto_equip_gear: bool,
    pub auto_sell_trash: bool,
    pub auto_store_house: bool,
    pub share_drop_with_tab1: bool,
    pub auto_drop_items: bool,
    pub drop_speed_ms: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub drop_item_ids: Vec<i32>,
    pub auto_shop_gear_enabled: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_shop_gear_milestones: Vec<i64>,
    pub auto_shop_gear_min_power: i64,
    pub auto_shop_gear_max_power: i64,
    #[serde(default, deserialize_with = "null_default")]
    pub auto_shop_gear_slot_order: Vec<i32>,

    // Integrated Win DT Stage 3/4 ĐHVT settings (NV #20.1 -> NV #20.2 -> NV #21)
    #[serde(default, deserialize_with = "null_default")]
    pub dhvt_tournament_types: Vec<u8>,
    pub dhvt_wait_mode: String, // "sleep" | "map52" | "farm"
    pub dhvt_wake_before_min: u8,
    #[serde(default, deserialize_with = "null_default")]
    pub dhvt_support_skills: Vec<i8>,

    // Dedicated Stage 2 (NV #20.0: 6M -> 15M SM) farm map & stats (defaults to sharing Stage 1!)
    pub stage2_use_stage1: bool,
    pub stage2_farm_map_id: i32,
    pub stage2_farm_zone_id: i32,
    pub stage2_target_hp: i32,
    pub stage2_target_ki: i32,
    pub stage2_target_sd: i32,
}

impl Default for WinDtConfig {
    fn default() -> Self {
        Self {
            auto_start_fed: false,
            max_tabs: 10,
            farm_mode: "sp_tdlt".into(),
            target_stage: "nv19_done".into(),
            target_power_enabled: false,
            target_power: 0,
            on_milestone_done: "stop_rotate".into(),
            farm_map_id: 37,
            farm_zone_id: -1,
            group_farm_enabled: true,
            group_by_clan: true,
            clan_farm_spots: Vec::new(),
            group_quest_mode: "quest_first".into(),
            group_farm_target_power_enabled: false,
            group_farm_target_power: 0,
            auto_satellite: true,
            satellite_item_id: 343,
            satellite_target_count: 3,
            zone_strategy: "empty".into(),
            fixed_zone_id: 0,
            max_players_zone: 2,
            auto_up_potential: true,
            potential_mode: "custom".into(),
            target_hp: 10_000,
            target_ki: 1_000,
            target_sd: 300,
            auto_learn_skills: false,
            learn_skill_mode: "excess_tn".into(),
            learn_skill_plan: Vec::new(),
            auto_buy_tdlt: true,
            tdlt_item_id: 521,
            tdlt_min_minutes: 60,
            min_gem_keep: 0,
            auto_buy_charm: false,
            charm_duration: "1h".into(),
            charm_ids: Vec::new(),
            auto_flag_type: 8,
            auto_bean_hp: 30,
            auto_bean_mp: 20,
            auto_ask_clan_bean: true,
            auto_donate_clan_bean: true,
            attack_skill_mode: "auto_all".into(),
            attack_skill_slots: vec![1, 3],
            attack_skill_ids: vec![0, 2, 4, 17],
            auto_skill3: true,
            skill3_hp_ki_pct: 30,
            nm_heal_team: true,
            nm_heal_team_pct: 55,
            auto_equip_gear: true,
            auto_sell_trash: true,
            auto_store_house: true,
            share_drop_with_tab1: true,
            auto_drop_items: false,
            drop_speed_ms: 1000,
            drop_item_ids: Vec::new(),
            auto_shop_gear_enabled: false,
            auto_shop_gear_milestones: Vec::new(),
            auto_shop_gear_min_power: 0,
            auto_shop_gear_max_power: 0,
            auto_shop_gear_slot_order: vec![2, 0, 1, 3, 4],
            dhvt_tournament_types: vec![2, 3, 4],
            dhvt_wait_mode: "sleep".into(),
            dhvt_wake_before_min: 2,
            dhvt_support_skills: vec![6, 8, 12, 13, 19, 20, 21, 22, 23],
            stage2_use_stage1: true,
            stage2_farm_map_id: 19,
            stage2_farm_zone_id: -1,
            stage2_target_hp: 20_000,
            stage2_target_ki: 2_000,
            stage2_target_sd: 500,
        }
    }
}

impl WinDtConfig {
    pub fn normalized(mut self) -> Self {
        self.max_tabs = if self.max_tabs <= 0 { 10 } else { self.max_tabs.clamp(1, 500) };
        if self.farm_mode != "sp_normal" {
            self.farm_mode = "sp_tdlt".into();
        }
        if self.target_stage == "nv20_trung_uy" {
            self.target_stage = "nv21_trung_uy".into();
        }
        if !matches!(
            self.target_stage.as_str(),
            "nv19_done" | "nv20_15m" | "nv20_dhvt" | "nv21_trung_uy"
        ) {
            self.target_stage = "nv19_done".into();
        }
        self.target_power = self.target_power.max(0);
        if !matches!(self.on_milestone_done.as_str(), "stop_rotate" | "stand_home" | "keep_farming") {
            self.on_milestone_done = "stop_rotate".into();
        }
        if self.group_quest_mode != "farm_first_sync" {
            self.group_quest_mode = "quest_first".into();
        }
        if !matches!(self.satellite_item_id, 342 | 343 | 344 | 345) {
            self.satellite_item_id = 343;
        }
        self.satellite_target_count = self.satellite_target_count.clamp(1, 3);
        if self.potential_mode.is_empty() {
            self.potential_mode = "custom".into();
        }
        if self.target_hp <= 0 && self.target_ki <= 0 && self.target_sd <= 0 {
            self.target_hp = 10_000;
            self.target_ki = 1_000;
            self.target_sd = 300;
        }
        if self.learn_skill_mode != "prioritize_skill" {
            self.learn_skill_mode = "excess_tn".into();
        }
        self.drop_speed_ms = self.drop_speed_ms.clamp(300, 60_000);
        if self.charm_duration.is_empty() {
            self.charm_duration = "1h".into();
        }
        self.skill3_hp_ki_pct = self.skill3_hp_ki_pct.clamp(10, 95);
        self.nm_heal_team_pct = self.nm_heal_team_pct.clamp(15, 95);
        if self.attack_skill_mode.is_empty() {
            self.attack_skill_mode = "auto_all".into();
        }
        if self.attack_skill_ids.is_empty() {
            self.attack_skill_ids = vec![0, 2, 4, 17];
        }
        self.dhvt_tournament_types = crate::manager::windt_dhvt::normalize_dhvt_tournaments(&self.dhvt_tournament_types);
        if !matches!(self.dhvt_wait_mode.as_str(), "sleep" | "map52" | "farm") {
            self.dhvt_wait_mode = "sleep".into();
        }
        self.dhvt_wake_before_min = self.dhvt_wake_before_min.min(15);
        self.dhvt_support_skills = crate::manager::windt_dhvt::normalize_dhvt_support_skills(&self.dhvt_support_skills);
        if self.stage2_farm_map_id < -1 {
            self.stage2_farm_map_id = 19;
        }
        if self.stage2_farm_zone_id < -1 {
            self.stage2_farm_zone_id = -1;
        }
        if self.stage2_target_hp <= 0 && self.stage2_target_ki <= 0 && self.stage2_target_sd <= 0 {
            self.stage2_target_hp = 20_000;
            self.stage2_target_ki = 2_000;
            self.stage2_target_sd = 500;
        }
        self
    }

    pub fn is_dhvt_stage(&self) -> bool {
        matches!(self.target_stage.as_str(), "nv20_dhvt" | "nv21_trung_uy" | "nv20_trung_uy")
    }

    /// SSOT goal resolver: returns `(target_task_id, effective_target_power)`.
    /// TeaMobi NRO v250 exact quest table:
    /// - NV #17(TĐ)/#18(NM)/#19(XD): 6M SM + Akkuman/Tambourine/Drum -> NV #20
    /// - NV #20: 20.0 Đạt 15M SM -> 20.1 Thắng vòng 2 Đại Hội Võ Thuật -> NV #21
    /// - NV #21: Tiêu diệt Trung Úy Trắng trong Doanh Trại Độc Nhãn -> NV #22 (Nappa)
    /// Optional SM gate (`target_power_enabled`) defaults to OFF so it only applies when ticked.
    pub fn effective_goal(&self) -> (i32, i64) {
        let custom_pow = if self.target_power_enabled {
            self.target_power.max(0)
        } else {
            0
        };
        match self.target_stage.as_str() {
            "nv20_15m" => (20, custom_pow.max(15_000_000)),
            "nv20_dhvt" => (21, custom_pow),
            "nv21_trung_uy" | "nv20_trung_uy" => (22, custom_pow),
            _ => (20, custom_pow),
        }
    }

    pub fn stage_label(&self) -> &'static str {
        match self.target_stage.as_str() {
            "nv20_15m" => "NV #20.0 (Đạt 15M SM · tới ĐHVT)",
            "nv20_dhvt" => "NV #20 (Thắng Vòng 2 ĐHVT → NV #21)",
            "nv21_trung_uy" | "nv20_trung_uy" => "NV #21 (Trung Úy Trắng · Doanh Trại → NV #22)",
            _ => "NV #17–19 (Akkuman/Tambourine/Drum → NV #20)",
        }
    }

    /// SSOT resolver for Win DT auto-drop settings:
    /// When `share_drop_with_tab1` is true and Tab 1 has a profile, inherits its exact
    /// `(auto_drop_items, drop_speed_ms, drop_item_ids)`; otherwise uses Win DT's own config.
    pub fn resolve_drop_settings(&self, tab1_profiles: &[FarmProfile]) -> (bool, i32, Vec<i32>) {
        if self.share_drop_with_tab1 {
            if let Some(src) = pick_shared_drop_source(tab1_profiles) {
                return (
                    src.auto_drop_items,
                    src.drop_speed_ms.clamp(300, 60_000),
                    src.drop_item_ids.clone(),
                );
            }
        }
        (
            self.auto_drop_items,
            self.drop_speed_ms.clamp(300, 60_000),
            self.drop_item_ids.clone(),
        )
    }

    /// Convert `WinDtConfig` into a dedicated `FarmProfile` with `milestone_mode = "windt_nv17"`.
    pub fn to_farm_profile(&self) -> FarmProfile {
        self.to_farm_profile_with_profiles(&[])
    }

    /// Convert `WinDtConfig` into a dedicated `FarmProfile`, resolving shared drop config from Tab 1.
    pub fn to_farm_profile_with_profiles(&self, tab1_profiles: &[FarmProfile]) -> FarmProfile {
        self.to_farm_profile_for_account(tab1_profiles, None)
    }

    /// Convert `WinDtConfig` into a per-account `FarmProfile` (including ĐHVT role, registered slot, champion days).
    pub fn to_farm_profile_for_account(
        &self,
        tab1_profiles: &[FarmProfile],
        acc: Option<&Account>,
    ) -> FarmProfile {
        let (goal_task, goal_pow) = self.effective_goal();
        let (eff_auto_drop, eff_drop_speed, eff_drop_ids) = self.resolve_drop_settings(tab1_profiles);
        let eff_tours = crate::manager::windt_dhvt::normalize_dhvt_tournaments(&self.dhvt_tournament_types);
        let eff_sup = crate::manager::windt_dhvt::normalize_dhvt_support_skills(&self.dhvt_support_skills);
        let eff_wait = if matches!(self.dhvt_wait_mode.as_str(), "sleep" | "map52" | "farm") {
            self.dhvt_wait_mode.clone()
        } else {
            "sleep".into()
        };
        let (dhvt_role, dhvt_reg, dhvt_champs) = match acc {
            Some(a) => (
                crate::manager::windt_dhvt::normalize_dhvt_role(&a.dhvt_role),
                a.dhvt_registered_slot.clone(),
                a.dhvt_champion_days.clone(),
            ),
            None => ("fighter".into(), String::new(), std::collections::HashMap::new()),
        };
        FarmProfile {
            id: "windt_profile".into(),
            name: format!("Setup Tới Win DT ({})", self.stage_label()),
            description: "Áp dụng cho acc đã xong NV #16 (Thách Đấu 10 người)".into(),
            farm_mode: self.farm_mode.clone(),
            milestone_mode: "windt_nv17".into(),
            target_power: goal_pow,
            target_task_id: goal_task,
            do_main_quest: true,
            dynamic_power_map: true,
            on_milestone_done: self.on_milestone_done.clone(),
            preferred_gender: -1,
            auto_equip_gear: self.auto_equip_gear,
            auto_harvest_pea: true,
            auto_upgrade_punch_lv2: false,
            auto_upgrade_pea_lv2: false,
            pea_upgrade_target_level: 0,
            auto_join_clan: false,
            farm_map_id: self.farm_map_id,
            farm_zone_id: self.farm_zone_id,
            group_farm_enabled: self.group_farm_enabled,
            group_by_clan: self.group_by_clan,
            clan_farm_spots: self.clan_farm_spots.clone(),
            group_quest_mode: self.group_quest_mode.clone(),
            group_farm_target_power_enabled: self.group_farm_target_power_enabled,
            group_farm_target_power: self.group_farm_target_power,
            auto_satellite: self.auto_satellite,
            satellite_item_id: self.satellite_item_id,
            satellite_target_count: self.satellite_target_count,
            default_map_td: 6,
            default_map_nm: 10,
            default_map_xd: 19,
            zone_strategy: self.zone_strategy.clone(),
            fixed_zone_id: self.fixed_zone_id,
            max_players_zone: self.max_players_zone.max(1),
            no_exp_switch_sec: 35,
            no_exp_restart_sec: 120,
            auto_buy_tdlt: self.auto_buy_tdlt,
            tdlt_item_id: self.tdlt_item_id,
            tdlt_min_minutes: self.tdlt_min_minutes.max(10),
            min_gem_keep: self.min_gem_keep.max(0),
            auto_buy_charm: self.auto_buy_charm,
            charm_duration: self.charm_duration.clone(),
            charm_ids: self.charm_ids.clone(),
            auto_bean_hp: self.auto_bean_hp,
            auto_bean_mp: self.auto_bean_mp,
            auto_ask_clan_bean: self.auto_ask_clan_bean,
            auto_donate_clan_bean: self.auto_donate_clan_bean,
            auto_flag_type: self.auto_flag_type.clamp(0, 8),
            auto_up_potential: self.auto_up_potential,
            potential_mode: self.potential_mode.clone(),
            target_hp: if self.target_hp > 0 { self.target_hp } else { 10_000 },
            target_ki: if self.target_ki > 0 { self.target_ki } else { 1_000 },
            target_sd: if self.target_sd > 0 { self.target_sd } else { 300 },
            keep_all_skh: true,
            min_keep_stars: 3,
            auto_store_house: self.auto_store_house,
            on_box_full: "keep_farming".into(),
            auto_sell_trash: self.auto_sell_trash,
            auto_shop_gear_enabled: self.auto_shop_gear_enabled,
            auto_shop_gear_milestones: self.auto_shop_gear_milestones.clone(),
            auto_shop_gear_min_power: self.auto_shop_gear_min_power,
            auto_shop_gear_max_power: self.auto_shop_gear_max_power,
            auto_shop_gear_slot_order: self.auto_shop_gear_slot_order.clone(),
            auto_drop_items: eff_auto_drop,
            drop_speed_ms: eff_drop_speed,
            drop_item_ids: eff_drop_ids,
            game_speed: 1.0,
            char_speed: 7,
            target_fps: 30,
            show_mob_graphics: true,
            show_char_graphics: true,
            fast_attack_no_anim: true,
            attack_skill_mode: self.attack_skill_mode.clone(),
            attack_skill_slots: self.attack_skill_slots.clone(),
            attack_skill_ids: self.attack_skill_ids.clone(),
            auto_skill3: self.auto_skill3,
            skill3_hp_ki_pct: self.skill3_hp_ki_pct,
            nm_heal_team: self.nm_heal_team,
            nm_heal_team_pct: self.nm_heal_team_pct,
            auto_learn_skills: false,
            learn_skill_mode: self.learn_skill_mode.clone(),
            learn_skill_plan: Vec::new(),
            freeze_mobs: true,
            dhvt_tournament_types: eff_tours,
            dhvt_wait_mode: eff_wait,
            dhvt_wake_before_min: self.dhvt_wake_before_min.min(15),
            dhvt_support_skills: eff_sup,
            dhvt_role,
            dhvt_registered_slot: dhvt_reg,
            dhvt_champion_days: dhvt_champs,
            stage2_use_stage1: self.stage2_use_stage1,
            stage2_farm_map_id: if self.stage2_farm_map_id >= 0 { self.stage2_farm_map_id } else { 19 },
            stage2_farm_zone_id: self.stage2_farm_zone_id,
            stage2_target_hp: if self.stage2_target_hp > 0 { self.stage2_target_hp } else { 20_000 },
            stage2_target_ki: if self.stage2_target_ki > 0 { self.stage2_target_ki } else { 2_000 },
            stage2_target_sd: if self.stage2_target_sd > 0 { self.stage2_target_sd } else { 500 },
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WinDtSummary {
    pub total: usize,
    pub running: usize,
    pub connected: usize,
    pub sleeping: usize,
    pub in_ring: usize,
    pub done: usize,
    pub error: usize,
    pub auto_fed: usize,
    pub auto_running: bool,
    pub auto_run_mode: String,
    pub max_tabs: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WinDtDhvtScheduleInfo {
    pub tournament_names: String,
    pub hours_text: String,
    pub server_clock: String,
    pub phase: String,
    pub phase_label: String,
    pub next_event_label: String,
    pub countdown_sec: i64,
    pub wait_mode: String,
    pub wake_before_min: u8,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SharedDropSource {
    pub profile_name: String,
    pub auto_drop_items: bool,
    pub drop_speed_ms: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub drop_item_ids: Vec<i32>,
}

/// SSOT selector: picks the canonical Tab 1 profile supplying shared auto-drop settings.
/// Priority: active drop with non-empty IDs -> any profile with non-empty IDs -> first profile.
pub fn pick_shared_drop_source<'a>(profiles: &'a [FarmProfile]) -> Option<&'a FarmProfile> {
    profiles
        .iter()
        .find(|p| p.auto_drop_items && !p.drop_item_ids.is_empty())
        .or_else(|| profiles.iter().find(|p| !p.drop_item_ids.is_empty()))
        .or_else(|| profiles.first())
}

pub fn resolve_shared_drop_source(profiles: &[FarmProfile]) -> SharedDropSource {
    match pick_shared_drop_source(profiles) {
        Some(src) => SharedDropSource {
            profile_name: src.name.clone(),
            auto_drop_items: src.auto_drop_items,
            drop_speed_ms: src.drop_speed_ms.clamp(300, 60_000),
            drop_item_ids: src.drop_item_ids.clone(),
        },
        None => SharedDropSource {
            profile_name: String::new(),
            auto_drop_items: false,
            drop_speed_ms: 1000,
            drop_item_ids: Vec::new(),
        },
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WinDtSnapshot {
    pub config: WinDtConfig,
    pub rows: Vec<AccountRow>,
    pub summary: WinDtSummary,
    pub shared_drop_source: SharedDropSource,
    pub dhvt_schedule: WinDtDhvtScheduleInfo,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_prof(name: &str, auto_drop: bool, ids: Vec<i32>, speed: i32) -> FarmProfile {
        FarmProfile {
            name: name.into(),
            auto_drop_items: auto_drop,
            drop_item_ids: ids,
            drop_speed_ms: speed,
            ..Default::default()
        }
    }

    #[test]
    fn legacy_windt_json_defaults_share_drop_true_and_inherits_tab1() {
        let raw = r#"{"auto_drop_items":false,"drop_item_ids":[],"drop_speed_ms":1000}"#;
        let cfg: WinDtConfig = serde_json::from_str(raw).expect("parse legacy windt_config");
        assert!(cfg.share_drop_with_tab1, "legacy config must default share_drop_with_tab1=true");

        let tab1 = vec![
            mk_prof("empty", false, vec![], 1000),
            mk_prof("cut", true, vec![18, 19, 20, 225], 800),
        ];
        let prof = cfg.to_farm_profile_with_profiles(&tab1);
        assert!(prof.auto_drop_items);
        assert_eq!(prof.drop_item_ids, vec![18, 19, 20, 225]);
        assert_eq!(prof.drop_speed_ms, 800);

        let src = resolve_shared_drop_source(&tab1);
        assert_eq!(src.profile_name, "cut");
        assert!(src.auto_drop_items);
        assert_eq!(src.drop_item_ids, vec![18, 19, 20, 225]);
    }

    #[test]
    fn share_drop_off_uses_windt_custom_values_and_clamps_speed() {
        let mut cfg = WinDtConfig::default();
        cfg.share_drop_with_tab1 = false;
        cfg.auto_drop_items = true;
        cfg.drop_item_ids = vec![441, 442];
        cfg.drop_speed_ms = 100; // below min 300

        let tab1 = vec![mk_prof("cut", true, vec![18, 19], 1200)];
        let prof = cfg.to_farm_profile_with_profiles(&tab1);
        assert!(prof.auto_drop_items);
        assert_eq!(prof.drop_item_ids, vec![441, 442]);
        assert_eq!(prof.drop_speed_ms, 300);
    }

    #[test]
    fn share_drop_reflects_tab1_toggle_off_without_losing_ids() {
        let cfg = WinDtConfig::default(); // share_drop_with_tab1 = true
        let tab1 = vec![mk_prof("cut", false, vec![18, 225], 1500)];
        let prof = cfg.to_farm_profile_with_profiles(&tab1);
        assert!(!prof.auto_drop_items);
        assert_eq!(prof.drop_item_ids, vec![18, 225]);
        assert_eq!(prof.drop_speed_ms, 1500);
    }

    #[test]
    fn legacy_windt_json_defaults_stage2_shared_and_disables_inline_skill_learn() {
        let raw = r#"{"target_stage":"nv20_15m","auto_learn_skills":true,"learn_skill_plan":[{"skill_id":5,"target_level":3}]}"#;
        let cfg: WinDtConfig = serde_json::from_str::<WinDtConfig>(raw).expect("parse legacy").normalized();
        assert!(cfg.stage2_use_stage1, "legacy windt_config must default stage2_use_stage1=true");
        assert_eq!(cfg.stage2_target_hp, 20_000);
        assert_eq!(cfg.stage2_target_ki, 2_000);
        assert_eq!(cfg.stage2_target_sd, 500);
        let prof = cfg.to_farm_profile();
        assert!(!prof.auto_learn_skills, "Win DT profile must keep inline auto_learn_skills disabled");
        assert!(prof.learn_skill_plan.is_empty());
        assert!(prof.stage2_use_stage1);
    }

    #[test]
    fn stage2_custom_fields_propagate_into_farm_profile() {
        let mut cfg = WinDtConfig::default();
        cfg.stage2_use_stage1 = false;
        cfg.stage2_farm_map_id = 19;
        cfg.stage2_farm_zone_id = 4;
        cfg.stage2_target_hp = 25_000;
        cfg.stage2_target_ki = 2_500;
        cfg.stage2_target_sd = 600;
        let prof = cfg.normalized().to_farm_profile();
        assert!(!prof.stage2_use_stage1);
        assert_eq!(prof.stage2_farm_map_id, 19);
        assert_eq!(prof.stage2_farm_zone_id, 4);
        assert_eq!(prof.stage2_target_hp, 25_000);
        assert_eq!(prof.stage2_target_ki, 2_500);
        assert_eq!(prof.stage2_target_sd, 600);
    }
}
