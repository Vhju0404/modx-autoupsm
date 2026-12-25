use std::collections::{HashMap, HashSet};

use crate::bot::fsm::BotEvent;
use crate::bot::group_drop::is_protected_from_drop;
use crate::bot::potential::{effective_str_require, get_gear_score, should_keep_for_box};
use crate::bot::profile::FarmProfile;
use crate::bot::survival::SurvivalEngine;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::{ItemSlot, SessionState};
use crate::text::fold_vi;
use crate::world::shared::SharedWorld;
use crate::world::xmap::{move_toward, Navigator};

const TRAVEL_TIMEOUT_MS: i64 = 120_000;
const SESSION_TIMEOUT_MS: i64 = 60_000;
const SHOP_POPULATE_WAIT_MS: i64 = 4_000;
const BUY_MIN_GAP_MS: i64 = 1_800;
const BUY_ACK_TIMEOUT_MS: i64 = 2_800;
const SLOT_PRIORITY: [i8; 5] = [2, 0, 1, 3, 4]; // Găng -> Áo -> Quần -> Giày -> Rada
const SURVIVAL_SLOT_PRIORITY: [i32; 5] = [1, 0, 2, 3, 4]; // Quần (HP) -> Áo (Giáp) -> Găng -> Giày -> Rada
const SURVIVAL_RESCUE_COOLDOWN_MS: i64 = 600_000;

#[derive(Clone, Debug)]
pub struct ShopGearCandidate {
    pub template_id: i16,
    pub name: String,
    pub slot_type: i8,
    pub gender: i8,
    pub str_require: i64,
    pub buy_coin: i32,
    pub buy_gold: i32,
    pub score: i32,
}

/// Mirror 1-1 `UpSmShopGear.cs`:
/// Tới mốc SM tự chạy về NPC Cửa hàng làng (Bunma M0:7 / Dende M7:8 / Appule M14:9):
/// 1) Bán rác gom vàng & giải phóng ô túi (bảo vệ SKH/Sao/đậu/TĐLT/vệ tinh/ngọc/đồ mạnh hơn đang mặc).
/// 2) Quét shop làng mua đồ mặc được bằng VÀNG (`buy_coin > 0 && buy_gold <= 0`, 0 tốn ngọc) trong khoảng `[min..max]`,
///    đủ vàng mua mặc luôn, thiếu vàng nhịn quay lại bãi train.
#[derive(Default)]
pub struct ShopGearEngine {
    last_profile_key: String,
    highest_checked_milestone: i64,
    active_milestone: i64,
    pub active_session: bool,
    survival_rescue_mode: bool,
    survival_rescue_cooldown_until_ms: i64,
    sell_phase_done: bool,
    travel_started_ms: i64,
    session_started_ms: i64,
    shop_opened_ms: i64,
    last_action_ms: i64,
    last_move_ms: i64,
    sell_quoted_idx: Option<i8>,
    sell_quoted_at_ms: i64,
    sold_count: i32,
    bought_count: i32,
    backoff_until_ms: i64,
    pending_equip_until_ms: i64,
    last_equip_act_ms: i64,
    xu_before_buy: i64,
    buy_ack_wait_until_ms: i64,
    pending_buy: Option<(i8, i16, String, i32)>,
    skipped_sell_slots: HashSet<i8>,
    attempted_buy_tpls: HashSet<i16>,
    attempted_buy_slots: HashSet<i8>,
    slot_retry_fails: HashMap<i8, u8>,
    wait_gold_min_xu: i64,
}

pub fn build_profile_key(prof: &FarmProfile) -> String {
    if !prof.auto_shop_gear_enabled || prof.auto_shop_gear_milestones.is_empty() {
        return "off".into();
    }
    let ms: Vec<String> = prof.auto_shop_gear_milestones.iter().map(|v| v.to_string()).collect();
    let sl: Vec<String> = prof.auto_shop_gear_slot_order.iter().map(|v| v.to_string()).collect();
    format!("{}|{}|{}|{}", prof.auto_shop_gear_min_power, prof.auto_shop_gear_max_power, sl.join(","), ms.join(","))
}

