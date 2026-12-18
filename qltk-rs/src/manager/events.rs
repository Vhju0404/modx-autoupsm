use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rand::Rng;

use crate::hub::{CaptchaPayload, EventPayload, HubHandler, TelemetryPayload};
use crate::loot;
use crate::model::{now_unix_ms, LootHistoryEntry, LootItem};
use crate::store::layout;
use super::Manager;

pub struct ManagerHubBridge {
    pub mgr: Arc<Manager>,
}

impl HubHandler for ManagerHubBridge {
    fn validate_hello(&self, account_id: &str, username: &str, pid: u32, sig: &str) -> bool {
        self.mgr.validate_hello(account_id, username, pid, sig)
    }
    fn on_hello(&self, account_id: &str, username: &str, pid: u32, sig: &str) {
        self.mgr.handle_hello(account_id, username, pid, sig);
    }
    fn on_telemetry(&self, account_id: &str, payload: TelemetryPayload) {
        self.mgr.handle_telemetry(account_id, payload);
    }
    fn on_event(&self, account_id: &str, payload: EventPayload) {
        self.mgr.handle_event(account_id, payload);
    }
    fn on_captcha(&self, account_id: &str, payload: CaptchaPayload) {
        self.mgr.handle_captcha_request(account_id, payload);
    }
    fn on_disconnect(&self, account_id: &str) {
        self.mgr.handle_disconnect(account_id);
    }
}

fn skh_sig(it: &LootItem) -> String {
    format!("{}|{}|{}|{}", it.template_id, it.set_name, it.slot, it.stars)
}

fn count_skh_by_sig(items: &[LootItem]) -> HashMap<String, usize> {
    let mut m = HashMap::new();
    for it in items {
        if it.is_skh && !it.set_name.is_empty() {
            *m.entry(skh_sig(it)).or_insert(0) += 1;
        }
    }
    m
}

impl Manager {
    pub fn validate_hello(&self, account_id: &str, username: &str, pid: u32, sig: &str) -> bool {
        if Self::is_ephem_challenge_dummy(account_id) {
            return self.validate_challenge_dummy_hello(account_id, sig);
        }
        let Some(acc) = self.store.get_account_by_id(account_id) else {
            return false;
        };
        if !username.trim().is_empty()
            && !username.trim().eq_ignore_ascii_case(acc.username.trim())
            && !(acc.pending_reg && username.trim().to_ascii_lowercase().starts_with("user"))
        {
            return false;
        }
        if !layout::runtime_integrity_ok() || !sig.eq_ignore_ascii_case(&layout::compute_session_sig(account_id)) {
            let mut st = self.state.lock().unwrap();
            st.desired_running.remove(account_id);
            st.remove_from_queue_locked(account_id);
            st.fatal_errors.insert(account_id.to_string(), "Chữ ký phiên không hợp lệ".into());
            let rt = st.runtimes.entry(account_id.to_string()).or_default();
            rt.account_id = account_id.to_string();
            rt.fsm_state = "ERROR".into();
            rt.status_text = "Chữ ký phiên không hợp lệ".into();
            return false;
        }
        // Reject stale late hello if user explicitly stopped this account (kiem-chung-lien-thong 2b.2)
        {
            let st = self.state.lock().unwrap();
            let desired = st.desired_running.contains(account_id);
            let launching = st.launching.contains(account_id);
            let running = st.runtimes.get(account_id).map(|r| r.running).unwrap_or(false);
            if !desired && !launching && !running {
                return false;
            }
            if let Some(rt) = st.runtimes.get(account_id) {
                if rt.running && rt.pid > 0 && pid > 0 && rt.pid != pid && !self.shards.is_swarm_pid(pid) {
                    return false;
                }
            }
        }
        true
    }

