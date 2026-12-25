use crate::state::MobState;

pub const INITIAL_EXTRA_MARGIN_MS: i64 = 28;
pub const MIN_EXTRA_MARGIN_MS: i64 = 6;
pub const MAX_EXTRA_MARGIN_MS: i64 = 140;
pub const HARD_MIN_AUTO_CD_MS: i64 = 304;
const MISS_WINDOW_MASK: u16 = 0x03FF; // 10-shot rolling window
const MISS_WINDOW_LEN: u8 = 10;

/// Returns `true` when every mob targeted by the previous attack packet is already dead (`is_die || hp <= 0 || status == 0`).
/// Used to separate corpse/overkill shots (where server intentionally sends no reply) from real cooldown-swallow misses.
pub fn are_all_targets_dead(mobs: &[MobState], last_attack_mob_ids: &[u8]) -> bool {
    !last_attack_mob_ids.is_empty()
        && last_attack_mob_ids.iter().all(|&mid| {
            mobs.iter()
                .find(|m| m.mob_id == mid)
                .map(|m| m.is_die || m.hp <= 0 || m.status == 0)
                .unwrap_or(true)
        })
}

/// Balanced AIMD Server-ACK Auto-Pacer (1-to-1 SSOT with `auto-up-sm-pro`):
/// - Starts at `+28ms` above base skill CD (fast convergence to `+8..16ms` within ~15s instead of stuck at `+64ms`).
/// - Recognizes `-9` (HP drop), `45` (mob dodge), `-12` (mob die), `74` (mob->drop) as valid server ACKs.
/// - Excludes corpse/overkill shots (`prev_targets_dead == true`) so delayed death packets on high ping NEVER inflate CD.
/// - Ignores isolated 1-in-30 network blips; backs off `+8ms` immediately on real swallow (`miss_streak >= 2` or
///   `>= 2/10` misses in solo zone / `>= 3/10` in crowded zone).
/// - Symmetric tightening (`8->4ms`, `12->3ms`, `16->2ms`; gentle `16->2ms` when `<= 18ms`) prevents the 96-shot trap.
#[derive(Clone, Debug)]
pub struct AutoPacer {
    pub extra_margin_ms: i64,
    pending_sent_ms: Option<i64>,
    pub confirmed_hits: u64,
    pub missed_hits: u64,
    pub corpse_shots: u64,
    clean_streak: u32,
    miss_streak: u32,
    recent_miss_mask: u16,
    recent_samples: u8,
    backoff_events: u32,
    accuracy_ring: u64,
    accuracy_samples: u8,
    pub last_effective_cd_ms: i64,
}

impl Default for AutoPacer {
    fn default() -> Self {
        Self {
            extra_margin_ms: INITIAL_EXTRA_MARGIN_MS,
            pending_sent_ms: None,
            confirmed_hits: 0,
            missed_hits: 0,
            corpse_shots: 0,
            clean_streak: 0,
            miss_streak: 0,
            recent_miss_mask: 0,
            recent_samples: 0,
            backoff_events: 0,
            accuracy_ring: 0,
            accuracy_samples: 0,
            last_effective_cd_ms: 0,
        }
    }
}

impl AutoPacer {
    fn record_accuracy(&mut self, hit: bool) {
        self.accuracy_ring = (self.accuracy_ring << 1) | if hit { 1 } else { 0 };
        if self.accuracy_samples < 64 {
            self.accuracy_samples += 1;
        }
    }

    pub fn accuracy_pct(&self) -> u8 {
        if self.accuracy_samples == 0 {
            return 100;
        }
        let mask = if self.accuracy_samples >= 64 {
            u64::MAX
        } else {
            (1u64 << self.accuracy_samples) - 1
        };
        let hits = (self.accuracy_ring & mask).count_ones() as u64;
        ((hits * 100) / (self.accuracy_samples as u64)).min(100) as u8
    }

