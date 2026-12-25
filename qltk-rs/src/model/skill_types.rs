//! Isolated data models for Zone 4 — Standalone Tab "📚 Auto Học Skill" (default OFF).
//! Stored ONLY in `data/skill_accounts.json` & `data/skill_config.json`. ZERO sharing with Tab 1 or Win DT!

use serde::{Deserialize, Serialize};
use super::{null_default, AccountRow, FarmProfile, SkillLearnRule};

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SkillToolConfig {
    /// Mặc định TẮT — chỉ kích hoạt khi người dùng chủ động bật hoặc bấm chạy trong tab Học Skill.
    pub enabled: bool,
    pub max_tabs: i32,
    /// Khi Sư Phụ đang dạy skill (còn thời gian chờ), tự tắt tab nhường luồng và tự bật lại đúng giờ nhận.
    #[serde(default = "default_true")]
    pub sleep_during_timer: bool,
    #[serde(default, deserialize_with = "null_default")]
    pub learn_skill_plan: Vec<SkillLearnRule>,
}

impl Default for SkillToolConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            max_tabs: 5,
            sleep_during_timer: true,
            learn_skill_plan: Vec::new(),
        }
    }
}

impl SkillToolConfig {
    pub fn normalized(mut self) -> Self {
        self.max_tabs = if self.max_tabs <= 0 { 5 } else { self.max_tabs.clamp(1, 500) };
        self.learn_skill_plan.retain(|r| r.skill_id >= 0 && r.target_level > 0);
        for r in &mut self.learn_skill_plan {
            r.target_level = r.target_level.clamp(1, 7);
        }
        self
    }

    /// Build a zero-spend, zero-quest, zero-farm standalone skill-learning `FarmProfile`.
    pub fn to_farm_profile(&self) -> FarmProfile {
        FarmProfile {
            id: "skill_tool_profile".into(),
            name: "Auto Học Skill (Độc lập)".into(),
            description: "Chạy độc lập tại Sư Phụ (0 tốn ngọc · tự chờ hẹn nhận)".into(),
            farm_mode: "sp_normal".into(),
            milestone_mode: "skill_learn_standalone".into(),
            target_power: 0,
            target_task_id: 0,
            do_main_quest: false,
            dynamic_power_map: false,
            on_milestone_done: "stop_rotate".into(),
            preferred_gender: -1,
            auto_equip_gear: false,
            auto_harvest_pea: false,
            auto_upgrade_punch_lv2: false,
            auto_upgrade_pea_lv2: false,
            auto_join_clan: false,
            auto_buy_tdlt: false,
            auto_buy_charm: false,
            auto_flag_type: 0,
            auto_up_potential: false,
            auto_store_house: false,
            auto_sell_trash: false,
            auto_drop_items: false,
            auto_shop_gear_enabled: false,
            auto_learn_skills: true,
            learn_skill_mode: "prioritize_skill".into(),
            learn_skill_plan: self.learn_skill_plan.clone(),
            game_speed: 1.0,
            char_speed: 7,
            target_fps: 30,
            show_mob_graphics: true,
            show_char_graphics: true,
            fast_attack_no_anim: true,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SkillToolSummary {
    pub total: usize,
    pub running: usize,
    pub connected: usize,
    pub waiting_timer: usize,
    pub done: usize,
    pub short_tn: usize,
    pub error: usize,
    pub auto_running: bool,
    pub auto_run_mode: String,
    pub max_tabs: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SkillToolSnapshot {
    pub config: SkillToolConfig,
    pub rows: Vec<AccountRow>,
    pub summary: SkillToolSummary,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skill_tool_defaults_off_and_builds_zero_spend_standalone_profile() {
        let cfg = SkillToolConfig::default().normalized();
        assert!(!cfg.enabled, "Standalone Auto Học Skill MUST default OFF");
        assert!(cfg.sleep_during_timer);
        assert_eq!(cfg.max_tabs, 5);
        let prof = cfg.to_farm_profile();
        assert_eq!(prof.milestone_mode, "skill_learn_standalone");
        assert!(prof.auto_learn_skills);
        assert!(!prof.do_main_quest);
        assert!(!prof.auto_buy_tdlt);
        assert!(!prof.auto_buy_charm);
        assert!(!prof.auto_up_potential);
        assert!(!prof.auto_drop_items);
        assert!(
            crate::store::layout::lookup_frontend_asset("js/tab_skill.js").is_some(),
            "js/tab_skill.js MUST be embedded in QLTK binary"
        );
    }
}
