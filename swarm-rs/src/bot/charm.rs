use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::bot::profile::FarmProfile;
use crate::bot::survival::SurvivalEngine;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::{SessionState, ShopItem};
use crate::text::fold_vi;
use crate::world::shared::SharedWorld;
use crate::world::xmap::{move_toward, Navigator};

pub const BA_HAT_MIT_NPC_ID: i16 = 21;
pub const CHARM_TRAVEL_TIMEOUT_MS: i64 = 60_000;
pub const CHARM_SHOP_TIMEOUT_MS: i64 = 28_000;
pub const CHARM_SHOP_POPULATE_WAIT_MS: i64 = 3_200;
pub const FREE_CHARM_TIMEOUT_MS: i64 = 15_000;
pub const RENEW_THRESHOLD_MS: i64 = 180_000; // chỉ chạy mua lại khi bùa còn <= 3 phút

/// Mirror 1-to-1 `UpSmCharm.cs`:
/// 1) Tiện tay nhận Bùa 1h miễn phí tại Bà Hạt Mít (NPC 21, map 42/43/44).
/// 2) Theo dõi hạn từng bùa bằng Unix ms (đọc chuẩn OPT[63/64/65/66] từ NRitem0 + đồng bộ Go QLTK):
///    - Không chạy về check khi mọi bùa đang chọn còn > 3 phút hoặc thiếu ngọc theo giá đã đọc.
///    - Không reset timer khi đổi setting khác trong Profile (chỉ reset nếu đổi config Bùa).
#[derive(Default)]
pub struct CharmEngine {
    free_done_day: u64,
    free_start_ms: i64,
    free_last_act_ms: i64,
    free_menu_misses: u8,

    pub buy_active: bool,
    buy_travel_start_ms: i64,
    buy_arrived_ms: i64,
    buy_shop_opened_ms: i64,
    buy_last_act_ms: i64,
    buy_move_ms: i64,
    buy_cursor: usize,
    buy_count: u32,
    next_buy_check_ms: i64,
    last_no_buy_spendable: Option<i32>,
    last_no_buy_min_active_exp_unix: i64,
    last_charm_profile_key: String,

    charm_expiry_unix_ms: HashMap<i32, i64>,
    charm_cost_by_id: HashMap<i32, i32>,
}

pub fn ba_hat_mit_map(gender: i8) -> u16 {
    (42 + gender.clamp(0, 2)) as u16
}

pub fn now_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn current_day_bucket() -> u64 {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    (secs + 7 * 3600) / 86_400
}

pub fn duration_to_ms(duration: &str) -> i64 {
    match duration.trim().to_ascii_lowercase().as_str() {
        "1m" => 30 * 86_400_000,
        "8h" => 8 * 3_600_000,
        _ => 3_600_000,
    }
}

pub fn charm_short_name(id: i32) -> &'static str {
    match id {
        213 => "Trí tuệ",
        214 => "Mạnh mẽ",
        215 => "Da trâu",
        216 => "Oai hùng",
        217 => "Bất tử",
        218 => "Dẻo dai",
        219 => "Thu hút",
        671 => "TT x3",
        672 => "TT x4",
        _ => "Bùa",
    }
}

pub fn format_remain_short(rem_ms: i64) -> String {
    if rem_ms <= 0 {
        return "0s".into();
    }
    let sec = rem_ms / 1000;
    if sec < 60 {
        return format!("{}s", sec);
    }
    let min = sec / 60;
    if min < 60 {
        return format!("{}p", min);
    }
    let hr = min / 60;
    let r_min = min % 60;
    if hr < 24 {
        return if r_min > 0 {
            format!("{}h{:02}p", hr, r_min)
        } else {
            format!("{}h", hr)
        };
    }
    let day = hr / 24;
    let r_hr = hr % 24;
    if r_hr > 0 {
        format!("{}n{}h", day, r_hr)
    } else {
        format!("{}n", day)
    }
}

pub fn build_charm_profile_key(prof: &FarmProfile) -> String {
    if !prof.auto_buy_charm || prof.charm_ids.is_empty() {
        return "off".into();
    }
    let mut ids = prof.charm_ids.clone();
    ids.sort_unstable();
    let s: Vec<String> = ids.iter().map(|id| id.to_string()).collect();
    format!("{}|{}", prof.charm_duration.trim().to_ascii_lowercase(), s.join(","))
}