    pub fn handle_hello(self: &Arc<Self>, account_id: &str, username: &str, pid: u32, _sig: &str) {
        if self.handle_challenge_dummy_hello(account_id) {
            return;
        }
        self.try_commit_pending_reg_on_hello(account_id, username);
        let Some(acc) = self.store.get_account_by_id(account_id) else {
            let _ = self.hub.send_to(account_id, "exit", None);
            self.hub.disconnect(account_id);
            return;
        };
        let prof = self.store.get_profile_by_id(&acc.profile_id).unwrap_or_default();
        let cfg = self.store.get_settings();
        let now = now_unix_ms();

        // Guard against late hello flipping stopped account back to running
        {
            let mut st = self.state.lock().unwrap();
            let desired = st.desired_running.contains(account_id);
            let launching = st.launching.contains(account_id);
            let running = st.runtimes.get(account_id).map(|r| r.running).unwrap_or(false);
            if !desired && !launching && !running {
                drop(st);
                let _ = self.hub.send_to(account_id, "exit", None);
                self.hub.disconnect(account_id);
                return;
            }
            let rt = st.runtimes.entry(account_id.to_string()).or_default();
            rt.account_id = account_id.to_string();
            rt.running = true;
            rt.connected = true;
            if pid > 0 {
                rt.pid = pid;
            }
            rt.last_heartbeat = now;
            rt.headless = !self.viewers.is_open(account_id);
        }

        let _ = self.hub.send_to(
            account_id,
            "session_sync",
            Some(serde_json::json!({
                "ack": layout::compute_server_ack(account_id),
                "tag": layout::hud_header_label(),
            })),
        );
        if let Ok(pval) = serde_json::to_value(&prof) {
            let _ = self.hub.send_to(account_id, "profile_update", Some(pval));
        }
        let _ = self.hub.send_to(account_id, "set_privacy", Some(serde_json::json!({ "enabled": cfg.privacy_mode })));

        self.on_clan_client_hello(&acc);
        self.send_charm_sync_on_hello(&acc);
        self.send_skill_learn_sync_on_hello(&acc);
        self.reset_group_farm_sig(account_id);
        self.tick_group_farm();
        self.notify_ui();
    }

