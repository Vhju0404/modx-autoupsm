//! Parallel Multi-Dummy NV#16 Challenge Coordinator (`Thách đấu thắng 10 người`).
//! Scales ephemeral guest-user (`-101`) or helper dummy clones dynamically per server & planet:
//! - ~1 dummy per `HUNTERS_PER_DUMMY` (2) concurrent hunters, capped at `MAX_DUMMIES_PER_SERVER` (12)
//! - Each dummy claims its own distinct village `(map_id, zone_id)` via `avoid_zones` (zero collision!)
//! - Hunters are evenly load-balanced across dummies of their own planet (zero cross-planet delay & zero 100-acc queue!)
//! - Independent per-dummy watchdog & auto-cleanup when a dummy's hunters finish.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::model::{now_unix_ms, Account, FarmProfile};
use crate::shard_pool::SwarmLaunchSpec;
use crate::store::layout;
pub use super::challenge_pool::{
    compute_desired_dummies_per_planet, normalize_challenge_mode, parse_helper_line, planet_label,
    select_dummy_proxy_from_hunters, village_map_for_gender, ChallengeCoordinator, ChallengeHunter,
    ChallengeSession, DummySlot, DUMMY_HB_MAX_MS, DUMMY_READY_MAX_MS, EPHEM_CHALLENGE_PREFIX,
    HUNTERS_PER_DUMMY, HUNTER_TTL_MS, MAX_DUMMIES_PER_SERVER, SPAWN_STAGGER_MS, ZERO_PROG_MAX_MS,
};
use super::Manager;

impl Manager {
    pub fn is_ephem_challenge_dummy(account_id: &str) -> bool {
        account_id.starts_with(EPHEM_CHALLENGE_PREFIX)
    }

    pub fn validate_challenge_dummy_hello(&self, account_id: &str, sig: &str) -> bool {
        if !Self::is_ephem_challenge_dummy(account_id) {
            return false;
        }
        let exists = self
            .challenge
            .lock()
            .unwrap()
            .ephem_to_server
            .contains_key(account_id);
        exists
            && layout::runtime_integrity_ok()
            && sig.eq_ignore_ascii_case(&layout::compute_session_sig(account_id))
    }

    pub fn handle_challenge_dummy_hello(&self, account_id: &str) -> bool {
        if !Self::is_ephem_challenge_dummy(account_id) {
            return false;
        }
        let (map_id, mode, avoid_zones) = {
            let mut g = self.challenge.lock().unwrap();
            let Some(sv) = g.ephem_to_server.get(account_id).cloned() else {
                return true;
            };
            if let Some(sess) = g.by_server.get_mut(&sv) {
                let mid = if let Some(d) = sess.dummies.get_mut(account_id) {
                    d.last_hb_ms = now_unix_ms();
                    d.map_id
                } else {
                    0
                };
                let av = sess.avoid_zones_for(mid, account_id);
                (mid, sess.mode.clone(), av)
            } else {
                (0, "auto_guest_user".into(), Vec::new())
            }
        };
        let _ = self.hub.send_to(
            account_id,
            "session_sync",
            Some(serde_json::json!({
                "ack": layout::compute_server_ack(account_id),
                "tag": layout::hud_header_label()
            })),
        );
        self.send_dummy_target_assign(account_id, map_id, &mode, &avoid_zones);
        true
    }

    fn send_dummy_target_assign(&self, target_id: &str, map_id: i32, mode: &str, avoid_zones: &[i32]) {
        let _ = self.hub.send_to(
            target_id,
            "challenge_assign",
            Some(serde_json::json!({
                "role": "target",
                "map_id": map_id,
                "zone_id": -1,
                "avoid_zones": avoid_zones,
                "no_home_bean": true,
                "mode": mode,
            })),
        );
    }

