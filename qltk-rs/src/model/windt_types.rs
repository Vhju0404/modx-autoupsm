//! Isolated data models for Zone 3 — Tab "🏆 Setup Tới Win DT" (NV #16+ -> NV #19 Tambourine/Drum/Akkuman -> NV #20).
//! Stored ONLY in `data/windt_accounts.json` & `data/windt_config.json`. ZERO sharing with Tab 1!

use serde::{Deserialize, Serialize};
use super::{null_default, pick_shared_drop_source, Account, ClanFarmSpot, FarmProfile, SkillLearnRule};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WinDtConfig {
    pub auto_start_fed: bool,
    pub auto_advance_stage: bool,
    pub auto_advance_max_stage: String, // "nv20_15m" | "nv20_dhvt" (default) | "nv21_trung_uy"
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

    // Dedicated Stage 4 (NV #21 Trung Úy Trắng · Doanh Trại -> NV #22)
    // Pha 1 (NV #21.0 < 25M SM): optional dedicated map/zone/stats (`-1` / `0` = share Stage 2)
    pub stage4_up25_map_id: i32,
    pub stage4_up25_zone_id: i32,
    pub stage4_up25_hp: i32,
    pub stage4_up25_ki: i32,
    pub stage4_up25_sd: i32,
    // Pha 2 (NV #21.1 >= 25M SM): M27 clan gather & Doanh Trại settings
    pub stage4_zone27: i32,
    pub stage4_min_party: i32,
    pub stage4_wait_party_sec: i32,
    pub stage4_allow_gems: bool,

    // Dedicated Stage 5 ("Up Tự Do" — 0% NV/ĐHVT/DT interference):
    // mode: "clan" (per-clan Map+Zone cards) | "solo_split" (1 acc / 1 non-colliding zone)
    pub stage5_mode: String,
    pub stage5_map_id: i32,
    pub stage5_zone_id: i32,
    pub stage5_solo_min_zone: i32,
    pub stage5_solo_max_zone: i32,
    pub stage5_target_power: i64,
    pub stage5_auto_accept_from_s4: bool,
    pub stage5_auto_start_fed: bool,
    pub stage5_auto_up_potential: bool,
    pub stage5_potential_mode: String,
    pub stage5_target_hp: i32,
    pub stage5_target_ki: i32,
    pub stage5_target_sd: i32,
    pub stage5_charm_use_common: bool,
    pub stage5_auto_buy_charm: bool,
    pub stage5_charm_duration: String,
    #[serde(default, deserialize_with = "null_default")]
    pub stage5_charm_ids: Vec<i32>,
    pub stage5_min_gem_keep: i32,
    pub stage5_drop_use_common: bool,
    pub stage5_auto_drop_items: bool,
    pub stage5_drop_speed_ms: i32,
    #[serde(default, deserialize_with = "null_default")]
    pub stage5_drop_item_ids: Vec<i32>,
    pub stage5_stop_on_zero_stamina: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub stage5_clan_spots: Vec<ClanFarmSpot>,
}

impl Default for WinDtConfig {
    fn default() -> Self {
        Self {
            auto_start_fed: false,
            auto_advance_stage: false,
            auto_advance_max_stage: "nv20_dhvt".into(),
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
            stage4_up25_map_id: -1,
            stage4_up25_zone_id: -1,
            stage4_up25_hp: 0,
            stage4_up25_ki: 0,
            stage4_up25_sd: 0,
            stage4_zone27: -1,
            stage4_min_party: 2,
            stage4_wait_party_sec: 25,
            stage4_allow_gems: false,
            stage5_mode: "clan".into(),
            stage5_map_id: 19,
            stage5_zone_id: -1,
            stage5_solo_min_zone: 0,
            stage5_solo_max_zone: 25,
            stage5_target_power: 0,
            stage5_auto_accept_from_s4: false,
            stage5_auto_start_fed: false,
            stage5_auto_up_potential: true,
            stage5_potential_mode: "custom".into(),
            stage5_target_hp: 0,
            stage5_target_ki: 0,
            stage5_target_sd: 0,
            stage5_charm_use_common: false,
            stage5_auto_buy_charm: false,
            stage5_charm_duration: "1h".into(),
            stage5_charm_ids: Vec::new(),
            stage5_min_gem_keep: 0,
            stage5_drop_use_common: true,
            stage5_auto_drop_items: false,
            stage5_drop_speed_ms: 1000,
            stage5_drop_item_ids: Vec::new(),
            stage5_stop_on_zero_stamina: false,
            stage5_clan_spots: Vec::new(),
        }
    }
}

