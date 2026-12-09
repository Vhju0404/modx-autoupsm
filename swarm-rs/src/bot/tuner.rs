pub const INITIAL_EXTRA_MARGIN_MS: i64 = 64;
pub const MIN_EXTRA_MARGIN_MS: i64 = 4;
pub const MAX_EXTRA_MARGIN_MS: i64 = 140;
pub const HARD_MIN_AUTO_CD_MS: i64 = 304;

/// AIMD Server-ACK Auto-Pacer (ported 1-to-1 from auto-up-sm-pro):
/// - Starts at +64ms margin above skill base CD so initial hits are never eaten by server.
/// - Tightens smoothly (-5/-3/-2ms) after clean server-confirmed hit streaks (8/14/24 hits).
/// - Backs off +8ms on real server-missed hits (ignores 1 isolated KS miss when zone has other players).
/// - Preserves learned margin across zone switches and skips penalties during 2s map-entry warmup.
#[derive(Clone, Debug)]
pub struct AutoPacer {
    pub extra_margin_ms: i64,
    pending_sent_ms: Option<i64>,
    pub confirmed_hits: u64,
    pub missed_hits: u64,
    clean_streak: u32,
    miss_streak: u32,
    recent_miss_mask: u8,
    recent_samples: u8,
    backoff_events: u32,
    pub last_effective_cd_ms: i64,
}

impl Default for AutoPacer {
    fn default() -> Self {
        Self {
            extra_margin_ms: INITIAL_EXTRA_MARGIN_MS,
            pending_sent_ms: None,
            confirmed_hits: 0,
            missed_hits: 0,
            clean_streak: 0,
            miss_streak: 0,
            recent_miss_mask: 0,
            recent_samples: 0,
            backoff_events: 0,
            last_effective_cd_ms: 0,
        }
    }
}

impl AutoPacer {
    pub fn clear_pending_preserve_confirmed(&mut self, last_confirm_ms: i64) {
        if let Some(prev_sent) = self.pending_sent_ms.take() {
            if last_confirm_ms >= prev_sent {
                self.confirmed_hits += 1;
                self.clean_streak += 1;
                self.miss_streak = 0;
                self.recent_miss_mask <<= 1;
                self.recent_samples = self.recent_samples.saturating_add(1).min(8);
            }
        }
    }

    pub fn reset_miss_streak(&mut self) {
        self.miss_streak = 0;
    }

    pub fn on_zone_change(&mut self) {
        self.pending_sent_ms = None;
        self.clean_streak = 0;
        self.miss_streak = 0;
        self.recent_miss_mask = 0;
        self.recent_samples = 0;
        self.backoff_events = 0;
        if self.extra_margin_ms > 100 {
            self.extra_margin_ms = 96;
        }
    }

    pub fn compute_cooldown_ms(&self, tpl_id: i8, skill_type: i8, base_cd_ms: i32) -> i64 {
        let cd = base_cd_ms.max(0) as i64;
        if skill_type >= 2 || matches!(tpl_id, 7 | 18 | 20 | 22 | 23) {
            return (cd + 500).max(500);
        }
        (cd + self.extra_margin_ms).max(HARD_MIN_AUTO_CD_MS)
    }

    pub fn on_attack_sent(
        &mut self,
        now_ms: i64,
        last_confirm_ms: i64,
        effective_cd_ms: i64,
        solo_zone: bool,
        in_warmup: bool,
    ) {
        self.last_effective_cd_ms = effective_cd_ms;
        if let Some(prev_sent) = self.pending_sent_ms {
            if now_ms - prev_sent >= 180 {
                if last_confirm_ms >= prev_sent {
                    self.confirmed_hits += 1;
                    self.clean_streak += 1;
                    self.miss_streak = 0;
                    self.recent_miss_mask <<= 1;
                    self.recent_samples = self.recent_samples.saturating_add(1).min(8);
                    let (needed, step) = match self.backoff_events {
                        0 => (8, 5),
                        1 => (14, 3),
                        _ => (24, 2),
                    };
                    if self.clean_streak >= needed {
                        self.clean_streak = 0;
                        self.extra_margin_ms = (self.extra_margin_ms - step).max(MIN_EXTRA_MARGIN_MS);
                        if self.backoff_events > 0 {
                            self.backoff_events -= 1;
                        }
                    }
                } else {
                    self.missed_hits += 1;
                    self.clean_streak = 0;
                    self.miss_streak = self.miss_streak.saturating_add(1);
                    self.recent_miss_mask = (self.recent_miss_mask << 1) | 1;
                    self.recent_samples = self.recent_samples.saturating_add(1).min(8);
                    let window_misses = self.recent_miss_mask.count_ones();
                    let should_backoff = !in_warmup
                        && (solo_zone || self.miss_streak >= 2 || (self.recent_samples >= 4 && window_misses >= 2));
                    if should_backoff {
                        self.backoff_events = self.backoff_events.saturating_add(1).min(3);
                        self.extra_margin_ms = (self.extra_margin_ms + 8).min(MAX_EXTRA_MARGIN_MS);
                    }
                }
            }
        }
        self.pending_sent_ms = Some(now_ms);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pacer_tightens_on_clean_streak_and_backs_off_on_server_eaten_hits() {
        let mut p = AutoPacer::default();
        assert_eq!(p.compute_cooldown_ms(0, 1, 300), 364);
        assert_eq!(p.compute_cooldown_ms(7, 2, 5000), 5500);

        let mut now = 5_000i64;
        for _ in 0..9 {
            let eff = p.compute_cooldown_ms(17, 1, 330);
            p.on_attack_sent(now, now - 10, eff, true, false);
            now += eff;
        }
        assert_eq!(p.confirmed_hits, 8);
        assert_eq!(p.extra_margin_ms, INITIAL_EXTRA_MARGIN_MS - 5);

        // Solo unconfirmed hit immediately backs off +8ms
        let eff = p.compute_cooldown_ms(17, 1, 330);
        p.on_attack_sent(now, 0, eff, true, false);
        assert_eq!(p.extra_margin_ms, INITIAL_EXTRA_MARGIN_MS + 3);

        // Preserve confirmed hit across move/wait
        p.clear_pending_preserve_confirmed(now + 25);
        assert_eq!(p.confirmed_hits, 9);
    }
}