    fn send_hunter_assign(&self, hid: &str, map_id: i32, zone_id: i32, target_char: &str, mode: &str) {
        let _ = self.hub.send_to(
            hid,
            "challenge_assign",
            Some(serde_json::json!({
                "role": "hunter",
                "map_id": map_id,
                "zone_id": zone_id,
                "target_chars": [target_char],
                "no_home_bean": true,
                "mode": mode,
            })),
        );
    }

    pub fn handle_challenge_dummy_telemetry(&self, account_id: &str, t: &crate::hub::TelemetryPayload) -> bool {
        if !Self::is_ephem_challenge_dummy(account_id) { return false; }
        let mut g = self.challenge.lock().unwrap();
        if let Some(sv) = g.ephem_to_server.get(account_id).cloned() {
            if let Some(sess) = g.by_server.get_mut(&sv) {
                if let Some(d) = sess.dummies.get_mut(account_id) {
                    d.last_hb_ms = now_unix_ms();
                    d.last_diag = format!("M{} K{} NV#{}.{} flag={} '{}' [{}]", t.map_id, t.zone_id, t.task_id, t.task_index, t.c_flag, t.char_name, t.status_text);
                }
            }
        }
        true
    }

    pub fn handle_challenge_dummy_event(&self, account_id: &str, kind: &str, message: &str) -> bool {
        if !Self::is_ephem_challenge_dummy(account_id) { return false; }
        let mut log_line: Option<(String, String)> = None;
        {
            let mut g = self.challenge.lock().unwrap();
            if let Some(sv) = g.ephem_to_server.get(account_id).cloned() {
                if let Some(sess) = g.by_server.get_mut(&sv) {
                    if let Some(d) = sess.dummies.get_mut(account_id) {
                        d.last_hb_ms = now_unix_ms();
                        let diag = format!("{}: {}", kind, message.trim());
                        if matches!(kind, "user_registered" | "login_heartbeat" | "create_char_ip_limit" | "create_char_data_sync" | "create_char_busy" | "server_maintenance") && d.last_diag != diag {
                            log_line = Some((sv.clone(), format!("Bia {} -> {}", account_id, diag)));
                        }
                        d.last_diag = diag;
                    }
                }
            }
        }
        if let Some((sv, msg)) = log_line { self.add_log("INFO", &sv, &msg); }
        match kind {
            "user_registered" => {
                let _ = self.hub.send_to(account_id, "user_registered_ack", Some(serde_json::json!({ "username": message.trim() })));
            }
            "challenge_dummy_ready" => { self.on_challenge_target_ready(account_id, message); }
            "fatal_auth" | "fatal_error" | "challenge_dummy_fatal" => {
                self.add_log("WARN", account_id, &format!("Bia NV#16 lỗi ({}): {}", kind, message));
                let sv = self.challenge.lock().unwrap().ephem_to_server.get(account_id).cloned();
                if let Some(sv_id) = sv { self.stop_and_clear_dummy(&sv_id, account_id, true); }
            }
            _ => {}
        }
        true
    }

    pub fn handle_challenge_event(self: &Arc<Self>, account_id: &str, kind: &str, message: &str) -> bool {
        match kind {
            "challenge_need" => {
                self.on_challenge_need(account_id, message);
                true
            }
            "challenge_done" => {
                self.on_challenge_done(account_id);
                true
            }
            "challenge_dummy_ready" => {
                self.on_challenge_target_ready(account_id, message);
                true
            }
            _ => false,
        }
    }