    pub fn handle_telemetry(self: &Arc<Self>, account_id: &str, t: TelemetryPayload) {
        if self.handle_challenge_dummy_telemetry(account_id, &t) {
            return;
        }
        let Some(acc) = self.store.get_account_by_id(account_id) else {
            let _ = self.hub.send_to(account_id, "exit", None);
            self.hub.disconnect(account_id);
            return;
        };
        let prof = self.store.get_profile_by_id(&acc.profile_id).unwrap_or_default();
        let norm_loot = loot::normalize_items(&t.loot);
        let skh_count = norm_loot.iter().filter(|i| i.is_skh && !i.set_name.is_empty()).count() as i32;
        let star_count = norm_loot.iter().filter(|i| !i.is_skh && i.stars > 0).count() as i32;
        let planet = match t.gender {
            0 => "TĐ",
            1 => "NM",
            2 => "XD",
            _ => "",
        }
        .to_string();
        let now = now_unix_ms();

        let mut new_skh_drops: Vec<LootItem> = Vec::new();
        let mut mark_done_now = false;
        let viewer_open = self.viewers.is_open(account_id);

        {
            let mut st = self.state.lock().unwrap();
            // Do not revive stopped account on late telemetry
            if !st.desired_running.contains(account_id)
                && !st.runtimes.get(account_id).map(|r| r.running).unwrap_or(false)
            {
                return;
            }
            if !t.char_name.is_empty() {
                st.data_sync_soft_reopens.remove(account_id);
            }
            let rt = st.runtimes.entry(account_id.to_string()).or_default();
            let prev_state = rt.fsm_state.clone();
            let prev_status = rt.status_text.clone();
            let prev_map = rt.map_id;

            rt.account_id = account_id.to_string();
            rt.running = true;
            rt.connected = true;
            rt.headless = !viewer_open;
            rt.hwnd = self.viewers.get_hwnd(account_id);
            rt.paused = t.paused;
            rt.char_name = t.char_name.clone();
            rt.gender = t.gender;
            rt.planet = planet.clone();
            rt.map_id = t.map_id;
            rt.map_name = t.map_name;
            rt.zone_id = t.zone_id;
            rt.zone_players = t.zone_players;
            rt.zone_max = t.zone_max;
            rt.cx = t.cx;
            rt.cy = t.cy;
            rt.in_private_map = t.in_private_map;
            rt.ticket_remain = t.ticket_remain;
            rt.last_exp_sec = t.last_exp_sec;
            rt.hits_per_min = t.hits_per_min;
            rt.total_hits = t.total_hits;
            rt.pick_tx = t.pick_tx;
            rt.pick_ok = t.pick_ok;
            rt.reset_point_count = t.reset_point_count;
            rt.mob_blacklist_count = t.mob_blacklist_count;
            rt.target_mob = t.target_mob;
            rt.active_skill = t.active_skill;
            rt.hp = t.hp;
            rt.hp_max = t.hp_max;
            rt.mp = t.mp;
            rt.mp_max = t.mp_max;
            rt.power = t.power;
            rt.potential = t.potential;
            rt.hp_goc = t.hp_goc;
            rt.mp_goc = t.mp_goc;
            rt.sd_goc = t.sd_goc;
            rt.task_id = t.task_id;
            rt.task_index = t.task_index;
            rt.task_title = t.task_title;
            rt.milestone_mode = t.milestone_mode;
            rt.target_power = t.target_power;
            rt.progress_pct = t.progress_pct;
            rt.power_per_min = t.power_per_min;
            rt.has_clan = t.has_clan;
            rt.clan_id = t.clan_id;
            rt.clan_name = t.clan_name;
            rt.clan_curr = t.clan_curr;
            rt.clan_max = t.clan_max;
            rt.clan_role = t.clan_role;
            rt.gold = t.gold;
            rt.gem = t.gem;
            rt.gem_lock = t.gem_lock;
            rt.tdlt_minutes = t.tdlt_minutes;
            rt.has_tdlt_active = t.has_tdlt_active;
            rt.charm_summary = t.charm_summary;
            rt.charm_expiries = t.charm_expiries.clone();
            rt.skill_learn_ready_at = t.skill_learn_ready_at;
            rt.skill_learn_label = t.skill_learn_label.clone();
            rt.skill_learn_master_map = t.skill_learn_master_map;
            rt.skill_learn_master_npc = t.skill_learn_master_npc;
            rt.c_flag = t.c_flag;
            rt.has_lucky_grass = t.has_lucky_grass;
            rt.is_new_member = t.is_new_member;
            rt.mam_remain = t.mam_remain;
            rt.luck_percent = t.luck_percent;
            rt.luck_detail = t.luck_detail;
            rt.title_name = t.title_name.clone();
            rt.title_remain = t.title_remain;
            rt.title_expiry_ms = t.title_expiry_ms;
            rt.bag_used = t.bag_used;
            rt.bag_max = t.bag_max;
            rt.box_used = t.box_used;
            rt.box_max = t.box_max;
            rt.sat_bag_count = t.sat_bag_count;
            rt.sat_map_count = t.sat_map_count;
            rt.fsm_state = t.fsm_state.clone();
            rt.status_text = t.status_text.clone();
            if !t.active_proxy.is_empty() {
                rt.active_proxy = t.active_proxy;
            }
            rt.loot = norm_loot.clone();
            rt.skh_count = skh_count;
            rt.star_count = star_count;
            rt.last_heartbeat = now;

            if rt.fsm_state != prev_state || rt.status_text != prev_status || rt.map_id != prev_map {
                let entry = format!("[{}] {}", rt.fsm_state, rt.status_text);
                if rt.recent_events.last().map(|s| s.as_str()) != Some(entry.as_str()) {
                    rt.recent_events.push(entry);
                    if rt.recent_events.len() > 25 {
                        rt.recent_events.remove(0);
                    }
                }
            }

            if t.loot_ready {
                let cur_counts = count_skh_by_sig(&norm_loot);
                if let Some(seen) = st.known_loot_counts.get_mut(account_id) {
                    for (sig, &cnt) in &cur_counts {
                        let prev = seen.get(sig).copied().unwrap_or(0);
                        if cnt > prev {
                            if let Some(sample) = norm_loot.iter().find(|it| skh_sig(it) == *sig) {
                                for _ in 0..(cnt - prev) {
                                    new_skh_drops.push(sample.clone());
                                }
                            }
                            seen.insert(sig.clone(), cnt);
                        }
                    }
                } else {
                    st.known_loot_counts.insert(account_id.to_string(), cur_counts);
                }
            }

            if t.fsm_state == "DONE" && !acc.done && prof.on_milestone_done != "keep_farming" {
                st.desired_running.remove(account_id);
                st.remove_from_queue_locked(account_id);
                mark_done_now = true;
            }
        }

        if !t.charm_expiries.is_empty() {
            self.persist_charm_expiries_if_changed(account_id, &t.charm_expiries);
        }
        if !matches!(t.fsm_state.as_str(), "LOGIN" | "IDLE") && !t.char_name.is_empty() {
            self.persist_skill_learn_if_changed(
                account_id,
                t.skill_learn_ready_at,
                &t.skill_learn_label,
                t.skill_learn_master_map,
                t.skill_learn_master_npc,
            );
        }
        if !t.char_name.is_empty() || !planet.is_empty() {
            let _ = self.store.update_account_char_meta(account_id, &t.char_name, &planet);
        }
        if !t.title_name.is_empty() || t.title_expiry_ms > 0 {
            let _ = self.store.update_account_title_info(account_id, &t.title_name, t.title_expiry_ms);
        }
        if mark_done_now {
            let _ = self.store.mark_account_milestone_done(account_id, "Đạt mốc hoàn thành", t.power, t.task_id);
        }
        for it in new_skh_drops {
            self.on_new_skh_dropped(&acc, it);
        }
        self.notify_ui();
    }