pub fn detect_charm_id_from_text(folded: &str) -> i32 {
    if !folded.contains("bua") { return 0; }
    for (kw, id) in [
        ("trituex4", 672), ("trituex3", 671), ("tritue", 213), ("manhme", 214),
        ("datrau", 215), ("oaihung", 216), ("battu", 217), ("deodai", 218), ("thuhut", 219),
    ] {
        if folded.contains(kw) { return id; }
    }
    0
}

pub fn pick_free_charm_option(options: &[String]) -> Option<usize> {
    for (i, raw) in options.iter().enumerate() {
        let f = fold_vi(raw);
        if f.is_empty() || f.contains("dong") || f.contains("tuchoi") {
            continue;
        }
        if f.contains("bua")
            && (f.contains("thuong")
                || f.contains("mienphi")
                || f.contains("ngaunhien")
                || f.contains("nhan"))
        {
            return Some(i);
        }
    }
    None
}

pub fn pick_charm_buy_option(options: &[String], duration: &str) -> Option<usize> {
    let dur = duration.trim().to_ascii_lowercase();
    let dur_keys: &[&str] = match dur.as_str() {
        "8h" => &["8gio", "8h"],
        "1m" => &["1thang", "30ngay"],
        _ => &["1gio", "1h"],
    };

    for (i, raw) in options.iter().enumerate() {
        let f = fold_vi(raw);
        if f.is_empty()
            || f.contains("thuong")
            || f.contains("mienphi")
            || f.contains("ngaunhien")
            || f.contains("dong")
        {
            continue;
        }
        if f.contains("bua") && dur_keys.iter().any(|k| f.contains(k)) {
            return Some(i);
        }
    }

    for (i, raw) in options.iter().enumerate() {
        let f = fold_vi(raw);
        if f.contains("cuahangbua") || (f.contains("cuahang") && f.contains("bua")) {
            return Some(i);
        }
    }
    None
}

/// Chuẩn TeaMobi NRitem0: OPT[63]=ngày, OPT[64]=giờ, OPT[65]=phút, OPT[66]=chưa có.
pub fn parse_charm_option_id_ms(opt_id: i32, param: i32) -> i64 {
    if param <= 0 {
        return 0;
    }
    match opt_id {
        63 => (param as i64).saturating_mul(86_400_000),
        64 => (param as i64).saturating_mul(3_600_000),
        65 => (param as i64).saturating_mul(60_000),
        _ => 0,
    }
}

pub fn parse_charm_remain_text_ms(raw: &str) -> i64 {
    let f = fold_vi(raw);
    let Some(pos) = f.find("conlai") else {
        return 0;
    };
    let rest = &f[pos + 6..];
    let bytes = rest.as_bytes();
    let mut i = 0;
    while i < bytes.len() && !bytes[i].is_ascii_digit() {
        i += 1;
    }
    let mut j = i;
    while j < bytes.len() && bytes[j].is_ascii_digit() {
        j += 1;
    }
    if j == i {
        return 3_600_000;
    }
    let n: i64 = rest[i..j.min(i + 9)].parse().unwrap_or(1).max(1);
    let unit = &rest[j..];
    let mul = if unit.starts_with("ngay") {
        86_400_000
    } else if unit.starts_with("phut") {
        60_000
    } else if unit.starts_with("giay") {
        1_000
    } else {
        3_600_000
    };
    n.saturating_mul(mul)
}

pub fn shop_item_charm_remain_ms(item: &ShopItem, world: &SharedWorld) -> i64 {
    let mut total = 0i64;
    for opt in &item.options {
        if opt.id == 66 {
            return 0;
        }
        let by_id = parse_charm_option_id_ms(opt.id.into(), opt.param);
        if by_id > 0 {
            total = total.saturating_add(by_id);
            continue;
        }
        let txt = world.format_item_option(opt.id, opt.param);
        let by_txt = parse_charm_remain_text_ms(&txt);
        if by_txt > 0 {
            total = total.saturating_add(by_txt);
        }
    }
    total
}

impl CharmEngine {
    pub fn on_disconnected(&mut self) {
        self.free_start_ms = 0;
        self.free_last_act_ms = 0;
        self.free_menu_misses = 0;
        self.buy_active = false;
        self.buy_travel_start_ms = 0;
        self.buy_arrived_ms = 0;
        self.buy_shop_opened_ms = 0;
        self.buy_last_act_ms = 0;
        self.buy_cursor = 0;
        self.buy_count = 0;
    }

