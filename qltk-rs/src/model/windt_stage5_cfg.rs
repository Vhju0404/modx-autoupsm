//! Dedicated Stage 5 ("Trạm 5 · Up Tự Do") config normalizer & FarmProfile override resolver.
//! Kept in its own module so `windt_types.rs` stays concise and well under 800 lines.

use super::{Account, FarmProfile, WinDtConfig};

/// Normalize all Stage 5 extended settings (`stage5_potential_mode`, `stage5_charm_*`, `stage5_drop_*`).
pub fn normalize_stage5_extended(cfg: &mut WinDtConfig) {
    if !matches!(
        cfg.stage5_potential_mode.as_str(),
        "custom" | "sd_first" | "hp_first" | "ki_first" | "default_400_sd"
    ) {
        cfg.stage5_potential_mode = "custom".into();
    }
    if !matches!(cfg.stage5_charm_duration.as_str(), "1h" | "8h" | "1m") {
        cfg.stage5_charm_duration = "1h".into();
    }
    cfg.stage5_min_gem_keep = cfg.stage5_min_gem_keep.max(0);
    cfg.stage5_charm_ids.retain(|&id| id > 0);
    cfg.stage5_charm_ids.sort_unstable();
    cfg.stage5_charm_ids.dedup();
    cfg.stage5_drop_speed_ms = if cfg.stage5_drop_speed_ms <= 0 {
        1000
    } else {
        cfg.stage5_drop_speed_ms.clamp(300, 60_000)
    };
    cfg.stage5_drop_item_ids.retain(|&id| id > 0);
    cfg.stage5_drop_item_ids.sort_unstable();
    cfg.stage5_drop_item_ids.dedup();
}

/// Apply Stage 5 dedicated overrides (potential, charm, trash drop, zero-stamina auto-off)
/// onto a `FarmProfile` already initialized for `free_farm`.
pub fn apply_stage5_overrides(
    cfg: &WinDtConfig,
    tab1_profiles: &[FarmProfile],
    prof: &mut FarmProfile,
) {
    // 1. Potential (dedicated for Stage 5)
    prof.auto_up_potential = cfg.stage5_auto_up_potential;
    prof.potential_mode = if cfg.stage5_potential_mode.is_empty() {
        "custom".into()
    } else {
        cfg.stage5_potential_mode.clone()
    };
    let has_s5_targets =
        cfg.stage5_target_hp > 0 || cfg.stage5_target_ki > 0 || cfg.stage5_target_sd > 0;
    if has_s5_targets {
        // Explicit Stage 5 stat targets: 0 means "do not raise that stat" (e.g. HP=0, KI=0, SĐ=5000)
        prof.target_hp = cfg.stage5_target_hp.max(0);
        prof.target_ki = cfg.stage5_target_ki.max(0);
        prof.target_sd = cfg.stage5_target_sd.max(0);
    } else {
        prof.target_hp = if cfg.target_hp > 0 { cfg.target_hp } else { 10_000 };
        prof.target_ki = if cfg.target_ki > 0 { cfg.target_ki } else { 1_000 };
        prof.target_sd = if cfg.target_sd > 0 { cfg.target_sd } else { 300 };
    }

    // 2. Charm (dedicated for Stage 5 like Stage 1, or inherit Common Win DT)
    if !cfg.stage5_charm_use_common {
        prof.auto_buy_charm = cfg.stage5_auto_buy_charm;
        prof.charm_duration = if matches!(cfg.stage5_charm_duration.as_str(), "1h" | "8h" | "1m") {
            cfg.stage5_charm_duration.clone()
        } else {
            "1h".into()
        };
        prof.charm_ids = cfg.stage5_charm_ids.clone();
        prof.min_gem_keep = cfg.stage5_min_gem_keep.max(0);
    }

    // 3. Auto-Drop trash items & timed disguise (dedicated for Stage 5, or inherit Common / Tab 1)
    if !cfg.stage5_drop_use_common {
        prof.auto_drop_items = cfg.stage5_auto_drop_items;
        prof.drop_speed_ms = cfg.stage5_drop_speed_ms.clamp(300, 60_000);
        prof.drop_item_ids = cfg.stage5_drop_item_ids.clone();
        prof.accessories.auto_drop_timed_disguise = cfg.drop_extra.stage5_auto_drop_timed_disguise;
    } else {
        let (en, spd, ids) = cfg.resolve_drop_settings(tab1_profiles);
        prof.auto_drop_items = en;
        prof.drop_speed_ms = spd;
        prof.drop_item_ids = ids;
        prof.accessories.auto_drop_timed_disguise = resolve_common_drop_timed_disguise(cfg, tab1_profiles);
    }

    // 4. Zero-Stamina Auto-Off
    prof.stop_on_zero_stamina = cfg.stage5_stop_on_zero_stamina;
}

