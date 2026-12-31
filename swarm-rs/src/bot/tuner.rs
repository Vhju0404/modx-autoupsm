use std::collections::VecDeque;

use crate::bot::stats_combat::ShotOutcome;
use crate::state::MobState;

pub const INITIAL_EXTRA_MARGIN_MS: i64 = 24;
pub const MIN_EXTRA_MARGIN_MS: i64 = 6;
pub const MAX_EXTRA_MARGIN_MS: i64 = 260;
pub const INITIAL_SERVER_FLOOR_MS: i64 = 415;
pub const HARD_MIN_AUTO_CD_MS: i64 = 385;
pub const MAX_SERVER_FLOOR_MS: i64 = 560;
pub const MULTI_SKILL_COMBO_OVERLAP_MS: i64 = 210;
pub const HIT_CONFIRM_WINDOW_MS: i64 = 1_100;
pub const WALL_LOCK_DURATION_MS: i64 = 60_000;
const MAX_PENDING_SHOTS: usize = 16;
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

#[derive(Clone, Debug)]
struct PendingShot {
    sent_ms: i64,
    base_cd_ms: i64,
    eff_cd_ms: i64,
    used_floor: bool,
    mob_ids: Vec<u8>,
}

/// Adaptive AIMD Server-ACK Auto-Pacer with 16-slot FIFO pending queue (1-to-1 SSOT with `Mod PC v2.0.5`):
/// - Dynamic server floor (`415ms` initial, `385..560ms`) prevents fast skills like `Liên hoàn (330-350ms)`
///   from slamming into TeaMobi's server-side cooldown swallow trap (2-cycle ~720ms/kill).
/// - 60s CUBIC-style Wall Memory (`wall_floor_ms` / `wall_margin_ms`) remembers the exact rejected floor/margin
///   so AIMD hugs the server ceiling without ping-ponging into swallowed shots every 10s.
/// - 16-slot FIFO pending queue with `HIT_CONFIRM_WINDOW_MS = 1100ms` lets high-RTT residential SOCKS5 proxies
///   (`RTT 250-750ms > skill CD 520ms`) keep shots in flight without falsely scoring them as misses before reply!
#[derive(Clone, Debug)]
pub struct AutoPacer {
    pub extra_margin_ms: i64,
    pub dynamic_floor_ms: i64,
    wall_floor_ms: i64,
    wall_floor_until_ms: i64,
    wall_margin_ms: i64,
    wall_margin_until_ms: i64,
    pending: VecDeque<PendingShot>,
    last_seen_confirm_count: u64,
    last_sent_ms: i64,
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
    pub last_base_cd_ms: i64,
}

