use serde::Serialize;

use crate::bot::stats_combat::{CombatAnalytics, MobTypeStatWire};

#[derive(Clone, Debug, Default, Serialize)]
pub struct TrainStatsWire {
    pub start_time_ms: i64,
    pub elapsed_sec: i64,
    pub gained_power: i64,
    pub power_per_min: f64,
    pub power_per_hour: f64,
    pub gained_potential: i64,
    pub potential_per_hour: f64,
    pub gained_gold: i64,
    pub gold_per_hour: f64,
    pub total_hits: i64,
    pub hits_per_min: f64,
    pub mobs_killed: i64,
    pub mobs_per_min: f64,
    pub mobs_per_hour: f64,
    pub hit_accuracy_pct: f64,
    pub effective_cd_ms: i64,
    pub extra_margin_ms: i64,
    pub deaths: i32,
    pub relogs: i32,
    pub items_picked: i64,
    pub shots_sent: i64,
    pub shots_per_min: f64,
    pub mob_touches: i64,
    pub touches_per_min: f64,
    pub mob_lasthits: i64,
    pub lasthits_per_min: f64,
    pub pet_touches: i64,
    pub pet_touches_per_min: f64,
    pub pet_lasthits: i64,
    pub pet_lasthits_per_min: f64,
    pub hits_per_mob: f64,
    pub shots_per_mob: f64,
    pub one_shot_kills: i64,
    pub one_shot_pct: f64,
    pub hit_not_dead_pct: f64,
    pub miss_pct: f64,
    pub corpse_shot_pct: f64,
    pub unack_pct: f64,
    pub recent_5m_mobs_per_min: f64,
    pub recent_5m_shots_per_min: f64,
    pub recent_5m_ack_pct: f64,
    pub mob_breakdown: Vec<MobTypeStatWire>,
}

/// Persistent session train tracker (survives map switches & reconnects; tracks both delta-accumulated
/// SM/TN/Gold so spending Tiềm Năng or buying gear never erases earned gains!).
#[derive(Clone, Debug, Default)]
pub struct TrainStatsTracker {
    pub initialized: bool,
    pub start_mono_ms: i64,
    pub start_unix_ms: i64,
    pub start_power: i64,
    pub start_potential: i64,
    pub start_gold: i64,
    pub last_power: i64,
    pub last_potential: i64,
    pub last_gold: i64,
    pub gained_power_accum: i64,
    pub gained_potential_accum: i64,
    pub gained_gold_accum: i64,
    pub total_hits: i64,
    pub mobs_killed: i64,
    pub hit_accuracy_pct: f64,
    pub effective_cd_ms: i64,
    pub extra_margin_ms: i64,
    pub deaths: i32,
    pub relogs: i32,
}

fn r1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

impl TrainStatsTracker {
    pub fn ensure_baseline(&mut self, now_ms: i64, power: i64, potential: i64, gold: i64) {
        if !self.initialized && power > 0 {
            self.reset(now_ms, power, potential, gold);
            return;
        }
        self.last_power = power;
        self.last_potential = potential;
        self.last_gold = gold;
    }

    pub fn reset(&mut self, now_ms: i64, power: i64, potential: i64, gold: i64) {
        let unix_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        self.initialized = true;
        self.start_mono_ms = now_ms;
        self.start_unix_ms = unix_ms;
        self.start_power = power;
        self.start_potential = potential;
        self.start_gold = gold;
        self.last_power = power;
        self.last_potential = potential;
        self.last_gold = gold;
        self.gained_power_accum = 0;
        self.gained_potential_accum = 0;
        self.gained_gold_accum = 0;
        self.total_hits = 0;
        self.mobs_killed = 0;
        self.hit_accuracy_pct = 100.0;
        self.effective_cd_ms = 0;
        self.extra_margin_ms = 0;
        self.deaths = 0;
        self.relogs = 0;
    }