/// Emergency survival gear check for naked/400-HP builds (`< 1500 HP`) repeatedly dying on NV#14+ high-HP quests
/// while holding `>= 5,000` spendable gold (0 gems ever spent, 10m cooldown, never overwrites user milestones).
pub fn should_trigger_survival_gear_rescue(
    enabled: bool,
    task_id: i32,
    hp_max: i64,
    spendable_xu: i64,
    map_tier_penalty: i32,
    now_ms: i64,
    cooldown_until_ms: i64,
) -> bool {
    enabled
        && task_id >= 14
        && hp_max > 0
        && hp_max < 1_500
        && spendable_xu >= 5_000
        && map_tier_penalty > 0
        && now_ms >= cooldown_until_ms
}

/// Pass 27: Bỏ chuyến chạy xuyên hành tinh về shop làng nếu ví rỗng (< 3,000 vàng) và hành trang 0 rác bán được.
pub fn should_skip_empty_shop_trip(rescue: bool, spendable_xu: i64, has_sellable_trash: bool) -> bool {
    !rescue && spendable_xu < 3_000 && !has_sellable_trash
}

pub fn pick_pending_milestone(enabled: bool, milestones: &[i64], current_power: i64, highest_checked: i64) -> i64 {
    if !enabled || milestones.is_empty() || current_power <= 0 {
        return 0;
    }
    let mut best = 0i64;
    for &m in milestones {
        if m > 0 && m <= current_power && m > highest_checked && m > best {
            best = m;
        }
    }
    best
}

pub fn resolve_effective_gear_power_bounds(min_gear_power: i64, max_gear_power: i64) -> (i64, i64) {
    let min_p = min_gear_power.max(0);
    let max_p = max_gear_power.max(0);
    if min_p > 0 && max_p > 0 && min_p == max_p {
        return (min_p * 40 / 100, max_p);
    }
    if min_p > 0 && max_p > 0 && min_p > max_p {
        return (max_p, min_p);
    }
    (min_p, max_p)
}

#[allow(clippy::too_many_arguments)]
pub fn pick_best_affordable_shop_gear(
    items: &[ShopGearCandidate],
    char_gender: i8,
    char_power: i64,
    spendable_xu: i64,
    min_gear_power: i64,
    max_gear_power: i64,
    hold_armor_off: bool,
    owned_scores: &[i32; 5],
    owned_has: &[bool; 5],
    attempted_tpls: &HashSet<i16>,
    slot_order: &[i32],
    attempted_slots: &HashSet<i8>,
) -> Option<usize> {
    if items.is_empty() || spendable_xu <= 0 {
        return None;
    }
    let (eff_min, eff_max) = resolve_effective_gear_power_bounds(min_gear_power, max_gear_power);
    let default_order: [i8; 5] = SLOT_PRIORITY;
    let custom_order: Vec<i8> = slot_order
        .iter()
        .copied()
        .filter(|&s| (0..=4).contains(&s))
        .map(|s| s as i8)
        .collect();
    let order: &[i8] = if custom_order.is_empty() { &default_order } else { &custom_order };
    for &slot in order {
        if slot == 0 && hold_armor_off {
            continue;
        }
        if attempted_slots.contains(&slot) {
            continue;
        }
        let s_idx = slot as usize;
        let owned_sc = owned_scores[s_idx];
        let has_owned = owned_has[s_idx];
        let mut best_idx: Option<usize> = None;
        let mut best_score = i32::MIN;
        let mut best_coin = i32::MAX;
        for (i, c) in items.iter().enumerate() {
            if c.slot_type != slot { continue; }
            if c.buy_coin <= 0 || c.buy_gold > 0 { continue; } // Tuyệt đối 0 tốn ngọc!
            if (c.buy_coin as i64) > spendable_xu { continue; }
            if c.slot_type != 4 && c.gender != 3 && c.gender != char_gender { continue; }
            if c.str_require > char_power { continue; }
            if eff_min > 0 && c.str_require < eff_min { continue; }
            if eff_max > 0 && c.str_require > eff_max { continue; }
            if attempted_tpls.contains(&c.template_id) { continue; }
            let upgrade = !has_owned || c.score > owned_sc + 2;
            if !upgrade { continue; }
            if c.score > best_score || (c.score == best_score && c.buy_coin < best_coin) {
                best_score = c.score;
                best_coin = c.buy_coin;
                best_idx = Some(i);
            }
        }
        if best_idx.is_some() {
            return best_idx;
        }
    }
    None
}

impl ShopGearEngine {
    pub fn on_profile_changed(&mut self, prof: &FarmProfile) {
        let key = build_profile_key(prof);
        if key == self.last_profile_key {
            return;
        }
        self.last_profile_key = key;
        self.highest_checked_milestone = 0;
        self.backoff_until_ms = 0;
        self.end_session_state(false);
    }

