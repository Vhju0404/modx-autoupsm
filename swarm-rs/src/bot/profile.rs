use serde::{Deserialize, Deserializer, Serialize};

use crate::text::fold_vi;

fn null_to_default<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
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
    pub auto_harvest_pea: bool,
    pub auto_join_clan: bool,
    pub target_clan_name: String,
    pub max_clones_per_clan: i32,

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
    pub auto_buy_tdlt: bool,
    pub tdlt_item_id: i32,
    pub tdlt_min_minutes: i32,
    pub min_gem_keep: i32,
    pub auto_flag_type: i32, // 0=Tắt, 1..7=Cờ màu, 8=Cờ Đen (+10% TNSM)
    pub auto_up_potential: bool,
    pub target_hp: i32,
    pub target_ki: i32,
    pub target_sd: i32,

    pub keep_all_skh: bool,
    #[serde(default, deserialize_with = "null_to_default")]
    pub keep_skh_sets: Vec<String>,
    pub min_keep_stars: i32,
    pub auto_store_house: bool,
    pub auto_sell_trash: bool,
    pub pick_all: bool,
    #[serde(default, deserialize_with = "null_to_default")]
    pub pick_item_ids: Vec<i32>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub sell_item_ids: Vec<i32>,

    pub attack_skill_mode: String, // "auto_all" | "punch_only" | "melee_only" | "slots"
    #[serde(default, deserialize_with = "null_to_default")]
    pub attack_skill_slots: Vec<i32>,
    pub tele_to_mob_tdlt: bool,
    pub freeze_mobs: bool,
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
            auto_harvest_pea: true,
            auto_join_clan: false,
            target_clan_name: String::new(),
            max_clones_per_clan: 3,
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
            auto_buy_tdlt: false,
            tdlt_item_id: 521,
            tdlt_min_minutes: 60,
            min_gem_keep: 0,
            auto_flag_type: 0,
            auto_up_potential: true,
            target_hp: 400,
            target_ki: 400,
            target_sd: 0,
            keep_all_skh: true,
            keep_skh_sets: Vec::new(),
            min_keep_stars: 3,
            auto_store_house: true,
            auto_sell_trash: true,
            pick_all: false,
            pick_item_ids: Vec::new(),
            sell_item_ids: Vec::new(),
            attack_skill_mode: "auto_all".into(),
            attack_skill_slots: Vec::new(),
            tele_to_mob_tdlt: false,
            freeze_mobs: true,
        }
    }
}

impl FarmProfile {
    pub fn is_tdlt_mode(&self) -> bool {
        self.farm_mode == "sp_tdlt" || self.farm_mode == "private_ticket"
    }
    pub fn effective_target_power(&self) -> i64 {
        match self.milestone_mode.as_str() {
            "moc_1_karin" => if self.target_power > 0 { self.target_power } else { 340_000 },
            "moc_2_clan" | "moc_nappa" => self.target_power.max(0),
            "moc_3_1m5" => if self.target_power > 0 { self.target_power } else { 1_500_000 },
            _ => self.target_power.max(0),
        }
    }

    pub fn effective_target_task_id(&self) -> i32 {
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
    has_clan: bool,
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
        if !is_clan_quest_reached(cur_task, need_task, sub_low, main_low) {
            return false;
        }
        if need_pow > 0 && power < need_pow {
            return false;
        }
        return !prof.auto_join_clan || prof.target_clan_name.trim().is_empty() || has_clan;
    }
    if need_pow > 0 && power < need_pow {
        return false;
    }
    if need_task > 0 && !is_milestone_task_reached(cur_task, need_task, sub_low, main_low) {
        return false;
    }
    if need_task == 12 && prof.auto_join_clan && !prof.target_clan_name.trim().is_empty() && !has_clan {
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
    let clan_ok = !(need_task == 12
        && prof.auto_join_clan
        && !prof.target_clan_name.trim().is_empty()
        && !has_clan);
    task_ok && pow_ok && clan_ok && (need_task > 0 || need_pow > 0)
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
        assert!(!evaluate_milestone_reached(&p, 200_000, 10, false, "", ""));
        assert!(evaluate_milestone_reached(&p, 350_000, 10, false, "", ""));
        p.milestone_mode = "moc_2_clan".into();
        p.target_power = 0;
        p.target_task_id = 12;
        assert!(!evaluate_milestone_reached(&p, 400_000, 11, false, "tim truyen doremon", ""));
        assert!(evaluate_milestone_reached(&p, 400_000, 11, false, "vào 1 bang hội", ""));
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
    fn nappa_milestone_and_task12_auto_join_clan_override() {
        let mut p = FarmProfile::default();
        p.milestone_mode = "moc_2_clan".into();
        p.auto_join_clan = true;
        p.target_clan_name = "BangVip".into();
        // Override task 12 must still wait for has_clan when auto_join_clan + target_clan_name set
        assert!(!evaluate_milestone_with_overrides(&p, 12, 0, 200_000, 12, false, "vào 1 bang hội", ""));
        assert!(evaluate_milestone_with_overrides(&p, 12, 0, 200_000, 12, true, "vào 1 bang hội", ""));

        // Nappa boss milestones
        assert!(!is_milestone_task_reached(20, 22, "quái nappa", ""));
        assert!(is_milestone_task_reached(21, 22, "Tiêu diệt Kuku", ""));
        assert!(is_milestone_task_reached(22, 22, "", ""));
        assert!(is_milestone_task_reached(16, 17, "Tiêu diệt Akkuman", ""));
    }
}
