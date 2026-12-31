use std::collections::HashMap;

use serde::Serialize;

pub const RECENT_5M_BUCKETS: usize = 30;
pub const RECENT_BUCKET_MS: i64 = 10_000;
const MAX_MOB_SLOTS: usize = 64;
const MAX_MOB_TYPE_ENTRIES: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShotOutcome {
    Confirmed,
    Corpse,
    Unack,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct MobTypeStatWire {
    pub template_id: i16,
    pub name: String,
    pub touches: i64,
    pub lasthits: i64,
    pub hits_per_mob: f64,
}

#[derive(Clone, Copy, Debug, Default)]
struct MobLifeSlot {
    touched_by_me: bool,
    touched_by_pet: bool,
    last_1hp_hit_ms: i64,
}

#[derive(Clone, Copy, Debug, Default)]
struct Bucket10s {
    bucket_id: i64,
    kills: u32,
    shots_sent: u32,
    settled: u32,
    ack: u32,
}

#[derive(Clone, Debug, Default)]
struct MobTypeAccum {
    name: String,
    touches: i64,
    lasthits: i64,
    hits_landed: i64,
}

/// Server-authoritative combat & loot analytics (SSOT for Tab "Thông Tin Úp").
/// Strictly bounded memory: fixed 64 mob slots, 30x10s rolling ring (5 minutes), <=32 mob templates.
#[derive(Clone, Debug)]
pub struct CombatAnalytics {
    pub shots_sent: u64,
    pub mob_touches: u64,
    pub mob_lasthits: u64,
    pub mobs_killed: u64,
    pub pet_touches: u64,
    pub pet_lasthits: u64,
    pub one_shot_kills: u64,
    pub hit_not_dead: u64,
    pub killing_hits: u64,
    pub miss_hits: u64,
    pub corpse_shots: u64,
    pub unack_shots: u64,
    pub items_picked: u64,
    pub last_pet_attack_ms: i64,
    pub last_pet_attack_mob_ids: Vec<u8>,
    life: [MobLifeSlot; MAX_MOB_SLOTS],
    ring: [Bucket10s; RECENT_5M_BUCKETS],
    mob_types: HashMap<i16, MobTypeAccum>,
}

impl Default for CombatAnalytics {
    fn default() -> Self {
        Self {
            shots_sent: 0,
            mob_touches: 0,
            mob_lasthits: 0,
            mobs_killed: 0,
            pet_touches: 0,
            pet_lasthits: 0,
            one_shot_kills: 0,
            hit_not_dead: 0,
            killing_hits: 0,
            miss_hits: 0,
            corpse_shots: 0,
            unack_shots: 0,
            items_picked: 0,
            last_pet_attack_ms: 0,
            last_pet_attack_mob_ids: Vec::new(),
            life: [MobLifeSlot::default(); MAX_MOB_SLOTS],
            ring: [Bucket10s::default(); RECENT_5M_BUCKETS],
            mob_types: HashMap::new(),
        }
    }
}

impl CombatAnalytics {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn clear_map_life(&mut self) {
        self.life = [MobLifeSlot::default(); MAX_MOB_SLOTS];
        self.last_pet_attack_ms = 0;
        self.last_pet_attack_mob_ids.clear();
    }

    fn bucket_mut(&mut self, now_ms: i64) -> &mut Bucket10s {
        let bid = (now_ms.max(0) / RECENT_BUCKET_MS) + 1;
        let idx = (bid as usize) % RECENT_5M_BUCKETS;
        let slot = &mut self.ring[idx];
        if slot.bucket_id != bid {
            *slot = Bucket10s { bucket_id: bid, ..Default::default() };
        }
        slot
    }

    fn mob_entry_mut(&mut self, tpl_id: i16, tpl_name: &str) -> Option<&mut MobTypeAccum> {
        if !self.mob_types.contains_key(&tpl_id) && self.mob_types.len() >= MAX_MOB_TYPE_ENTRIES {
            return None;
        }
        let ent = self.mob_types.entry(tpl_id).or_insert_with(|| MobTypeAccum {
            name: if tpl_name.is_empty() {
                format!("Quái #{}", tpl_id)
            } else {
                tpl_name.to_string()
            },
            ..Default::default()
        });
        if !tpl_name.is_empty() && ent.name.starts_with("Quái #") {
            ent.name = tpl_name.to_string();
        }
        Some(ent)
    }

    pub fn on_shot_sent(&mut self, now_ms: i64) {
        self.shots_sent = self.shots_sent.saturating_add(1);
        let b = self.bucket_mut(now_ms);
        b.shots_sent = b.shots_sent.saturating_add(1);
    }

    pub fn on_shot_settled(&mut self, outcome: ShotOutcome, now_ms: i64) {
        match outcome {
            ShotOutcome::Confirmed => {
                let b = self.bucket_mut(now_ms);
                b.settled = b.settled.saturating_add(1);
                b.ack = b.ack.saturating_add(1);
            }
            ShotOutcome::Corpse => {
                self.corpse_shots = self.corpse_shots.saturating_add(1);
                let b = self.bucket_mut(now_ms);
                b.settled = b.settled.saturating_add(1);
            }
            ShotOutcome::Unack => {
                self.unack_shots = self.unack_shots.saturating_add(1);
                let b = self.bucket_mut(now_ms);
                b.settled = b.settled.saturating_add(1);
            }
        }
    }

    pub fn on_pet_attack(&mut self, mob_ids: Vec<u8>, now_ms: i64) {
        if !mob_ids.is_empty() {
            self.last_pet_attack_ms = now_ms;
            self.last_pet_attack_mob_ids = mob_ids;
        }
    }

    pub fn is_recent_pet_target(&self, mob_id: u8, now_ms: i64) -> bool {
        self.last_pet_attack_ms > 0
            && now_ms - self.last_pet_attack_ms <= 850
            && self.last_pet_attack_mob_ids.contains(&mob_id)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn on_mob_hit(
        &mut self,
        mob_id: u8,
        tpl_id: i16,
        tpl_name: &str,
        dmg: i64,
        is_mine: bool,
        is_pet: bool,
    ) {
        let idx = mob_id as usize;
        if is_mine {
            if dmg == 0 {
                self.miss_hits = self.miss_hits.saturating_add(1);
                return;
            }
            if dmg < 0 {
                return;
            }
            self.hit_not_dead = self.hit_not_dead.saturating_add(1);
            let first_touch = if idx < MAX_MOB_SLOTS {
                let s = &mut self.life[idx];
                if !s.touched_by_me {
                    s.touched_by_me = true;
                    true
                } else {
                    false
                }
            } else {
                false
            };
            if first_touch {
                self.mob_touches = self.mob_touches.saturating_add(1);
            }
            if let Some(ent) = self.mob_entry_mut(tpl_id, tpl_name) {
                if first_touch {
                    ent.touches += 1;
                }
                ent.hits_landed += 1;
            }
        } else if is_pet && dmg > 0 && idx < MAX_MOB_SLOTS {
            let s = &mut self.life[idx];
            if !s.touched_by_pet {
                s.touched_by_pet = true;
                self.pet_touches = self.pet_touches.saturating_add(1);
            }
        }
    }

    pub fn note_mob_dropped_to_1hp(&mut self, mob_id: u8, now_ms: i64) {
        let idx = mob_id as usize;
        if idx < MAX_MOB_SLOTS {
            self.life[idx].last_1hp_hit_ms = now_ms;
        }
    }

    pub fn is_1hp_followup_echo(&self, mob_id: u8, hp: i64, prev_hp: i64, now_ms: i64) -> bool {
        let idx = mob_id as usize;
        if hp != 1 || prev_hp != 1 || idx >= MAX_MOB_SLOTS {
            return false;
        }
        let t = self.life[idx].last_1hp_hit_ms;
        t > 0 && now_ms >= t && now_ms - t <= 650
    }

    pub fn on_mob_miss(&mut self, is_mine: bool) {
        if is_mine {
            self.miss_hits = self.miss_hits.saturating_add(1);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn on_mob_die(
        &mut self,
        mob_id: u8,
        tpl_id: i16,
        tpl_name: &str,
        prev_hp: i64,
        max_hp: i64,
        is_mine: bool,
        is_pet: bool,
        now_ms: i64,
    ) -> bool {
        let idx = mob_id as usize;
        let slot = if idx < MAX_MOB_SLOTS {
            std::mem::take(&mut self.life[idx])
        } else {
            MobLifeSlot::default()
        };

        if is_mine {
            let first_touch = !slot.touched_by_me;
            if first_touch {
                self.mob_touches = self.mob_touches.saturating_add(1);
            }
            let one_shot = first_touch && max_hp > 0 && prev_hp >= max_hp;
            if one_shot {
                self.one_shot_kills = self.one_shot_kills.saturating_add(1);
            }
            self.mob_lasthits = self.mob_lasthits.saturating_add(1);
            self.killing_hits = self.killing_hits.saturating_add(1);
            self.mobs_killed = self.mobs_killed.saturating_add(1);
            if let Some(ent) = self.mob_entry_mut(tpl_id, tpl_name) {
                if first_touch {
                    ent.touches += 1;
                }
                ent.lasthits += 1;
                ent.hits_landed += 1;
            }
            let b = self.bucket_mut(now_ms);
            b.kills = b.kills.saturating_add(1);
            true
        } else if is_pet {
            if !slot.touched_by_pet {
                self.pet_touches = self.pet_touches.saturating_add(1);
            }
            self.pet_lasthits = self.pet_lasthits.saturating_add(1);
            if slot.touched_by_me {
                self.mobs_killed = self.mobs_killed.saturating_add(1);
                let b = self.bucket_mut(now_ms);
                b.kills = b.kills.saturating_add(1);
                true
            } else {
                false
            }
        } else if slot.touched_by_me {
            self.mobs_killed = self.mobs_killed.saturating_add(1);
            let b = self.bucket_mut(now_ms);
            b.kills = b.kills.saturating_add(1);
            true
        } else {
            false
        }
    }

    pub fn on_mob_respawn(&mut self, mob_id: u8) {
        let idx = mob_id as usize;
        if idx < MAX_MOB_SLOTS {
            self.life[idx] = MobLifeSlot::default();
        }
    }

    pub fn on_item_picked(&mut self) {
        self.items_picked = self.items_picked.saturating_add(1);
    }

    pub fn recent_5m_rates(&self, now_ms: i64, elapsed_sec: i64) -> (f64, f64, f64) {
        let cur_bid = (now_ms.max(0) / RECENT_BUCKET_MS) + 1;
        let mut kills: u64 = 0;
        let mut shots: u64 = 0;
        let mut settled: u64 = 0;
        let mut ack: u64 = 0;
        for b in &self.ring {
            if b.bucket_id > 0 && cur_bid >= b.bucket_id && cur_bid - b.bucket_id < RECENT_5M_BUCKETS as i64 {
                kills += b.kills as u64;
                shots += b.shots_sent as u64;
                settled += b.settled as u64;
                ack += b.ack as u64;
            }
        }
        let win_mins = (elapsed_sec.clamp(1, 300) as f64) / 60.0;
        let kpm = (kills as f64 / win_mins * 10.0).round() / 10.0;
        let spm = (shots as f64 / win_mins * 10.0).round() / 10.0;
        let ack_pct = if settled > 0 {
            ((ack as f64 * 100.0 / settled as f64) * 10.0).round() / 10.0
        } else {
            100.0
        };
        (kpm, spm, ack_pct.clamp(0.0, 100.0))
    }

    pub fn mob_breakdown(&self) -> Vec<MobTypeStatWire> {
        let mut out: Vec<MobTypeStatWire> = self
            .mob_types
            .iter()
            .map(|(&tpl_id, acc)| {
                let denom = acc.lasthits.max(acc.touches).max(1) as f64;
                let hpm = ((acc.hits_landed as f64 / denom) * 10.0).round() / 10.0;
                MobTypeStatWire {
                    template_id: tpl_id,
                    name: acc.name.clone(),
                    touches: acc.touches,
                    lasthits: acc.lasthits,
                    hits_per_mob: hpm,
                }
            })
            .collect();
        out.sort_by(|a, b| b.touches.cmp(&a.touches).then_with(|| b.lasthits.cmp(&a.lasthits)));
        out.truncate(12);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracks_one_shot_two_hit_miss_pet_and_5m_window_cleanly() {
        let mut a = CombatAnalytics::default();

        a.on_shot_sent(1_000);
        a.on_mob_hit(0, 55, "Khỉ giáp sắt", 180_000, true, false);
        a.on_shot_settled(ShotOutcome::Confirmed, 1_450);
        a.on_shot_sent(1_450);
        assert!(a.on_mob_die(0, 55, "Khỉ giáp sắt", 170_000, 350_000, true, false, 1_500));
        a.on_shot_settled(ShotOutcome::Confirmed, 1_900);

        a.on_shot_sent(2_000);
        assert!(a.on_mob_die(1, 10, "Heo rừng", 1_500, 1_500, true, false, 2_050));
        a.on_shot_settled(ShotOutcome::Confirmed, 2_500);

        a.on_shot_sent(3_000);
        a.on_mob_miss(true);
        a.on_shot_settled(ShotOutcome::Confirmed, 3_450);
        a.on_shot_sent(3_500);
        a.on_shot_settled(ShotOutcome::Corpse, 3_950);
        a.on_shot_sent(4_000);
        a.on_shot_settled(ShotOutcome::Unack, 4_450);

        a.on_pet_attack(vec![2], 5_000);
        assert!(a.is_recent_pet_target(2, 5_100));
        a.on_mob_hit(2, 55, "Khỉ giáp sắt", 50_000, false, true);
        assert!(!a.on_mob_die(2, 55, "Khỉ giáp sắt", 50_000, 350_000, false, true, 5_400));
        a.on_item_picked();

        assert_eq!(a.shots_sent, 6);
        assert_eq!(a.mob_touches, 2);
        assert_eq!(a.mob_lasthits, 2);
        assert_eq!(a.mobs_killed, 2);
        assert_eq!(a.one_shot_kills, 1);
        assert_eq!(a.hit_not_dead, 1);
        assert_eq!(a.killing_hits, 2);
        assert_eq!(a.miss_hits, 1);
        assert_eq!(a.corpse_shots, 1);
        assert_eq!(a.unack_shots, 1);
        assert_eq!(a.pet_touches, 1);
        assert_eq!(a.pet_lasthits, 1);
        assert_eq!(a.items_picked, 1);

        let (kpm, spm, ack) = a.recent_5m_rates(6_000, 60);
        assert!((kpm - 2.0).abs() < 0.05);
        assert!((spm - 6.0).abs() < 0.05);
        assert!((ack - 66.7).abs() < 0.2);

        let bd = a.mob_breakdown();
        assert_eq!(bd.len(), 2);
        let khi = bd.iter().find(|m| m.template_id == 55).unwrap();
        assert_eq!(khi.touches, 1);
        assert_eq!(khi.lasthits, 1);
        assert!((khi.hits_per_mob - 2.0).abs() < 0.05);
    }
}