    pub fn on_reconnect(&mut self) {
        self.end_session_state(false);
    }

    pub fn on_server_notice(&mut self, text: &str) {
        if !self.active_session || text.trim().is_empty() {
            return;
        }
        let f = fold_vi(text);
        if f.contains("khongduvang") || f.contains("thieuvang") {
            if let Some((slot, _, _, _)) = self.pending_buy.take() {
                self.attempted_buy_slots.insert(slot);
            }
            self.buy_ack_wait_until_ms = 0;
        } else if (f.contains("khongtheban") || f.contains("khongbanduoc")) && self.sell_quoted_idx.is_some() {
            if let Some(idx) = self.sell_quoted_idx.take() {
                self.skipped_sell_slots.insert(idx);
            }
            self.sell_quoted_at_ms = 0;
        }
    }

    pub fn abort_timed_out_travel(&mut self, nav: &mut Navigator, now_ms: i64) -> Option<String> {
        if self.active_session && self.travel_started_ms > 0 && now_ms - self.travel_started_ms > TRAVEL_TIMEOUT_MS {
            nav.cancel();
            self.backoff_until_ms = now_ms + 90_000;
            self.end_session_state(false);
            return Some("Về làng xem mua đồ quá hạn -> thử lại sau 90s".into());
        }
        None
    }

    pub fn tick_post_purchase_equip(
        &mut self,
        st: &SessionState,
        world: &SharedWorld,
        hold_armor_off: bool,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) {
        if self.pending_equip_until_ms <= 0 {
            return;
        }
        if now_ms > self.pending_equip_until_ms {
            self.pending_equip_until_ms = 0;
            return;
        }
        if st.is_die || st.is_loading_map || st.shop_open || now_ms - self.last_equip_act_ms < 550 {
            return;
        }
        let meta = match world.meta.read() {
            Ok(m) => m,
            Err(_) => return,
        };
        for it in st.bag.iter().flatten() {
            let Some(tpl) = meta.items.get(&it.template_id) else { continue };
            let tp = tpl.item_type;
            if !(0..=4).contains(&tp) { continue; }
            if tp == 0 && hold_armor_off { continue; }
            if tp != 4 && tpl.gender != 3 && tpl.gender != st.gender { continue; }
            if effective_str_require(&it.options, tpl.str_require as i64) > st.power { continue; }
            let cur = st.body.get(tp as usize).and_then(|o| o.as_ref());
            let better = match cur {
                None => true,
                Some(c) => get_gear_score(it, world) > get_gear_score(c, world) + 2,
            };
            if better {
                self.last_equip_act_ms = now_ms;
                out.push(tx::get_item(4, it.index_ui));
                return;
            }
        }
        self.pending_equip_until_ms = 0;
    }

