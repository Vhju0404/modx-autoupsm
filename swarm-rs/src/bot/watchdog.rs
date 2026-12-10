use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitWatchdogAction {
    None,
    ResyncMove,
    SkipMob,
    SwitchZone,
}

/// Rust port of `UpSmHitWatchdog`: breaks 0-EXP punching-air loops in ~3-8s instead of 105s.
#[derive(Default)]
pub struct HitWatchdog {
    blacklist_until: HashMap<u8, i64>,
    tracked_mob_id: Option<u8>,
    tracked_mob_hp: i64,
    tracked_power: i64,
    whiff_hits: u32,
    consecutive_skips: u32,
    pub blacklist_count: u64,
    last_map_id: u16,
    last_zone_id: i8,
}

impl HitWatchdog {
    pub const RESYNC_WHIFF: u32 = 6;
    pub const SKIP_WHIFF: u32 = 12;
    pub const BLACKLIST_MS: i64 = 20_000;
    pub const SWITCH_ZONE_SKIPS: u32 = 2;

    pub fn whiff_hits(&self) -> u32 {
        self.whiff_hits
    }

    pub fn reset(&mut self) {
        self.blacklist_until.clear();
        self.tracked_mob_id = None;
        self.tracked_mob_hp = -1;
        self.tracked_power = -1;
        self.whiff_hits = 0;
        self.consecutive_skips = 0;
    }

    pub fn sync_location(&mut self, map_id: u16, zone_id: i8) {
        if map_id != self.last_map_id || zone_id != self.last_zone_id {
            self.last_map_id = map_id;
            self.last_zone_id = zone_id;
            self.reset();
        }
    }

    pub fn blacklist_mob(&mut self, mob_id: u8, now_ms: i64, duration_ms: i64) {
        self.blacklist_until.insert(mob_id, now_ms + duration_ms.max(2_000));
        self.blacklist_count = self.blacklist_count.saturating_add(1);
        if self.tracked_mob_id == Some(mob_id) {
            self.tracked_mob_id = None;
            self.whiff_hits = 0;
        }
    }

    pub fn is_blacklisted(&mut self, mob_id: u8, now_ms: i64) -> bool {
        if let Some(&until) = self.blacklist_until.get(&mob_id) {
            if now_ms >= until {
                self.blacklist_until.remove(&mob_id);
                return false;
            }
            return true;
        }
        false
    }

    pub fn record_attack(&mut self, mob_id: u8, mob_hp: i64, char_power: i64, now_ms: i64) -> HitWatchdogAction {
        if self.tracked_mob_id != Some(mob_id) {
            self.tracked_mob_id = Some(mob_id);
            self.tracked_mob_hp = mob_hp;
            self.tracked_power = char_power;
            self.whiff_hits = 0;
            return HitWatchdogAction::None;
        }
        if (self.tracked_mob_hp > 0 && mob_hp < self.tracked_mob_hp)
            || (self.tracked_power >= 0 && char_power > self.tracked_power)
        {
            self.tracked_mob_hp = mob_hp;
            self.tracked_power = char_power;
            self.whiff_hits = 0;
            self.consecutive_skips = 0;
            return HitWatchdogAction::None;
        }
        self.tracked_mob_hp = mob_hp;
        self.tracked_power = char_power;
        self.whiff_hits += 1;

        if self.whiff_hits == Self::RESYNC_WHIFF {
            return HitWatchdogAction::ResyncMove;
        }
        if self.whiff_hits >= Self::SKIP_WHIFF {
            self.blacklist_until.insert(mob_id, now_ms + Self::BLACKLIST_MS);
            self.blacklist_count = self.blacklist_count.saturating_add(1);
            self.tracked_mob_id = None;
            self.whiff_hits = 0;
            self.consecutive_skips += 1;
            if self.consecutive_skips >= Self::SWITCH_ZONE_SKIPS {
                self.consecutive_skips = 0;
                return HitWatchdogAction::SwitchZone;
            }
            return HitWatchdogAction::SkipMob;
        }
        HitWatchdogAction::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resync_then_skip_then_switch_zone() {
        let mut wd = HitWatchdog::default();
        wd.sync_location(2, 8);
        let mut a6 = HitWatchdogAction::None;
        let mut a12 = HitWatchdogAction::None;
        for i in 0..13 {
            let a = wd.record_attack(7, 2000, 35020, 1000 + i * 500);
            if i == 6 { a6 = a; }
            if i == 12 { a12 = a; }
        }
        assert_eq!(a6, HitWatchdogAction::ResyncMove);
        assert_eq!(a12, HitWatchdogAction::SkipMob);
        assert!(wd.is_blacklisted(7, 8000));
        assert!(!wd.is_blacklisted(7, 30000));

        let mut last = HitWatchdogAction::None;
        for i in 0..13 {
            last = wd.record_attack(9, 2000, 35020, 8000 + i * 500);
        }
        assert_eq!(last, HitWatchdogAction::SwitchZone);
    }
}
