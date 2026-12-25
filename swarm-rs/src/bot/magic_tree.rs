//! Configurable Magic Tree (Cây Đậu Thần) upgrade helper (levels 2..=10, zero-gem invariant).
//! Kept in a separate module so `survival.rs` stays under the 800-line ceiling.

use crate::bot::profile::FarmProfile;
use crate::bot::survival::SurvivalEngine;
use crate::state::SessionState;
use crate::text::fold_vi;
use crate::world::xmap::Navigator;

/// Effective target level for Magic Tree upgrade:
/// - `pea_upgrade_target_level >= 2`: clamped to `2..=10`.
/// - Backward compatibility: if `pea_upgrade_target_level == 0` and legacy `auto_upgrade_pea_lv2 == true` -> `2`.
/// - Otherwise `0` (disabled).
pub fn effective_pea_upgrade_target_level(prof: &FarmProfile) -> i32 {
    if prof.pea_upgrade_target_level >= 2 {
        prof.pea_upgrade_target_level.clamp(2, 10)
    } else if prof.pea_upgrade_target_level == 0 && prof.auto_upgrade_pea_lv2 {
        2
    } else {
        0
    }
}

/// TeaMobi ground-truth gold threshold to upgrade from `cur_level` -> `cur_level + 1`.
/// Adds 10,000 gold buffer when saving gold to create a clan at NV#12.
pub fn min_gold_for_next_tree_level(cur_level: i32, reserve_gold_for_clan: bool) -> i64 {
    let base: i64 = match cur_level {
        1 => 5_000,
        2 => 10_000,
        3 => 100_000,
        4 => 1_000_000,
        5 => 10_000_000,
        6 => 20_000_000,
        7 => 50_000_000,
        8 => 100_000_000,
        9 => 300_000_000,
        _ => i64::MAX / 2,
    };
    if reserve_gold_for_clan {
        base.saturating_add(10_000)
    } else {
        base
    }
}

pub fn should_upgrade_pea_to_level(
    target_level: i32,
    tree_level: i32,
    is_update: bool,
    gold: i64,
    now_ms: i64,
    backoff_until_ms: i64,
    reserve_gold_for_clan: bool,
) -> bool {
    if target_level < 2 || tree_level < 1 || tree_level >= target_level || is_update {
        return false;
    }
    if now_ms < backoff_until_ms {
        return false;
    }
    gold >= min_gold_for_next_tree_level(tree_level, reserve_gold_for_clan)
}

pub fn upgrade_status_label(cur_level: i32, target_level: i32) -> &'static str {
    let next = (cur_level + 1).min(target_level);
    match next {
        2 => "Đang nâng Cây Đậu Thần lên Cấp 2...",
        3 => "Đang nâng Cây Đậu Thần lên Cấp 3...",
        4 => "Đang nâng Cây Đậu Thần lên Cấp 4...",
        5 => "Đang nâng Cây Đậu Thần lên Cấp 5...",
        6 => "Đang nâng Cây Đậu Thần lên Cấp 6...",
        7 => "Đang nâng Cây Đậu Thần lên Cấp 7...",
        8 => "Đang nâng Cây Đậu Thần lên Cấp 8...",
        9 => "Đang nâng Cây Đậu Thần lên Cấp 9...",
        10 => "Đang nâng Cây Đậu Thần lên Cấp 10...",
        _ => "Đang nâng Cây Đậu Thần...",
    }
}

pub fn is_safe_magic_tree_confirm_chat(chat: &str) -> bool {
    let f = fold_vi(chat);
    if f.is_empty() { return true; }
    if f.contains("ngoc") || f.contains("luong") || f.contains("nhanh") { return false; }
    f.contains("nangcap") || f.contains("caydau") || f.contains("dauthan")
}

pub fn pick_magic_tree_menu_option(
    options: &[String],
    want_harvest: bool,
    want_upgrade: bool,
    is_confirm_step: bool,
) -> Option<usize> {
    if !is_confirm_step && want_harvest {
        for (i, o) in options.iter().enumerate() {
            let f = fold_vi(o);
            if f.contains("ngoc") || f.contains("luong") || f.contains("nhanh") { continue; }
            if f.contains("thuhoach") { return Some(i); }
        }
    }
    if want_upgrade {
        for (i, o) in options.iter().enumerate() {
            let f = fold_vi(o);
            if f.is_empty() || f.contains("ngoc") || f.contains("luong") || f.contains("nhanh") { continue; }
            if is_confirm_step {
                if matches!(f.as_str(), "khong" | "huy" | "tuchoi" | "dong") || f.starts_with("khong") { continue; }
                if f.contains("dongy") || f.contains("xacnhan") || f.contains("nangcap")
                    || f == "ok" || f == "co" || f.starts_with("co ") { return Some(i); }
            } else if f.contains("nangcap") || f.contains("dongy") {
                return Some(i);
            }
        }
    }
    None
}