    pub fn handle_event(self: &Arc<Self>, account_id: &str, e: EventPayload) {
        if self.handle_challenge_dummy_event(account_id, &e.kind, &e.message) {
            return;
        }
        let Some(acc) = self.store.get_account_by_id(account_id) else {
            let _ = self.hub.send_to(account_id, "exit", None);
            self.hub.disconnect(account_id);
            return;
        };
        let prof = self.store.get_profile_by_id(&acc.profile_id).unwrap_or_default();

        match e.kind.as_str() {
            "milestone_done" => {
                let (mut cur_pow, mut cur_task) = {
                    let st = self.state.lock().unwrap();
                    let rt = st.runtimes.get(account_id);
                    (rt.map(|r| r.power).unwrap_or(0), rt.map(|r| r.task_id).unwrap_or(0))
                };
                let low = e.message.to_lowercase();
                if cur_task < 12 && (low.contains("nv#12") || low.contains("moc_2_clan") || low.contains("vào 1 bang")) {
                    cur_task = 12;
                }
                if cur_pow == 0 { cur_pow = acc.reached_power; }
                if prof.on_milestone_done != "keep_farming" {
                    {
                        let mut st = self.state.lock().unwrap();
                        st.desired_running.remove(account_id);
                        st.remove_from_queue_locked(account_id);
                        let rt = st.runtimes.entry(account_id.to_string()).or_default();
                        rt.fsm_state = "DONE".into();
                        rt.progress_pct = 100;
                        rt.status_text = e.message.clone();
                    }
                    let _ = self.store.mark_account_milestone_done(account_id, &e.message, cur_pow, cur_task);
                    if prof.on_milestone_done.is_empty() || prof.on_milestone_done == "stop_rotate" {
                        self.schedule_stop_after_done(account_id.to_string());
                    }
                }
                self.add_log("LOOT", &acc.username, &format!("Đạt mốc: {}", e.message));
                self.send_telegram_if_enabled(
                    |c| c.notify_on_milestone,
                    &format!("milestone_{}", account_id),
                    Duration::from_secs(300),
                    &format!("<b>{}</b>\nAcc: <code>{}</code>\nĐạt mốc: {}", layout::notify_header_text(), acc.username, e.message),
                );
                self.notify_ui();
            }
            "kyc_reopen" => {
                let jitter = rand::thread_rng().gen_range(0..2000u64);
                let mgr = self.clone();
                let aid = account_id.to_string();
                tokio::spawn(async move {
                    mgr.restart_single_with_cooldown(aid, Duration::from_millis(6500 + jitter), "Khai báo 18+ -> mở lại...", false).await;
                });
            }
            "create_char_ip_limit" => {
                let (cnt, rotated) = {
                    let mut st = self.state.lock().unwrap();
                    let c = st.ip_limit_retries.entry(account_id.to_string()).or_insert(0);
                    *c += 1;
                    let cnt = *c;
                    drop(st);
                    let rot = self.rotate_sticky_session_if_supported(&acc);
                    (cnt, rot)
                };
                if rotated && cnt <= 6 {
                    let jitter = rand::thread_rng().gen_range(0..2000u64);
                    let mgr = self.clone();
                    let aid = account_id.to_string();
                    tokio::spawn(async move {
                        mgr.restart_single_with_cooldown(aid, Duration::from_millis(8000 + jitter), "Đổi IP Sticky tạo NV...", false).await;
                    });
                } else {
                    {
                        let mut st = self.state.lock().unwrap();
                        st.desired_running.remove(account_id);
                        st.remove_from_queue_locked(account_id);
                        let rt = st.runtimes.entry(account_id.to_string()).or_default();
                        rt.fsm_state = "ERROR".into();
                        rt.status_text = format!("Giới hạn tạo NV theo IP: {}", e.message);
                    }
                    let mgr = self.clone();
                    let aid = account_id.to_string();
                    tokio::spawn(async move {
                        tokio::time::sleep(Duration::from_millis(1200)).await;
                        mgr.stop_one_internal(&aid, "Giới hạn IP tạo nhân vật", false).await;
                    });
                }
                self.add_log("WARN", &acc.username, &e.message);
                self.notify_ui();
            }
            "data_sync_reopen" | "create_char_data_sync" => {
                let soft_cnt = {
                    let mut st = self.state.lock().unwrap();
                    let c = st.data_sync_soft_reopens.entry(account_id.to_string()).or_insert(0);
                    *c += 1;
                    *c
                };
                if soft_cnt >= 2 {
                    self.trigger_server_maintenance_probe_async();
                }
                let base = if soft_cnt <= 1 { 18_000 } else { 32_000 };
                let jitter = rand::thread_rng().gen_range(0..2500u64);
                let mgr = self.clone();
                let aid = account_id.to_string();
                tokio::spawn(async move {
                    mgr.restart_single_with_cooldown(aid, Duration::from_millis(base + jitter), "Đợi đồng bộ dữ liệu...", soft_cnt > 3).await;
                });
            }
            "server_unreachable" => {
                {
                    let mut st = self.state.lock().unwrap();
                    let rt = st.runtimes.entry(account_id.to_string()).or_default();
                    if !matches!(rt.fsm_state.as_str(), "DONE" | "ERROR") {
                        rt.fsm_state = "LOGIN".into();
                    }
                    rt.status_text = e.message.clone();
                    rt.last_heartbeat = now_unix_ms();
                }
                self.trigger_server_maintenance_probe_async();
                self.notify_ui();
            }
            "create_char" | "quest_info" => {
                self.add_log("INFO", &acc.username, &format!("[QUEST] {}", e.message));
            }
            "box_full" => {
                {
                    let mut st = self.state.lock().unwrap();
                    st.desired_running.remove(account_id);
                    st.remove_from_queue_locked(account_id);
                    let rt = st.runtimes.entry(account_id.to_string()).or_default();
                    rt.fsm_state = "DONE".into();
                    rt.status_text = "Full rương nhà".into();
                }
                let _ = self.store.mark_account_milestone_done(account_id, "Full rương nhà", 0, 0);
                if prof.on_box_full == "mark_done_rotate" {
                    self.schedule_stop_after_done(account_id.to_string());
                }
                self.add_log("WARN", &acc.username, &format!("Full rương: {}", e.message));
                self.send_telegram_if_enabled(
                    |c| c.notify_on_box_full,
                    &format!("boxfull_{}", account_id),
                    Duration::from_secs(600),
                    &format!("<b>{}</b>\nAcc <code>{}</code> full rương nhà!", layout::notify_header_text(), acc.username),
                );
                self.notify_ui();
            }
            "low_gem" => {
                self.add_log("WARN", &acc.username, &format!("Thiếu ngọc: {}", e.message));
                self.send_telegram_if_enabled(
                    |c| c.notify_on_low_gem,
                    &format!("lowgem_{}", account_id),
                    Duration::from_secs(1800),
                    &format!("<b>{}</b>\nAcc <code>{}</code>: {}", layout::notify_header_text(), acc.username, e.message),
                );
            }
            "skh_drop" => {
                if let Some(item) = e.item {
                    let norm = loot::normalize_items(&[item]);
                    if let Some(it) = norm.into_iter().next() {
                        {
                            let mut st = self.state.lock().unwrap();
                            let seen = st.known_loot_counts.entry(account_id.to_string()).or_default();
                            *seen.entry(skh_sig(&it)).or_insert(0) += 1;
                        }
                        self.on_new_skh_dropped(&acc, it);
                    }
                }
            }
            "stuck" => {
                self.add_log("WARN", &acc.username, &format!("[STUCK] {}", e.message));
            }
            "boss_zone" => {
                self.handle_group_boss_zone_event(account_id, &e.message);
            }
            "login_status" => {
                {
                    let mut st = self.state.lock().unwrap();
                    let rt = st.runtimes.entry(account_id.to_string()).or_default();
                    if !matches!(rt.fsm_state.as_str(), "DONE" | "ERROR") {
                        rt.fsm_state = "LOGIN".into();
                    }
                    rt.status_text = e.message.clone();
                    rt.last_heartbeat = now_unix_ms();
                }
                self.add_log("WARN", &acc.username, &e.message);
                self.notify_ui();
            }
            "login_heartbeat" => {
                let mut st = self.state.lock().unwrap();
                if let Some(rt) = st.runtimes.get_mut(account_id) {
                    rt.last_heartbeat = now_unix_ms();
                    if rt.fsm_state == "LOGIN" && !e.message.is_empty() {
                        rt.status_text = e.message;
                    }
                }
            }
            "title_acquired" => {
                self.add_log("LOOT", &acc.username, &format!("[TITLE] {}", e.message));
            }
            "maint_notice" => {
                self.add_log("WARN", &acc.username, &e.message);
            }
            "server_maintenance" => {
                let imminent = e.message.to_ascii_lowercase().starts_with("imminent|");
                let already_maint = {
                    let mut m = self.maint.lock().unwrap();
                    let was = m.dynamic_active;
                    let woke_recently = m.last_wake_at.map(|t| t.elapsed() < Duration::from_secs(300)).unwrap_or(false);
                    let wait = if imminent {
                        Duration::from_secs(120)
                    } else if woke_recently {
                        Duration::from_secs(180)
                    } else {
                        Duration::from_secs(60)
                    };
                    m.dynamic_active = true;
                    m.in_maintenance = true;
                    m.reason = format!("Server bảo trì: {}", e.message);
                    m.dynamic_until = Some(Instant::now() + wait);
                    m.last_probe_at = None;
                    was
                };
                self.add_log("WARN", &acc.username, &format!("Server bảo trì: {}", e.message));
                if !already_maint {
                    let mgr = self.clone();
                    tokio::spawn(async move {
                        mgr.stop_all_tabs_internal("Tạm dừng chờ Server bảo trì...", true).await;
                    });
                }
                self.notify_ui();
            }
            "fatal_error" => {
                {
                    let mut st = self.state.lock().unwrap();
                    st.desired_running.remove(account_id);
                    st.remove_from_queue_locked(account_id);
                    st.fatal_errors.insert(account_id.to_string(), e.message.clone());
                    let rt = st.runtimes.entry(account_id.to_string()).or_default();
                    rt.fsm_state = "ERROR".into();
                    rt.status_text = e.message.clone();
                    rt.last_error = e.message.clone();
                }
                self.add_log("ERROR", &acc.username, &e.message);
                self.send_telegram_if_enabled(
                    |_| true,
                    &format!("fatal_{}", account_id),
                    Duration::from_secs(1800),
                    &format!("<b>{}</b>\nLỗi acc <code>{}</code>: {}", layout::notify_header_text(), acc.username, e.message),
                );
                let mgr = self.clone();
                let aid = account_id.to_string();
                let msg = e.message.clone();
                tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(1500)).await;
                    mgr.stop_one_internal(&aid, &msg, false).await;
                });
                self.notify_ui();
            }
            "user_registered" => {
                self.handle_user_registered_event(account_id, &e.message);
            }
            _ => {
                if self.handle_challenge_event(account_id, &e.kind, &e.message) {
                    return;
                }
                if self.handle_clan_event(account_id, &e.kind, &e.message) {
                    return;
                }
                if !e.message.is_empty() {
                    self.add_log("INFO", &acc.username, &e.message);
                }
            }
        }
    }

    pub fn handle_disconnect(&self, account_id: &str) {
        if self.store.get_account_by_id(account_id).is_none() {
            let mut st = self.state.lock().unwrap();
            st.runtimes.remove(account_id);
            st.desired_running.remove(account_id);
            st.fatal_errors.remove(account_id);
            st.known_loot_counts.remove(account_id);
            drop(st);
            self.on_clan_client_disconnect(account_id);
            self.on_challenge_client_disconnect(account_id);
            self.notify_ui();
            return;
        }
        let alive = self.shards.is_account_active(account_id);
        {
            let mut st = self.state.lock().unwrap();
            if let Some(rt) = st.runtimes.get_mut(account_id) {
                rt.connected = false;
                if !alive {
                    rt.running = false;
                    rt.pid = 0;
                    rt.launch_seq = 0;
                    if !matches!(rt.fsm_state.as_str(), "DONE" | "ERROR") {
                        rt.fsm_state = "IDLE".into();
                        rt.status_text = "Đã ngắt kết nối".into();
                    }
                }
            }
        }
        self.on_clan_client_disconnect(account_id);
        self.on_challenge_client_disconnect(account_id);
        self.notify_ui();
    }

    pub fn handle_swarm_account_exit(&self, account_id: &str, reason: &str) {
        self.hub.disconnect(account_id);
        let is_fatal_proxy = reason.to_ascii_lowercase().contains("proxy error");
        let is_fatal_auth = reason.contains("FatalAuth");
        {
            let mut st = self.state.lock().unwrap();
            if is_fatal_proxy || is_fatal_auth {
                st.desired_running.remove(account_id);
                st.remove_from_queue_locked(account_id);
                st.fatal_errors.insert(account_id.to_string(), reason.to_string());
            }
            if let Some(rt) = st.runtimes.get_mut(account_id) {
                rt.running = false;
                rt.connected = false;
                rt.pid = 0;
                rt.launch_seq = 0;
                if is_fatal_proxy || is_fatal_auth {
                    rt.fsm_state = "ERROR".into();
                    rt.status_text = reason.to_string();
                    rt.last_error = reason.to_string();
                } else if !matches!(rt.fsm_state.as_str(), "DONE" | "ERROR") {
                    rt.fsm_state = "IDLE".into();
                    rt.status_text = if reason.is_empty() { "Tab đã thoát".into() } else { format!("Tab vừa thoát: {}", reason) };
                }
            }
        }
        self.on_clan_client_disconnect(account_id);
        self.on_challenge_client_disconnect(account_id);
        self.notify_ui();
    }

    fn on_new_skh_dropped(&self, acc: &crate::model::Account, item: LootItem) {
        let sv_name = self.store.get_server_by_id(&acc.server_id).map(|s| s.name).unwrap_or_else(|| acc.server_id.clone());
        let entry = LootHistoryEntry {
            id: format!("lh_{}_{}", acc.id, now_unix_ms()),
            account_id: acc.id.clone(),
            username: acc.username.clone(),
            server_name: sv_name.clone(),
            item: item.clone(),
            found_at: now_unix_ms(),
        };
        let _ = self.store.append_loot_history(entry);
        self.add_log("LOOT", &acc.username, &format!("Rớt SKH: {} [{} · {}]", item.name, item.set_name, item.slot));
        self.send_telegram_if_enabled(
            |c| c.notify_on_skh,
            "",
            Duration::ZERO,
            &format!(
                "<b>{}</b>\n🔥 RỚT SKH: <b>{}</b> ({} · {})\nAcc: <code>{}</code> ({})",
                layout::notify_header_text(),
                item.name,
                item.set_name,
                item.slot,
                acc.username,
                sv_name
            ),
        );
    }

    fn schedule_stop_after_done(self: &Arc<Self>, account_id: String) {
        let mgr = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(1800)).await;
            mgr.stop_one_internal(&account_id, "Đã hoàn thành mốc", false).await;
        });
    }

    pub fn send_telegram_if_enabled<F>(&self, pred: F, dedup_key: &str, cooldown: Duration, html: &str)
    where
        F: FnOnce(&crate::model::AppSettings) -> bool,
    {
        let cfg = self.store.get_settings();
        if !cfg.telegram_enabled || !pred(&cfg) || cfg.telegram_bot_token.trim().is_empty() || cfg.telegram_chat_id.trim().is_empty() {
            return;
        }
        let tg = self.telegram.clone();
        let tok = cfg.telegram_bot_token;
        let cid = cfg.telegram_chat_id;
        let dk = dedup_key.to_string();
        let msg = html.to_string();
        tokio::task::spawn_blocking(move || {
            let _ = tg.send(&tok, &cid, &dk, cooldown, &msg);
        });
    }
}
