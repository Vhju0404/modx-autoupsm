use std::collections::HashMap;
use std::sync::Arc;

use crate::model::{now_unix_ms, Account, AccountRuntime, ClanTarget};
use super::clan::stops_at_clan_quest_without_creating;
use super::Manager;

pub struct GoldPumpSession {
    pub mule_id: String,
    pub receiver_id: String,
    pub receiver_char: String,
    pub spot_map: i32,
    pub spot_zone: i32,
    pub gold_need: i64,
    pub state: String, // "waiting_mule" | "spot_selected" | "dropped"
    pub updated_ms: i64,
}

pub struct PvpKillSession {
    pub server_id: String,
    pub hunter_id: String,
    pub target_ids: Vec<String>,
    pub spot_map: i32,
    pub spot_zone: i32,
    pub updated_ms: i64,
}

pub struct SquadClanState {
    pub server_id: String,
    pub clan_id: i32,
    pub clan_name: String,
    pub leader_id: String,
    pub max_member: i32,
    pub assigned_members: Vec<String>,
    pub created_ms: i64,
    pub last_activity_ms: i64,
    pub leader_offline_since_ms: i64,
}

fn today_vn_str() -> String {
    let secs = (now_unix_ms() / 1000) + 7 * 3600;
    let days = secs / 86_400;
    format!("d{}", days)
}

fn is_busy_main_quest_for_pvp(rt: &AccountRuntime) -> bool {
    if rt.fsm_state == "QUEST" || rt.status_text.starts_with("Làm NV#") {
        return true;
    }
    if rt.task_id <= 12 || rt.task_id == 13 || rt.task_id == 16 {
        return true;
    }
    if (rt.task_id == 14 || rt.task_id == 15) && rt.task_index >= 1 {
        return true;
    }
    if rt.map_id == 46 || (rt.map_id == 47 && rt.task_id < 12) {
        return true;
    }
    false
}

fn is_squad_clan_eligible(rt: &AccountRuntime) -> bool {
    if !rt.running || !rt.connected || rt.char_name.is_empty() || rt.has_clan {
        return false;
    }
    if rt.task_id >= 12 {
        return true;
    }
    if rt.task_id >= 10 {
        let low = rt.task_title.to_lowercase();
        if low.contains("bang hội") || low.contains("vào 1 bang") || low.contains("gia nhập bang") {
            return true;
        }
    }
    false
}

/// Resolve total member cap for an auto-created squad clan (including the founder).
/// Enforces `prof_max_clones` (1..=20) clamped by server `clan_max` (Lv1 default 10):
/// e.g. `prof_max_clones = 9`, `server_clan_max = 10` => `9` (1 founder + 8 members, 1 free slot left).
pub fn resolve_squad_clan_cap(server_clan_max: i32, prof_max_clones: i32) -> i32 {
    let srv = if server_clan_max > 0 { server_clan_max.clamp(1, 20) } else { 10 };
    if prof_max_clones > 0 {
        srv.min(prof_max_clones.clamp(1, 20))
    } else {
        srv
    }
}