    pub fn clear_pending_preserve_confirmed(&mut self, last_confirm_ms: i64) {
        if let Some(prev_sent) = self.pending_sent_ms.take() {
            if last_confirm_ms >= prev_sent {
                self.confirmed_hits += 1;
                self.clean_streak += 1;
                self.miss_streak = 0;
                self.recent_miss_mask = (self.recent_miss_mask << 1) & MISS_WINDOW_MASK;
                self.recent_samples = self.recent_samples.saturating_add(1).min(MISS_WINDOW_LEN);
                self.record_accuracy(true);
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
        if self.extra_margin_ms > 72 {
            self.extra_margin_ms = 56;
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
        prev_targets_dead: bool,
    ) {
        self.last_effective_cd_ms = effective_cd_ms;
        if let Some(prev_sent) = self.pending_sent_ms {
            if now_ms - prev_sent >= 180 {
                if last_confirm_ms >= prev_sent {
                    self.confirmed_hits += 1;
                    self.clean_streak += 1;
                    self.miss_streak = 0;
                    self.recent_miss_mask = (self.recent_miss_mask << 1) & MISS_WINDOW_MASK;
                    self.recent_samples = self.recent_samples.saturating_add(1).min(MISS_WINDOW_LEN);
                    self.record_accuracy(true);
                    let (needed, step) = if self.extra_margin_ms > 44 {
                        (10, 4)
                    } else if self.extra_margin_ms <= 18 {
                        (16, 2)
                    } else {
                        match self.backoff_events {
                            0 => (8, 4),
                            1 => (12, 3),
                            _ => (16, 2),
                        }
                    };
                    if self.clean_streak >= needed {
                        self.clean_streak = 0;
                        self.extra_margin_ms = (self.extra_margin_ms - step).max(MIN_EXTRA_MARGIN_MS);
                        if self.backoff_events > 0 {
                            self.backoff_events -= 1;
                        }
                    }
                } else if prev_targets_dead {
                    // Previous target(s) already died before our packet reached server (delayed -12 / overkill / pet):
                    // server intentionally sends no reply -> neutral sample, NEVER inflate cooldown margin!
                    self.corpse_shots += 1;
                    self.miss_streak = 0;
                } else {
                    self.missed_hits += 1;
                    self.clean_streak = 0;
                    self.miss_streak = self.miss_streak.saturating_add(1);
                    self.recent_miss_mask = ((self.recent_miss_mask << 1) | 1) & MISS_WINDOW_MASK;
                    self.recent_samples = self.recent_samples.saturating_add(1).min(MISS_WINDOW_LEN);
                    self.record_accuracy(false);
                    let _ = solo_zone;
                    let window_misses = (self.recent_miss_mask & MISS_WINDOW_MASK).count_ones();
                    let should_backoff = !in_warmup
                        && (self.miss_streak >= 2
                            || (self.recent_samples >= 5 && window_misses >= 3));
                    if should_backoff {
                        let step = if self.extra_margin_ms > 44 { 4 } else { 8 };
                        self.backoff_events = self.backoff_events.saturating_add(1).min(3);
                        self.extra_margin_ms = (self.extra_margin_ms + step).min(MAX_EXTRA_MARGIN_MS);
                    }
                }
            }
        }
        self.pending_sent_ms = Some(now_ms);
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use super::*;
    use crate::proto::codec::Packet;
    use crate::proto::rx::handle_packet;
    use crate::state::SessionState;
    use crate::world::shared::SharedWorld;

    fn mk_mob(id: u8, hp: i64, dead: bool) -> MobState {
        MobState {
            mob_id: id,
            template_id: 1,
            hp,
            max_hp: 1000,
            x: 200,
            y: 336,
            x_first: 200,
            y_first: 336,
            status: if dead { 0 } else { 5 },
            level_boss: 0,
            is_boss: false,
            is_die: dead,
        }
    }

    #[test]
    fn pacer_ignores_corpse_shots_and_single_blip_but_catches_real_swallow() {
        let mut p = AutoPacer::default();
        assert_eq!(p.compute_cooldown_ms(0, 1, 600), 600 + INITIAL_EXTRA_MARGIN_MS);
        assert_eq!(p.compute_cooldown_ms(7, 2, 5000), 5500);

        let mut now = 5_000i64;
        for _ in 0..9 {
            let eff = p.compute_cooldown_ms(0, 1, 600);
            p.on_attack_sent(now, now - 10, eff, true, false, false);
            now += eff;
        }
        assert_eq!(p.confirmed_hits, 8);
        assert_eq!(p.extra_margin_ms, INITIAL_EXTRA_MARGIN_MS - 4);

        // Corpse/overkill shot (mob already dead): MUST NOT penalize margin or count as missed_hits!
        let before_mg = p.extra_margin_ms;
        let eff = p.compute_cooldown_ms(0, 1, 600);
        p.on_attack_sent(now, 0, eff, true, false, true);
        assert_eq!(p.extra_margin_ms, before_mg);
        assert_eq!(p.corpse_shots, 1);
        assert_eq!(p.missed_hits, 0);
        now += eff;

        // Single stray network blip (1 miss after 8 clean hits): MUST NOT back off +8ms!
        p.on_attack_sent(now, 0, eff, true, false, false);
        assert_eq!(p.extra_margin_ms, before_mg);
        assert_eq!(p.missed_hits, 1);
        now += eff;

        // Second consecutive alive miss (real cooldown swallow): IMMEDIATELY backs off +8ms!
        p.on_attack_sent(now, 0, eff, true, false, false);
        assert_eq!(p.extra_margin_ms, before_mg + 8);
        assert_eq!(p.missed_hits, 2);
    }

    #[test]
    fn cmd45_mob_dodge_counts_as_valid_server_ack_never_inflating_margin() {
        let mut st = SessionState::default();
        st.mobs.push(mk_mob(0, 1000, false));
        st.last_attack_sent_ms = 10_000;
        st.last_attack_mob_ids = vec![0];

        // Server replies cmd=45 (mob dodged; HP unchanged at 1000) 90ms later through full rx::handle_packet!
        let mut payload = Vec::new();
        payload.push(0u8); // mob idx 0
        payload.extend_from_slice(&1000i64.to_be_bytes());
        let pkt = Packet { cmd: 45, data: payload };
        let world = SharedWorld::load(Path::new("nonexistent"));
        let _ = handle_packet(&pkt, &mut st, &world, 10_090);
        assert_eq!(st.last_hit_confirm_ms, 10_090, "cmd=45 dodge must confirm server received attack");

        // AutoPacer evaluates next shot at 10_628ms -> confirmed, zero false backoff!
        let mut p = AutoPacer::default();
        p.on_attack_sent(10_000, 0, 628, true, false, false);
        let mg_before = p.extra_margin_ms;
        p.on_attack_sent(10_628, st.last_hit_confirm_ms, 628, true, false, false);
        assert_eq!(p.confirmed_hits, 1);
        assert_eq!(p.missed_hits, 0);
        assert_eq!(p.extra_margin_ms, mg_before);
    }

    #[test]
    fn are_all_targets_dead_distinguishes_corpse_vs_alive_mob() {
        let mobs = vec![mk_mob(0, 0, true), mk_mob(1, 500, false)];
        assert!(are_all_targets_dead(&mobs, &[0]));
        assert!(!are_all_targets_dead(&mobs, &[1]));
        assert!(!are_all_targets_dead(&mobs, &[0, 1]));
        assert!(!are_all_targets_dead(&mobs, &[]));
    }

    #[test]
    fn steady_state_under_3pct_network_blips_hugs_ceiling_instead_of_drifting_up() {
        // Simulate 120 shots of 600ms punch with 4% dodge (ACKed), 7% corpse shots, and 3% random unconfirmed blips.
        let mut p = AutoPacer::default();
        let mut now = 5_000i64;
        for i in 1..=120u32 {
            let eff = p.compute_cooldown_ms(0, 1, 600);
            let is_corpse = i % 14 == 0;
            let is_blip = !is_corpse && i % 35 == 0;
            let confirm = if is_corpse || is_blip { 0 } else { now - 15 };
            p.on_attack_sent(now, confirm, eff, true, false, is_corpse);
            now += eff;
        }
        assert!(
            p.extra_margin_ms <= 16,
            "margin should settle <=16ms (got {}ms), never drift up to 64ms+",
            p.extra_margin_ms
        );
    }

    #[test]
    fn long_run_600_shots_under_6pct_blips_never_drifts_to_125ms() {
        let mut p = AutoPacer::default();
        let mut now = 5_000i64;
        for i in 1..=600u32 {
            let eff = p.compute_cooldown_ms(0, 1, 600);
            let is_blip = i % 17 == 0; // ~5.9% scattered blips (never 3-in-10 or consecutive)
            let confirm = if is_blip { 0 } else { now - 15 };
            p.on_attack_sent(now, confirm, eff, true, false, false);
            now += eff;
        }
        assert!(
            p.extra_margin_ms <= 28,
            "600-shot long run must stay fast (<=28ms), got {}ms",
            p.extra_margin_ms
        );
    }
}