    fn on_challenge_need(self: &Arc<Self>, account_id: &str, message: &str) {
        let Some(acc) = self.store.get_account_by_id(account_id) else { return };
        let Some(prof) = self.store.get_profile_by_id(&acc.profile_id) else { return };
        let parts: Vec<&str> = message.split('|').collect();
        let gender = parts
            .first()
            .and_then(|s| s.parse::<i32>().ok())
            .unwrap_or(0)
            .clamp(0, 2);
        let char_name = parts.get(1).map(|s| s.trim().to_string()).unwrap_or_default();
        let task_count = parts.get(2).and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
        let opt_mode = parts.get(3).map(|s| s.trim()).filter(|s| !s.is_empty());
        let mode = normalize_challenge_mode(opt_mode.unwrap_or(&prof.challenge_quest_mode));
        if mode == "off" {
            let _ = self.hub.send_to(account_id, "challenge_clear", None);
            return;
        }

        let now = now_unix_ms();
        let sv_id = acc.server_id.clone();
        let mut notify_hunters;
        let mut spawn_gender: Option<i32> = None;
        let mut should_pair_self_spar = false;

        {
            let mut g = self.challenge.lock().unwrap();
            let sess = g.by_server.entry(sv_id.clone()).or_insert_with(|| ChallengeSession {
                server_id: sv_id.clone(),
                mode: mode.into(),
                last_spawn_ms: 0,
                next_dummy_seq: 1,
                helper_cursor: 0,
                helpers: prof.challenge_helper_accounts.clone(),
                dummies: HashMap::new(),
                hunters: HashMap::new(),
            });
            sess.mode = mode.into();
            if !prof.challenge_helper_accounts.is_empty() {
                sess.helpers = prof.challenge_helper_accounts.clone();
            }

            let prev_assigned = sess
                .hunters
                .get(account_id)
                .and_then(|p| p.assigned_dummy_id.clone());
            let prev_sig = sess
                .hunters
                .get(account_id)
                .map(|p| p.last_assigned_sig.clone())
                .unwrap_or_default();
            if let Some(prev) = sess.hunters.get(account_id) {
                if task_count > prev.task_count {
                    if let Some(did) = prev.assigned_dummy_id.as_ref() {
                        if let Some(d) = sess.dummies.get_mut(did) {
                            d.last_prog_ms = now;
                        }
                    }
                }
            }
            sess.hunters.insert(
                account_id.to_string(),
                ChallengeHunter {
                    account_id: account_id.to_string(),
                    char_name,
                    gender,
                    task_count,
                    last_seen_ms: now,
                    assigned_dummy_id: prev_assigned,
                    last_assigned_sig: prev_sig,
                },
            );

            // Check if this server needs another parallel dummy clone!
            if mode == "self_spar" {
                if sess.dummies.is_empty() {
                    should_pair_self_spar = true;
                }
            } else if now - sess.last_spawn_ms >= SPAWN_STAGGER_MS {
                if let Some(pg) = sess.pick_underprovisioned_planet(Some(gender), None) {
                    sess.last_spawn_ms = now;
                    spawn_gender = Some(pg);
                }
            }

            notify_hunters = sess.rebalance_assignments();
            // Also re-emit assignment if hunter already has a ready dummy (e.g. re-sync)
            if notify_hunters.iter().all(|(hid, _, _, _, _)| hid != account_id) {
                if let Some(did) = sess.hunters.get(account_id).and_then(|h| h.assigned_dummy_id.as_ref()) {
                    if let Some(d) = sess.dummies.get(did) {
                        if d.ready && !d.target_char.is_empty() && d.zone_id >= 0 {
                            notify_hunters.push((
                                account_id.to_string(),
                                d.map_id,
                                d.zone_id,
                                d.target_char.clone(),
                                sess.mode.clone(),
                            ));
                        }
                    }
                }
            }
        }

        for (hid, mid, zid, tchar, md) in notify_hunters {
            self.send_hunter_assign(&hid, mid, zid, &tchar, &md);
        }
        if let Some(pg) = spawn_gender {
            self.spawn_ephemeral_dummy(&sv_id, pg);
        } else if should_pair_self_spar {
            self.try_pair_self_spar(&sv_id);
        }
    }