    pub fn snapshot(&self, now_ms: i64, analytics: &CombatAnalytics) -> TrainStatsWire {
        if !self.initialized || self.start_mono_ms <= 0 {
            return TrainStatsWire::default();
        }
        let elapsed_ms = (now_ms - self.start_mono_ms).max(1000);
        let elapsed_sec = elapsed_ms / 1000;
        let mins = elapsed_ms as f64 / 60_000.0;
        let hours = elapsed_ms as f64 / 3_600_000.0;

        let gained_power = self.gained_power_accum.max((self.last_power - self.start_power).max(0));
        let gained_potential = self.gained_potential_accum.max((self.last_potential - self.start_potential).max(0));
        let gained_gold = self.gained_gold_accum.max((self.last_gold - self.start_gold).max(0));

        let mobs_killed = self.mobs_killed.max(analytics.mobs_killed as i64);
        let total_hits = self.total_hits.max(analytics.shots_sent as i64);
        let shots = analytics.shots_sent as i64;
        let shots_f = analytics.shots_sent.max(1) as f64;
        let last_f = analytics.mob_lasthits.max(1) as f64;
        let landed_hits = analytics.hit_not_dead.saturating_add(analytics.killing_hits) as f64;

        let (k5, s5, ack5) = analytics.recent_5m_rates(now_ms, elapsed_sec);

        let mut wire = TrainStatsWire {
            start_time_ms: self.start_unix_ms,
            elapsed_sec,
            gained_power,
            power_per_min: r1(gained_power as f64 / mins),
            power_per_hour: r1(gained_power as f64 / hours),
            gained_potential,
            potential_per_hour: r1(gained_potential as f64 / hours),
            gained_gold,
            gold_per_hour: r1(gained_gold as f64 / hours),
            total_hits,
            hits_per_min: r1(total_hits as f64 / mins),
            mobs_killed,
            mobs_per_min: r1(mobs_killed as f64 / mins),
            mobs_per_hour: r1(mobs_killed as f64 / hours),
            hit_accuracy_pct: self.hit_accuracy_pct,
            effective_cd_ms: self.effective_cd_ms,
            extra_margin_ms: self.extra_margin_ms,
            deaths: self.deaths,
            relogs: self.relogs,
            items_picked: analytics.items_picked as i64,
            shots_sent: shots,
            shots_per_min: r1(shots as f64 / mins),
            mob_touches: analytics.mob_touches as i64,
            touches_per_min: r1(analytics.mob_touches as f64 / mins),
            mob_lasthits: analytics.mob_lasthits as i64,
            lasthits_per_min: r1(analytics.mob_lasthits as f64 / mins),
            pet_touches: analytics.pet_touches as i64,
            pet_touches_per_min: r1(analytics.pet_touches as f64 / mins),
            pet_lasthits: analytics.pet_lasthits as i64,
            pet_lasthits_per_min: r1(analytics.pet_lasthits as f64 / mins),
            hits_per_mob: if analytics.mob_lasthits > 0 { r1(landed_hits / last_f) } else { 0.0 },
            shots_per_mob: if analytics.mob_lasthits > 0 { r1(shots as f64 / last_f) } else { 0.0 },
            one_shot_kills: analytics.one_shot_kills as i64,
            one_shot_pct: if analytics.mob_lasthits > 0 {
                r1((analytics.one_shot_kills as f64 * 100.0 / last_f).clamp(0.0, 100.0))
            } else {
                0.0
            },
            hit_not_dead_pct: 0.0,
            miss_pct: 0.0,
            corpse_shot_pct: 0.0,
            unack_pct: 0.0,
            recent_5m_mobs_per_min: k5,
            recent_5m_shots_per_min: s5,
            recent_5m_ack_pct: ack5,
            mob_breakdown: analytics.mob_breakdown(),
        };
        if analytics.shots_sent > 0 {
            wire.hit_not_dead_pct = r1((analytics.hit_not_dead as f64 * 100.0 / shots_f).clamp(0.0, 100.0));
            wire.miss_pct = r1((analytics.miss_hits as f64 * 100.0 / shots_f).clamp(0.0, 100.0));
            wire.corpse_shot_pct = r1((analytics.corpse_shots as f64 * 100.0 / shots_f).clamp(0.0, 100.0));
            wire.unack_pct = r1((analytics.unack_shots as f64 * 100.0 / shots_f).clamp(0.0, 100.0));
        }
        wire
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::stats_combat::ShotOutcome;

    #[test]
    fn stats_tracker_preserves_potential_and_gold_gains_when_spent() {
        let mut t = TrainStatsTracker::default();
        t.reset(1_000, 100_000, 50_000, 20_000);
        // Simulate earning +80k TN & +15k gold, then spending TN down to 10k and gold down to 5k!
        t.gained_power_accum = 80_000;
        t.gained_potential_accum = 80_000;
        t.gained_gold_accum = 15_000;
        t.ensure_baseline(61_000, 180_000, 10_000, 5_000);
        t.total_hits = 100;
        t.mobs_killed = 50;
        let mut a = CombatAnalytics::default();
        a.on_shot_sent(60_000);
        a.on_mob_die(0, 10, "Heo rừng", 1000, 1000, true, false, 60_100);
        a.on_shot_settled(ShotOutcome::Confirmed, 60_500);
        a.on_item_picked();

        let w = t.snapshot(61_000, &a);
        assert_eq!(w.gained_power, 80_000);
        assert_eq!(w.gained_potential, 80_000, "spending TN must never zero earned TN");
        assert_eq!(w.gained_gold, 15_000, "spending gold must never zero earned gold");
        assert!((w.mobs_per_min - 50.0).abs() < 0.1);
        assert_eq!(w.one_shot_kills, 1);
        assert_eq!(w.items_picked, 1);
    }
}