impl Manager {
    pub fn try_elect_auto_create_clans(&self, by_sv: &HashMap<String, Vec<String>>) {
        let cfg = self.store.get_clan_config();
        if !cfg.enabled || !matches!(cfg.auto_create_mode.as_str(), "gold_mule" | "daily_quest") {
            return;
        }
        let clans = self.store.get_clans();
        let now = now_unix_ms();
        let mut elected: Vec<(String, String)> = Vec::new();
        {
            let mut cs = self.clan_state.lock().unwrap();
            cs.active_auto_creators.retain(|_, (_, ts)| now - *ts < 600_000);
            for (sv, pool) in by_sv {
                if pool.is_empty() || cs.active_auto_creators.contains_key(sv) {
                    continue;
                }
                let has_open = clans.iter().any(|c| c.server_id == *sv && matches!(c.status.as_str(), "ready" | "accepting"));
                if has_open {
                    continue;
                }
                if cfg.auto_create_target_count > 0 {
                    let auto_cnt = clans.iter().filter(|c| c.server_id == *sv && c.mode == "auto_created").count() as i32;
                    if auto_cnt >= cfg.auto_create_target_count {
                        continue;
                    }
                }
                let founder = pool[0].clone();
                cs.active_auto_creators.insert(sv.clone(), (founder.clone(), now));
                elected.push((sv.clone(), founder));
            }
        }
        for (_, founder) in elected {
            let _ = self.hub.send_to(
                &founder,
                "clan_create_assign",
                Some(serde_json::json!({
                    "method": cfg.auto_create_mode,
                    "gold_need": cfg.auto_create_gold_need,
                    "name_prefix": cfg.auto_create_name_prefix,
                    "daily_level": cfg.daily_level,
                    "daily_do_mob": cfg.daily_do_mob,
                    "daily_do_gold": cfg.daily_do_gold,
                    "daily_do_kill": cfg.daily_do_kill,
                    "daily_do_thief": cfg.daily_do_thief,
                    "sll_pipeline": true,
                })),
            );
        }
    }

    pub fn on_gold_mule_hello(&self, mule_id: &str) {
        let assign_data = {
            let cs = self.clan_state.lock().unwrap();
            cs.gold_pumps.get(mule_id).map(|s| {
                (s.receiver_id.clone(), s.receiver_char.clone(), s.spot_map, s.spot_zone)
            })
        };
        if let Some((rec_id, rec_char, smap, szone)) = assign_data {
            let fleet_chars = self.collect_fleet_char_names();
            let _ = self.hub.send_to(
                mule_id,
                "gold_pump_assign",
                Some(serde_json::json!({
                    "role": "mule",
                    "receiver_id": rec_id,
                    "receiver_char": rec_char,
                    "spot_map": smap,
                    "spot_zone": szone,
                    "allowed_chars": fleet_chars,
                })),
            );
        }
    }

    fn collect_fleet_char_names(&self) -> Vec<String> {
        let mut out = Vec::new();
        for rt in self.state.lock().unwrap().runtimes.values() {
            if !rt.char_name.is_empty() && !out.iter().any(|x| x == &rt.char_name) {
                out.push(rt.char_name.clone());
            }
        }
        out
    }