/// SSOT builder for a borrowed Stage 5 `FarmProfile` WITHOUT mutating the account's persisted
/// `windt_stage_override` (preserves native Station 2/3/4 identity, ĐHVT & DT schedules!).
pub fn to_stage5_farm_profile(
    cfg: &WinDtConfig,
    tab1_profiles: &[FarmProfile],
    acc: Option<&Account>,
) -> FarmProfile {
    if let Some(a) = acc {
        let mut tmp = a.clone();
        tmp.windt_stage_override = "free_farm".into();
        tmp.done = false;
        tmp.target_task_override = 0;
        cfg.to_farm_profile_for_account(tab1_profiles, Some(&tmp))
    } else {
        let mut c = cfg.clone();
        c.target_stage = "free_farm".into();
        c.to_farm_profile_for_account(tab1_profiles, None)
    }
}

/// SSOT resolver for `auto_drop_timed_disguise` on Win DT common config (honoring `share_drop_with_tab1`).
pub fn resolve_common_drop_timed_disguise(cfg: &WinDtConfig, tab1_profiles: &[FarmProfile]) -> bool {
    if cfg.share_drop_with_tab1 {
        if let Some(src) = super::pick_shared_drop_source(tab1_profiles) {
            return src.accessories.auto_drop_timed_disguise;
        }
    }
    cfg.drop_extra.auto_drop_timed_disguise
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Account;

    #[test]
    fn stage5_overrides_isolate_charm_potential_drop_and_stamina() {
        let mut cfg = WinDtConfig::default();
        cfg.auto_buy_charm = false;
        cfg.charm_duration = "1h".into();
        cfg.stage5_charm_use_common = false;
        cfg.stage5_auto_buy_charm = true;
        cfg.stage5_charm_duration = "8h".into();
        cfg.stage5_charm_ids = vec![213, 214, 218];
        cfg.stage5_min_gem_keep = 5;
        cfg.stage5_auto_up_potential = true;
        cfg.stage5_potential_mode = "sd_first".into();
        cfg.stage5_target_hp = 0;
        cfg.stage5_target_ki = 0;
        cfg.stage5_target_sd = 4500;
        cfg.stage5_drop_use_common = false;
        cfg.stage5_auto_drop_items = true;
        cfg.stage5_drop_speed_ms = 650;
        cfg.stage5_drop_item_ids = vec![225, 226];
        cfg.stage5_stop_on_zero_stamina = true;
        let cfg = cfg.normalized();

        let mut acc = Account::default();
        acc.windt_stage_override = "free_farm".into();
        let prof = cfg.to_farm_profile_for_account(&[], Some(&acc));
        assert_eq!(prof.milestone_mode, "free_farm");
        assert!(prof.auto_buy_charm);
        assert_eq!(prof.charm_duration, "8h");
        assert_eq!(prof.charm_ids, vec![213, 214, 218]);
        assert_eq!(prof.min_gem_keep, 5);
        assert_eq!(prof.potential_mode, "sd_first");
        assert_eq!((prof.target_hp, prof.target_ki, prof.target_sd), (0, 0, 4500));
        assert!(prof.auto_drop_items);
        assert_eq!(prof.drop_speed_ms, 650);
        assert_eq!(prof.drop_item_ids, vec![225, 226]);
        assert!(prof.stop_on_zero_stamina);
    }

    #[test]
    fn stage5_auto_accept_from_s4_promotes_only_completed_s4_even_if_global_advance_off() {
        let mut cfg = WinDtConfig::default();
        cfg.auto_advance_stage = false;
        cfg.stage5_auto_accept_from_s4 = true;

        // Stage 4 account that finished NV #21.3 -> promoted to free_farm!
        let mut s4_done = Account::default();
        s4_done.windt_stage_override = "nv21_trung_uy".into();
        s4_done.reached_task = 21;
        s4_done.reached_task_index = 3;
        assert_eq!(
            cfg.try_advance_account_stage(&mut s4_done, true),
            Some(("nv21_trung_uy", "free_farm"))
        );
        assert_eq!(s4_done.windt_stage_override, "free_farm");
        assert!(!s4_done.done);

        // Stage 2 account finished -> stays on Stage 2 because global auto_advance_stage is OFF
        let mut s2_done = Account::default();
        s2_done.windt_stage_override = "nv20_15m".into();
        s2_done.reached_task = 20;
        s2_done.reached_power = 16_000_000;
        assert_eq!(cfg.try_advance_account_stage(&mut s2_done, true), None);
    }
}