    pub fn on_profile_changed(&mut self, prof: &FarmProfile) {
        let key = build_charm_profile_key(prof);
        if key == self.last_charm_profile_key {
            return;
        }
        self.last_charm_profile_key = key;
        self.buy_active = false;
        self.buy_travel_start_ms = 0;
        self.buy_arrived_ms = 0;
        self.next_buy_check_ms = 0;
        self.last_no_buy_spendable = None;
        self.last_no_buy_min_active_exp_unix = 0;
    }

    pub fn apply_synced_expiries(&mut self, synced: &HashMap<i32, i64>, now_unix: i64) {
        for (&cid, &exp) in synced {
            if exp <= now_unix + 30_000 {
                continue;
            }
            let cur = self.charm_expiry_unix_ms.get(&cid).copied().unwrap_or(0);
            if exp > cur {
                self.charm_expiry_unix_ms.insert(cid, exp);
            }
        }
    }

    pub fn active_expiries_map(&self, now_unix: i64) -> HashMap<String, i64> {
        let mut out = HashMap::new();
        for (&cid, &exp) in &self.charm_expiry_unix_ms {
            if exp > now_unix + 1_000 {
                out.insert(cid.to_string(), exp);
            }
        }
        out
    }

    pub fn format_charm_summary(&self, now_unix: i64) -> String {
        let mut items: Vec<(i32, i64)> = self
            .charm_expiry_unix_ms
            .iter()
            .filter(|(_, &exp)| exp > now_unix + 1_000)
            .map(|(&cid, &exp)| (cid, exp))
            .collect();
        if items.is_empty() {
            return String::new();
        }
        items.sort_by_key(|(cid, _)| *cid);
        let parts: Vec<String> = items
            .into_iter()
            .map(|(cid, exp)| format!("{} {}", charm_short_name(cid), format_remain_short(exp - now_unix)))
            .collect();
        parts.join(" · ")
    }

    pub fn default_charm_gem_cost(cid: i32, duration: &str) -> i32 {
        let cost_1h = match cid {
            213 => 5,
            214 => 5,
            215 => 3,
            216 => 7,
            217 => 7,
            218 => 1,
            219 => 5,
            671 => 10,
            672 => 15,
            _ => 5,
        };
        match duration.trim().to_ascii_lowercase().as_str() {
            "1m" => cost_1h * 20,
            "8h" => cost_1h * 5,
            _ => cost_1h,
        }
    }

    pub fn is_charm_active(&self, charm_id: i32, now_unix: i64) -> bool {
        self.charm_expiry_unix_ms
            .get(&charm_id)
            .map(|&exp| exp > now_unix + 1_000)
            .unwrap_or(false)
    }

    pub fn needs_shop_visit_now(&self, prof: &FarmProfile, spendable: i32, now_unix: i64) -> bool {
        if !prof.auto_buy_charm || prof.charm_ids.is_empty() || spendable < 1 {
            return false;
        }
        if let Some(prev_gems) = self.last_no_buy_spendable {
            if spendable <= prev_gems {
                if self.last_no_buy_min_active_exp_unix <= 0
                    || now_unix < self.last_no_buy_min_active_exp_unix - RENEW_THRESHOLD_MS
                {
                    return false;
                }
            }
        }
        for &cid in &prof.charm_ids {
            if let Some(&exp) = self.charm_expiry_unix_ms.get(&cid) {
                if exp - now_unix > RENEW_THRESHOLD_MS {
                    continue;
                }
            }
            let need_cost = self
                .charm_cost_by_id
                .get(&cid)
                .copied()
                .filter(|&c| c > 0)
                .unwrap_or_else(|| Self::default_charm_gem_cost(cid, &prof.charm_duration));
            if spendable < need_cost {
                continue;
            }
            return true;
        }
        false
    }

    fn record_no_buy_lock(&mut self, prof: &FarmProfile, spendable: i32, now_unix: i64) {
        self.last_no_buy_spendable = Some(spendable.max(0));
        let mut min_active = 0i64;
        for &cid in &prof.charm_ids {
            if let Some(&exp) = self.charm_expiry_unix_ms.get(&cid) {
                if exp - now_unix > RENEW_THRESHOLD_MS && (min_active == 0 || exp < min_active) {
                    min_active = exp;
                }
            }
        }
        self.last_no_buy_min_active_exp_unix = min_active;
    }