/// Proactively sends the character home to upgrade Magic Tree when gold >= next level threshold
/// and not blocked by active quests/boss/services. Bounded by 45s trip timeout + 5m backoff.
pub fn handle_proactive_pea_upgrade(
    surv: &mut SurvivalEngine,
    st: &SessionState,
    prof: &FarmProfile,
    nav: &mut Navigator,
    now_ms: i64,
) -> Option<&'static str> {
    let target_lvl = effective_pea_upgrade_target_level(prof);
    if target_lvl < 2 || st.task.task_id < 2 || st.is_die || st.hp <= 0 || now_ms < surv.pea_upgrade_backoff_until_ms {
        surv.pea_upgrade_travel_started_ms = 0;
        return None;
    }
    let home_map = st.gender as u16 + 21;
    if st.map_id == home_map {
        surv.pea_upgrade_travel_started_ms = 0;
        return None;
    }
    if surv.known_tree_updating && surv.known_tree_ready_at_ms > 0 && now_ms >= surv.known_tree_ready_at_ms {
        surv.known_tree_updating = false;
        surv.known_tree_ready_at_ms = 0;
        if surv.known_tree_level > 0 {
            surv.known_tree_level = surv.known_tree_level.saturating_add(1);
        }
    }
    let reserve_for_clan = !st.has_clan() && st.task.task_id >= 12 && prof.profile_clan_mode.starts_with("auto_create_");
    let cur_lvl = if surv.known_tree_level > 0 { surv.known_tree_level as i32 } else { 1 };
    let need_go = if surv.known_tree_level == 0 {
        st.xu >= min_gold_for_next_tree_level(1, reserve_for_clan)
    } else {
        should_upgrade_pea_to_level(
            target_lvl, cur_lvl, surv.known_tree_updating, st.xu, now_ms, surv.pea_upgrade_backoff_until_ms, reserve_for_clan,
        )
    };
    if !need_go {
        surv.pea_upgrade_travel_started_ms = 0;
        return None;
    }
    if surv.pea_upgrade_travel_started_ms == 0 {
        surv.pea_upgrade_travel_started_ms = now_ms;
    } else if now_ms - surv.pea_upgrade_travel_started_ms >= 45_000 {
        surv.pea_upgrade_travel_started_ms = 0;
        surv.pea_upgrade_backoff_until_ms = now_ms + 300_000;
        if nav.target_map == Some(home_map) { nav.cancel(); }
        return None;
    }
    if nav.target_map != Some(home_map) {
        nav.goto(home_map, st.map_id);
    }
    Some(upgrade_status_label(cur_lvl, target_lvl))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_level_backward_compat_and_bounds() {
        let mut p = FarmProfile::default();
        p.auto_upgrade_pea_lv2 = false;
        p.pea_upgrade_target_level = 0;
        assert_eq!(effective_pea_upgrade_target_level(&p), 0);

        p.auto_upgrade_pea_lv2 = true;
        p.pea_upgrade_target_level = 0;
        assert_eq!(effective_pea_upgrade_target_level(&p), 2);

        p.pea_upgrade_target_level = 5;
        assert_eq!(effective_pea_upgrade_target_level(&p), 5);

        p.pea_upgrade_target_level = 99;
        assert_eq!(effective_pea_upgrade_target_level(&p), 10);
    }

    #[test]
    fn upgrade_checks_level_gold_and_updating_guard() {
        assert!(should_upgrade_pea_to_level(4, 1, false, 5_000, 1000, 0, false));
        assert!(!should_upgrade_pea_to_level(4, 1, false, 14_999, 1000, 0, true));
        assert!(should_upgrade_pea_to_level(4, 1, false, 15_000, 1000, 0, true));
        assert!(should_upgrade_pea_to_level(4, 2, false, 10_000, 1000, 0, false));
        assert!(!should_upgrade_pea_to_level(4, 3, false, 99_999, 1000, 0, false));
        assert!(should_upgrade_pea_to_level(4, 3, false, 100_000, 1000, 0, false));
        assert!(!should_upgrade_pea_to_level(4, 4, false, 50_000_000, 1000, 0, false));
        assert!(!should_upgrade_pea_to_level(4, 2, true, 50_000_000, 1000, 0, false));
        assert!(!should_upgrade_pea_to_level(4, 2, false, 50_000_000, 1000, 5000, false));
    }
}
