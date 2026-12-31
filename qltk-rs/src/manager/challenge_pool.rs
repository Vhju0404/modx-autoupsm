//! Parallel Multi-Dummy NV#16 Challenge Pool data structures, scaling math & load-balancing.

use std::collections::{HashMap, HashSet};

pub const EPHEM_CHALLENGE_PREFIX: &str = "ephem_pvp_";
/// Target ratio: 1 dummy clone per 2 concurrent hunters (e.g. 6 hunters -> 3 parallel dummies,
/// 20 hunters -> 10 dummies, 100 hunters -> 12 parallel dummies across 12 distinct zones!).
pub const HUNTERS_PER_DUMMY: usize = 2;
pub const MAX_DUMMIES_PER_SERVER: usize = 12;
pub const HUNTER_TTL_MS: i64 = 45_000;
pub const DUMMY_READY_MAX_MS: i64 = 150_000;
pub const DUMMY_HB_MAX_MS: i64 = 75_000;
pub const ZERO_PROG_MAX_MS: i64 = 110_000;
pub const SPAWN_STAGGER_MS: i64 = 2_200;

pub fn normalize_challenge_mode(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "custom_helper" => "custom_helper",
        "self_spar" => "self_spar",
        "off" => "off",
        _ => "auto_guest_user",
    }
}

pub fn village_map_for_gender(g: i32) -> i32 {
    match g {
        1 => 7,
        2 => 14,
        _ => 0,
    }
}

pub fn planet_label(g: i32) -> &'static str {
    match g {
        1 => "NM",
        2 => "XD",
        _ => "TD",
    }
}

/// Choose `(proxy_id, custom_proxy)` for an ephemeral NV#16 dummy by inheriting from
/// waiting hunters on the same server (preferring same planet, round-robin by `slot_num`).
/// Falls back to `("auto", "")` only when hunters themselves use `"auto"` / empty proxy.
/// Never silently fails-open to `"home"` unless the hunters themselves explicitly use `"home"`.
pub fn select_dummy_proxy_from_hunters(
    hunters: &[(i32, String, String)],
    target_gender: i32,
    slot_num: u64,
) -> (String, String) {
    let collect = |only_same_planet: bool| -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = hunters
            .iter()
            .filter(|(g, _, _)| !only_same_planet || *g == target_gender)
            .filter_map(|(_, pid, cp)| {
                let cp_t = cp.trim();
                let pid_t = pid.trim();
                if !cp_t.is_empty() {
                    Some(("custom".to_string(), cp_t.to_string()))
                } else if !pid_t.is_empty() && pid_t != "auto" && pid_t != "custom" {
                    Some((pid_t.to_string(), String::new()))
                } else {
                    None
                }
            })
            .collect();
        out.sort();
        out.dedup();
        out
    };
    let same_planet = collect(true);
    if !same_planet.is_empty() {
        return same_planet[(slot_num as usize) % same_planet.len()].clone();
    }
    let any_planet = collect(false);
    if !any_planet.is_empty() {
        return any_planet[(slot_num as usize) % any_planet.len()].clone();
    }
    ("auto".to_string(), String::new())
}

/// Compute desired parallel dummy count per planet `(td, nm, xd)` given active hunter counts.
/// Guarantees every planet with waiting hunters gets at least 1 dummy, scales ~1 per `HUNTERS_PER_DUMMY`,
/// and caps total per server at `MAX_DUMMIES_PER_SERVER`.
pub fn compute_desired_dummies_per_planet(counts: [usize; 3]) -> [usize; 3] {
    let mut want = [0usize; 3];
    for g in 0..3 {
        if counts[g] > 0 {
            want[g] = ((counts[g] + HUNTERS_PER_DUMMY - 1) / HUNTERS_PER_DUMMY).max(1);
        }
    }
    let total: usize = want.iter().sum();
    if total <= MAX_DUMMIES_PER_SERVER {
        return want;
    }
    // Proportional downscale while guaranteeing >=1 for every planet that has hunters
    let mut scaled = [0usize; 3];
    let mut rem = MAX_DUMMIES_PER_SERVER;
    for g in 0..3 {
        if counts[g] > 0 && rem > 0 {
            scaled[g] = 1;
            rem -= 1;
        }
    }
    let total_hunters: usize = counts.iter().sum();
    if rem > 0 && total_hunters > 0 {
        for g in 0..3 {
            if counts[g] > 0 {
                let extra = (rem * counts[g]) / total_hunters;
                scaled[g] += extra;
            }
        }
        let mut used: usize = scaled.iter().sum();
        while used < MAX_DUMMIES_PER_SERVER {
            // Give leftover slots to the planet with the highest hunters-per-dummy ratio
            let best = (0..3)
                .filter(|&g| counts[g] > 0)
                .max_by(|&a, &b| (counts[a] * scaled[b]).cmp(&(counts[b] * scaled[a])));
            let Some(g) = best else { break };
            scaled[g] += 1;
            used += 1;
        }
    }
    scaled
}