    fn on_challenge_target_ready(&self, target_id: &str, message: &str) {
        let parts: Vec<&str> = message.split('|').collect();
        if parts.len() < 3 {
            return;
        }
        let Ok(map_id) = parts[0].trim().parse::<i32>() else { return };
        let Ok(zone_id) = parts[1].trim().parse::<i32>() else { return };
        let target_char = parts[2].trim().to_string();
        if target_char.is_empty() || zone_id < 0 {
            return;
        }

        let mut hunters_to_notify: Vec<(String, i32, i32, String, String)> = Vec::new();
        let mut reroute_collision: Option<(i32, String, Vec<i32>)> = None;

        {
            let mut g = self.challenge.lock().unwrap();
            let sv_key = g.ephem_to_server.get(target_id).cloned().or_else(|| {
                g.by_server
                    .iter()
                    .find(|(_, s)| s.dummies.contains_key(target_id))
                    .map(|(k, _)| k.clone())
            });
            if let Some(sv) = sv_key {
                if let Some(sess) = g.by_server.get_mut(&sv) {
                    // Check if ANOTHER ready dummy on the same server & map already owns this zone!
                    let collides = sess.dummies.values().any(|other| {
                        other.target_id != target_id
                            && other.ready
                            && other.map_id == map_id
                            && other.zone_id == zone_id
                    });
                    if collides {
                        let mut av = sess.avoid_zones_for(map_id, target_id);
                        if !av.contains(&zone_id) {
                            av.push(zone_id);
                        }
                        if let Some(d) = sess.dummies.get_mut(target_id) {
                            d.ready = false;
                            d.zone_id = -1;
                            d.last_hb_ms = now_unix_ms();
                        }
                        reroute_collision = Some((map_id, sess.mode.clone(), av));
                    } else if let Some(d) = sess.dummies.get_mut(target_id) {
                        let was_ready = d.ready && d.zone_id == zone_id && d.target_char == target_char;
                        let now = now_unix_ms();
                        d.map_id = map_id;
                        d.zone_id = zone_id;
                        d.target_char = target_char.clone();
                        d.ready = true;
                        d.last_hb_ms = now;
                        d.last_prog_ms = now;
                        if !was_ready {
                            self.add_log("INFO", &sv, &format!("Bia NV#16 sẵn sàng: {} ({} · Map {} K{})", target_char, planet_label(d.gender), map_id, zone_id));
                        }
                        // Re-assign hunters cleanly (and balance overloaded dummies if this new dummy just became ready!)
                        let my_gender = d.gender;
                        sess.spread_planet_hunters_across_ready_dummies(my_gender);
                        hunters_to_notify = sess.rebalance_assignments();
                    }
                }
            }
        }

        if let Some((mid, mode, av)) = reroute_collision {
            self.send_dummy_target_assign(target_id, mid, &mode, &av);
            return;
        }
        for (hid, mid, zid, tchar, md) in hunters_to_notify {
            self.send_hunter_assign(&hid, mid, zid, &tchar, &md);
        }
    }

