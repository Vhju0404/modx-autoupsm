//! Bounded per-session raw packet snapshot (~8-14 KB/acc) for zero-disconnect `Soi Tab`.

use std::collections::HashMap;
use std::time::Instant;

use crate::proto::codec::Packet;
use crate::state::SessionState;

const MAX_CACHED_OTHERS: usize = 32;
const MAX_CACHED_ITEMS: usize = 32;
const MAX_CACHED_TASK_TAIL: usize = 16;
const MAX_CACHED_ADDED_SKILLS: usize = 16;
const MAX_CACHED_ITEM_TIMES: usize = 16;
const MAX_CACHED_BAG_UPDATES: usize = 128;

#[derive(Default)]
pub struct SessionRelayCache {
    pub me_load_all: Option<Vec<u8>>,
    pub me_load_info: Option<Vec<u8>>,
    pub me_load_hp: Option<Vec<u8>>,
    pub me_load_mp: Option<Vec<u8>>,
    pub me_load_point: Option<Vec<u8>>,
    pub gold_pkt: Option<Vec<u8>>,
    pub body_pkt: Option<Vec<u8>>,
    pub bag_pkt: Option<Vec<u8>>,
    pub bag_updates: Vec<Vec<u8>>,
    pub box_pkt: Option<Vec<u8>>,
    pub skills_pkt: Option<Vec<u8>>,
    pub added_skills: Vec<Vec<u8>>,
    pub on_skill_pkt: Option<Vec<u8>>,
    pub caption_pkt: Option<Vec<u8>>,
    pub task_pkt: Option<Vec<u8>>,
    pub task_tail: Vec<(i8, Vec<u8>)>,
    pub clan_pkt: Option<Vec<u8>>,
    pub can_auto_play_pkt: Option<Vec<u8>>,
    pub c_flag_pkt: Option<Vec<u8>>,
    pub flag_image_pkts: HashMap<i8, Vec<u8>>,
    pub max_stamina_pkt: Option<Vec<u8>>,
    pub stamina_pkt: Option<Vec<u8>>,
    pub pet_have_pkt: Option<Vec<u8>>,
    pub pet_info_pkt: Option<Vec<u8>>,
    pub item_time_pkts: HashMap<i16, (Instant, i16)>,
    pub map_info_pkt: Option<Vec<u8>>,
    pub magic_tree_pkt: Option<Vec<u8>>,
    pub other_chars: HashMap<i32, (i8, Vec<u8>)>,
    pub ground_items: HashMap<i16, Vec<u8>>,
}

impl SessionRelayCache {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn replay_item_time_packets(&self) -> Vec<Vec<u8>> {
        let mut out = Vec::with_capacity(self.item_time_pkts.len());
        for (&icon_id, &(recorded_at, secs)) in &self.item_time_pkts {
            let elapsed = recorded_at.elapsed().as_secs() as i64;
            let rem = (secs as i64) - elapsed;
            if rem > 0 {
                let rem_i16 = rem.min(i16::MAX as i64) as i16;
                let mut pkt = Vec::with_capacity(4);
                pkt.extend_from_slice(&icon_id.to_be_bytes());
                pkt.extend_from_slice(&rem_i16.to_be_bytes());
                out.push(pkt);
            }
        }
        out
    }