    pub fn handle_aux_clan_event(self: &Arc<Self>, account_id: &str, kind: &str, message: &str) -> bool {
        match kind {
            "clan_created" => {
                let parts: Vec<&str> = message.split('|').collect();
                let cid = parts.first().and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
                let cname = parts.get(1).map(|s| s.trim().to_string()).unwrap_or_default();
                let curr = parts.get(2).and_then(|s| s.parse::<i32>().ok()).unwrap_or(1);
                let max = parts.get(3).and_then(|s| s.parse::<i32>().ok()).unwrap_or(10);
                let char_name = parts.get(4).map(|s| s.trim().to_string()).unwrap_or_default();
                let Some(acc) = self.store.get_account_by_id(account_id) else { return true };
                {
                    let mut cs = self.clan_state.lock().unwrap();
                    cs.ready_pool.remove(account_id);
                    cs.active_auto_creators.retain(|_, (aid, _)| aid != account_id);
                    cs.squad_active_founder.retain(|_, aid| aid != account_id);
                }
                let cfg = self.store.get_clan_config();
                if cfg.enabled {
                    let ct = ClanTarget {
                        id: format!("clan_auto_{}_{}", acc.server_id, cid),
                        mode: "auto_created".into(),
                        server_id: acc.server_id.clone(),
                        clan_id: cid,
                        clan_name: cname.clone(),
                        leader_account_id: account_id.to_string(),
                        leader_username: acc.username.clone(),
                        leader_char_name: char_name,
                        curr_member: curr,
                        max_member: max.max(10),
                        quota: cfg.clones_per_clan,
                        status: "ready".into(),
                        updated_at: now_unix_ms(),
                        ..Default::default()
                    };
                    let _ = self.store.append_clan(ct);
                    let mgr = self.clone();
                    tokio::spawn(async move { mgr.coordinate_clan_pool_now().await });
                } else {
                    let prof_cap = self
                        .store
                        .get_profile_by_id(&acc.profile_id)
                        .map(|p| p.max_clones_per_clan)
                        .unwrap_or(0);
                    let eff_cap = resolve_squad_clan_cap(max, prof_cap);
                    if curr.max(1) >= eff_cap {
                        let _ = self.hub.send_to(account_id, "clan_leader_release", None);
                    } else {
                        let key = format!("{}:{}", acc.server_id, cid);
                        let now = now_unix_ms();
                        self.clan_state.lock().unwrap().squad_clans.insert(
                            key,
                            SquadClanState {
                                server_id: acc.server_id,
                                clan_id: cid,
                                clan_name: cname.clone(),
                                leader_id: account_id.to_string(),
                                max_member: eff_cap,
                                assigned_members: Vec::new(),
                                created_ms: now,
                                last_activity_ms: now,
                                leader_offline_since_ms: 0,
                            },
                        );
                    }
                }
                self.add_log("LOOT", &acc.username, &format!("Đã tạo Bang [{}] (ID={})", cname, cid));
                self.notify_ui();
                true
            }
            "gold_need" => {
                let parts: Vec<&str> = message.split('|').collect();
                let need_gold = parts.first().and_then(|s| s.parse::<i64>().ok()).unwrap_or(10_000);
                let gender = parts.get(1).and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
                let rec_char = parts.get(2).map(|s| s.trim().to_string()).unwrap_or_default();
                let Some(rec_acc) = self.store.get_account_by_id(account_id) else { return true };
                let cfg = self.store.get_clan_config();
                let spot_map = if cfg.gold_mule_spot_map >= 0 { cfg.gold_mule_spot_map } else { 42 + gender.clamp(0, 2) };
                let spot_zone = cfg.gold_mule_zone_id;

                let mules: Vec<Account> = self
                    .store
                    .get_accounts()
                    .into_iter()
                    .filter(|a| a.account_role == "gold_mule" && a.server_id == rec_acc.server_id)
                    .collect();
                if mules.is_empty() {
                    return true;
                }
                // Serialize 1 receiver per gold mule (GEMINI.md Rule #7.2)
                let chosen = {
                    let cs = self.clan_state.lock().unwrap();
                    if cs.gold_pumps.values().any(|s| s.receiver_id == account_id) {
                        return true;
                    }
                    mules
                        .iter()
                        .find(|m| !cs.gold_pumps.contains_key(&m.id) && self.hub.is_connected(&m.id))
                        .or_else(|| mules.iter().find(|m| !cs.gold_pumps.contains_key(&m.id)))
                        .cloned()
                };
                let Some(mule) = chosen else { return true };
                {
                    let mut cs = self.clan_state.lock().unwrap();
                    cs.gold_pumps.insert(
                        mule.id.clone(),
                        GoldPumpSession {
                            mule_id: mule.id.clone(),
                            receiver_id: account_id.to_string(),
                            receiver_char: rec_char.clone(),
                            spot_map,
                            spot_zone,
                            gold_need: need_gold,
                            state: "waiting_mule".into(),
                            updated_ms: now_unix_ms(),
                        },
                    );
                }
                if self.hub.is_connected(&mule.id) {
                    self.on_gold_mule_hello(&mule.id);
                } else {
                    let mgr = self.clone();
                    let mid = mule.id.clone();
                    tokio::spawn(async move { let _ = mgr.start_one_internal(&mid, None, false).await; });
                }
                true
            }
            "gold_mule_spot" => {
                let parts: Vec<&str> = message.split('|').collect();
                if parts.len() < 3 { return true; }
                let rec_id = parts[0].trim().to_string();
                let smap = parts[1].trim().parse::<i32>().unwrap_or(-1);
                let szone = parts[2].trim().parse::<i32>().unwrap_or(-1);
                let gold_need = {
                    let mut cs = self.clan_state.lock().unwrap();
                    if let Some(s) = cs.gold_pumps.get_mut(account_id) {
                        s.spot_map = smap;
                        s.spot_zone = szone;
                        s.state = "spot_selected".into();
                        s.updated_ms = now_unix_ms();
                        s.gold_need
                    } else {
                        10_000
                    }
                };
                let _ = self.hub.send_to(
                    &rec_id,
                    "gold_pump_assign",
                    Some(serde_json::json!({
                        "role": "receiver",
                        "mule_id": account_id,
                        "spot_map": smap,
                        "spot_zone": szone,
                        "gold_need": gold_need,
                    })),
                );
                true
            }
            "gold_spot_ready" => {
                let parts: Vec<&str> = message.split('|').collect();
                let smap = parts.first().and_then(|s| s.parse::<i32>().ok()).unwrap_or(-1);
                let szone = parts.get(1).and_then(|s| s.parse::<i32>().ok()).unwrap_or(-1);
                let rchar = parts.get(2).map(|s| s.trim().to_string()).unwrap_or_default();
                let mule_id = self
                    .clan_state
                    .lock()
                    .unwrap()
                    .gold_pumps
                    .values()
                    .find(|s| s.receiver_id == account_id)
                    .map(|s| s.mule_id.clone());
                if let Some(mid) = mule_id {
                    let _ = self.hub.send_to(
                        &mid,
                        "gold_receiver_ready",
                        Some(serde_json::json!({
                            "receiver_id": account_id,
                            "receiver_char": rchar,
                            "spot_map": smap,
                            "spot_zone": szone,
                        })),
                    );
                }
                true
            }
            "gold_dropped" => {
                let parts: Vec<&str> = message.split('|').collect();
                if parts.len() < 5 { return true; }
                let rec_id = parts[0].trim().to_string();
                let smap = parts[1].trim().parse::<i32>().unwrap_or(-1);
                let szone = parts[2].trim().parse::<i32>().unwrap_or(-1);
                let dx = parts[3].trim().parse::<i32>().unwrap_or(0);
                let dy = parts[4].trim().parse::<i32>().unwrap_or(0);
                let mcid = parts.get(5).and_then(|s| s.trim().parse::<i32>().ok()).unwrap_or(0);
                {
                    let mut cs = self.clan_state.lock().unwrap();
                    if let Some(s) = cs.gold_pumps.get_mut(account_id) {
                        s.state = "dropped".into();
                        s.updated_ms = now_unix_ms();
                    }
                }
                let _ = self.hub.send_to(
                    &rec_id,
                    "gold_pump_dropped",
                    Some(serde_json::json!({
                        "spot_map": smap,
                        "spot_zone": szone,
                        "drop_x": dx,
                        "drop_y": dy,
                        "mule_char_id": mcid,
                    })),
                );
                true
            }
            "gold_picked" => {
                let mule_id = {
                    let mut cs = self.clan_state.lock().unwrap();
                    let found = cs.gold_pumps.iter().find(|(_, s)| s.receiver_id == account_id).map(|(k, _)| k.clone());
                    if let Some(ref k) = found {
                        cs.gold_pumps.remove(k);
                    }
                    found
                };
                if let Some(mid) = mule_id {
                    let _ = self.hub.send_to(&mid, "gold_pump_ack", Some(serde_json::json!({ "receiver_id": account_id })));
                }
                true
            }
            "daily_kill_need" => {
                self.on_daily_kill_need(account_id, message);
                true
            }
            "daily_kill_done" => {
                self.release_pvp_session(account_id);
                true
            }
            "daily_gold_failed" => {
                let today = today_vn_str();
                {
                    let mut cs = self.clan_state.lock().unwrap();
                    cs.daily_exhausted_day.insert(account_id.to_string(), today);
                    cs.squad_active_founder.retain(|_, aid| aid != account_id);
                }
                let _ = self.hub.send_to(account_id, "clan_create_clear", None);
                self.tick_squad_clan_relay();
                true
            }
            _ => false,
        }
    }

