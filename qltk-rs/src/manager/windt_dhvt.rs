//! Integrated ĐHVT UTC+7 schedule engine, sleep/wake supervisor helper, and event handler for Tab Win DT (Stage 3/4).
//! Clean-room 1-to-1 port of verified `auto-dhvt/internal/model/schedule.go` + `manager_schedule.go`.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::model::{now_unix_ms, Account, AccountRuntime, WinDtConfig, WinDtDhvtScheduleInfo};
use super::Manager;

pub const DHVT_TOURNAMENT_NAMES: [&str; 5] = [
    "Nhi đồng",
    "Siêu cấp 1",
    "Siêu cấp 2",
    "Siêu cấp 3",
    "Ngoại hạng",
];

pub const DHVT_TOURNAMENT_HOURS: [&[u8]; 5] = [
    &[8, 14, 18],
    &[9, 13, 19],
    &[10, 15, 20],
    &[11, 16, 21],
    &[12, 17, 22, 23],
];

pub const DHVT_ALLOWED_SUPPORT_SKILLS: [i8; 9] = [6, 8, 12, 13, 19, 20, 21, 22, 23];
pub const DHVT_DEFAULT_TOURNAMENTS: [u8; 3] = [2, 3, 4];
pub const DHVT_REG_END_MIN: i64 = 25;
pub const DHVT_HARD_END_MIN: i64 = 55;
pub const DHVT_MIN_SLEEP_GAP_SECS: i64 = 60;
pub const DHVT_SLEEP_GRACE_MS: i64 = 2_500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VnClock {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub day_start_unix: i64,
}

impl VnClock {
    pub fn from_unix_secs(unix_secs: i64) -> Self {
        let vn = unix_secs + 7 * 3600;
        let days = vn.div_euclid(86_400);
        let rem = vn.rem_euclid(86_400);
        let z = days + 719_468;
        let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
        let doe = (z - era * 146_097) as u64;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let y = (yoe as i64) + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = if m <= 2 { y + 1 } else { y };
        Self {
            year: year as i32,
            month: m as u8,
            day: d as u8,
            hour: (rem / 3600) as u8,
            minute: ((rem % 3600) / 60) as u8,
            second: (rem % 60) as u8,
            day_start_unix: days * 86_400 - 7 * 3600,
        }
    }

    pub fn now() -> Self {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        Self::from_unix_secs(secs)
    }