    fn on_challenge_done(&self, account_id: &str) {
        let _ = self.hub.send_to(account_id, "challenge_clear", None);
        let mut stop_ephems: Vec<(String, String)> = Vec::new();
        let mut swap_to_target: Option<(String, i32, String)> = None;
        let mut clear_old_target: Option<String> = None;

        {
            let mut g = self.challenge.lock().unwrap();
            let mut empty_sv = None;
            for (sv, sess) in g.by_server.iter_mut() {
                if let Some(removed_h) = sess.hunters.remove(account_id) {
                    if let Some(did) = removed_h.assigned_dummy_id.as_ref() {
                        if let Some(d) = sess.dummies.get_mut(did) {
                            d.hunters.remove(account_id);
                        }
                    }
                    // Shut down any ephemeral dummy that now has 0 assigned hunters AND planet has no excess demand
                    let h_counts = sess.count_hunters_by_planet();
                    let want = compute_desired_dummies_per_planet(h_counts);
                    let mut d_counts = sess.count_dummies_by_planet();
                    let idle_ids: Vec<(String, i32, bool)> = sess
                        .dummies
                        .values()
                        .filter(|d| d.hunters.is_empty())
                        .map(|d| (d.target_id.clone(), d.gender, d.target_is_ephem))
                        .collect();
                    for (did, dg, is_ephem) in idle_ids {
                        let pg = dg.clamp(0, 2) as usize;
                        if d_counts[pg] > want[pg] {
                            d_counts[pg] -= 1;
                            if is_ephem {
                                stop_ephems.push((sv.clone(), did));
                            } else if sess.mode == "self_spar" && sess.hunters.is_empty() {
                                let old_rt = self.state.lock().unwrap().runtimes.get(&did).cloned();
                                sess.dummies.remove(&did);
                                if let Some(rt) = old_rt {
                                    if rt.task_id == 16 && rt.task_index == 0 && rt.connected {
                                        clear_old_target = Some(did.clone());
                                        let mid = village_map_for_gender(rt.gender);
                                        let now = now_unix_ms();
                                        sess.dummies.insert(
                                            account_id.to_string(),
                                            DummySlot {
                                                target_id: account_id.to_string(),
                                                target_is_ephem: false,
                                                gender: rt.gender.clamp(0, 2),
                                                map_id: mid,
                                                zone_id: -1,
                                                target_char: String::new(),
                                                ready: false,
                                                spawned_at_ms: now,
                                                last_hb_ms: now,
                                                last_prog_ms: now,
                                                hunters: HashSet::new(),
                                                last_diag: String::new(),
                                            },
                                        );
                                        swap_to_target = Some((account_id.to_string(), mid, sess.mode.clone()));
                                        break;
                                    }
                                }
                                clear_old_target = Some(did);
                            }
                        }
                    }
                    if sess.hunters.is_empty() && sess.dummies.is_empty() && stop_ephems.is_empty() {
                        empty_sv = Some(sv.clone());
                    }
                    break;
                }
            }
            if let Some(sv) = empty_sv {
                g.by_server.remove(&sv);
            }
        }

        for (sv, eid) in stop_ephems {
            self.stop_and_clear_dummy(&sv, &eid, false);
        }
        if let Some(old_t) = clear_old_target {
            let _ = self.hub.send_to(&old_t, "challenge_clear", None);
        }
        if let Some((new_t, mid, mode)) = swap_to_target {
            self.send_dummy_target_assign(&new_t, mid, &mode, &[]);
        }
    }