    fn on_daily_kill_need(&self, hunter_id: &str, message: &str) {
        let parts: Vec<&str> = message.split('|').collect();
        let gender = parts.get(1).and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
        let hunter_char = parts.get(2).map(|s| s.trim().to_string()).unwrap_or_default();
        let Some(h_acc) = self.store.get_account_by_id(hunter_id) else { return };
        let now = now_unix_ms();

        let accounts = self.store.get_accounts();
        let runtimes = self.state.lock().unwrap().runtimes.clone();

        let (target_id, target_char, spot_map, spot_zone) = {
            let mut cs = self.clan_state.lock().unwrap();
            if cs.pvp_sessions.contains_key(hunter_id) {
                return;
            }
            if let Some(&last) = cs.pvp_last_need.get(hunter_id) {
                if now - last < 90_000 {
                    return;
                }
            }
            let sv_sessions = cs.pvp_sessions.values().filter(|s| s.server_id == h_acc.server_id).count();
            if sv_sessions >= 2 {
                return;
            }
            let busy_pvp: std::collections::HashSet<String> = cs
                .pvp_sessions
                .values()
                .flat_map(|s| std::iter::once(s.hunter_id.clone()).chain(s.target_ids.clone()))
                .collect();
            let founders: std::collections::HashSet<String> = cs.squad_active_founder.values().cloned().collect();

            let mut cand_non_daily = None;
            let mut cand_daily = None;
            for a in &accounts {
                if a.id == hunter_id
                    || a.server_id != h_acc.server_id
                    || matches!(a.account_role.as_str(), "clan_leader" | "gold_mule")
                    || busy_pvp.contains(&a.id)
                    || founders.contains(&a.id)
                {
                    continue;
                }
                let Some(rt) = runtimes.get(&a.id) else { continue };
                if !rt.running || !rt.connected || rt.char_name.is_empty() || rt.task_id < 8 {
                    continue;
                }
                if matches!(rt.fsm_state.as_str(), "CLAN" | "DEAD" | "PVP" | "BUFF") || is_busy_main_quest_for_pvp(rt) {
                    continue;
                }
                if rt.fsm_state != "DAILY" {
                    cand_non_daily = Some((a.id.clone(), rt.char_name.clone()));
                    break;
                } else if cand_daily.is_none() {
                    cand_daily = Some((a.id.clone(), rt.char_name.clone()));
                }
            }
            let Some((tid, tchar)) = cand_non_daily.or(cand_daily) else { return };
            let smap = gender.clamp(0, 2) * 7 + 1;
            let used_z: std::collections::HashSet<i32> = cs.pvp_sessions.values().map(|s| s.spot_zone).collect();
            let szone = (7..=13).find(|z| !used_z.contains(z)).unwrap_or(7);
            cs.pvp_last_need.insert(hunter_id.to_string(), now);
            cs.pvp_sessions.insert(
                hunter_id.to_string(),
                PvpKillSession {
                    server_id: h_acc.server_id,
                    hunter_id: hunter_id.to_string(),
                    target_ids: vec![tid.clone()],
                    spot_map: smap,
                    spot_zone: szone,
                    updated_ms: now,
                },
            );
            (tid, tchar, smap, szone)
        };

        let _ = self.hub.send_to(
            hunter_id,
            "pvp_sparring_assign",
            Some(serde_json::json!({
                "role": "hunter",
                "map_id": spot_map,
                "zone_id": spot_zone,
                "target_chars": [target_char],
            })),
        );
        let _ = self.hub.send_to(
            &target_id,
            "pvp_sparring_assign",
            Some(serde_json::json!({
                "role": "target",
                "map_id": spot_map,
                "zone_id": spot_zone,
                "hunter_char": hunter_char,
            })),
        );
    }