    pub fn wants_survival_gear_rescue(&self, st: &SessionState, prof: &FarmProfile, map_tier_penalty: i32, now_ms: i64) -> bool {
        if self.active_session && self.survival_rescue_mode {
            return true;
        }
        let reserve = if !st.has_clan() && prof.profile_clan_mode.starts_with("auto_create_") { 10_000 } else { 0 };
        let spendable = (st.xu - reserve).max(0);
        should_trigger_survival_gear_rescue(
            prof.auto_shop_gear_enabled, st.task.task_id as i32, st.hp_max, spendable,
            map_tier_penalty, now_ms, self.survival_rescue_cooldown_until_ms,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        st: &mut SessionState,
        prof: &FarmProfile,
        world: &SharedWorld,
        nav: &mut Navigator,
        hold_armor_off: bool,
        map_tier_penalty: i32,
        now_ms: i64,
        out: &mut Vec<Packet>,
        events: &mut Vec<BotEvent>,
    ) -> Option<String> {
        if st.is_die || st.is_loading_map {
            return None;
        }
        if !prof.auto_shop_gear_enabled {
            if self.active_session {
                self.finish_close(st, false);
            }
            return None;
        }
        if !SurvivalEngine::is_village_shop_unlocked(st.task.task_id as i32, st.task.index as i32) {
            return None;
        }

        if !self.active_session {
            if now_ms < self.backoff_until_ms {
                return None;
            }
            let rescue = self.wants_survival_gear_rescue(st, prof, map_tier_penalty, now_ms);
            let next_m = if rescue {
                st.power.max(1)
            } else {
                pick_pending_milestone(true, &prof.auto_shop_gear_milestones, st.power, self.highest_checked_milestone)
            };
            if next_m <= 0 {
                return None;
            }
            let reserve = if !st.has_clan() && prof.profile_clan_mode.starts_with("auto_create_") { 10_000 } else { 0 };
            let spendable_xu = (st.xu - reserve).max(0);
            let has_trash = self.find_safe_sellable_trash(st, prof, world).is_some();
            if should_skip_empty_shop_trip(rescue, spendable_xu, has_trash) {
                if next_m > self.highest_checked_milestone {
                    self.highest_checked_milestone = next_m;
                }
                return None;
            }
            if !rescue {
                if self.wait_gold_min_xu > 0 && spendable_xu < self.wait_gold_min_xu && !has_trash {
                    return None;
                }
                match crate::bot::shop_gear_cache::advise_shop_trip(
                    st, prof, world, hold_armor_off, spendable_xu, has_trash,
                ) {
                    crate::bot::shop_gear_cache::ShopTripAdvice::AlreadyEquipped => {
                        if next_m > self.highest_checked_milestone {
                            self.highest_checked_milestone = next_m;
                        }
                        self.wait_gold_min_xu = 0;
                        return None;
                    }
                    crate::bot::shop_gear_cache::ShopTripAdvice::InsufficientGold(need_coin) => {
                        self.wait_gold_min_xu = need_coin as i64;
                        return None;
                    }
                    crate::bot::shop_gear_cache::ShopTripAdvice::Visit => {
                        self.wait_gold_min_xu = 0;
                    }
                }
            }
            self.active_session = true;
            self.survival_rescue_mode = rescue;
            self.active_milestone = next_m;
            self.sell_phase_done = false;
            self.travel_started_ms = 0;
            self.session_started_ms = 0;
            self.shop_opened_ms = 0;
            self.sell_quoted_idx = None;
            self.sell_quoted_at_ms = 0;
            self.sold_count = 0;
            self.bought_count = 0;
            self.xu_before_buy = 0;
            self.buy_ack_wait_until_ms = 0;
            self.pending_buy = None;
            self.skipped_sell_slots.clear();
            self.attempted_buy_tpls.clear();
            self.attempted_buy_slots.clear();
            self.slot_retry_fails.clear();
        }

        let (shop_map, shop_npc): (u16, i16) = match st.gender {
            1 => (7, 8),
            2 => (14, 9),
            _ => (0, 7),
        };
        if st.map_id != shop_map {
            if self.travel_started_ms == 0 {
                self.travel_started_ms = now_ms;
            }
            if now_ms - self.travel_started_ms > TRAVEL_TIMEOUT_MS {
                nav.cancel();
                self.backoff_until_ms = now_ms + 90_000;
                self.finish_close(st, false);
                return None;
            }
            if nav.target_map != Some(shop_map) {
                nav.goto(shop_map, st.map_id);
            }
            return Some(format!("Mốc {} SM → về làng bán rác & xem mua đồ...", self.active_milestone));
        }

        self.travel_started_ms = 0;
        if self.session_started_ms == 0 {
            self.session_started_ms = now_ms;
        }
        if now_ms - self.session_started_ms > SESSION_TIMEOUT_MS {
            if self.shop_opened_ms == 0 {
                self.backoff_until_ms = now_ms + 60_000;
                self.finish_close(st, false);
                events.push(BotEvent::QuestInfo("Mở Cửa hàng làng quá hạn -> thử lại sau 60s".into()));
                return None;
            }
            self.finish_with_summary(st, now_ms, events);
            return None;
        }

        if let Some((sale_type, sale_id)) = st.pending_sale_confirm {
            if now_ms - self.last_action_ms >= 300 {
                self.last_action_ms = now_ms;
                self.sell_quoted_idx = None;
                self.sell_quoted_at_ms = 0;
                st.pending_sale_confirm = None;
                self.sold_count += 1;
                out.push(tx::sale_item(1, sale_type, sale_id));
            }
            return Some("Xác nhận bán đồ rác gom vàng...".into());
        }

        if !(st.shop_open && st.shop_type == 0) {
            self.shop_opened_ms = 0;
            if let Some(menu) = st.menu.clone() {
                if now_ms - self.last_action_ms >= 500 {
                    self.last_action_ms = now_ms;
                    let idx = menu
                        .options
                        .iter()
                        .position(|o| {
                            let f = fold_vi(o);
                            ["cuahang", "shop", "muaban", "ban"].iter().any(|k| f.contains(k))
                                && !["tuchoi", "dong", "huy"].iter().any(|b| f.contains(b))
                        })
                        .unwrap_or(0) as i8;
                    st.menu = None;
                    out.push(if menu.use_cmd22 {
                        tx::menu(menu.npc_id as i8, idx, 0)
                    } else {
                        tx::confirm_menu(menu.npc_id, idx)
                    });
                }
                return Some("Mở Cửa hàng làng...".into());
            }
            if let Some(npc) = st.npcs.iter().find(|n| n.template_id as i16 == shop_npc).cloned() {
                let arrived = move_toward(st, npc.x, npc.y, 180, true, now_ms, &mut self.last_move_ms, out);
                if (arrived || (st.cx - npc.x).abs() + (st.cy - npc.y).abs() <= 48) && now_ms - self.last_action_ms >= 1000 {
                    self.last_action_ms = now_ms;
                    st.last_opened_npc_id = shop_npc;
                    out.push(tx::open_menu(shop_npc));
                }
                return Some("Gặp NPC Cửa hàng làng...".into());
            }
            if now_ms - self.session_started_ms < 5_000 {
                return Some("Chờ tải NPC Cửa hàng làng...".into());
            }
            self.backoff_until_ms = now_ms + 60_000;
            self.finish_close(st, false);
            return None;
        }

        if self.shop_opened_ms == 0 {
            self.shop_opened_ms = now_ms;
        }

        // Bước 2: Bán rác gom vàng trước
        if !self.sell_phase_done {
            if let Some(ti) = self.find_safe_sellable_trash(st, prof, world) {
                if self.sold_count < 16 && now_ms - self.session_started_ms < 18_000 {
                    if self.sell_quoted_idx == Some(ti) && self.sell_quoted_at_ms > 0 && now_ms - self.sell_quoted_at_ms >= 1200 {
                        if now_ms - self.last_action_ms >= 500 {
                            self.last_action_ms = now_ms;
                            self.skipped_sell_slots.insert(ti);
                            self.sell_quoted_idx = None;
                            self.sell_quoted_at_ms = 0;
                            self.sold_count += 1;
                            out.push(tx::sale_item(1, 1, ti as i16));
                        }
                    } else if self.sell_quoted_idx != Some(ti) && now_ms - self.last_action_ms >= 700 {
                        self.last_action_ms = now_ms;
                        self.sell_quoted_idx = Some(ti);
                        self.sell_quoted_at_ms = now_ms;
                        out.push(tx::sale_item(0, 1, ti as i16));
                    }
                    return Some(format!("Bán rác gom vàng slot #{}", ti));
                }
            }
            self.sell_phase_done = true;
        }

        // Bước 3: Quét shop mua đồ vàng mạnh hơn trong [min..max]
        let shop_list = collect_gold_gear_candidates(st, world);
        if shop_list.is_empty() {
            if now_ms - self.shop_opened_ms < SHOP_POPULATE_WAIT_MS {
                return Some("Chờ tải danh sách đồ Cửa hàng làng...".into());
            }
            self.backoff_until_ms = now_ms + 60_000;
            self.finish_close(st, false);
            return None;
        }
        crate::bot::shop_gear_cache::record_shop_candidates(st.gender, &shop_list);

        // Xác nhận món vừa bấm đã thực sự trừ vàng hay bị server nuốt do nhịp mua nhanh (tự retry 1 lần!)
        if let Some((p_slot, p_tpl, p_name, p_coin)) = self.pending_buy.clone() {
            if st.xu < self.xu_before_buy {
                self.attempted_buy_slots.insert(p_slot);
                self.attempted_buy_tpls.insert(p_tpl);
                self.bought_count += 1;
                self.pending_equip_until_ms = now_ms + 15_000;
                events.push(BotEvent::QuestInfo(format!(
                    "Đã mua [{}] {} ({} vàng)",
                    p_tpl, p_name, p_coin
                )));
                self.pending_buy = None;
                self.buy_ack_wait_until_ms = 0;
            } else if now_ms >= self.buy_ack_wait_until_ms {
                let ent = self.slot_retry_fails.entry(p_slot).or_insert(0);
                *ent = ent.saturating_add(1);
                if *ent >= 2 {
                    self.attempted_buy_slots.insert(p_slot);
                }
                self.pending_buy = None;
                self.buy_ack_wait_until_ms = 0;
            } else {
                return Some(format!("Chờ server xác nhận mua {}...", p_name));
            }
        }

        if self.bought_count >= 6 || st.free_bag_slots() < 1 {
            self.finish_with_summary(st, now_ms, events);
            return None;
        }
        if now_ms - self.last_action_ms < BUY_MIN_GAP_MS {
            return Some("Chờ nhịp mua kế tiếp tại Cửa hàng làng...".into());
        }

        let reserve_gold = if !st.has_clan() && prof.profile_clan_mode.starts_with("auto_create_") { 10_000 } else { 0 };
        let spendable_xu = (st.xu - reserve_gold).max(0);
        let (owned_scores, owned_has) = compute_owned_gear_scores(st, world);
        let slot_order: &[i32] = if self.survival_rescue_mode {
            &SURVIVAL_SLOT_PRIORITY
        } else {
            &prof.auto_shop_gear_slot_order
        };
        let Some(pick_idx) = pick_best_affordable_shop_gear(
            &shop_list, st.gender, st.power, spendable_xu,
            prof.auto_shop_gear_min_power, prof.auto_shop_gear_max_power,
            hold_armor_off, &owned_scores, &owned_has, &self.attempted_buy_tpls,
            slot_order, &self.attempted_buy_slots,
        ) else {
            self.finish_with_summary(st, now_ms, events);
            return None;
        };

        let best = &shop_list[pick_idx];
        self.last_action_ms = now_ms;
        self.xu_before_buy = st.xu;
        self.buy_ack_wait_until_ms = now_ms + BUY_ACK_TIMEOUT_MS;
        self.pending_buy = Some((best.slot_type, best.template_id, best.name.clone(), best.buy_coin));
        out.push(tx::buy_item(0, best.template_id, 0));
        Some(format!("Đang mua {} ({} vàng)...", best.name, best.buy_coin))
    }

    fn finish_with_summary(&mut self, st: &mut SessionState, now_ms: i64, events: &mut Vec<BotEvent>) {
        let done_m = self.active_milestone;
        let was_rescue = self.survival_rescue_mode;
        let s_cnt = self.sold_count;
        let b_cnt = self.bought_count;
        if was_rescue {
            self.survival_rescue_cooldown_until_ms = now_ms + SURVIVAL_RESCUE_COOLDOWN_MS;
        }
        self.finish_close(st, !was_rescue);
        if b_cnt > 0 {
            self.pending_equip_until_ms = now_ms + 15_000;
            events.push(BotEvent::QuestInfo(format!(
                "Shop làng mốc {} SM: bán {} rác, mua {} món nâng cấp -> mặc & quay lại bãi",
                done_m, s_cnt, b_cnt
            )));
        } else {
            events.push(BotEvent::QuestInfo(format!(
                "Shop làng mốc {} SM: bán {} rác, chưa có đồ mới đủ vàng -> nhịn, quay lại bãi",
                done_m, s_cnt
            )));
        }
    }

    fn finish_close(&mut self, st: &mut SessionState, mark_checked: bool) {
        self.end_session_state(mark_checked);
        st.shop_open = false;
        st.pending_sale_confirm = None;
    }

    fn end_session_state(&mut self, mark_checked: bool) {
        if mark_checked && self.active_milestone > self.highest_checked_milestone {
            self.highest_checked_milestone = self.active_milestone;
        }
        self.active_session = false;
        self.survival_rescue_mode = false;
        self.active_milestone = 0;
        self.sell_phase_done = false;
        self.travel_started_ms = 0;
        self.session_started_ms = 0;
        self.shop_opened_ms = 0;
        self.sell_quoted_idx = None;
        self.sell_quoted_at_ms = 0;
        self.xu_before_buy = 0;
        self.buy_ack_wait_until_ms = 0;
        self.pending_buy = None;
    }

    fn find_safe_sellable_trash(&self, st: &SessionState, prof: &FarmProfile, world: &SharedWorld) -> Option<i8> {
        let meta = world.meta.read().ok()?;
        for it in st.bag.iter().flatten() {
            if self.skipped_sell_slots.contains(&it.index_ui) { continue; }
            if should_keep_for_box(it, world, prof.keep_all_skh, &prof.keep_skh_sets, prof.min_keep_stars) { continue; }
            let Some(tpl) = meta.items.get(&it.template_id) else { continue };
            if is_protected_from_drop(it.template_id as i32, tpl.item_type, false, prof.satellite_item_id) { continue; }
            if (0..=4).contains(&tpl.item_type) {
                if self.attempted_buy_tpls.contains(&it.template_id) { continue; }
                let can_wear = (tpl.item_type == 4 || tpl.gender == 3 || tpl.gender == st.gender)
                    && effective_str_require(&it.options, tpl.str_require as i64) <= st.power;
                let eq = st.body.get(tpl.item_type as usize).and_then(|o| o.as_ref());
                let is_upgrade = match eq {
                    None => true,
                    Some(c) => get_gear_score(it, world) > get_gear_score(c, world) + 2,
                };
                if can_wear && is_upgrade { continue; }
                return Some(it.index_ui);
            }
            if prof.sell_item_ids.contains(&(it.template_id as i32)) {
                return Some(it.index_ui);
            }
        }
        None
    }
}

fn collect_gold_gear_candidates(st: &SessionState, world: &SharedWorld) -> Vec<ShopGearCandidate> {
    let mut out = Vec::new();
    let Ok(meta) = world.meta.read() else { return out };
    for si in &st.shop_items {
        if si.buy_coin <= 0 || si.buy_gold > 0 { continue; }
        let Some(tpl) = meta.items.get(&si.template_id) else { continue };
        if !(0..=4).contains(&tpl.item_type) { continue; }
        let fake_slot = ItemSlot {
            index_ui: 0,
            template_id: si.template_id,
            quantity: 1,
            options: si.options.clone(),
        };
        let score = get_gear_score(&fake_slot, world);
        let eff_req = effective_str_require(&si.options, tpl.str_require as i64);
        out.push(ShopGearCandidate {
            template_id: si.template_id,
            name: tpl.name.clone(),
            slot_type: tpl.item_type,
            gender: tpl.gender,
            str_require: eff_req,
            buy_coin: si.buy_coin,
            buy_gold: si.buy_gold,
            score,
        });
    }
    out
}

fn compute_owned_gear_scores(st: &SessionState, world: &SharedWorld) -> ([i32; 5], [bool; 5]) {
    let mut scores = [0i32; 5];
    let mut has = [false; 5];
    for s in 0..5 {
        if let Some(it) = st.body.get(s).and_then(|o| o.as_ref()) {
            has[s] = true;
            scores[s] = get_gear_score(it, world);
        }
    }
    if let Ok(meta) = world.meta.read() {
        for it in st.bag.iter().flatten() {
            let Some(tpl) = meta.items.get(&it.template_id) else { continue };
            let tp = tpl.item_type;
            if !(0..=4).contains(&tp) { continue; }
            if tp != 4 && tpl.gender != 3 && tpl.gender != st.gender { continue; }
            if effective_str_require(&it.options, tpl.str_require as i64) > st.power { continue; }
            let sc = get_gear_score(it, world);
            let idx = tp as usize;
            if !has[idx] || sc > scores[idx] {
                has[idx] = true;
                scores[idx] = sc;
            }
        }
    }
    (scores, has)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shop_gear_milestone_and_gold_only_selector() {
        let miles = vec![100_000, 500_000, 1_500_000];
        assert_eq!(pick_pending_milestone(true, &miles, 80_000, 0), 0);
        assert_eq!(pick_pending_milestone(true, &miles, 600_000, 0), 500_000);
        assert_eq!(pick_pending_milestone(true, &miles, 600_000, 500_000), 0);
        assert_eq!(pick_pending_milestone(true, &miles, 1_600_000, 500_000), 1_500_000);
        assert_eq!(pick_pending_milestone(false, &miles, 1_600_000, 0), 0);

        let mut cands = vec![
            ShopGearCandidate { template_id: 10, name: "Áo Ngọc".into(), slot_type: 0, gender: 2, str_require: 200_000, buy_coin: 50_000, buy_gold: 5, score: 9999 },
            ShopGearCandidate { template_id: 11, name: "Găng Sơ Sinh".into(), slot_type: 2, gender: 2, str_require: 50_000, buy_coin: 5_000, buy_gold: 0, score: 200 },
            ShopGearCandidate { template_id: 12, name: "Găng 150K".into(), slot_type: 2, gender: 2, str_require: 150_000, buy_coin: 30_000, buy_gold: 0, score: 500 },
            ShopGearCandidate { template_id: 13, name: "Găng 500K".into(), slot_type: 2, gender: 2, str_require: 500_000, buy_coin: 120_000, buy_gold: 0, score: 900 },
            ShopGearCandidate { template_id: 14, name: "Găng 5M".into(), slot_type: 2, gender: 2, str_require: 5_000_000, buy_coin: 50_000, buy_gold: 0, score: 5000 },
        ];
        cands.push(ShopGearCandidate { template_id: 15, name: "Quần 200K".into(), slot_type: 1, gender: 2, str_require: 200_000, buy_coin: 40_000, buy_gold: 0, score: 600 });
        let owned = [100, 100, 150, 100, 100];
        let has = [true; 5];
        let empty = HashSet::new();
        let empty_slots = HashSet::new();

        // Mặc định ưu tiên Găng -> mua Găng 500K mạnh nhất trong tầm
        assert_eq!(pick_best_affordable_shop_gear(&cands, 2, 600_000, 150_000, 100_000, 2_000_000, false, &owned, &has, &empty, &[], &empty_slots), Some(3));
        // Thứ tự người dùng chọn [1, 2, 0] -> ưu tiên mua Quần trước phòng thiếu vàng!
        assert_eq!(pick_best_affordable_shop_gear(&cands, 2, 600_000, 150_000, 100_000, 2_000_000, false, &owned, &has, &empty, &[1, 2, 0], &empty_slots), Some(5));
        // 50k vàng -> mua Găng 150K
        assert_eq!(pick_best_affordable_shop_gear(&cands, 2, 600_000, 50_000, 100_000, 2_000_000, false, &owned, &has, &empty, &[], &empty_slots), Some(2));
        // 10k vàng -> thiếu vàng -> nhịn (None)
        assert_eq!(pick_best_affordable_shop_gear(&cands, 2, 600_000, 10_000, 100_000, 2_000_000, false, &owned, &has, &empty, &[], &empty_slots), None);

        // Super 3 Tier-7 exact min==max==3.2M mở sàn 40% (1.28M..3.2M) -> mua đủ Giày 1.4M / Quần 1.8M / Áo 2.2M / Rada 2.3M / Găng 3.2M, bỏ đồ bậc 6 (800K)!
        assert_eq!(resolve_effective_gear_power_bounds(3_200_000, 3_200_000), (1_280_000, 3_200_000));
        assert_eq!(resolve_effective_gear_power_bounds(5_000_000, 1_000_000), (1_000_000, 5_000_000));
        let t7 = vec![
            ShopGearCandidate { template_id: 176, name: "Găng Bậc 6".into(), slot_type: 2, gender: 2, str_require: 800_000, buy_coin: 60_000, buy_gold: 0, score: 800 },
            ShopGearCandidate { template_id: 182, name: "Giày lông XD".into(), slot_type: 3, gender: 2, str_require: 1_400_000, buy_coin: 150_000, buy_gold: 0, score: 1500 },
            ShopGearCandidate { template_id: 174, name: "Quần lông XD".into(), slot_type: 1, gender: 2, str_require: 1_800_000, buy_coin: 180_000, buy_gold: 0, score: 1900 },
            ShopGearCandidate { template_id: 177, name: "Găng vàng".into(), slot_type: 2, gender: 2, str_require: 3_200_000, buy_coin: 120_000, buy_gold: 0, score: 3300 },
        ];
        let mut bought_slots = HashSet::new();
        assert_eq!(pick_best_affordable_shop_gear(&t7, 2, 3_300_000, 350_000, 3_200_000, 3_200_000, false, &owned, &has, &empty, &[2, 1, 0, 3, 4], &bought_slots), Some(3));
        // Sau khi mua slot 2 (Găng), attempted_slots chặn mua Găng bậc 6 lẫn Găng trùng -> chuyển sang mua Quần 1.8M!
        bought_slots.insert(2);
        assert_eq!(pick_best_affordable_shop_gear(&t7, 2, 3_300_000, 230_000, 3_200_000, 3_200_000, false, &owned, &has, &empty, &[2, 1, 0, 3, 4], &bought_slots), Some(2));
        bought_slots.insert(1);
        assert_eq!(pick_best_affordable_shop_gear(&t7, 2, 3_300_000, 230_000, 3_200_000, 3_200_000, false, &owned, &has, &empty, &[2, 1, 0, 3, 4], &bought_slots), Some(1));
    }
}