    pub fn day_key(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    pub fn slot_key(self, t: usize) -> String {
        format!("{}@{:02}#{}", self.day_key(), self.hour, t.min(4))
    }

    pub fn hhmm(self) -> String {
        format!("{:02}:{:02}", self.hour, self.minute)
    }

    pub fn hhmmss(self) -> String {
        format!("{:02}:{:02}:{:02}", self.hour, self.minute, self.second)
    }
}

pub fn normalize_dhvt_tournaments(raw: &[u8]) -> Vec<u8> {
    let mut seen = [false; 5];
    let mut out = Vec::with_capacity(5);
    for &v in raw {
        if v <= 4 && !seen[v as usize] {
            seen[v as usize] = true;
            out.push(v);
        }
    }
    if out.is_empty() {
        out.extend_from_slice(&DHVT_DEFAULT_TOURNAMENTS);
    }
    out.sort_unstable();
    out
}

pub fn normalize_dhvt_support_skills(raw: &[i8]) -> Vec<i8> {
    if raw.is_empty() {
        return DHVT_ALLOWED_SUPPORT_SKILLS.to_vec();
    }
    let mut out = Vec::with_capacity(DHVT_ALLOWED_SUPPORT_SKILLS.len());
    for &id in raw {
        if DHVT_ALLOWED_SUPPORT_SKILLS.contains(&id) && !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

pub fn normalize_dhvt_role(raw: &str) -> String {
    if raw.trim().eq_ignore_ascii_case("feeder") {
        "feeder".into()
    } else {
        "fighter".into()
    }
}

pub fn active_tournament_for_hour(types: &[u8], hour: u8) -> Option<usize> {
    for &t in types {
        let idx = (t as usize).min(4);
        if DHVT_TOURNAMENT_HOURS[idx].contains(&hour) {
            return Some(idx);
        }
    }
    None
}

pub fn is_account_at_nv20_dhvt(acc: &Account, rt: Option<&AccountRuntime>) -> bool {
    let (tid, tidx, pow) = match rt {
        Some(r) if r.task_id > 0 => (r.task_id, r.task_index, r.power.max(acc.reached_power)),
        _ => (acc.reached_task, acc.reached_task_index, acc.reached_power),
    };
    tid == 20 && (tidx == 1 || (tidx == 0 && pow >= 15_000_000))
}

#[derive(Debug, Clone, Default)]
pub struct DhvtSlotDecision {
    pub should_be_online: bool,
    pub next_wake_at_ms: i64,
    pub next_wake_label: String,
    pub reason: String,
}

fn is_champ_on_day(champ_days: &HashMap<String, String>, t: usize, day_key: &str) -> bool {
    champ_days
        .get(&t.to_string())
        .map(|d| d.trim() == day_key)
        .unwrap_or(false)
}

/// Pure UTC+7 schedule evaluator deciding whether a `NV #20.1` account should stay ONLINE or SLEEP (OFF).
pub fn evaluate_windt_dhvt_slot(
    cfg: &WinDtConfig,
    acc: &Account,
    live_reg_slot: &str,
    in_ring: bool,
    currently_running: bool,
    now_unix_secs: i64,
) -> DhvtSlotDecision {
    let vn = VnClock::from_unix_secs(now_unix_secs);
    let selected = normalize_dhvt_tournaments(&cfg.dhvt_tournament_types);
    let wake_before_secs = (cfg.dhvt_wake_before_min.min(15) as i64) * 60;
    let reg_slot = if !live_reg_slot.trim().is_empty() {
        live_reg_slot.trim()
    } else {
        acc.dhvt_registered_slot.trim()
    };
    let finished_slot = acc.dhvt_last_finished_slot.trim();
    let active_now_slot = active_tournament_for_hour(&selected, vn.hour)
        .map(|t| vn.slot_key(t))
        .unwrap_or_default();
    let slot_finished = !active_now_slot.is_empty() && finished_slot == active_now_slot;

    if in_ring && !slot_finished {
        return DhvtSlotDecision {
            should_be_online: true,
            reason: "Đang thi đấu trên đài ĐHVT [51]".into(),
            ..Default::default()
        };
    }

    struct Cand {
        slot_start: i64,
        wake_at: i64,
        reg_close: i64,
        hard_end: i64,
        slot_key: String,
        tour_type: usize,
        hour: u8,
        day_offset: i64,
    }

    let mut cands: Vec<Cand> = Vec::with_capacity(48);
    for d in 0..3i64 {
        let day_base = vn.day_start_unix + d * 86_400;
        let day_clock = VnClock::from_unix_secs(day_base + 3600);
        let day_key = day_clock.day_key();
        for &raw_t in &selected {
            let t = (raw_t as usize).min(4);
            if is_champ_on_day(&acc.dhvt_champion_days, t, &day_key) {
                continue;
            }
            for &h in DHVT_TOURNAMENT_HOURS[t] {
                let slot_start = day_base + (h as i64) * 3600;
                let sk = format!("{}@{:02}#{}", day_key, h, t);
                if !finished_slot.is_empty() && finished_slot == sk {
                    continue;
                }
                cands.push(Cand {
                    slot_start,
                    wake_at: slot_start - wake_before_secs,
                    reg_close: slot_start + DHVT_REG_END_MIN * 60,
                    hard_end: slot_start + DHVT_HARD_END_MIN * 60,
                    slot_key: sk,
                    tour_type: t,
                    hour: h,
                    day_offset: d,
                });
            }
        }
    }
    cands.sort_by_key(|c| c.slot_start);

    let mut next_future: Option<&Cand> = None;
    for c in &cands {
        if now_unix_secs >= c.wake_at && now_unix_secs < c.reg_close {
            let tname = DHVT_TOURNAMENT_NAMES[c.tour_type];
            let reason = if now_unix_secs < c.slot_start {
                format!("Bật sớm ghi danh {} {:02}:00", tname, c.hour)
            } else {
                format!("Đang khung ghi danh {} {:02}h", tname, c.hour)
            };
            return DhvtSlotDecision {
                should_be_online: true,
                reason,
                ..Default::default()
            };
        }
        if reg_slot == c.slot_key && now_unix_secs >= c.reg_close && now_unix_secs < c.hard_end {
            return DhvtSlotDecision {
                should_be_online: true,
                reason: format!("Đã ghi danh {} {:02}h — chờ/đang đánh đài", DHVT_TOURNAMENT_NAMES[c.tour_type], c.hour),
                ..Default::default()
            };
        }
        if c.wake_at > now_unix_secs && next_future.is_none() {
            next_future = Some(c);
        }
    }

    if let Some(nf) = next_future {
        let gap = nf.wake_at - now_unix_secs;
        let tname = DHVT_TOURNAMENT_NAMES[nf.tour_type];
        if currently_running && gap < DHVT_MIN_SLEEP_GAP_SECS {
            return DhvtSlotDecision {
                should_be_online: true,
                reason: format!("Sắp tới giờ bật {} {:02}:00 (giữ online)", tname, nf.hour),
                ..Default::default()
            };
        }
        let wake_clk = VnClock::from_unix_secs(nf.wake_at);
        let day_txt = if nf.day_offset == 1 {
            " ngày mai".to_string()
        } else if nf.day_offset > 1 {
            format!(" ({:02}/{:02})", wake_clk.day, wake_clk.month)
        } else {
            String::new()
        };
        let lbl = format!("{} {:02}h{} (bật {})", tname, nf.hour, day_txt, wake_clk.hhmm());
        return DhvtSlotDecision {
            should_be_online: false,
            next_wake_at_ms: nf.wake_at * 1000,
            next_wake_label: lbl.clone(),
            reason: format!("💤 Ngủ chờ ĐHVT · {}", lbl),
        };
    }

    DhvtSlotDecision {
        should_be_online: false,
        reason: "💤 Đã vô địch hết giải hôm nay — chờ ngày mai".into(),
        ..Default::default()
    }
}

pub fn compute_dhvt_schedule_info(cfg: &WinDtConfig, now_unix_secs: i64) -> WinDtDhvtScheduleInfo {
    let vn = VnClock::from_unix_secs(now_unix_secs);
    let selected = normalize_dhvt_tournaments(&cfg.dhvt_tournament_types);
    let names = if selected.len() == 5 {
        "Tất cả 5 giải".to_string()
    } else {
        selected
            .iter()
            .map(|&t| DHVT_TOURNAMENT_NAMES[(t as usize).min(4)])
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut hrs: Vec<u8> = Vec::new();
    for &t in &selected {
        for &h in DHVT_TOURNAMENT_HOURS[(t as usize).min(4)] {
            if !hrs.contains(&h) {
                hrs.push(h);
            }
        }
    }
    hrs.sort_unstable();
    let hours_text = if selected.len() == 5 {
        "8h–23h (mọi khung)".to_string()
    } else {
        hrs.iter().map(|h| format!("{}h", h)).collect::<Vec<_>>().join(", ")
    };

    let mut info = WinDtDhvtScheduleInfo {
        tournament_names: names,
        hours_text,
        server_clock: vn.hhmmss(),
        wait_mode: cfg.dhvt_wait_mode.clone(),
        wake_before_min: cfg.dhvt_wake_before_min.min(15),
        ..Default::default()
    };

    if let Some(t) = active_tournament_for_hour(&selected, vn.hour) {
        if vn.minute < 45 {
            let tname = DHVT_TOURNAMENT_NAMES[t];
            if vn.minute < 25 {
                info.phase = "register".into();
                info.phase_label = format!("Đang mở ghi danh {} {:02}:00–{:02}:24", tname, vn.hour, vn.hour);
                info.next_event_label = format!("Chốt ĐK {:02}:25", vn.hour);
                info.countdown_sec = ((25 - vn.minute as i64) * 60 - vn.second as i64).max(0);
                return info;
            }
            if vn.minute < 30 {
                info.phase = "summon".into();
                info.phase_label = format!("Tập kết NPC 23 · {} ({:02}:30)", tname, vn.hour);
                info.next_event_label = format!("Lên đài {:02}:30", vn.hour);
                info.countdown_sec = ((30 - vn.minute as i64) * 60 - vn.second as i64).max(0);
                return info;
            }
            info.phase = "fighting".into();
            info.phase_label = format!("Đang đánh đài {} ({:02}h)", tname, vn.hour);
            info.next_event_label = format!("Hết khung {:02}:45", vn.hour);
            info.countdown_sec = ((45 - vn.minute as i64) * 60 - vn.second as i64).max(0);
            return info;
        }
    }

    // Find next upcoming hour across today & tomorrow
    let mut best_next: Option<(i64, u8, usize, bool)> = None;
    for d in 0..2i64 {
        let day_base = vn.day_start_unix + d * 86_400;
        for &raw_t in &selected {
            let t = (raw_t as usize).min(4);
            for &h in DHVT_TOURNAMENT_HOURS[t] {
                let start = day_base + (h as i64) * 3600;
                if start > now_unix_secs && best_next.map_or(true, |(bs, _, _, _)| start < bs) {
                    best_next = Some((start, h, t, d > 0));
                }
            }
        }
    }
    if let Some((start, h, t, tomorrow)) = best_next {
        let tname = DHVT_TOURNAMENT_NAMES[t];
        let day_tag = if tomorrow { " ngày mai" } else { "" };
        info.phase = "idle".into();
        info.phase_label = format!("Chờ mở giải {} {:02}:00{}", tname, h, day_tag);
        info.next_event_label = format!("Mở ĐK {} {:02}:00", tname, h);
        info.countdown_sec = (start - now_unix_secs).max(0);
    }
    info
}

#[derive(serde::Deserialize, Default)]
struct DhvtEventWire {
    #[serde(default)]
    kind: String,
    #[serde(default)]
    slot: String,
    #[serde(default)]
    tournament_type: u8,
    #[serde(default)]
    round: i32,
    #[serde(default)]
    wins: i32,
    #[serde(default)]
    losses: i32,
    #[serde(default)]
    message: String,
}

impl Manager {
    /// Pre-launch ĐHVT sleep/wake gate (1-to-1 with `auto-dhvt/manager_schedule.go::ArmAccountOrStart`).
    /// Returns `(slept_now, dhvt_managed)`:
    /// - When `dhvt_wait_mode == "sleep"` and the account is on a ĐHVT stage, arms it in `dhvt_scheduled`
    ///   (never setting `manual_override`). If it is already known to be at `NV #20.1` and outside the
    ///   tournament registration window, puts it directly into `SLEEP` (OFF, 0 RAM, 0 time-on) and skips login!
    pub fn precheck_windt_dhvt_sleep(
        &self,
        wcfg: &WinDtConfig,
        acc: &Account,
        visible: bool,
    ) -> (bool, bool) {
        if wcfg.dhvt_wait_mode != "sleep" || !wcfg.is_dhvt_stage_for_account(Some(acc)) {
            return (false, false);
        }
        let now_secs = now_unix_ms() / 1000;
        let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
        live.dhvt_scheduled.insert(acc.id.clone(), visible);
        live.manual_override.remove(&acc.id);
        let rt_snap = live.runtimes.get(&acc.id).cloned();
        if !is_account_at_nv20_dhvt(acc, rt_snap.as_ref()) {
            return (false, true);
        }
        let live_reg = rt_snap.as_ref().map(|r| r.dhvt_registered_slot.as_str()).unwrap_or("");
        let in_ring = rt_snap.as_ref().map(|r| r.dhvt_in_ring || r.map_id == 51).unwrap_or(false);
        let is_running = rt_snap.as_ref().map(|r| r.running).unwrap_or(false);
        let dec = evaluate_windt_dhvt_slot(wcfg, acc, live_reg, in_ring, is_running, now_secs);
        if dec.should_be_online {
            return (false, true);
        }
        let rt = live.runtimes.entry(acc.id.clone()).or_default();
        rt.account_id = acc.id.clone();
        if rt.char_name.is_empty() { rt.char_name = acc.last_char_name.clone(); }
        if rt.planet.is_empty() { rt.planet = acc.last_planet.clone(); }
        if rt.power == 0 { rt.power = acc.reached_power; }
        if rt.task_id == 0 { rt.task_id = acc.reached_task; rt.task_index = acc.reached_task_index; }
        rt.running = false;
        rt.connected = false;
        rt.headless = !visible;
        rt.sleeping = true;
        rt.next_wake_at = dec.next_wake_at_ms;
        rt.next_wake_slot = dec.next_wake_label.clone();
        rt.fsm_state = "SLEEP".into();
        rt.status_text = dec.reason.clone();
        drop(live);
        self.add_log("INFO", &acc.username, &format!("[Win DT ĐHVT] Hẹn giờ ngủ OFF · {}", dec.reason));
        (true, true)
    }

    /// Stops active game sessions for ĐHVT sleep while PRESERVING `dhvt_scheduled` so they auto-wake on time.
    pub async fn stop_windt_accounts_for_sleep(
        self: &Arc<Self>,
        items: Vec<(String, DhvtSlotDecision)>,
    ) {
        if items.is_empty() {
            return;
        }
        let stop_ids: Vec<String> = items.iter().map(|(id, _)| id.clone()).collect();
        let saved_sched: Vec<(String, bool)> = {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            let mut out = Vec::with_capacity(items.len());
            for (id, _) in &items {
                let vis = live
                    .dhvt_scheduled
                    .get(id)
                    .copied()
                    .or_else(|| live.runtimes.get(id).map(|r| !r.headless))
                    .unwrap_or(false);
                if live.dhvt_scheduled.contains_key(id) || !live.auto_running {
                    out.push((id.clone(), vis));
                }
                live.sleep_grace_until.remove(id);
            }
            out
        };
        self.stop_windt_accounts(&stop_ids).await;
        {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            for (id, vis) in saved_sched {
                live.dhvt_scheduled.insert(id, vis);
            }
            for (id, dec) in items {
                let rt = live.runtimes.entry(id.clone()).or_default();
                rt.account_id = id;
                rt.running = false;
                rt.connected = false;
                rt.sleeping = true;
                rt.next_wake_at = dec.next_wake_at_ms;
                rt.next_wake_slot = dec.next_wake_label;
                rt.fsm_state = "SLEEP".into();
                rt.status_text = dec.reason;
            }
        }
        self.notify_ui();
    }

    pub fn set_windt_account_dhvt_role(&self, id: &str, role: &str) -> Result<String, String> {
        let clean = normalize_dhvt_role(role);
        let updated = self.store.mutate_windt_accounts(|list| {
            if let Some(a) = list.iter_mut().find(|x| x.id == id) {
                if a.dhvt_role != clean {
                    a.dhvt_role = clean.clone();
                    return true;
                }
            }
            false
        })?;
        if updated {
            if let Some(acc) = self.store.get_windt_account_by_id(id) {
                let prof = self.build_windt_farm_profile_for_account(&acc);
                if let Ok(pval) = serde_json::to_value(&prof) {
                    let _ = self.hub.send_to(id, "profile_update", Some(pval));
                }
            }
            self.notify_ui();
        }
        Ok(clean)
    }

    pub fn handle_windt_dhvt_event(self: &Arc<Self>, account_id: &str, raw_json: &str) {
        let Ok(ev) = serde_json::from_str::<DhvtEventWire>(raw_json) else {
            return;
        };
        let uname = self
            .store
            .get_windt_account_by_id(account_id)
            .map(|a| a.username)
            .unwrap_or_else(|| account_id.to_string());
        let lvl = match ev.kind.as_str() {
            "registered" | "round_win" | "champion" => "LOOT",
            "register_failed" | "round_loss" | "slot_closed" => "WARN",
            _ => "INFO",
        };
        let msg = if ev.message.trim().is_empty() {
            format!("ĐHVT [{}] vòng {} ({}W/{}L)", ev.kind, ev.round, ev.wins, ev.losses)
        } else {
            ev.message.clone()
        };
        self.add_log(lvl, &uname, &format!("[Win DT ĐHVT] {}", msg));

        let day_key = VnClock::now().day_key();
        let _ = self.store.mutate_windt_accounts(|list| {
            if let Some(a) = list.iter_mut().find(|x| x.id == account_id) {
                match ev.kind.as_str() {
                    "registered" => {
                        if !ev.slot.is_empty() {
                            a.dhvt_registered_slot = ev.slot.clone();
                        }
                    }
                    "round_win" => {
                        a.dhvt_wins = a.dhvt_wins.saturating_add(1).max(ev.wins);
                    }
                    "round_loss" => {
                        a.dhvt_losses = a.dhvt_losses.saturating_add(1).max(ev.losses);
                        if !ev.slot.is_empty() {
                            a.dhvt_last_finished_slot = ev.slot.clone();
                        }
                    }
                    "register_failed" | "slot_closed" => {
                        if !ev.slot.is_empty() {
                            a.dhvt_last_finished_slot = ev.slot.clone();
                        }
                    }
                    "champion" => {
                        a.dhvt_champion_days
                            .insert(ev.tournament_type.min(4).to_string(), day_key.clone());
                        if !ev.slot.is_empty() {
                            a.dhvt_last_finished_slot = ev.slot.clone();
                        }
                    }
                    _ => return false,
                }
                return true;
            }
            false
        });

        let wcfg = self.store.get_windt_config();
        let acc_opt = self.store.get_windt_account_by_id(account_id);
        let acc_is_dhvt = wcfg.is_dhvt_stage_for_account(acc_opt.as_ref());
        let terminal = matches!(
            ev.kind.as_str(),
            "round_loss" | "champion" | "register_failed" | "slot_closed"
        );
        {
            let mut live = self.windt_state.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(rt) = live.runtimes.get_mut(account_id) {
                if ev.kind == "ring_enter" {
                    rt.dhvt_in_ring = true;
                } else if ev.kind == "round_loss" {
                    rt.dhvt_in_ring = false;
                }
                if ev.kind == "registered" && !ev.slot.is_empty() {
                    rt.dhvt_registered_slot = ev.slot.clone();
                }
                rt.dhvt_wins = rt.dhvt_wins.max(ev.wins);
                rt.dhvt_losses = rt.dhvt_losses.max(ev.losses);
                rt.status_text = msg;
            }
            if terminal
                && acc_is_dhvt
                && wcfg.dhvt_wait_mode == "sleep"
                && !live.manual_override.contains(account_id)
            {
                live.sleep_grace_until
                    .insert(account_id.to_string(), now_unix_ms() + DHVT_SLEEP_GRACE_MS);
            }
        }
        self.notify_ui();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unix_for_vn(year: i32, month: u8, day: u8, hour: u8, minute: u8) -> i64 {
        // Compute UTC unix seconds for VN (UTC+7) wall time via civil days formula
        let (y, m) = if month <= 2 { (year as i64 - 1, month as i64 + 9) } else { (year as i64, month as i64 - 3) };
        let era = y.div_euclid(400);
        let yoe = y.rem_euclid(400);
        let doy = (153 * m + 2) / 5 + day as i64 - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        let days = era * 146_097 + doe - 719_468;
        days * 86_400 + (hour as i64) * 3600 + (minute as i64) * 60 - 7 * 3600
    }

    #[test]
    fn vn_clock_and_dhvt_schedule_sleep_wake_invariants() {
        let mut cfg = WinDtConfig::default();
        cfg.target_stage = "nv20_dhvt".into();
        cfg.dhvt_tournament_types = vec![2, 3, 4]; // 10,11,12,15,16,17,20,21,22,23h
        cfg.dhvt_wait_mode = "sleep".into();
        cfg.dhvt_wake_before_min = 2;

        let mut acc = Account::default();
        acc.id = "wdt_01".into();
        acc.reached_task = 20;
        acc.reached_task_index = 1;

        // 13:10 VN -> outside [2,3,4] slots -> sleeps & schedules 15:00 Siêu cấp 2 (wake 14:58)
        let t_1310 = unix_for_vn(2026, 12, 24, 13, 10);
        assert_eq!(VnClock::from_unix_secs(t_1310).hhmm(), "13:10");
        let d1 = evaluate_windt_dhvt_slot(&cfg, &acc, "", false, false, t_1310);
        assert!(!d1.should_be_online);
        assert!(d1.next_wake_label.contains("15h") && d1.next_wake_label.contains("14:58"), "got {}", d1.next_wake_label);

        // 14:58 VN (pre-wake 2m before 15:00) -> wakes ONLINE!
        let t_1458 = unix_for_vn(2026, 12, 24, 14, 58);
        let d2 = evaluate_windt_dhvt_slot(&cfg, &acc, "", false, false, t_1458);
        assert!(d2.should_be_online);

        // 15:30 VN with registered slot -> stays ONLINE during match!
        let t_1530 = unix_for_vn(2026, 12, 24, 15, 30);
        let d3 = evaluate_windt_dhvt_slot(&cfg, &acc, "2026-12-24@15#2", false, true, t_1530);
        assert!(d3.should_be_online);

        // 15:30 VN NOT registered, NOT in ring -> sleeps until 16h (15:58)
        let d4 = evaluate_windt_dhvt_slot(&cfg, &acc, "", false, true, t_1530);
        assert!(!d4.should_be_online);

        // On ring (in_ring = true) -> NEVER sleeps!
        let d5 = evaluate_windt_dhvt_slot(&cfg, &acc, "", true, true, t_1530);
        assert!(d5.should_be_online);

        // Account lost 15h slot -> sleeps until 16h even at 15:10
        acc.dhvt_last_finished_slot = "2026-12-24@15#2".into();
        let t_1510 = unix_for_vn(2026, 12, 24, 15, 10);
        let d6 = evaluate_windt_dhvt_slot(&cfg, &acc, "", false, true, t_1510);
        assert!(!d6.should_be_online);
        assert!(d6.next_wake_label.contains("16h"));
    }

    #[test]
    fn legacy_windt_config_defaults_dhvt_fields_and_roundtrips_profile() {
        let raw = r#"{"target_stage":"nv20_dhvt"}"#;
        let cfg: WinDtConfig = serde_json::from_str::<WinDtConfig>(raw).unwrap().normalized();
        assert_eq!(cfg.dhvt_tournament_types, vec![2, 3, 4]);
        assert_eq!(cfg.dhvt_wait_mode, "sleep");
        assert_eq!(cfg.dhvt_wake_before_min, 2);
        assert_eq!(cfg.dhvt_support_skills.len(), 9);
        assert!(cfg.is_dhvt_stage());

        let mut acc = Account::default();
        acc.dhvt_role = "feeder".into();
        acc.dhvt_registered_slot = "2026-12-24@12#4".into();
        let prof = cfg.to_farm_profile_for_account(&[], Some(&acc));
        assert_eq!(prof.target_task_id, 21);
        assert_eq!(prof.dhvt_role, "feeder");
        assert_eq!(prof.dhvt_registered_slot, "2026-12-24@12#4");
        assert_eq!(prof.dhvt_tournament_types, vec![2, 3, 4]);
    }

    #[test]
    fn external_override_dhvt_sleep_blocks_login_at_1807_and_wakes_at_2158() {
        // Exact live user scenario: global target_stage = "nv20_15m" (Station 2),
        // account promoted to Station 3 (`windt_stage_override = "nv20_dhvt"`),
        // tournament [4] (Ngoại hạng: 12/17/22/23h), dhvt_wait_mode = "sleep", wake_before = 2m.
        let mut cfg = WinDtConfig::default();
        cfg.target_stage = "nv20_15m".into();
        cfg.dhvt_tournament_types = vec![4];
        cfg.dhvt_wait_mode = "sleep".into();
        cfg.dhvt_wake_before_min = 2;

        let mut acc = Account::default();
        acc.id = "wdt_st3_01".into();
        acc.windt_stage_override = "nv20_dhvt".into();
        acc.reached_task = 20;
        acc.reached_task_index = 1;
        acc.reached_power = 15_000_000;

        assert!(!cfg.is_dhvt_stage(), "global target_stage is still nv20_15m");
        assert!(cfg.is_dhvt_stage_for_account(Some(&acc)), "per-account stage MUST be ĐHVT");
        assert!(is_account_at_nv20_dhvt(&acc, None));

        // 18:07 VN -> MUST sleep OFF until 21:58 (Ngoại hạng 22h)
        let t_1807 = unix_for_vn(2026, 12, 28, 18, 7);
        let d_off = evaluate_windt_dhvt_slot(&cfg, &acc, "", false, false, t_1807);
        assert!(!d_off.should_be_online, "must NOT stand online waiting 4 hours at Map 52");
        assert!(d_off.next_wake_label.contains("22h") && d_off.next_wake_label.contains("21:58"), "got {}", d_off.next_wake_label);

        // 21:58 VN -> MUST wake ONLINE automatically!
        let t_2158 = unix_for_vn(2026, 12, 28, 21, 58);
        let d_wake = evaluate_windt_dhvt_slot(&cfg, &acc, "", false, false, t_2158);
        assert!(d_wake.should_be_online, "must auto-wake 2 minutes before 22:00");
    }
}