    fn release_pvp_session(&self, hunter_id: &str) {
        let removed = self.clan_state.lock().unwrap().pvp_sessions.remove(hunter_id);
        if let Some(s) = removed {
            let _ = self.hub.send_to(&s.hunter_id, "pvp_sparring_clear", None);
            for tid in s.target_ids {
                let _ = self.hub.send_to(&tid, "pvp_sparring_clear", None);
            }
        }
    }

    pub fn on_aux_client_disconnect(&self, account_id: &str) {
        let pvp_to_clear: Vec<String> = {
            let mut cs = self.clan_state.lock().unwrap();
            cs.active_auto_creators.retain(|_, (aid, _)| aid != account_id);
            cs.squad_active_founder.retain(|_, aid| aid != account_id);
            cs.gold_pumps.retain(|mid, s| mid != account_id && s.receiver_id != account_id);
            cs.pvp_sessions
                .iter()
                .filter(|(hid, s)| hid.as_str() == account_id || s.target_ids.iter().any(|t| t == account_id))
                .map(|(hid, _)| hid.clone())
                .collect()
        };
        for hid in pvp_to_clear {
            self.release_pvp_session(&hid);
        }
    }

    pub fn tick_auto_create_and_helpers(self: &Arc<Self>) {
        let now = now_unix_ms();
        let expired_pvp: Vec<String> = {
            let mut cs = self.clan_state.lock().unwrap();
            cs.gold_pumps.retain(|_, s| now - s.updated_ms <= 120_000);
            cs.pvp_sessions
                .iter()
                .filter(|(_, s)| now - s.updated_ms > 95_000)
                .map(|(k, _)| k.clone())
                .collect()
        };
        for hid in expired_pvp {
            self.release_pvp_session(&hid);
        }
        self.tick_squad_clan_relay();
        self.tick_challenge_sessions();
    }