    fn spawn_ephemeral_dummy(self: &Arc<Self>, server_id: &str, gender: i32) {
        let Some(server) = self.store.get_server_by_id(server_id) else { return };
        let g_clamped = gender.clamp(0, 2);
        let map_id = village_map_for_gender(g_clamped);
        let all_accs = self.store.get_accounts();
        let (ephem_id, acc, prof, slot_num, total_dummies, hunter_cnt) = {
            let mut g = self.challenge.lock().unwrap();
            let Some(sess) = g.by_server.get_mut(server_id) else { return };
            if sess.dummies.len() >= MAX_DUMMIES_PER_SERVER {
                return;
            }
            let now = now_unix_ms();
            let seq = sess.next_dummy_seq;
            sess.next_dummy_seq += 1;
            let eid = format!(
                "{}{}_s{}_{}",
                EPHEM_CHALLENGE_PREFIX,
                server_id,
                seq,
                now % 1_000_000
            );
            let hunter_proxies: Vec<(i32, String, String)> = sess
                .hunters
                .values()
                .filter_map(|h| {
                    all_accs
                        .iter()
                        .find(|x| x.id == h.account_id)
                        .map(|x| (h.gender, x.proxy_id.clone(), x.custom_proxy.clone()))
                })
                .collect();
            let (inh_pid, inh_custom) =
                select_dummy_proxy_from_hunters(&hunter_proxies, g_clamped, seq);
            let mut a = Account {
                id: eid.clone(),
                server_id: server_id.to_string(),
                account_role: "pvp_dummy".into(),
                proxy_id: inh_pid,
                custom_proxy: inh_custom,
                zone_mode: "empty".into(),
                preferred_gender: g_clamped,
                ..Default::default()
            };
            if sess.mode == "custom_helper" && !sess.helpers.is_empty() {
                let idx = sess.helper_cursor % sess.helpers.len();
                sess.helper_cursor = sess.helper_cursor.wrapping_add(1);
                if let Some((u, p, is_g)) = parse_helper_line(&sess.helpers[idx]) {
                    a.username = u;
                    a.password = p;
                    a.is_guest_user = is_g;
                } else {
                    a.pending_reg = true;
                    a.is_guest_user = true;
                }
            } else {
                a.pending_reg = true;
                a.is_guest_user = true;
            }
            let p = FarmProfile {
                char_name_prefix: "bia".into(),
                headless_mode: true,
                ..Default::default()
            };
            sess.dummies.insert(
                eid.clone(),
                DummySlot {
                    target_id: eid.clone(),
                    target_is_ephem: true,
                    gender: g_clamped,
                    map_id,
                    zone_id: -1,
                    target_char: String::new(),
                    ready: false,
                    spawned_at_ms: now,
                    last_hb_ms: now,
                    last_prog_ms: now,
                    hunters: HashSet::new(),
                    last_diag: String::new(),
                },
            );
            sess.last_spawn_ms = now;
            let total_d = sess.dummies.len();
            let hc = sess.hunters.values().filter(|h| h.gender == g_clamped).count();
            g.ephem_to_server.insert(eid.clone(), server_id.to_string());
            (eid, a, p, seq, total_d, hc)
        };

        let cfg = self.store.get_settings();
        let (proxy_str, proxy_type, proxy_label) = self.resolve_proxy_for_account(&acc, &cfg);
        self.add_log(
            "INFO",
            server_id,
            &format!(
                "Mở bia NV#16 #{} ({} · Map {} · {} thợ săn, tổng {} bia · {})",
                slot_num,
                planet_label(g_clamped),
                map_id,
                hunter_cnt,
                total_dummies,
                proxy_label
            ),
        );
        let spec = SwarmLaunchSpec {
            account: acc,
            server,
            profile: prof,
            proxy_str,
            proxy_type,
            hub_port: self.hub.port(),
            clan_join_mode: String::new(),
        };
        let mgr = self.clone();
        let sv_owned = server_id.to_string();
        tokio::spawn(async move {
            if let Err(e) = mgr.shards.start_account(spec).await {
                mgr.add_log("WARN", &ephem_id, &format!("Mở bia NV#16 lỗi: {}", e));
                mgr.stop_and_clear_dummy(&sv_owned, &ephem_id, true);
            }
        });
    }

    fn try_pair_self_spar(&self, server_id: &str) {
        let accounts = self.store.get_accounts();
        let runtimes = self.state.lock().unwrap().runtimes.clone();
        let mut chosen: Option<(String, i32, String, Vec<i32>)> = None;
        {
            let mut g = self.challenge.lock().unwrap();
            let Some(sess) = g.by_server.get_mut(server_id) else { return };
            if !sess.dummies.is_empty() {
                return;
            }
            let now = now_unix_ms();
            if sess.hunters.len() >= 2 {
                if let Some(hid) = sess.hunters.keys().next().cloned() {
                    if let Some(h) = sess.hunters.remove(&hid) {
                        let mid = village_map_for_gender(h.gender);
                        let av = sess.avoid_zones_for(mid, &hid);
                        sess.dummies.insert(
                            hid.clone(),
                            DummySlot {
                                target_id: hid.clone(),
                                target_is_ephem: false,
                                gender: h.gender.clamp(0, 2),
                                map_id: mid,
                                zone_id: -1,
                                target_char: String::new(),
                                ready: false,
                                spawned_at_ms: now,
                                last_hb_ms: now,
                                last_prog_ms: now,
                                hunters: HashSet::new(),
                                last_diag: String::new(),
                            },
                        );
                        chosen = Some((hid, mid, sess.mode.clone(), av));
                    }
                }
            } else {
                for acc in &accounts {
                    if acc.server_id != server_id
                        || matches!(acc.account_role.as_str(), "clan_leader" | "gold_mule")
                        || sess.hunters.contains_key(&acc.id)
                    {
                        continue;
                    }
                    if let Some(rt) = runtimes.get(&acc.id) {
                        if rt.running && rt.connected && rt.task_id >= 2 {
                            let mid = village_map_for_gender(rt.gender);
                            let av = sess.avoid_zones_for(mid, &acc.id);
                            sess.dummies.insert(
                                acc.id.clone(),
                                DummySlot {
                                    target_id: acc.id.clone(),
                                    target_is_ephem: false,
                                    gender: rt.gender.clamp(0, 2),
                                    map_id: mid,
                                    zone_id: -1,
                                    target_char: String::new(),
                                    ready: false,
                                    spawned_at_ms: now,
                                    last_hb_ms: now,
                                    last_prog_ms: now,
                                    hunters: HashSet::new(),
                                    last_diag: String::new(),
                                },
                            );
                            chosen = Some((acc.id.clone(), mid, sess.mode.clone(), av));
                            break;
                        }
                    }
                }
            }
        }
        if let Some((tid, mid, mode, av)) = chosen {
            self.send_dummy_target_assign(&tid, mid, &mode, &av);
        }
    }