    fn add_charm_duration(&mut self, cid: i32, add_ms: i64, now_unix: i64) {
        let base = self
            .charm_expiry_unix_ms
            .get(&cid)
            .copied()
            .filter(|&e| e > now_unix)
            .unwrap_or(now_unix);
        self.charm_expiry_unix_ms.insert(cid, base.saturating_add(add_ms));
    }

    fn record_shop_snapshot(&mut self, st: &SessionState, world: &SharedWorld, now_unix: i64) {
        for it in &st.shop_items {
            let cid = it.template_id as i32;
            if it.buy_gold > 0 {
                self.charm_cost_by_id.insert(cid, it.buy_gold);
            }
            let rem = shop_item_charm_remain_ms(it, world);
            if rem > 0 {
                self.charm_expiry_unix_ms.insert(cid, now_unix.saturating_add(rem));
            }
        }
    }

    pub fn on_server_notice(&mut self, text: &str) {
        let f = fold_vi(text);
        if (f.contains("bua") && (f.contains("danhan") || f.contains("ngaunhien") || f.contains("thuong")))
            || (f.contains("nhanduoc") && f.contains("bua"))
        {
            self.free_done_day = current_day_bucket().max(1);
            self.free_start_ms = 0;
            let free_id = detect_charm_id_from_text(&f);
            if free_id > 0 {
                self.add_charm_duration(free_id, 3_600_000, now_unix_ms());
            }
        }
    }

    fn is_free_done_today(&self) -> bool {
        let today = current_day_bucket().max(1);
        self.free_done_day == today
    }

    fn mark_free_done_today(&mut self) {
        self.free_done_day = current_day_bucket().max(1);
        self.free_start_ms = 0;
    }