/// TeaMobi NRO v250 ground truth (verified live on Super 3):
/// NV #21.0 = 25M SM, NV #21.1 = Diệt Trung Úy Trắng, NV #21.2 = Báo cáo Sư Phụ,
/// NV #21.3 = "Đạt 30 Tr sức mạnh" -> Trung Úy Trắng & Báo cáo COMPLETE!
pub fn is_stage4_trung_uy_done(task_id: i32, task_index: i32) -> bool {
    task_id >= 22 || (task_id == 21 && task_index >= 3)
}

pub fn normalize_windt_stage_override(raw: &str) -> String {
    match raw.trim() {
        "nv19_done" => "nv19_done".into(),
        "nv20_15m" => "nv20_15m".into(),
        "nv20_dhvt" => "nv20_dhvt".into(),
        "nv21_trung_uy" | "nv20_trung_uy" => "nv21_trung_uy".into(),
        "free_farm" | "st5" => "free_farm".into(),
        _ => String::new(),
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
            "nv19_done" | "nv20_15m" | "nv20_dhvt" | "nv21_trung_uy" | "free_farm"
        ) {
            self.target_stage = "nv19_done".into();
        }
        if self.auto_advance_max_stage == "nv20_trung_uy" {
            self.auto_advance_max_stage = "nv21_trung_uy".into();
        }
        if !matches!(
            self.auto_advance_max_stage.as_str(),
            "nv20_15m" | "nv20_dhvt" | "nv21_trung_uy" | "free_farm"
        ) {
            self.auto_advance_max_stage = "nv20_dhvt".into();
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
        self.stage4_up25_map_id = self.stage4_up25_map_id.clamp(-1, 300);
        self.stage4_up25_zone_id = self.stage4_up25_zone_id.clamp(-1, 99);
        self.stage4_up25_hp = self.stage4_up25_hp.max(0);
        self.stage4_up25_ki = self.stage4_up25_ki.max(0);
        self.stage4_up25_sd = self.stage4_up25_sd.max(0);
        if self.stage4_zone27 < -1 || self.stage4_zone27 > 99 {
            self.stage4_zone27 = -1;
        }
        self.stage4_min_party = if self.stage4_min_party <= 0 { 2 } else { self.stage4_min_party.clamp(2, 10) };
        self.stage4_wait_party_sec = if self.stage4_wait_party_sec <= 0 { 25 } else { self.stage4_wait_party_sec.clamp(5, 120) };
        if self.stage5_mode != "solo_split" {
            self.stage5_mode = "clan".into();
        }
        self.stage5_map_id = if self.stage5_map_id < 0 { 19 } else { self.stage5_map_id.clamp(0, 300) };
        self.stage5_zone_id = self.stage5_zone_id.clamp(-1, 99);
        self.stage5_solo_min_zone = self.stage5_solo_min_zone.clamp(0, 99);
        self.stage5_solo_max_zone = self.stage5_solo_max_zone.clamp(self.stage5_solo_min_zone, 99);
        self.stage5_target_power = self.stage5_target_power.max(0);
        self.stage5_target_hp = self.stage5_target_hp.max(0);
        self.stage5_target_ki = self.stage5_target_ki.max(0);
        self.stage5_target_sd = self.stage5_target_sd.max(0);
        super::windt_stage5_cfg::normalize_stage5_extended(&mut self);
        for sp in &mut self.stage5_clan_spots {
            sp.clan_name = sp.clan_name.trim().to_string();
            sp.map_id = sp.map_id.clamp(-1, 300);
            sp.zone_id = sp.zone_id.clamp(-1, 99);
        }
        self.stage5_clan_spots.retain(|s| !s.clan_name.is_empty());
        self
    }

    pub fn is_dhvt_stage(&self) -> bool {
        Self::is_dhvt_stage_code(&self.target_stage)
    }

    pub fn is_dhvt_stage_code(stage: &str) -> bool {
        matches!(stage, "nv20_dhvt" | "nv21_trung_uy" | "nv20_trung_uy")
    }

    pub fn effective_stage_for_account<'a>(&'a self, acc: Option<&'a Account>) -> &'a str {
        if let Some(a) = acc {
            match a.windt_stage_override.trim() {
                "nv19_done" => return "nv19_done",
                "nv20_15m" => return "nv20_15m",
                "nv20_dhvt" => return "nv20_dhvt",
                "nv21_trung_uy" | "nv20_trung_uy" => return "nv21_trung_uy",
                "free_farm" | "st5" => return "free_farm",
                _ => {}
            }
        }
        &self.target_stage
    }

    pub fn is_dhvt_stage_for_account(&self, acc: Option<&Account>) -> bool {
        Self::is_dhvt_stage_code(self.effective_stage_for_account(acc))
    }

    /// SSOT goal resolver: returns `(target_task_id, effective_target_power)`.
    /// TeaMobi NRO v250 exact quest table:
    /// - NV #17(TĐ)/#18(NM)/#19(XD): 6M SM + Akkuman/Tambourine/Drum -> NV #20
    /// - NV #20: 20.0 Đạt 15M SM -> 20.1 Thắng vòng 2 Đại Hội Võ Thuật -> NV #21
    /// - NV #21: Tiêu diệt Trung Úy Trắng trong Doanh Trại Độc Nhãn -> NV #22 (Nappa)
    /// Optional SM gate (`target_power_enabled`) defaults to OFF so it only applies when ticked.
    pub fn effective_goal(&self) -> (i32, i64) {
        self.effective_goal_for_account(None)
    }

    pub fn effective_goal_for_account(&self, acc: Option<&Account>) -> (i32, i64) {
        let stage = self.effective_stage_for_account(acc);
        if stage == "free_farm" {
            let pow_ov = acc.map(|a| a.target_power_override).unwrap_or(0);
            let goal_pow = if pow_ov > 0 { pow_ov } else { self.stage5_target_power.max(0) };
            return (0, goal_pow);
        }
        let (base_task, base_pow) = match stage {
            "nv20_15m" => (20, 15_000_000i64),
            "nv20_dhvt" => (21, 0i64),
            "nv21_trung_uy" | "nv20_trung_uy" => (22, 0i64),
            _ => (20, 0i64),
        };
        let has_stage_ov = acc
            .map(|a| !normalize_windt_stage_override(&a.windt_stage_override).is_empty())
            .unwrap_or(false);
        let task_ov = acc.map(|a| a.target_task_override).unwrap_or(0);
        let pow_ov = acc.map(|a| a.target_power_override).unwrap_or(0);
        let goal_task = if task_ov > 0 { task_ov.max(20) } else { base_task };
        let extra_pow = if pow_ov > 0 {
            pow_ov
        } else if !has_stage_ov && self.target_power_enabled {
            self.target_power.max(0)
        } else {
            0
        };
        (goal_task, base_pow.max(extra_pow))
    }

    pub fn is_account_goal_met(&self, acc: &Account) -> bool {
        let eff = self.effective_stage_for_account(Some(acc));
        let (goal_task, goal_pow) = self.effective_goal_for_account(Some(acc));
        if eff == "free_farm" {
            return goal_pow > 0 && acc.reached_power >= goal_pow;
        }
        let task_ok = if goal_task == 22 && eff == "nv21_trung_uy" {
            is_stage4_trung_uy_done(acc.reached_task, acc.reached_task_index)
        } else {
            acc.reached_task >= goal_task
        };
        task_ok && (goal_pow <= 0 || acc.reached_power >= goal_pow)
    }

    pub fn stage_order(stage: &str) -> u8 {
        match stage.trim() {
            "nv19_done" => 1,
            "nv20_15m" => 2,
            "nv20_dhvt" => 3,
            "nv21_trung_uy" | "nv20_trung_uy" => 4,
            "free_farm" | "st5" => 5,
            _ => 1,
        }
    }

    pub fn next_stage_capped(current_stage: &str, max_stage: &str) -> Option<&'static str> {
        let cur = Self::stage_order(current_stage);
        let cap = Self::stage_order(max_stage);
        if cur >= cap {
            return None;
        }
        match cur {
            1 => Some("nv20_15m"),
            2 => Some("nv20_dhvt"),
            3 => Some("nv21_trung_uy"),
            4 => Some("free_farm"),
            _ => None,
        }
    }

    /// Idempotent SSOT stage promoter for one Win DT account:
    /// Advances `acc` to the next unfinished stage (up to `self.auto_advance_max_stage`)
    /// ONLY when `self.auto_advance_stage` is enabled and `acc` has completed its current stage
    /// (`is_account_goal_met(acc)` or `allow_done_flag && acc.done`).
    /// Returns `Some((from_stage, to_stage))` if promoted (mutating `acc` in place).
    pub fn try_advance_account_stage(
        &self,
        acc: &mut Account,
        allow_done_flag: bool,
    ) -> Option<(&'static str, &'static str)> {
        let start_stage = match self.effective_stage_for_account(Some(acc)) {
            "nv20_15m" => "nv20_15m",
            "nv20_dhvt" => "nv20_dhvt",
            "nv21_trung_uy" | "nv20_trung_uy" => "nv21_trung_uy",
            "free_farm" | "st5" => "free_farm",
            _ => "nv19_done",
        };
        if start_stage == "free_farm" {
            return None;
        }
        let s4_to_s5_enabled = start_stage == "nv21_trung_uy" && self.stage5_auto_accept_from_s4;
        if !self.auto_advance_stage && !s4_to_s5_enabled {
            return None;
        }
        let effective_max = if self.stage5_auto_accept_from_s4 {
            "free_farm"
        } else {
            self.auto_advance_max_stage.as_str()
        };
        let has_progress = acc.reached_task > 0 || acc.reached_power > 0;
        let current_met = self.is_account_goal_met(acc) || (allow_done_flag && acc.done);
        if !current_met {
            return None;
        }
        let mut cur = start_stage;
        let mut promoted_to: Option<&'static str> = None;
        for _ in 0..5 {
            let Some(next) = Self::next_stage_capped(cur, effective_max) else {
                break;
            };
            if !self.auto_advance_stage && !(cur == "nv21_trung_uy" && next == "free_farm" && self.stage5_auto_accept_from_s4) {
                break;
            }
            acc.windt_stage_override = next.to_string();
            acc.target_task_override = 0;
            acc.target_power_override = 0;
            acc.done = false;
            acc.done_reason.clear();
            acc.dhvt_registered_slot.clear();
            acc.dhvt_last_finished_slot.clear();
            promoted_to = Some(next);
            cur = next;
            if !has_progress || !self.is_account_goal_met(acc) {
                break;
            }
        }
        promoted_to.map(|to| (start_stage, to))
    }

    pub fn stage_label(&self) -> &'static str {
        Self::stage_label_for(&self.target_stage)
    }

    pub fn stage_label_for(stage: &str) -> &'static str {
        match stage {
            "nv20_15m" => "Trạm 2 · Tiền ĐHVT (NV #17–19 → 15M SM)",
            "nv20_dhvt" => "Trạm 3 · Auto ĐHVT (Thắng V2 → NV #21)",
            "nv21_trung_uy" | "nv20_trung_uy" => "Trạm 4 · Trung Úy Trắng (Doanh Trại → NV #22)",
            "free_farm" | "st5" => "Trạm 5 · Up Tự Do (Theo Bang / Tách Khu)",
            _ => "Trạm 2 · NV #17–19 (→ NV #20)",
        }
    }

    pub fn stage_short_label(stage: &str) -> &'static str {
        match stage {
            "nv20_15m" => "Trạm 2 · 15M",
            "nv20_dhvt" => "Trạm 3 · ĐHVT",
            "nv21_trung_uy" | "nv20_trung_uy" => "Trạm 4 · Tr.Úy",
            "free_farm" | "st5" => "Trạm 5 · Up Tự Do",
            _ => "Trạm 2 · NV#19",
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
        let eff_stage = self.effective_stage_for_account(acc);
        let (goal_task, goal_pow) = self.effective_goal_for_account(acc);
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
        let is_free_farm = eff_stage == "free_farm";
        let default_map = if is_free_farm {
            if self.stage5_map_id >= 0 { self.stage5_map_id } else { 19 }
        } else {
            self.farm_map_id
        };
        let eff_map_id = acc
            .and_then(|a| {
                let has_ov = if is_free_farm { a.map_id > 0 } else { a.map_id >= 0 };
                has_ov.then_some(a.map_id)
            })
            .unwrap_or(default_map);
        let (eff_zone_strategy, eff_fixed_zone, eff_farm_zone) = match acc.map(|a| a.zone_mode.as_str()) {
            Some("fixed") => {
                let z = acc.map(|a| a.zone_id.max(0)).unwrap_or(0);
                ("fixed".to_string(), z, z)
            }
            Some("empty") => ("empty".to_string(), 0, -1),
            _ if is_free_farm => {
                if self.stage5_mode == "solo_split" {
                    ("empty".to_string(), 0, -1)
                } else if self.stage5_zone_id >= 0 {
                    ("fixed".to_string(), self.stage5_zone_id, self.stage5_zone_id)
                } else {
                    ("empty".to_string(), 0, -1)
                }
            }
            _ => (self.zone_strategy.clone(), self.fixed_zone_id, self.farm_zone_id),
        };
        let eff_hp = if is_free_farm && self.stage5_target_hp > 0 {
            self.stage5_target_hp
        } else if self.target_hp > 0 {
            self.target_hp
        } else {
            10_000
        };
        let eff_ki = if is_free_farm && self.stage5_target_ki > 0 {
            self.stage5_target_ki
        } else if self.target_ki > 0 {
            self.target_ki
        } else {
            1_000
        };
        let eff_sd = if is_free_farm && self.stage5_target_sd > 0 {
            self.stage5_target_sd
        } else if self.target_sd > 0 {
            self.target_sd
        } else {
            300
        };
        let mut prof = FarmProfile {
            id: "windt_profile".into(),
            name: format!("Setup Tới Win DT ({})", Self::stage_label_for(eff_stage)),
            description: if is_free_farm {
                "Trạm 5 · Up Tự Do (chỉ cày SM, tắt cứng NV/ĐHVT/DT)".into()
            } else {
                "Áp dụng cho acc đã xong NV #16 (Thách Đấu 10 người)".into()
            },
            farm_mode: self.farm_mode.clone(),
            milestone_mode: if is_free_farm { "free_farm".into() } else { "windt_nv17".into() },
            target_power: goal_pow,
            target_task_id: if is_free_farm { 0 } else { goal_task },
            do_main_quest: !is_free_farm,
            dynamic_power_map: !is_free_farm,
            on_milestone_done: self.on_milestone_done.clone(),
            preferred_gender: -1,
            auto_equip_gear: self.auto_equip_gear,
            auto_harvest_pea: true,
            auto_upgrade_punch_lv2: false,
            auto_upgrade_pea_lv2: false,
            pea_upgrade_target_level: 0,
            auto_join_clan: false,
            farm_map_id: eff_map_id,
            farm_zone_id: eff_farm_zone,
            group_farm_enabled: if is_free_farm { true } else { self.group_farm_enabled },
            group_by_clan: if is_free_farm { false } else { self.group_by_clan },
            clan_farm_spots: if is_free_farm { self.stage5_clan_spots.clone() } else { self.clan_farm_spots.clone() },
            group_quest_mode: self.group_quest_mode.clone(),
            group_farm_target_power_enabled: self.group_farm_target_power_enabled,
            group_farm_target_power: self.group_farm_target_power,
            auto_satellite: self.auto_satellite,
            satellite_item_id: self.satellite_item_id,
            satellite_target_count: self.satellite_target_count,
            default_map_td: if is_free_farm { eff_map_id } else { 6 },
            default_map_nm: if is_free_farm { eff_map_id } else { 10 },
            default_map_xd: if is_free_farm { eff_map_id } else { 19 },
            zone_strategy: eff_zone_strategy,
            fixed_zone_id: eff_fixed_zone,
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
            target_hp: eff_hp,
            target_ki: eff_ki,
            target_sd: eff_sd,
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
            stage4_up25_map_id: self.stage4_up25_map_id.clamp(-1, 300),
            stage4_up25_zone_id: self.stage4_up25_zone_id.clamp(-1, 99),
            stage4_up25_hp: self.stage4_up25_hp.max(0),
            stage4_up25_ki: self.stage4_up25_ki.max(0),
            stage4_up25_sd: self.stage4_up25_sd.max(0),
            stage4_zone27: self.stage4_zone27,
            stage4_min_party: self.stage4_min_party.clamp(2, 10),
            stage4_wait_party_sec: self.stage4_wait_party_sec.clamp(5, 120),
            stage4_allow_gems: self.stage4_allow_gems,
            challenge_quest_mode: "off".into(),
            auto_daily_quest: false,
            auto_claim_bo_mong_gems: false,
            ..Default::default()
        };
        if is_free_farm {
            super::windt_stage5_cfg::apply_stage5_overrides(self, tab1_profiles, &mut prof);
        }
        prof
    }
}