    pub fn record_rx(&mut self, pkt: &Packet, my_char_id: i32) {
        let d = &pkt.data;
        match pkt.cmd {
            -30 => match d.first().copied() {
                Some(0) => {
                    self.me_load_all = Some(d.clone());
                    self.me_load_info = None;
                    self.me_load_hp = None;
                    self.me_load_mp = None;
                    self.gold_pkt = None;
                    self.body_pkt = None;
                    self.bag_pkt = None;
                    self.bag_updates.clear();
                    self.box_pkt = None;
                    self.skills_pkt = None;
                    self.added_skills.clear();
                }
                Some(2) => {
                    self.skills_pkt = Some(d.clone());
                    self.added_skills.clear();
                }
                Some(4) => self.me_load_info = Some(d.clone()),
                Some(5) => self.me_load_hp = Some(d.clone()),
                Some(6) => self.me_load_mp = Some(d.clone()),
                Some(7) if d.len() >= 5 => {
                    let cid = i32::from_be_bytes([d[1], d[2], d[3], d[4]]);
                    if self.other_chars.len() < MAX_CACHED_OTHERS || self.other_chars.contains_key(&cid) {
                        self.other_chars.insert(cid, (-30, d.clone()));
                    }
                }
                Some(23) => {
                    if self.added_skills.len() < MAX_CACHED_ADDED_SKILLS {
                        self.added_skills.push(d.clone());
                    }
                }
                _ => {}
            },
            -42 => self.me_load_point = Some(d.clone()),
            6 if d.len() >= 16 => self.gold_pkt = Some(d.clone()),
            -37 if d.first() == Some(&0) => self.body_pkt = Some(d.clone()),
            -36 => match d.first().copied() {
                Some(0) => {
                    self.bag_pkt = Some(d.clone());
                    self.bag_updates.clear();
                }
                Some(2) => {
                    if self.bag_updates.len() >= MAX_CACHED_BAG_UPDATES {
                        self.bag_updates.remove(0);
                    }
                    self.bag_updates.push(d.clone());
                }
                _ => {}
            },
            -35 if d.first() == Some(&0) => self.box_pkt = Some(d.clone()),
            -113 => self.on_skill_pkt = Some(d.clone()),
            -41 => self.caption_pkt = Some(d.clone()),
            40 => {
                self.task_pkt = Some(d.clone());
                self.task_tail.clear();
            }
            41 | 43 => {
                if self.task_tail.len() < MAX_CACHED_TASK_TAIL {
                    self.task_tail.push((pkt.cmd, d.clone()));
                }
            }
            -53 => self.clan_pkt = Some(d.clone()),
            -69 if d.len() >= 2 => self.max_stamina_pkt = Some(d.clone()),
            -68 if d.len() >= 2 => self.stamina_pkt = Some(d.clone()),
            -116 => self.can_auto_play_pkt = Some(d.clone()),
            -107 => match d.first().copied() {
                Some(0 | 1) => self.pet_have_pkt = Some(d.clone()),
                Some(2) => self.pet_info_pkt = Some(d.clone()),
                _ => {}
            },
            -103 if d.len() >= 5 && d[0] == 1 => {
                let cid = i32::from_be_bytes([d[1], d[2], d[3], d[4]]);
                if cid == my_char_id {
                    self.c_flag_pkt = Some(d.clone());
                }
            }
            -103 if d.len() >= 2 && d[0] == 2 => {
                let flag_id = d[1] as i8;
                if self.flag_image_pkts.len() < 16 || self.flag_image_pkts.contains_key(&flag_id) {
                    self.flag_image_pkts.insert(flag_id, d.clone());
                }
            }
            -106 if d.len() >= 4 => {
                let icon_id = i16::from_be_bytes([d[0], d[1]]);
                let secs = i16::from_be_bytes([d[2], d[3]]);
                if secs <= 0 {
                    self.item_time_pkts.remove(&icon_id);
                } else if self.item_time_pkts.len() < MAX_CACHED_ITEM_TIMES
                    || self.item_time_pkts.contains_key(&icon_id)
                {
                    self.item_time_pkts.insert(icon_id, (Instant::now(), secs));
                }
            }
            -24 => {
                self.map_info_pkt = Some(d.clone());
                self.magic_tree_pkt = None;
                self.other_chars.clear();
                self.ground_items.clear();
            }
            -34 if d.first() == Some(&0) => self.magic_tree_pkt = Some(d.clone()),
            -5 if d.len() >= 4 => {
                let cid = i32::from_be_bytes([d[0], d[1], d[2], d[3]]);
                if self.other_chars.len() < MAX_CACHED_OTHERS || self.other_chars.contains_key(&cid) {
                    self.other_chars.insert(cid, (-5, d.clone()));
                }
            }
            -6 if d.len() >= 4 => {
                let cid = i32::from_be_bytes([d[0], d[1], d[2], d[3]]);
                self.other_chars.remove(&cid);
            }
            68 if d.len() >= 2 => {
                let iid = i16::from_be_bytes([d[0], d[1]]);
                if self.ground_items.len() < MAX_CACHED_ITEMS || self.ground_items.contains_key(&iid) {
                    self.ground_items.insert(iid, d.clone());
                }
            }
            -21 | -20 if d.len() >= 2 => {
                let iid = i16::from_be_bytes([d[0], d[1]]);
                self.ground_items.remove(&iid);
            }
            _ => {}
        }
    }
}