    pub fn try_opportunistic_free_charm(
        &mut self,
        st: &mut SessionState,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> Option<(String, Option<String>)> {
        if st.is_die || st.is_loading_map || self.buy_active || self.is_free_done_today() {
            return None;
        }
        if st.map_id != ba_hat_mit_map(st.gender) {
            self.free_start_ms = 0;
            return None;
        }
        let npc = st.npcs.iter().find(|n| n.template_id as i16 == BA_HAT_MIT_NPC_ID).cloned()?;
        if self.free_start_ms == 0 {
            self.free_start_ms = now_ms;
            self.free_menu_misses = 0;
        }
        if now_ms - self.free_start_ms > FREE_CHARM_TIMEOUT_MS {
            self.mark_free_done_today();
            return None;
        }

        if let Some(menu) = st.menu.clone() {
            if now_ms - self.free_last_act_ms < 550 {
                return Some(("Tiện tay nhận Bùa 1h miễn phí...".into(), None));
            }
            self.free_last_act_ms = now_ms;
            if let Some(idx) = pick_free_charm_option(&menu.options) {
                st.menu = None;
                out.push(if menu.use_cmd22 {
                    tx::menu(menu.npc_id as i8, idx as i8, 0)
                } else {
                    tx::confirm_menu(menu.npc_id, idx as i8)
                });
                self.mark_free_done_today();
                return Some((
                    "Đã nhận Bùa 1h miễn phí!".into(),
                    Some("Tiện tay nhận Bùa 1 giờ miễn phí tại Bà Hạt Mít".into()),
                ));
            }
            st.menu = None;
            self.free_menu_misses += 1;
            if self.free_menu_misses >= 2 {
                self.mark_free_done_today();
                return None;
            }
            return Some(("Kiểm tra Bùa 1h miễn phí...".into(), None));
        }

        let arrived = move_toward(st, npc.x, npc.y, 180, true, now_ms, &mut self.buy_move_ms, out);
        if (arrived || (st.cx - npc.x).abs() + (st.cy - npc.y).abs() <= 48)
            && now_ms - self.free_last_act_ms >= 1000
        {
            self.free_last_act_ms = now_ms;
            st.last_opened_npc_id = BA_HAT_MIT_NPC_ID;
            out.push(tx::open_menu(BA_HAT_MIT_NPC_ID));
        }
        Some(("Ghé Bà Hạt Mít nhận Bùa 1h miễn phí...".into(), None))
    }

    pub fn abort_timed_out_travel(
        &mut self,
        st: &mut SessionState,
        nav: &mut Navigator,
        now_ms: i64,
    ) -> Option<String> {
        if !self.buy_active || self.buy_arrived_ms > 0 || now_ms - self.buy_travel_start_ms <= CHARM_TRAVEL_TIMEOUT_MS {
            return None;
        }
        if nav.target_map.map(|m| (42..=44).contains(&m)).unwrap_or(false) {
            nav.cancel();
        }
        self.next_buy_check_ms = now_ms + 900_000;
        self.finish_buy(st);
        Some("Đi Bà Hạt Mít mua bùa quá 60s -> thử lại sau 15p".into())
    }

    pub fn abort_on_locked_map(&mut self, nav: &mut Navigator, now_ms: i64) {
        if !self.buy_active { return; }
        if nav.target_map.map(|m| (42..=44).contains(&m)).unwrap_or(false) { nav.cancel(); }
        self.next_buy_check_ms = now_ms + 180_000;
        self.buy_active = false;
        self.buy_travel_start_ms = 0;
        self.buy_arrived_ms = 0;
    }

    pub fn handle_auto_buy_charm(
        &mut self,
        st: &mut SessionState,
        prof: &FarmProfile,
        world: &SharedWorld,
        nav: &mut Navigator,
        map_locked: bool,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> Option<(String, Option<String>)> {
        if st.is_die || st.hp <= 0 {
            return None;
        }
        if !prof.auto_buy_charm || prof.charm_ids.is_empty() {
            if self.buy_active { self.finish_buy(st); }
            return None;
        }
        let target_map = ba_hat_mit_map(st.gender);
        if !crate::bot::daily_db::is_map_accessible_for_task(target_map, st.task.task_id as i32) || map_locked {
            if self.buy_active {
                if nav.target_map == Some(target_map) { nav.cancel(); }
                self.finish_buy(st);
            }
            return None;
        }
        let avail_gems = SurvivalEngine::available_gems(st);
        let spendable = avail_gems - prof.min_gem_keep.max(0);
        let now_unix = now_unix_ms();

        if !self.buy_active {
            if now_ms < self.next_buy_check_ms || !self.needs_shop_visit_now(prof, spendable, now_unix) {
                return None;
            }
            self.buy_active = true;
            self.buy_travel_start_ms = now_ms;
            self.buy_arrived_ms = 0;
            self.buy_shop_opened_ms = 0;
            self.buy_last_act_ms = 0;
            self.buy_cursor = 0;
            self.buy_count = 0;
            st.shop_open = false;
            st.shop_items.clear();
        }

        let travel_expired = self.buy_arrived_ms == 0 && now_ms - self.buy_travel_start_ms > CHARM_TRAVEL_TIMEOUT_MS;
        let shop_expired = self.buy_arrived_ms > 0 && now_ms - self.buy_arrived_ms > CHARM_SHOP_TIMEOUT_MS;
        if travel_expired || shop_expired || spendable < 1 {
            self.next_buy_check_ms = now_ms + 900_000;
            if travel_expired && nav.target_map.map(|m| (42..=44).contains(&m)).unwrap_or(false) {
                nav.cancel();
            }
            self.finish_buy(st);
            return if travel_expired || shop_expired {
                Some(("Tạm dừng mua bùa".into(), Some("Mua bùa Bà Hạt Mít hết thời gian -> thử lại sau 15p".into())))
            } else {
                None
            };
        }

        if st.map_id != target_map {
            self.buy_arrived_ms = 0;
            self.buy_shop_opened_ms = 0;
            st.shop_open = false;
            nav.goto(target_map, st.map_id);
            return Some((format!("Đi Bà Hạt Mít mua Bùa ({})...", prof.charm_duration), None));
        }

        if self.buy_arrived_ms == 0 {
            self.buy_arrived_ms = now_ms;
        }
        if let Some((_, ptxt)) = st.popup_text.take() {
            self.on_server_notice(&ptxt);
        }

        if st.shop_open && st.shop_type == 0 {
            if self.buy_shop_opened_ms == 0 {
                self.buy_shop_opened_ms = now_ms;
            }
            if st.shop_items.is_empty() && now_ms - self.buy_shop_opened_ms < CHARM_SHOP_POPULATE_WAIT_MS {
                return Some(("Chờ tải Cửa hàng Bùa...".into(), None));
            }
            if self.buy_cursor == 0 {
                let c218 = st.shop_items.iter().find(|i| i.template_id == 218).map(|i| i.buy_gold).unwrap_or(0);
                let c214 = st.shop_items.iter().find(|i| i.template_id == 214).map(|i| i.buy_gold).unwrap_or(0);
                if !is_charm_shop_matching_duration(&prof.charm_duration, c218, c214) {
                    st.shop_open = false;
                    st.shop_items.clear();
                    self.buy_shop_opened_ms = 0;
                    self.buy_last_act_ms = now_ms;
                    return Some((format!("Đóng nhầm shop Bùa, mở lại {}...", prof.charm_duration), None));
                }
                self.record_shop_snapshot(st, world, now_unix);
            }
            if now_ms - self.buy_last_act_ms < 1_050 {
                return Some((format!("Đang mua Bùa ({}/{})...", self.buy_cursor, prof.charm_ids.len()), None));
            }
            let dur_ms = duration_to_ms(&prof.charm_duration);
            while self.buy_cursor < prof.charm_ids.len() {
                let cid_i32 = prof.charm_ids[self.buy_cursor];
                let cid = cid_i32 as i16;
                let item_opt = st.shop_items.iter().find(|it| it.template_id == cid).cloned();
                if let Some(it) = item_opt {
                    let rem = shop_item_charm_remain_ms(&it, world);
                    if rem > RENEW_THRESHOLD_MS {
                        self.charm_expiry_unix_ms.insert(cid_i32, now_unix.saturating_add(rem));
                        self.buy_cursor += 1;
                        continue;
                    }
                    let cost = if it.buy_gold > 0 { it.buy_gold } else { 1 };
                    self.charm_cost_by_id.insert(cid_i32, cost);
                    if spendable < cost {
                        self.buy_cursor += 1;
                        continue;
                    }
                    self.buy_last_act_ms = now_ms;
                    self.buy_cursor += 1;
                    self.buy_count += 1;
                    let btype = SurvivalEngine::resolve_shop_buy_type(st, cid, 1);
                    out.push(tx::buy_item(btype, cid, 0));
                    self.add_charm_duration(cid_i32, dur_ms, now_unix);
                    return Some((
                        format!("Đã mua Bùa {}!", charm_short_name(cid_i32)),
                        Some(format!(
                            "Mua Bùa {} ({}, {} ngọc) tại Bà Hạt Mít",
                            charm_short_name(cid_i32),
                            prof.charm_duration,
                            cost
                        )),
                    ));
                } else {
                    self.buy_cursor += 1;
                }
            }
            // Đã mua -> giữ lịch 60s; không mua được bùa nào -> khóa tuyệt đối theo mức ngọc hiện tại (không quay lại check lặp!)
            if self.buy_count > 0 {
                self.last_no_buy_spendable = None;
                self.last_no_buy_min_active_exp_unix = 0;
                self.next_buy_check_ms = now_ms + 60_000;
            } else {
                self.record_no_buy_lock(prof, spendable, now_unix);
                self.next_buy_check_ms = now_ms + 300_000;
            }
            self.finish_buy(st);
            return None;
        }

        if let Some(menu) = st.menu.clone() {
            if now_ms - self.buy_last_act_ms < 550 {
                return Some(("Mở Cửa hàng Bùa...".into(), None));
            }
            self.buy_last_act_ms = now_ms;
            let is_dur_submenu = pick_charm_buy_option(&menu.options, "8h").is_some()
                || pick_charm_buy_option(&menu.options, "1m").is_some();
            if !is_dur_submenu && !self.is_free_done_today() {
                if let Some(fidx) = pick_free_charm_option(&menu.options) {
                    st.menu = None;
                    out.push(if menu.use_cmd22 {
                        tx::menu(menu.npc_id as i8, fidx as i8, 0)
                    } else {
                        tx::confirm_menu(menu.npc_id, fidx as i8)
                    });
                    self.mark_free_done_today();
                    return Some((
                        "Nhận Bùa 1h miễn phí...".into(),
                        Some("Tiện tay nhận Bùa 1 giờ miễn phí trước khi mua bùa".into()),
                    ));
                }
                self.mark_free_done_today();
            }
            if let Some(bidx) = pick_charm_buy_option(&menu.options, &prof.charm_duration) {
                let opt_fold = fold_vi(&menu.options[bidx]);
                if opt_fold.contains("gio") || opt_fold.contains("thang") {
                    st.shop_open = false;
                    st.shop_items.clear();
                }
                st.menu = None;
                out.push(if menu.use_cmd22 {
                    tx::menu(menu.npc_id as i8, bidx as i8, 0)
                } else {
                    tx::confirm_menu(menu.npc_id, bidx as i8)
                });
            } else {
                st.menu = None;
            }
            return Some((format!("Chọn mục Bùa {}...", prof.charm_duration), None));
        }

        if let Some(npc) = st.npcs.iter().find(|n| n.template_id as i16 == BA_HAT_MIT_NPC_ID).cloned() {
            let arrived = move_toward(st, npc.x, npc.y, 180, true, now_ms, &mut self.buy_move_ms, out);
            if (arrived || (st.cx - npc.x).abs() + (st.cy - npc.y).abs() <= 48)
                && now_ms - self.buy_last_act_ms >= 1000
            {
                self.buy_last_act_ms = now_ms;
                st.last_opened_npc_id = BA_HAT_MIT_NPC_ID;
                out.push(tx::open_menu(BA_HAT_MIT_NPC_ID));
            }
        }
        Some(("Gặp Bà Hạt Mít mua Bùa...".into(), None))
    }

    fn finish_buy(&mut self, st: &mut SessionState) {
        self.buy_active = false;
        self.buy_travel_start_ms = 0;
        self.buy_arrived_ms = 0;
        self.buy_shop_opened_ms = 0;
        self.buy_last_act_ms = 0;
        self.buy_cursor = 0;
        self.buy_count = 0;
        st.shop_open = false;
    }
}

pub fn is_charm_shop_matching_duration(duration: &str, c218: i32, c214: i32) -> bool {
    match duration.trim().to_ascii_lowercase().as_str() {
        "8h" => !((c218 > 0 && !(3..10).contains(&c218)) || (c214 > 0 && !(9..40).contains(&c214))),
        "1m" => !((c218 > 0 && c218 <= 6) || (c214 > 0 && c214 <= 25)),
        _ => !(c218 >= 3 || c214 >= 12),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charm_menu_distinguishes_free_1h_from_paid_shop() {
        let lvl1 = vec!["Nói chuyện".into(), "Cửa hàng Bùa".into(), "Thưởng Bùa 1h ngẫu nhiên".into()];
        assert_eq!(pick_free_charm_option(&lvl1), Some(2));
        assert_eq!(pick_charm_buy_option(&lvl1, "1h"), Some(1));
        let lvl2 = vec!["Bùa Dùng 1 giờ".into(), "Bùa Dùng 8 giờ".into(), "Bùa Dùng 1 tháng".into(), "Đóng".into()];
        assert_eq!(pick_free_charm_option(&lvl2), None);
        assert_eq!(pick_charm_buy_option(&lvl2, "1h"), Some(0));
        assert_eq!(pick_charm_buy_option(&lvl2, "8h"), Some(1));
        assert_eq!(pick_charm_buy_option(&lvl2, "1m"), Some(2));
    }

    #[test]
    fn charm_option_ids_and_sticky_expiry_prevent_useless_shop_runs() {
        assert_eq!(parse_charm_option_id_ms(63, 2), 2 * 86_400_000);
        assert_eq!(parse_charm_option_id_ms(64, 3), 3 * 3_600_000);
        assert_eq!(parse_charm_option_id_ms(65, 25), 25 * 60_000);
        assert_eq!(parse_charm_option_id_ms(66, 1), 0);
        assert_eq!(parse_charm_remain_text_ms("Chưa có"), 0);
        assert_eq!(parse_charm_remain_text_ms("Còn lại 25 phút"), 25 * 60_000);

        let mut eng = CharmEngine::default();
        let mut prof = FarmProfile::default();
        prof.auto_buy_charm = true;
        prof.charm_duration = "1h".into();
        prof.charm_ids = vec![214];
        eng.on_profile_changed(&prof);

        let fake_now = 1_700_000_000_000i64;
        let mut synced = HashMap::new();
        synced.insert(214, fake_now + 3_000_000);
        eng.apply_synced_expiries(&synced, fake_now);

        assert!(!eng.needs_shop_visit_now(&prof, 10, fake_now));
        assert!(eng.format_charm_summary(fake_now).contains("Mạnh mẽ"));

        // Unrelated profile change must NOT reset charm schedule
        eng.next_buy_check_ms = 999_999;
        prof.max_players_in_zone = 3;
        eng.on_profile_changed(&prof);
        assert_eq!(eng.next_buy_check_ms, 999_999);
    }
}