    pub fn stop_and_clear_dummy(&self, server_id: &str, ephem_id: &str, advance_helper: bool) {
        let _ = self.hub.send_to(ephem_id, "exit", None);
        self.hub.disconnect(ephem_id);
        self.shards.stop_account(ephem_id);
        self.state.lock().unwrap().sticky_sessions.remove(ephem_id);

        let mut affected_to_clear: Vec<String> = Vec::new();
        let mut reassigned: Vec<(String, i32, i32, String, String)> = Vec::new();
        {
            let mut g = self.challenge.lock().unwrap();
            g.ephem_to_server.remove(ephem_id);
            if let Some(sess) = g.by_server.get_mut(server_id) {
                let removed = sess.dummies.remove(ephem_id);
                if advance_helper {
                    sess.helper_cursor = sess.helper_cursor.wrapping_add(1);
                }
                if let Some(slot) = removed {
                    for hid in slot.hunters {
                        if let Some(hm) = sess.hunters.get_mut(&hid) {
                            if hm.assigned_dummy_id.as_deref() == Some(ephem_id) {
                                hm.assigned_dummy_id = None;
                                hm.last_assigned_sig.clear();
                                affected_to_clear.push(hid);
                            }
                        }
                    }
                }
                // Immediately reassign orphaned hunters to any other healthy dummy if available!
                reassigned = sess.rebalance_assignments();
                let reassigned_set: HashSet<&str> =
                    reassigned.iter().map(|(h, _, _, _, _)| h.as_str()).collect();
                affected_to_clear.retain(|h| !reassigned_set.contains(h.as_str()));
            }
        }
        for hid in affected_to_clear {
            let _ = self.hub.send_to(&hid, "challenge_clear", None);
        }
        for (hid, mid, zid, tchar, md) in reassigned {
            self.send_hunter_assign(&hid, mid, zid, &tchar, &md);
        }
    }

    pub fn stop_all_challenge_dummies(&self) {
        let dummies: Vec<(String, String)> = {
            let mut g = self.challenge.lock().unwrap();
            let list: Vec<_> = g.ephem_to_server.drain().map(|(e, s)| (s, e)).collect();
            g.by_server.clear();
            list
        };
        for (_, eid) in dummies {
            let _ = self.hub.send_to(&eid, "exit", None);
            self.hub.disconnect(&eid);
            self.shards.stop_account(&eid);
            self.state.lock().unwrap().sticky_sessions.remove(&eid);
        }
    }