    pub fn tick_squad_clan_relay(&self) {
        let cfg = self.store.get_clan_config();
        // Rule #7.2: disable squad relay when SLL ClanPipeline is enabled
        if cfg.enabled {
            return;
        }
        let accounts = self.store.get_accounts();
        let profiles: HashMap<String, crate::model::FarmProfile> = self.store.get_profiles().into_iter().map(|p| (p.id.clone(), p)).collect();
        let runtimes = self.state.lock().unwrap().runtimes.clone();
        let now = now_unix_ms();
        let today = today_vn_str();

        // Filter eligible accounts per server
        let mut clanless_by_sv: HashMap<String, Vec<(Account, AccountRuntime, crate::model::FarmProfile)>> = HashMap::new();
        let mut leaders_by_sv: HashMap<String, Vec<(Account, AccountRuntime, i32)>> = HashMap::new();
        let mut acc_prof_cap: HashMap<String, i32> = HashMap::new();

        for acc in accounts {
            if matches!(acc.account_role.as_str(), "clan_leader" | "gold_mule") {
                continue;
            }
            let Some(prof) = profiles.get(&acc.profile_id) else { continue };
            acc_prof_cap.insert(acc.id.clone(), prof.max_clones_per_clan);
            if !matches!(prof.profile_clan_mode.as_str(), "auto_create_daily" | "auto_create_gold_mule" | "auto_create_farm") {
                continue;
            }
            if stops_at_clan_quest_without_creating(prof, &acc) {
                continue;
            }
            let Some(rt) = runtimes.get(&acc.id) else { continue };
            if rt.running && rt.connected && rt.has_clan && rt.clan_role == 0 && rt.clan_id > 0 {
                let cap = resolve_squad_clan_cap(rt.clan_max, prof.max_clones_per_clan);
                if rt.clan_curr < cap {
                    leaders_by_sv.entry(acc.server_id.clone()).or_default().push((acc, rt.clone(), cap));
                }
            } else if is_squad_clan_eligible(rt) {
                clanless_by_sv.entry(acc.server_id.clone()).or_default().push((acc, rt.clone(), prof.clone()));
            }
        }

        let mut cmds: Vec<(String, &'static str, Option<serde_json::Value>)> = Vec::new();
        {
            let mut cs = self.clan_state.lock().unwrap();
            // Phase 0: Reopen existing leader with room
            for (sv, ldrs) in &leaders_by_sv {
                if clanless_by_sv.get(sv).map(|v| v.is_empty()).unwrap_or(true) {
                    continue;
                }
                for (acc, rt, eff_cap) in ldrs {
                    let key = format!("{}:{}", sv, rt.clan_id);
                    cs.squad_clans.entry(key).or_insert_with(|| SquadClanState {
                        server_id: sv.clone(),
                        clan_id: rt.clan_id,
                        clan_name: rt.clan_name.clone(),
                        leader_id: acc.id.clone(),
                        max_member: *eff_cap,
                        assigned_members: Vec::new(),
                        created_ms: now,
                        last_activity_ms: now,
                        leader_offline_since_ms: 0,
                    });
                }
            }

            // Phase 1: Fill & release open squads
            let mut remove_keys = Vec::new();
            for (key, sq) in cs.squad_clans.iter_mut() {
                if now - sq.created_ms > 900_000 {
                    cmds.push((sq.leader_id.clone(), "clan_leader_release", None));
                    remove_keys.push(key.clone());
                    continue;
                }
                let ldr_rt = runtimes.get(&sq.leader_id);
                let ldr_online = ldr_rt.map(|r| r.running && r.connected).unwrap_or(false);
                if !ldr_online {
                    if sq.leader_offline_since_ms == 0 {
                        sq.leader_offline_since_ms = now;
                    } else if now - sq.leader_offline_since_ms > 60_000 {
                        remove_keys.push(key.clone());
                    }
                    continue;
                }
                sq.leader_offline_since_ms = 0;
                let curr_mem = ldr_rt.map(|r| r.clan_curr).unwrap_or(1).max(1);
                let ldr_prof_cap = acc_prof_cap.get(&sq.leader_id).copied().unwrap_or(0);
                let srv_max = ldr_rt.map(|r| if r.clan_max > 0 { r.clan_max } else { sq.max_member }).unwrap_or(sq.max_member);
                let max_mem = resolve_squad_clan_cap(srv_max, ldr_prof_cap);
                sq.max_member = max_mem;

                // Prune members who already joined (now counted in `curr_mem`) or went offline so slots stay exact.
                sq.assigned_members.retain(|mid| {
                    runtimes
                        .get(mid)
                        .map(|mrt| mrt.running && mrt.connected && !mrt.has_clan)
                        .unwrap_or(false)
                });

                let sv_list = clanless_by_sv.entry(sq.server_id.clone()).or_default();
                let mut newly_added = false;
                while curr_mem + (sq.assigned_members.len() as i32) < max_mem {
                    if let Some(pos) = sv_list.iter().position(|(a, _, _)| !sq.assigned_members.contains(&a.id)) {
                        let (m_acc, _, _) = sv_list.remove(pos);
                        sq.assigned_members.push(m_acc.id.clone());
                        cmds.push((
                            m_acc.id,
                            "clan_assign",
                            Some(serde_json::json!({
                                "clan_id": sq.clan_id,
                                "clan_name": sq.clan_name,
                                "mode": "wait_accept",
                            })),
                        ));
                        newly_added = true;
                        sq.last_activity_ms = now;
                    } else {
                        break;
                    }
                }

                let mut allowed = Vec::new();
                for mid in &sq.assigned_members {
                    if let Some(mrt) = runtimes.get(mid) {
                        if !mrt.has_clan && !mrt.char_name.is_empty() {
                            allowed.push(mrt.char_name.clone());
                        }
                    }
                }
                let all_joined = sq.assigned_members.is_empty();
                if newly_added || !allowed.is_empty() {
                    cmds.push((
                        sq.leader_id.clone(),
                        "clan_leader_config",
                        Some(serde_json::json!({
                            "accept_all": false,
                            "allowed_chars": allowed,
                            "promote": true,
                        })),
                    ));
                }

                let idle = now - sq.last_activity_ms;
                let rem_clanless = sv_list.len();
                if curr_mem >= max_mem
                    || (all_joined && rem_clanless == 0 && curr_mem > 1 && idle >= 12_000)
                    || (all_joined && idle >= 90_000)
                {
                    cmds.push((sq.leader_id.clone(), "clan_leader_release", None));
                    remove_keys.push(key.clone());
                }
            }
            for k in remove_keys {
                cs.squad_clans.remove(&k);
            }

            // Phase 2: Elect single founder per server when no open squad exists
            for (sv, mut cands) in clanless_by_sv {
                let has_open_sq = cs.squad_clans.values().any(|s| s.server_id == sv);
                if has_open_sq || cands.is_empty() {
                    if let Some(old_f) = cs.squad_active_founder.remove(&sv) {
                        cmds.push((old_f, "clan_create_clear", None));
                    }
                    continue;
                }
                cands.sort_by(|a, b| {
                    let a_ex = cs.daily_exhausted_day.get(&a.0.id).map(|d| d == &today).unwrap_or(false);
                    let b_ex = cs.daily_exhausted_day.get(&b.0.id).map(|d| d == &today).unwrap_or(false);
                    a_ex.cmp(&b_ex).then(b.1.gold.cmp(&a.1.gold)).then(a.0.id.cmp(&b.0.id))
                });
                if let Some(cur_f) = cs.squad_active_founder.get(&sv).cloned() {
                    let cur_gold = runtimes.get(&cur_f).map(|r| r.gold).unwrap_or(0);
                    let cur_alive = cands.iter().any(|(a, _, _)| a.id == cur_f);
                    let best_has_10k = cands[0].1.gold >= 10_000 && cands[0].0.id != cur_f;
                    if cur_alive && !(cur_gold < 10_000 && best_has_10k) {
                        continue;
                    }
                    cmds.push((cur_f, "clan_create_clear", None));
                    cs.squad_active_founder.remove(&sv);
                }
                let (best_acc, _, best_prof) = &cands[0];
                let all_ex = cands.iter().all(|(a, _, _)| cs.daily_exhausted_day.get(&a.id).map(|d| d == &today).unwrap_or(false));
                let method = match best_prof.profile_clan_mode.as_str() {
                    "auto_create_gold_mule" => "gold_mule",
                    "auto_create_daily" if !all_ex => "daily_quest",
                    _ => "farm",
                };
                cs.squad_active_founder.insert(sv, best_acc.id.clone());
                cmds.push((
                    best_acc.id.clone(),
                    "clan_create_assign",
                    Some(serde_json::json!({
                        "method": method,
                        "gold_need": 10_000,
                        "name_prefix": "",
                        "daily_level": best_prof.daily_level,
                        "daily_do_mob": best_prof.daily_do_mob,
                        "daily_do_gold": best_prof.daily_do_gold,
                        "daily_do_kill": best_prof.daily_do_kill,
                        "daily_do_thief": best_prof.daily_do_thief,
                        "sll_pipeline": false,
                        "squad_leader": true,
                    })),
                ));
            }
        }

        for (aid, cmd, data) in cmds {
            let _ = self.hub.send_to(&aid, cmd, data);
        }
    }
}