#[derive(Clone)]
pub struct ChallengeHunter {
    pub account_id: String,
    pub char_name: String,
    pub gender: i32,
    pub task_count: i32,
    pub last_seen_ms: i64,
    pub assigned_dummy_id: Option<String>,
    pub last_assigned_sig: String,
}

#[derive(Clone)]
pub struct DummySlot {
    pub target_id: String,
    pub target_is_ephem: bool,
    pub gender: i32,
    pub map_id: i32,
    pub zone_id: i32,
    pub target_char: String,
    pub ready: bool,
    pub spawned_at_ms: i64,
    pub last_hb_ms: i64,
    pub last_prog_ms: i64,
    pub hunters: HashSet<String>,
    pub last_diag: String,
}

pub struct ChallengeSession {
    pub server_id: String,
    pub mode: String,
    pub last_spawn_ms: i64,
    pub next_dummy_seq: u64,
    pub helper_cursor: usize,
    pub helpers: Vec<String>,
    pub dummies: HashMap<String, DummySlot>,
    pub hunters: HashMap<String, ChallengeHunter>,
}

impl ChallengeSession {
    pub fn avoid_zones_for(&self, map_id: i32, exclude_target_id: &str) -> Vec<i32> {
        let mut out: Vec<i32> = self
            .dummies
            .values()
            .filter(|d| d.target_id != exclude_target_id && d.map_id == map_id && d.zone_id >= 0)
            .map(|d| d.zone_id)
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    pub fn count_hunters_by_planet(&self) -> [usize; 3] {
        let mut c = [0usize; 3];
        for h in self.hunters.values() {
            let idx = h.gender.clamp(0, 2) as usize;
            c[idx] += 1;
        }
        c
    }

    pub fn count_dummies_by_planet(&self) -> [usize; 3] {
        let mut c = [0usize; 3];
        for d in self.dummies.values() {
            let idx = d.gender.clamp(0, 2) as usize;
            c[idx] += 1;
        }
        c
    }

    pub fn pick_underprovisioned_planet(
        &self,
        prefer_gender: Option<i32>,
        exclude_ids: Option<&HashSet<String>>,
    ) -> Option<i32> {
        let want = compute_desired_dummies_per_planet(self.count_hunters_by_planet());
        let mut live = [0usize; 3];
        for d in self.dummies.values() {
            if exclude_ids.map(|s| s.contains(&d.target_id)).unwrap_or(false) {
                continue;
            }
            live[d.gender.clamp(0, 2) as usize] += 1;
        }
        let total_live: usize = live.iter().sum();
        if total_live >= MAX_DUMMIES_PER_SERVER {
            return None;
        }
        if let Some(pg) = prefer_gender {
            let idx = pg.clamp(0, 2) as usize;
            if live[idx] < want[idx] {
                return Some(idx as i32);
            }
        }
        (0..3).find(|&pg| live[pg] < want[pg]).map(|pg| pg as i32)
    }

    pub fn spread_planet_hunters_across_ready_dummies(&mut self, gender: i32) {
        let same_planet_dummies: Vec<String> = self
            .dummies
            .values()
            .filter(|x| x.gender == gender && x.ready && !x.target_char.is_empty() && x.zone_id >= 0)
            .map(|x| x.target_id.clone())
            .collect();
        if same_planet_dummies.len() <= 1 {
            return;
        }
        for did in &same_planet_dummies {
            if let Some(dm) = self.dummies.get_mut(did) {
                dm.hunters.clear();
            }
        }
        let mut hids: Vec<String> = self
            .hunters
            .values()
            .filter(|h| h.gender == gender)
            .map(|h| h.account_id.clone())
            .collect();
        hids.sort();
        for (i, hid) in hids.into_iter().enumerate() {
            let did = &same_planet_dummies[i % same_planet_dummies.len()];
            if let Some(dm) = self.dummies.get_mut(did) {
                dm.hunters.insert(hid.clone());
            }
            if let Some(hm) = self.hunters.get_mut(&hid) {
                hm.assigned_dummy_id = Some(did.clone());
            }
        }
    }

    /// Rebalance unassigned hunters onto the least-loaded active dummy of matching planet
    /// (falling back to any ready dummy on the server only if own planet has none yet).
    pub fn rebalance_assignments(&mut self) -> Vec<(String, i32, i32, String, String)> {
        let mut to_notify = Vec::new();
        let hunter_ids: Vec<String> = self.hunters.keys().cloned().collect();
        for hid in hunter_ids {
            let Some(h) = self.hunters.get(&hid).cloned() else { continue };
            let cur_valid = h
                .assigned_dummy_id
                .as_ref()
                .map(|did| self.dummies.contains_key(did))
                .unwrap_or(false);

            let chosen_did = if cur_valid {
                h.assigned_dummy_id.clone()
            } else {
                // Prefer same-planet dummy with smallest load (prefer ready on tie)
                let same_planet = self
                    .dummies
                    .values()
                    .filter(|d| d.gender == h.gender)
                    .min_by_key(|d| (d.hunters.len(), if d.ready { 0usize } else { 1usize }))
                    .map(|d| d.target_id.clone());
                same_planet.or_else(|| {
                    self.dummies
                        .values()
                        .filter(|d| d.ready)
                        .min_by_key(|d| d.hunters.len())
                        .map(|d| d.target_id.clone())
                })
            };

            if let Some(did) = chosen_did {
                if let Some(d) = self.dummies.get_mut(&did) {
                    d.hunters.insert(hid.clone());
                    let sig = if d.ready && !d.target_char.is_empty() && d.zone_id >= 0 {
                        format!("{}:{}:{}", d.map_id, d.zone_id, d.target_char)
                    } else {
                        String::new()
                    };
                    let (mid, zid, tchar) = (d.map_id, d.zone_id, d.target_char.clone());
                    if let Some(hm) = self.hunters.get_mut(&hid) {
                        hm.assigned_dummy_id = Some(did.clone());
                        if !sig.is_empty() && hm.last_assigned_sig != sig {
                            hm.last_assigned_sig = sig;
                            to_notify.push((hid, mid, zid, tchar, self.mode.clone()));
                        }
                    }
                }
            } else if let Some(hm) = self.hunters.get_mut(&hid) {
                hm.assigned_dummy_id = None;
                hm.last_assigned_sig.clear();
            }
        }
        to_notify
    }
}

#[derive(Default)]
pub struct ChallengeCoordinator {
    pub by_server: HashMap<String, ChallengeSession>,
    pub ephem_to_server: HashMap<String, String>,
}

pub fn parse_helper_line(line: &str) -> Option<(String, String, bool)> {
    let t = line.trim();
    if t.is_empty() || t.starts_with('#') {
        return None;
    }
    let sep = if t.contains('|') {
        '|'
    } else if t.contains('\t') {
        '\t'
    } else if t.contains(':') {
        ':'
    } else if t.contains(',') {
        ','
    } else {
        '\0'
    };
    if sep == '\0' {
        return Some((t.to_string(), String::new(), true));
    }
    let parts: Vec<&str> = t.split(sep).collect();
    let user = parts.first().map(|s| s.trim()).unwrap_or("");
    let pass = parts.get(1).map(|s| s.trim()).unwrap_or("");
    if user.is_empty() {
        return None;
    }
    if crate::account_parser::looks_like_guest_username(user) {
        let svs = crate::store::defaults::default_official_servers();
        if pass.is_empty() || crate::account_parser::match_server_token(pass, &svs).is_some() {
            return Some((user.to_string(), String::new(), true));
        }
    }
    Some((user.to_string(), pass.to_string(), pass.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaling_spawns_multiple_parallel_dummies_and_caps_cleanly() {
        // 2 TD + 2 NM + 2 XD -> 3 parallel dummies (1 per planet!)
        assert_eq!(compute_desired_dummies_per_planet([2, 2, 2]), [1, 1, 1]);
        // 6 XD only -> 3 parallel dummies on Map 14 (2 hunters each!)
        assert_eq!(compute_desired_dummies_per_planet([0, 0, 6]), [0, 0, 3]);
        // 100 XD hunters -> capped at MAX_DUMMIES_PER_SERVER (12 parallel dummies!)
        assert_eq!(
            compute_desired_dummies_per_planet([0, 0, 100]),
            [0, 0, MAX_DUMMIES_PER_SERVER]
        );
        // 40 TD + 30 NM + 30 XD (100 total) -> 12 parallel dummies distributed across all 3 planets!
        let mix = compute_desired_dummies_per_planet([40, 30, 30]);
        assert_eq!(mix.iter().sum::<usize>(), MAX_DUMMIES_PER_SERVER);
        assert!(mix[0] >= 4 && mix[1] >= 3 && mix[2] >= 3);
    }

    #[test]
    fn session_rebalances_hunters_evenly_across_same_planet_dummies_with_distinct_zones() {
        let mut sess = ChallengeSession {
            server_id: "super2".into(),
            mode: "auto_guest_user".into(),
            last_spawn_ms: 0,
            next_dummy_seq: 1,
            helper_cursor: 0,
            helpers: Vec::new(),
            dummies: HashMap::new(),
            hunters: HashMap::new(),
        };
        for (i, zid) in [(1, 14), (2, 13), (3, 12)] {
            let id = format!("ephem_pvp_super2_s{}_1", i);
            sess.dummies.insert(
                id.clone(),
                DummySlot {
                    target_id: id,
                    target_is_ephem: true,
                    gender: 2,
                    map_id: 14,
                    zone_id: zid,
                    target_char: format!("bia{}", i),
                    ready: true,
                    spawned_at_ms: 1000,
                    last_hb_ms: 1000,
                    last_prog_ms: 1000,
                    hunters: HashSet::new(),
                    last_diag: String::new(),
                },
            );
        }
        assert_eq!(sess.avoid_zones_for(14, "ephem_pvp_super2_s1_1"), vec![12, 13]);
        for k in 0..6 {
            let hid = format!("acc_{}", k);
            sess.hunters.insert(
                hid.clone(),
                ChallengeHunter {
                    account_id: hid,
                    char_name: format!("xd{}", k),
                    gender: 2,
                    task_count: 0,
                    last_seen_ms: 1000,
                    assigned_dummy_id: None,
                    last_assigned_sig: String::new(),
                },
            );
        }
        let assigned = sess.rebalance_assignments();
        assert_eq!(assigned.len(), 6);
        // Every dummy must get EXACTLY 2 hunters!
        for d in sess.dummies.values() {
            assert_eq!(d.hunters.len(), 2, "dummy {} should have 2 hunters", d.target_id);
        }
        // Single hunter on XD -> want=[0,0,1]; once 1 dummy exists, must NOT spawn a 2nd dummy!
        let mut s1 = ChallengeSession {
            server_id: "super2".into(),
            mode: "auto_guest_user".into(),
            last_spawn_ms: 0,
            next_dummy_seq: 2,
            helper_cursor: 0,
            helpers: Vec::new(),
            dummies: HashMap::new(),
            hunters: HashMap::new(),
        };
        s1.hunters.insert("h1".into(), ChallengeHunter {
            account_id: "h1".into(), char_name: "xd1".into(), gender: 2, task_count: 0,
            last_seen_ms: 1000, assigned_dummy_id: None, last_assigned_sig: String::new(),
        });
        assert_eq!(s1.pick_underprovisioned_planet(None, None), Some(2));
        s1.dummies.insert("d1".into(), DummySlot {
            target_id: "d1".into(), target_is_ephem: true, gender: 2, map_id: 14, zone_id: -1,
            target_char: String::new(), ready: false, spawned_at_ms: 1000, last_hb_ms: 1000,
            last_prog_ms: 1000, hunters: HashSet::new(), last_diag: String::new(),
        });
        assert_eq!(s1.pick_underprovisioned_planet(None, None), None, "must never over-spawn for 1 hunter");
    }

    #[test]
    fn dummy_proxy_inherits_hunter_custom_or_explicit_proxy_never_fails_open() {
        let hunters = vec![
            (0, "custom".into(), "http://u1-session-aaaaaaaa:p1@p.example:9696".into()),
            (2, "custom".into(), "http://u2-session-bbbbbbbb:p2@p.example:9696".into()),
            (1, "prx_live_nm".into(), String::new()),
        ];
        // Same-planet custom proxy preferred
        assert_eq!(
            select_dummy_proxy_from_hunters(&hunters, 2, 1),
            ("custom".into(), "http://u2-session-bbbbbbbb:p2@p.example:9696".into())
        );
        // Same-planet explicit proxy_id preferred
        assert_eq!(
            select_dummy_proxy_from_hunters(&hunters, 1, 1),
            ("prx_live_nm".into(), String::new())
        );
        // Auto hunters stay "auto" (never silently fail-open to "home")
        let auto_hunters = vec![(0, "auto".into(), String::new()), (2, String::new(), String::new())];
        assert_eq!(
            select_dummy_proxy_from_hunters(&auto_hunters, 0, 1),
            ("auto".into(), String::new())
        );
        // Explicit "home" hunters keep "home"
        let home_hunters = vec![(0, "home".into(), String::new())];
        assert_eq!(
            select_dummy_proxy_from_hunters(&home_hunters, 0, 1),
            ("home".into(), String::new())
        );
    }
}