    pub fn on_challenge_client_disconnect(&self, account_id: &str) {
        if Self::is_ephem_challenge_dummy(account_id) {
            let sv = self
                .challenge
                .lock()
                .unwrap()
                .ephem_to_server
                .get(account_id)
                .cloned();
            if let Some(sv_id) = sv {
                self.stop_and_clear_dummy(&sv_id, account_id, false);
            }
            return;
        }
        self.on_challenge_done(account_id);
    }

    pub fn tick_challenge_sessions(self: &Arc<Self>) {
        let now = now_unix_ms();
        let runtimes = self.state.lock().unwrap().runtimes.clone();
        let mut to_clear: Vec<String> = Vec::new();
        let mut to_kill_dummy: Vec<(String, String, &'static str, String)> = Vec::new();
        let mut to_pair: Vec<String> = Vec::new();

        {
            let mut g = self.challenge.lock().unwrap();
            for (sv, sess) in g.by_server.iter_mut() {
                let mut removed_hunters = Vec::new();
                sess.hunters.retain(|hid, h| {
                    let expired = now - h.last_seen_ms > HUNTER_TTL_MS;
                    let past_nv16 = runtimes.get(hid).map(|rt| rt.task_id > 16 || (rt.task_id == 16 && rt.task_index > 0)).unwrap_or(false);
                    if expired || past_nv16 { to_clear.push(hid.clone()); removed_hunters.push(hid.clone()); false } else { true }
                });
                for hid in &removed_hunters {
                    for d in sess.dummies.values_mut() { d.hunters.remove(hid); }
                }
                if sess.hunters.is_empty() {
                    for d in sess.dummies.values() {
                        if d.target_is_ephem { to_kill_dummy.push((sv.clone(), d.target_id.clone(), "empty", d.last_diag.clone())); }
                    }
                    continue;
                }
                for d in sess.dummies.values() {
                    if !d.target_is_ephem { continue; }
                    if !d.ready && now - d.spawned_at_ms > DUMMY_READY_MAX_MS {
                        to_kill_dummy.push((sv.clone(), d.target_id.clone(), "stale_ready", d.last_diag.clone()));
                    } else if now - d.last_hb_ms > DUMMY_HB_MAX_MS {
                        to_kill_dummy.push((sv.clone(), d.target_id.clone(), "stale_hb", d.last_diag.clone()));
                    } else if d.ready && !d.hunters.is_empty() && now - d.last_prog_ms > ZERO_PROG_MAX_MS {
                        to_kill_dummy.push((sv.clone(), d.target_id.clone(), "zero_prog", d.last_diag.clone()));
                    }
                }
                if sess.mode == "self_spar" && sess.dummies.is_empty() { to_pair.push(sv.clone()); }
            }
        }

        for hid in to_clear { let _ = self.hub.send_to(&hid, "challenge_clear", None); }
        for (sv, eid, reason, diag) in to_kill_dummy {
            if reason != "empty" {
                self.add_log("WARN", &sv, &format!("Thu hồi bia NV#16 {} ({} · {})", eid, reason, diag));
            }
            self.stop_and_clear_dummy(&sv, &eid, reason != "empty");
        }

        // Single clean scale-up / replacement pass AFTER dead dummies are removed (never double-spawns!)
        let mut to_spawn_extra: Vec<(String, i32)> = Vec::new();
        {
            let mut g = self.challenge.lock().unwrap();
            let now2 = now_unix_ms();
            for (sv, sess) in g.by_server.iter_mut() {
                if sess.hunters.is_empty() || sess.mode == "self_spar" {
                    continue;
                }
                if now2 - sess.last_spawn_ms >= SPAWN_STAGGER_MS {
                    if let Some(pg) = sess.pick_underprovisioned_planet(None, None) {
                        sess.last_spawn_ms = now2;
                        to_spawn_extra.push((sv.clone(), pg));
                    }
                }
            }
        }
        for (sv, pg) in to_spawn_extra {
            self.spawn_ephemeral_dummy(&sv, pg);
        }
        for sv in to_pair {
            self.try_pair_self_spar(&sv);
        }
    }
}