impl Default for AutoPacer {
    fn default() -> Self {
        Self {
            extra_margin_ms: INITIAL_EXTRA_MARGIN_MS,
            dynamic_floor_ms: INITIAL_SERVER_FLOOR_MS,
            wall_floor_ms: 0,
            wall_floor_until_ms: 0,
            wall_margin_ms: 0,
            wall_margin_until_ms: 0,
            pending: VecDeque::with_capacity(MAX_PENDING_SHOTS),
            last_seen_confirm_count: 0,
            last_sent_ms: 0,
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
            last_base_cd_ms: 0,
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

    /// Effective margin above the active skill's base cooldown (reflects `dynamic_floor_ms` when floor-bound).
    pub fn display_margin_ms(&self) -> i64 {
        if self.last_base_cd_ms > 0 && self.last_effective_cd_ms > self.last_base_cd_ms {
            self.last_effective_cd_ms - self.last_base_cd_ms
        } else {
            self.extra_margin_ms
        }
    }

    pub fn clear_pending_preserve_confirmed(&mut self, last_confirm_ms: i64) -> Option<ShotOutcome> {
        let mut last_hit = None;
        while let Some(prev) = self.pending.pop_front() {
            if last_confirm_ms >= prev.sent_ms {
                self.apply_hit(&prev, last_confirm_ms);
                last_hit = Some(ShotOutcome::Confirmed);
            }
        }
        last_hit
    }

    pub fn reset_miss_streak(&mut self) {
        self.miss_streak = 0;
    }

    pub fn on_zone_change(&mut self) {
        self.pending.clear();
        self.last_sent_ms = 0;
        self.clean_streak = 0;
        self.miss_streak = 0;
        self.recent_miss_mask = 0;
        self.recent_samples = 0;
        self.backoff_events = 0;
        if self.extra_margin_ms > 72 {
            self.extra_margin_ms = 56;
        }
        if self.dynamic_floor_ms > 450 {
            self.dynamic_floor_ms = 425;
        }
    }

    pub fn compute_cooldown_ms(&self, tpl_id: i8, skill_type: i8, base_cd_ms: i32) -> i64 {
        let cd = base_cd_ms.max(0) as i64;
        if skill_type >= 2 || matches!(tpl_id, 7 | 18 | 20 | 22 | 23) {
            return (cd + 500).max(500);
        }
        (cd + self.extra_margin_ms)
            .max(self.dynamic_floor_ms)
            .max(HARD_MIN_AUTO_CD_MS)
    }

    fn apply_hit(&mut self, prev: &PendingShot, now_ms: i64) {
        self.confirmed_hits += 1;
        self.clean_streak += 1;
        self.miss_streak = 0;
        self.recent_miss_mask = (self.recent_miss_mask << 1) & MISS_WINDOW_MASK;
        self.recent_samples = self.recent_samples.saturating_add(1).min(MISS_WINDOW_LEN);
        self.record_accuracy(true);
        if prev.used_floor {
            let min_floor = if self.wall_floor_ms > HARD_MIN_AUTO_CD_MS && now_ms < self.wall_floor_until_ms {
                self.wall_floor_ms
            } else {
                HARD_MIN_AUTO_CD_MS
            };
            if self.clean_streak >= 20 && self.dynamic_floor_ms > min_floor {
                self.clean_streak = 0;
                self.dynamic_floor_ms = (self.dynamic_floor_ms - 4).max(min_floor);
            }
            return;
        }
        let min_margin = if self.wall_margin_ms > MIN_EXTRA_MARGIN_MS && now_ms < self.wall_margin_until_ms {
            self.wall_margin_ms
        } else {
            MIN_EXTRA_MARGIN_MS
        };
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
        if self.clean_streak >= needed && self.extra_margin_ms > min_margin {
            self.clean_streak = 0;
            self.extra_margin_ms = (self.extra_margin_ms - step).max(min_margin);
            if self.backoff_events > 0 {
                self.backoff_events -= 1;
            }
        }
    }

    fn apply_miss(&mut self, prev: &PendingShot, now_ms: i64, in_warmup: bool) {
        self.missed_hits += 1;
        self.clean_streak = 0;
        self.miss_streak = self.miss_streak.saturating_add(1);
        self.recent_miss_mask = ((self.recent_miss_mask << 1) | 1) & MISS_WINDOW_MASK;
        self.recent_samples = self.recent_samples.saturating_add(1).min(MISS_WINDOW_LEN);
        self.record_accuracy(false);
        let window_misses = (self.recent_miss_mask & MISS_WINDOW_MASK).count_ones();
        let should_backoff = !in_warmup
            && (self.miss_streak >= 2 || (self.recent_samples >= 3 && window_misses >= 2));
        if !should_backoff {
            return;
        }
        self.backoff_events = self.backoff_events.saturating_add(1).min(3);
        self.miss_streak = 0;
        if prev.used_floor || (prev.eff_cd_ms > 0 && prev.eff_cd_ms <= self.dynamic_floor_ms + 4) {
            let rej_floor = if prev.eff_cd_ms > 0 { prev.eff_cd_ms } else { self.dynamic_floor_ms };
            self.wall_floor_ms = (rej_floor + 10).min(MAX_SERVER_FLOOR_MS);
            self.wall_floor_until_ms = now_ms + WALL_LOCK_DURATION_MS;
            self.dynamic_floor_ms = (self.dynamic_floor_ms + 10)
                .max(self.wall_floor_ms)
                .min(MAX_SERVER_FLOOR_MS);
        } else {
            let rej_margin = if prev.base_cd_ms > 0 && prev.eff_cd_ms >= prev.base_cd_ms {
                prev.eff_cd_ms - prev.base_cd_ms
            } else {
                self.extra_margin_ms
            };
            let step = if self.extra_margin_ms > 44 { 6 } else { 8 };
            self.wall_margin_ms = (rej_margin + 8).min(MAX_EXTRA_MARGIN_MS);
            self.wall_margin_until_ms = now_ms + WALL_LOCK_DURATION_MS;
            self.extra_margin_ms = (self.extra_margin_ms + step)
                .max(self.wall_margin_ms)
                .min(MAX_EXTRA_MARGIN_MS);
        }
    }

    /// Reconcile real server ACK counter (`st.hit_confirm_count`) against the 16-slot FIFO pending queue
    /// and expire only shots older than `HIT_CONFIRM_WINDOW_MS (1100ms)`. Safe for high-RTT proxies!
    pub fn sync_confirmations(
        &mut self,
        now_ms: i64,
        confirm_count: u64,
        last_confirm_ms: i64,
        mobs: &[MobState],
        in_warmup: bool,
    ) -> Vec<ShotOutcome> {
        let mut outcomes = Vec::new();
        if confirm_count < self.last_seen_confirm_count {
            self.last_seen_confirm_count = confirm_count;
        }
        let mut new_acks = confirm_count.saturating_sub(self.last_seen_confirm_count);
        self.last_seen_confirm_count = confirm_count;

        while new_acks > 0 {
            let Some(front) = self.pending.front() else {
                break;
            };
            if last_confirm_ms > 0 && front.sent_ms > last_confirm_ms {
                break;
            }
            let shot = self.pending.pop_front().unwrap();
            self.apply_hit(&shot, now_ms);
            outcomes.push(ShotOutcome::Confirmed);
            new_acks -= 1;
        }

        while let Some(front) = self.pending.front() {
            if now_ms - front.sent_ms < HIT_CONFIRM_WINDOW_MS {
                break;
            }
            let expired = self.pending.pop_front().unwrap();
            if !expired.mob_ids.is_empty() && are_all_targets_dead(mobs, &expired.mob_ids) {
                self.corpse_shots += 1;
                self.miss_streak = 0;
                outcomes.push(ShotOutcome::Corpse);
            } else {
                self.apply_miss(&expired, now_ms, in_warmup);
                outcomes.push(ShotOutcome::Unack);
            }
        }
        outcomes
    }

    /// Record a newly sent attack into the 16-slot FIFO queue (for live combat with `sync_confirmations`).
    #[allow(clippy::too_many_arguments)]
    pub fn record_attack_queued(
        &mut self,
        now_ms: i64,
        base_cd_ms: i32,
        effective_cd_ms: i64,
        mob_ids: Vec<u8>,
        mobs: &[MobState],
        in_warmup: bool,
    ) -> Option<ShotOutcome> {
        let mut overflow = None;
        if self.pending.len() >= MAX_PENDING_SHOTS {
            if let Some(old) = self.pending.pop_front() {
                if !old.mob_ids.is_empty() && are_all_targets_dead(mobs, &old.mob_ids) {
                    self.corpse_shots += 1;
                    overflow = Some(ShotOutcome::Corpse);
                } else {
                    self.apply_miss(&old, now_ms, in_warmup);
                    overflow = Some(ShotOutcome::Unack);
                }
            }
        }
        let base_cd = base_cd_ms.max(0) as i64;
        self.last_base_cd_ms = base_cd;
        self.last_effective_cd_ms = effective_cd_ms;
        let prev_gap_ms = if self.last_sent_ms > 0 { now_ms - self.last_sent_ms } else { 0 };
        self.last_sent_ms = now_ms;
        let switch_floor_bound = prev_gap_ms >= MULTI_SKILL_COMBO_OVERLAP_MS
            && prev_gap_ms <= self.dynamic_floor_ms + 16;
        let used_floor = switch_floor_bound
            || if base_cd > 0 {
                (base_cd + self.extra_margin_ms) < self.dynamic_floor_ms
                    || effective_cd_ms <= HARD_MIN_AUTO_CD_MS
            } else {
                effective_cd_ms > 0 && effective_cd_ms <= self.dynamic_floor_ms + 4
            };
        self.pending.push_back(PendingShot {
            sent_ms: now_ms,
            base_cd_ms: base_cd,
            eff_cd_ms: if switch_floor_bound { prev_gap_ms } else { effective_cd_ms },
            used_floor,
            mob_ids,
        });
        overflow
    }

    /// Legacy single-step API preserved for existing deterministic unit tests.
    pub fn on_attack_sent(
        &mut self,
        now_ms: i64,
        last_confirm_ms: i64,
        effective_cd_ms: i64,
        solo_zone: bool,
        in_warmup: bool,
        prev_targets_dead: bool,
    ) -> Option<ShotOutcome> {
        self.on_attack_sent_with_base(now_ms, last_confirm_ms, 0, effective_cd_ms, solo_zone, in_warmup, prev_targets_dead)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn on_attack_sent_with_base(
        &mut self,
        now_ms: i64,
        last_confirm_ms: i64,
        base_cd_ms: i32,
        effective_cd_ms: i64,
        solo_zone: bool,
        in_warmup: bool,
        prev_targets_dead: bool,
    ) -> Option<ShotOutcome> {
        let _ = solo_zone;
        let base_cd = base_cd_ms.max(0) as i64;
        self.last_base_cd_ms = base_cd;
        self.last_effective_cd_ms = effective_cd_ms;

        let prev_gap_ms = self.pending.back().map(|p| now_ms - p.sent_ms).unwrap_or(0);
        let mut settled = None;
        if let Some(prev) = self.pending.pop_front() {
            let gap = now_ms - prev.sent_ms;
            if gap >= MULTI_SKILL_COMBO_OVERLAP_MS {
                if last_confirm_ms >= prev.sent_ms {
                    self.apply_hit(&prev, now_ms);
                    settled = Some(ShotOutcome::Confirmed);
                } else if prev_targets_dead {
                    self.corpse_shots += 1;
                    self.miss_streak = 0;
                    settled = Some(ShotOutcome::Corpse);
                } else {
                    self.apply_miss(&prev, now_ms, in_warmup);
                    settled = Some(ShotOutcome::Unack);
                }
            } else if last_confirm_ms >= prev.sent_ms {
                self.apply_hit(&prev, now_ms);
                settled = Some(ShotOutcome::Confirmed);
            }
        }

        let switch_floor_bound = prev_gap_ms >= MULTI_SKILL_COMBO_OVERLAP_MS
            && prev_gap_ms <= self.dynamic_floor_ms + 16;
        let used_floor = switch_floor_bound
            || if base_cd > 0 {
                (base_cd + self.extra_margin_ms) < self.dynamic_floor_ms
                    || effective_cd_ms <= HARD_MIN_AUTO_CD_MS
            } else {
                effective_cd_ms > 0 && effective_cd_ms <= self.dynamic_floor_ms + 4
            };
        self.last_sent_ms = now_ms;
        self.pending.push_back(PendingShot {
            sent_ms: now_ms,
            base_cd_ms: base_cd,
            eff_cd_ms: if switch_floor_bound { prev_gap_ms } else { effective_cd_ms },
            used_floor,
            mob_ids: Vec::new(),
        });
        settled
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
        assert_eq!(p.compute_cooldown_ms(17, 1, 350), INITIAL_SERVER_FLOOR_MS);

        let mut now = 5_000i64;
        for _ in 0..9 {
            let eff = p.compute_cooldown_ms(0, 1, 600);
            p.on_attack_sent_with_base(now, now - 10, 600, eff, true, false, false);
            now += eff;
        }
        assert_eq!(p.confirmed_hits, 8);
        assert_eq!(p.extra_margin_ms, INITIAL_EXTRA_MARGIN_MS - 4);

        let before_mg = p.extra_margin_ms;
        let eff = p.compute_cooldown_ms(0, 1, 600);
        p.on_attack_sent_with_base(now, 0, 600, eff, true, false, true);
        assert_eq!(p.extra_margin_ms, before_mg);
        assert_eq!(p.corpse_shots, 1);
        assert_eq!(p.missed_hits, 0);
        now += eff;

        p.on_attack_sent_with_base(now, 0, 600, eff, true, false, false);
        assert_eq!(p.extra_margin_ms, before_mg);
        assert_eq!(p.missed_hits, 1);
        now += eff;

        p.on_attack_sent_with_base(now, 0, 600, eff, true, false, false);
        assert_eq!(p.extra_margin_ms, before_mg + 8);
        assert_eq!(p.missed_hits, 2);
    }

    #[test]
    fn cmd45_mob_dodge_counts_as_valid_server_ack_never_inflating_margin() {
        let mut st = SessionState::default();
        st.mobs.push(mk_mob(0, 1000, false));
        st.last_attack_sent_ms = 10_000;
        st.last_attack_mob_ids = vec![0];

        let mut payload = Vec::new();
        payload.push(0u8);
        payload.extend_from_slice(&1000i64.to_be_bytes());
        let pkt = Packet { cmd: 45, data: payload };
        let world = SharedWorld::load(Path::new("nonexistent"));
        let _ = handle_packet(&pkt, &mut st, &world, 10_090);
        assert_eq!(st.last_hit_confirm_ms, 10_090);
        assert_eq!(st.hit_confirm_count, 1);

        let mut p = AutoPacer::default();
        p.record_attack_queued(10_000, 600, 624, vec![0], &st.mobs, false);
        let mg_before = p.extra_margin_ms;
        let outs = p.sync_confirmations(10_100, st.hit_confirm_count, st.last_hit_confirm_ms, &st.mobs, false);
        assert_eq!(outs, vec![ShotOutcome::Confirmed]);
        assert_eq!(p.confirmed_hits, 1);
        assert_eq!(p.missed_hits, 0);
        assert_eq!(p.extra_margin_ms, mg_before);
    }

    #[test]
    fn high_rtt_650ms_residential_proxy_keeps_100pct_accuracy_without_bloating_cd() {
        // Real residential SOCKS5 proxy scenario: RTT = 650ms > Galick 524ms skill CD!
        // With 16-slot FIFO queue + 1100ms window, replies arriving at T+650ms match cleanly -> 100% acc, 0 false backoff!
        let mut p = AutoPacer::default();
        let mobs = vec![mk_mob(0, 10_000, false)];
        let mut pending_server_replies: VecDeque<i64> = VecDeque::new();
        let mut confirm_count = 0u64;
        let mut last_confirm_ms = 0i64;
        let mut next_shot_ms = 5_000i64;

        for now in (5_000..=35_000).step_by(20) {
            while let Some(&arrival) = pending_server_replies.front() {
                if arrival <= now {
                    pending_server_replies.pop_front();
                    confirm_count += 1;
                    last_confirm_ms = now;
                } else {
                    break;
                }
            }
            p.sync_confirmations(now, confirm_count, last_confirm_ms, &mobs, false);
            if now >= next_shot_ms {
                let eff = p.compute_cooldown_ms(4, 1, 500);
                p.record_attack_queued(now, 500, eff, vec![0], &mobs, false);
                pending_server_replies.push_back(now + 650); // 650ms proxy RTT!
                next_shot_ms = now + eff;
            }
        }
        assert_eq!(p.missed_hits, 0, "650ms proxy RTT must NEVER cause false misses");
        assert_eq!(p.accuracy_pct(), 100);
        assert!(p.extra_margin_ms <= 16, "margin must tighten smoothly under 650ms RTT, got {}ms", p.extra_margin_ms);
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
        let mut p = AutoPacer::default();
        let mut now = 5_000i64;
        for i in 1..=120u32 {
            let eff = p.compute_cooldown_ms(0, 1, 600);
            let is_corpse = i % 14 == 0;
            let is_blip = !is_corpse && i % 35 == 0;
            let confirm = if is_corpse || is_blip { 0 } else { now - 15 };
            p.on_attack_sent_with_base(now, confirm, 600, eff, true, false, is_corpse);
            now += eff;
        }
        assert!(p.extra_margin_ms <= 16, "margin should settle <=16ms, got {}ms", p.extra_margin_ms);
    }

    #[test]
    fn long_run_600_shots_under_6pct_blips_never_drifts_to_125ms() {
        let mut p = AutoPacer::default();
        let mut now = 5_000i64;
        for i in 1..=600u32 {
            let eff = p.compute_cooldown_ms(0, 1, 600);
            let is_blip = i % 17 == 0;
            let confirm = if is_blip { 0 } else { now - 15 };
            p.on_attack_sent_with_base(now, confirm, 600, eff, true, false, false);
            now += eff;
        }
        assert!(p.extra_margin_ms <= 28, "600-shot run must stay <=28ms, got {}ms", p.extra_margin_ms);
    }

    #[test]
    fn lien_hoan_350ms_converges_fast_on_strict_410ms_and_lagging_438ms_servers() {
        let mut p1 = AutoPacer::default();
        let mut now = 10_000i64;
        let mut last_srv_accept = 0i64;
        let mut last_confirm = 0i64;
        while now < 70_000 {
            let eff = p1.compute_cooldown_ms(17, 1, 350);
            p1.on_attack_sent_with_base(now, last_confirm, 350, eff, true, false, false);
            if last_srv_accept == 0 || now - last_srv_accept >= 410 {
                last_srv_accept = now;
                last_confirm = now + 35;
            }
            now += eff;
        }
        assert!(p1.confirmed_hits >= 135, "410ms server must land >=135 hits/min, got {}", p1.confirmed_hits);
        assert!(p1.accuracy_pct() >= 95, "410ms server accuracy must be >=95%, got {}%", p1.accuracy_pct());

        let mut p2 = AutoPacer::default();
        now = 10_000;
        last_srv_accept = 0;
        last_confirm = 0;
        while now < 70_000 {
            let eff = p2.compute_cooldown_ms(17, 1, 350);
            p2.on_attack_sent_with_base(now, last_confirm, 350, eff, true, false, false);
            if last_srv_accept == 0 || now - last_srv_accept >= 438 {
                last_srv_accept = now;
                last_confirm = now + 40;
            }
            now += eff;
        }
        assert!(p2.confirmed_hits >= 122, "438ms server must land >=122 hits/min, got {}", p2.confirmed_hits);
        assert!(p2.dynamic_floor_ms >= 438, "dynamic_floor_ms must climb above 438ms wall, got {}", p2.dynamic_floor_ms);
        assert!(p2.display_margin_ms() >= 88, "display_margin_ms must reflect floor delta (+88ms+), got {}", p2.display_margin_ms());
    }

    #[test]
    fn multi_skill_90ms_combo_overlap_never_triggers_false_miss_backoff() {
        let mut p = AutoPacer::default();
        let before_mg = p.extra_margin_ms;
        let eff1 = p.compute_cooldown_ms(0, 1, 500);
        p.on_attack_sent_with_base(5_000, 0, 500, eff1, true, false, false);
        let eff2 = p.compute_cooldown_ms(1, 1, 1000);
        let oc = p.on_attack_sent_with_base(5_090, 0, 1000, eff2, true, false, false);
        assert!(oc.is_none(), "< 210ms multi-skill overlap must NOT count as Unack miss");
        assert_eq!(p.missed_hits, 0);
        assert_eq!(p.extra_margin_ms, before_mg);
    }

    #[test]
    fn skill_switch_at_dynamic_floor_bumps_floor_not_margin_when_server_swallows() {
        let mut p = AutoPacer::default();
        let before_mg = p.extra_margin_ms;
        let eff1 = p.compute_cooldown_ms(4, 1, 500);
        p.on_attack_sent_with_base(5_000, 0, 500, eff1, true, false, false);
        let eff2 = p.compute_cooldown_ms(5, 1, 1000);
        p.on_attack_sent_with_base(5_415, 5_060, 1000, eff2, true, false, false);
        p.on_attack_sent_with_base(5_830, 5_060, 4, eff1, true, false, false);
        p.on_attack_sent_with_base(6_245, 5_060, 5, eff2, true, false, false);
        assert!(p.dynamic_floor_ms > INITIAL_SERVER_FLOOR_MS, "switch-floor swallow must adapt dynamic_floor_ms");
        assert_eq!(p.extra_margin_ms, before_mg, "switch-floor swallow must NOT inflate extra_margin_ms");
    }
}