/// Synthesize exact live mob HP/alive/dead packets right after replaying `-24` `map_info_pkt`.
pub fn build_live_mob_sync_packets(st: &SessionState) -> Vec<(i8, Vec<u8>)> {
    let mut out = Vec::with_capacity(st.mobs.len());
    for m in &st.mobs {
        if m.is_die || m.hp <= 0 || m.status == 0 {
            out.push((-12i8, vec![m.mob_id]));
        } else {
            let max_hp = m.max_hp.max(m.hp).max(1);
            let mut live = Vec::with_capacity(11);
            live.push(m.mob_id);
            live.push(0u8);
            live.push(m.level_boss as u8);
            live.extend_from_slice(&max_hp.to_be_bytes());
            out.push((-13i8, live));
            if m.hp < max_hp {
                let mut hit = Vec::with_capacity(17);
                hit.push(m.mob_id);
                hit.extend_from_slice(&m.hp.to_be_bytes());
                hit.extend_from_slice(&1i64.to_be_bytes());
                out.push((-9i8, hit));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::MobState;
    use std::time::Duration;

    #[test]
    fn caches_stamina_bag_updates_item_time_and_live_mob_sync() {
        let mut c = SessionRelayCache::default();
        c.record_rx(&Packet { cmd: -69, data: 1000i16.to_be_bytes().to_vec() }, 1);
        c.record_rx(&Packet { cmd: -68, data: 875i16.to_be_bytes().to_vec() }, 1);
        c.record_rx(&Packet { cmd: -36, data: vec![0, 1] }, 1);
        c.record_rx(&Packet { cmd: -36, data: vec![2, 0, 0, 0, 0, 5] }, 1);
        c.record_rx(&Packet { cmd: -30, data: vec![4, 1, 2] }, 1);
        c.record_rx(&Packet { cmd: 6, data: vec![0; 16] }, 1);
        c.item_time_pkts.insert(4387, (Instant::now() - Duration::from_secs(5), 120));
        c.item_time_pkts.insert(9999, (Instant::now() - Duration::from_secs(20), 10));
        let it_pkts = c.replay_item_time_packets();
        assert_eq!(it_pkts.len(), 1);
        let rem = i16::from_be_bytes([it_pkts[0][2], it_pkts[0][3]]);
        assert!((113..=115).contains(&rem));
        assert_eq!(c.max_stamina_pkt.as_deref(), Some(&1000i16.to_be_bytes()[..]));
        assert_eq!(c.stamina_pkt.as_deref(), Some(&875i16.to_be_bytes()[..]));
        assert_eq!(c.bag_updates.len(), 1);
        assert!(c.me_load_info.is_some());
        assert!(c.gold_pkt.is_some());

        let mut st = SessionState::default();
        st.mobs.push(MobState { mob_id: 0, template_id: 1, hp: 0, max_hp: 1000, x: 100, y: 200, x_first: 100, y_first: 200, status: 0, level_boss: 0, is_boss: false, is_die: true });
        st.mobs.push(MobState { mob_id: 1, template_id: 1, hp: 400, max_hp: 1000, x: 200, y: 200, x_first: 200, y_first: 200, status: 5, level_boss: 0, is_boss: false, is_die: false });
        let sync = build_live_mob_sync_packets(&st);
        assert_eq!(sync.len(), 3);
        assert_eq!(sync[0], (-12, vec![0]));
        assert_eq!(sync[1].0, -13);
        assert_eq!(sync[2].0, -9);
    }
}
