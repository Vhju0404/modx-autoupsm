use crate::bot::profile::FarmProfile;
use crate::bot::tuner::AutoPacer;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::{MobState, SessionState};
use crate::world::shared::{is_air_map, SharedWorld, SkillMeta};
use crate::world::xmap::teleport_to_capped;

pub const MIN_GLOBAL_ATTACK_GAP_MS: i64 = 320;
pub const MIN_SKILL_SWITCH_GAP_MS: i64 = 360;
pub const SKILL_SWITCH_COOLDOWN_MS: i64 = 700;

pub const PUNCH_PRIORITY: [i8; 3] = [0, 2, 4];
pub const MELEE_PRIORITY: [i8; 5] = [17, 0, 2, 4, 9];
pub const ALL_SKILL_PRIORITY: [i8; 8] = [17, 0, 2, 4, 1, 3, 5, 9];

/// Map Làng / Sư Phụ / Bà Hạt Mít / Trạm tàu / Siêu thị an toàn (không có bãi train, trừ NV#1 Mộc nhân ở 0/7/14):
/// KHÔNG BAO GIỜ mở danh sách đổi khu, né boss đổi khu, hay bật TĐLT lãng phí trên các map này.
pub fn is_safe_town_or_npc_map(map_id: u16) -> bool {
    matches!(map_id, 0 | 5 | 7 | 13 | 14 | 20 | 21..=26 | 42..=48 | 84)
}

pub fn is_support_skill(tpl_id: i8) -> bool {
    matches!(tpl_id, 6 | 7 | 8 | 12 | 13 | 14 | 19 | 21)
}

pub fn is_punch_skill(tpl_id: i8) -> bool {
    matches!(tpl_id, 0 | 2 | 4)
}

pub fn is_melee_skill(tpl_id: i8) -> bool {
    matches!(tpl_id, 0 | 2 | 4 | 17 | 9)
}

pub fn is_offensive_skill(sk: &SkillMeta) -> bool {
    (sk.skill_type == 1 || sk.skill_type == 4 || sk.template_id == 10 || sk.template_id == 11)
        && !is_support_skill(sk.template_id)
}

pub fn is_fly_mob_type(mob_type: i8) -> bool {
    matches!(mob_type, 4 | 5)
}

pub fn is_mob_alive_for_combat(m: &MobState) -> bool {
    m.hp > 0 && m.status != 0 && m.status != 1 && !(m.is_die && m.status != 5)
}

/// Mirror `UpSmCombatHelper.EffectiveSkillRangePure`:
/// - Melee (`0/2/4/17/9` or `dx <= 64`): `rx = [44..52]`, `ry = [36..42]` (strictly < 48px so 2-tile ledge hovers always drop to floor!)
/// - Ranged (`dx > 64`): `rx = [64..215]`, `ry = [42..84]`.
pub fn effective_skill_range_pure(tpl_id: i8, dx: i16, dy: i16) -> (i16, i16) {
    if is_melee_skill(tpl_id) || dx <= 64 {
        let rx = if dx > 0 { (dx - 8).clamp(44, 52) } else { 48 };
        let ry = if dy > 0 { (dy - 14).clamp(36, 42) } else { 40 };
        (rx, ry)
    } else {
        let rx = (dx - 14).clamp(64, 215);
        let ry = if dy > 0 { (dy - 12).clamp(42, 84) } else { 48 };
        (rx, ry)
    }
}

pub fn effective_skill_range(sk: Option<&SkillMeta>) -> (i16, i16) {
    match sk {
        Some(s) => effective_skill_range_pure(s.template_id, s.dx, s.dy),
        None => (48, 40),
    }
}

/// Ground mobs always snap onto `floor_y` (never hover above them); flying mobs stay at `target_y`.
pub fn compute_combat_stand_y(target_y: i16, floor_y: i16, is_fly: bool) -> i16 {
    if is_fly {
        return target_y;
    }
    if floor_y > 0 && (floor_y - target_y).abs() <= 48 {
        floor_y
    } else {
        target_y
    }
}

/// Stand at the center of 2 nearby same-floor mobs while clamping strictly within `rx - 8` of `anchor_x`.
pub fn compute_cluster_stand_x(
    anchor_x: i16,
    anchor_y: i16,
    rx: i16,
    ry: i16,
    other_anchors: &[(i16, i16)],
) -> i16 {
    if other_anchors.is_empty() || rx < 24 {
        return anchor_x;
    }
    let max_span = (rx * 2 - 12).max(24);
    let y_tol = ry.min(32);
    let mut best_dx = i16::MAX;
    let mut best_ox = anchor_x;
    let mut found = false;
    for &(ox, oy) in other_anchors {
        if (oy - anchor_y).abs() > y_tol {
            continue;
        }
        let d = (ox - anchor_x).abs();
        if d < 12 || d > max_span {
            continue;
        }
        if d < best_dx {
            best_dx = d;
            best_ox = ox;
            found = true;
        }
    }
    if !found {
        return anchor_x;
    }
    let mid = ((anchor_x as i32 + best_ox as i32) / 2) as i16;
    let shift = (rx - 8).max(0).min(44);
    mid.clamp(anchor_x - shift, anchor_x + shift)
}

/// TĐLT stands still in 1 spot firing across the whole map when `!tele_to_mob_tdlt && mob_template_id != 0`
/// (ported from Mod PC + auto-up-sm-pro; only drops out if whiff_hits >= 8).
pub fn can_tdlt_stand_still(
    can_auto_play: bool,
    tele_to_mob_tdlt: bool,
    mob_template_id: i16,
    whiff_hits: u32,
    _dx: i16,
    _dy: i16,
    _range_x: i16,
    _range_y: i16,
) -> bool {
    can_auto_play && !tele_to_mob_tdlt && mob_template_id != 0 && whiff_hits < 8
}

/// Count nearby alive mobs within `(rx, ry)` of `(cx, cy)` for 2-phase cluster target scoring.
pub fn count_mob_neighbors(cx: i16, cy: i16, rx: i16, ry: i16, anchors: &[(i16, i16)]) -> i32 {
    let mut cnt = 0i32;
    for &(ax, ay) in anchors {
        if (ax - cx).abs() <= rx && (ay - cy).abs() <= ry {
            cnt += 1;
        }
    }
    cnt
}

/// Mirror 1-1 `UpSmCombatHelper.ResolveEffectiveZoneConfigPure`:
/// - Trước khi vào Bang (khi bật `group_by_clan`): LUÔN tìm khu vắng `("empty", -1, false)` để né tool phá!
/// - Đã vào Bang nhưng đang ở map NV sơ sinh / ngoài bãi chung: tự tìm khu vắng `("empty", -1, false)`.
/// - Đã vào Bang VÀ vào đúng bãi chung của Bang: khóa đúng khu chung `("fixed", z, true)`.
pub fn resolve_effective_zone_config_pure(
    group_farm_enabled: bool,
    group_by_clan: bool,
    has_clan: bool,
    group_sync_enabled: bool,
    group_map_id: i32,
    group_zone_id: i8,
    farm_map_id: i32,
    farm_zone_id: i32,
    current_map_id: i32,
    override_zone_mode: &str,
    override_zone_id: i8,
) -> (String, i8, bool) {
    if group_farm_enabled && group_by_clan && !has_clan {
        return ("empty".into(), -1, false);
    }
    if group_farm_enabled || group_sync_enabled {
        let target_group_map = if group_sync_enabled && group_map_id >= 0 {
            group_map_id
        } else {
            farm_map_id
        };
        if target_group_map >= 0 && current_map_id != target_group_map {
            return ("empty".into(), -1, false);
        }
        let z = if group_sync_enabled && group_zone_id >= 0 {
            group_zone_id
        } else {
            farm_zone_id as i8
        };
        return (if z >= 0 { "fixed".into() } else { "empty".into() }, z, true);
    }
    if override_zone_mode == "fixed" && override_zone_id >= 0 {
        return ("fixed".into(), override_zone_id, false);
    }
    if farm_zone_id >= 0 {
        if farm_map_id >= 0 && current_map_id != farm_map_id {
            return ("empty".into(), -1, false);
        }
        return ("fixed".into(), farm_zone_id as i8, false);
    }
    let m = if override_zone_mode.is_empty() { "empty" } else { override_zone_mode };
    (m.into(), override_zone_id, false)
}

pub fn should_crowd_switch_zone(max_players_in_zone: i32, other_players: i32) -> bool {
    max_players_in_zone > 0 && other_players >= max_players_in_zone
}

pub fn pick_safe_best_zone(
    current_zone: i8,
    max_players: i32,
    cur_other_players: i32,
    forced_switch: bool,
    zones: &[(i8, i8, i8, bool)],
) -> Option<i8> {
    let mut best: Option<(i8, i8)> = None;
    let mut fallback: Option<(i8, i8)> = None;
    for &(zid, num_p, raw_cap, blacklisted) in zones {
        if zid == current_zone || blacklisted {
            continue;
        }
        let cap = if raw_cap > 0 { raw_cap } else { 15 };
        if num_p >= cap {
            continue;
        }
        if fallback.map(|(_, c)| num_p < c).unwrap_or(true) {
            fallback = Some((zid, num_p));
        }
        let under_max = max_players <= 0 || (num_p as i32) < max_players;
        let strictly_quieter = forced_switch || (num_p as i32) < cur_other_players;
        if under_max && strictly_quieter && best.map(|(_, c)| num_p < c).unwrap_or(true) {
            best = Some((zid, num_p));
        }
    }
    best.map(|(z, _)| z).or_else(|| if forced_switch { fallback.map(|(z, _)| z) } else { None })
}

pub fn compute_effective_skill_cooldown_ms_with_stale(
    raw_cd_ms: i32,
    skill_type: i8,
    tpl_id: i8,
    stale_hits: u32,
) -> i64 {
    let cd = (raw_cd_ms as i64).max(0);
    if skill_type >= 2 || matches!(tpl_id, 7 | 18 | 20 | 22 | 23) {
        return (cd + 500).max(500);
    }
    let pad = if stale_hits >= 2 { 40 } else { 15 };
    (cd + pad).max(MIN_GLOBAL_ATTACK_GAP_MS)
}

pub fn compute_effective_skill_cooldown_ms(raw_cd_ms: i32, skill_type: i8, tpl_id: i8) -> i64 {
    compute_effective_skill_cooldown_ms_with_stale(raw_cd_ms, skill_type, tpl_id, 0)
}

/// Conservative 55% punch-finish estimate: never downgrade strong skills near mob HP (prevents 1-HP leftovers).
pub fn estimate_conservative_hit_damage(dam_goc: i32, skill_damage_pct: i16) -> i64 {
    if dam_goc <= 0 {
        return 0;
    }
    let pct = if skill_damage_pct >= 50 { skill_damage_pct as i64 } else { 100 };
    (((dam_goc as i64) * pct * 55) / 10_000).max(1)
}

pub fn is_tdlt_blink_paused(st: &SessionState, now_ms: i64) -> bool {
    st.reset_point_count >= 2 && st.last_reset_point_ms > 0 && now_ms - st.last_reset_point_ms < 8_000
}

/// Direct 1-packet TĐLT blink mirroring `GameScr.autoPlay` (`cx/cy -> charMove`).
/// Falls back to bounded 108px hops for 8s after >= 2 RESET_POINT packets.
pub fn instant_blink_to(
    st: &mut SessionState,
    dst_x: i16,
    dst_y: i16,
    snap_floor: bool,
    now_ms: i64,
    out: &mut Vec<Packet>,
) -> bool {
    if st.last_reset_point_ms > 0 && now_ms - st.last_reset_point_ms < 350 {
        return false;
    }
    if is_tdlt_blink_paused(st, now_ms) {
        return teleport_to_capped(st, dst_x, dst_y, snap_floor, 108, out);
    }
    let max_w = st.map_grid.as_ref().map(|g| (g.pxw() - 2).max(20)).unwrap_or(2000);
    let max_h = st.map_grid.as_ref().map(|g| (g.pxh() - 2).max(20)).unwrap_or(1000);
    let tx = dst_x.clamp(2, max_w);
    let air = is_air_map(st.map_id);
    let ty = if snap_floor && !air {
        st.map_grid
            .as_ref()
            .map(|g| g.find_floor_y(&st.tile_types, tx, dst_y))
            .unwrap_or(dst_y)
            .clamp(2, max_h)
    } else {
        dst_y.clamp(2, max_h)
    };
    st.cdir = if tx >= st.cx { 1 } else { -1 };
    st.cx = tx;
    st.cy = ty;
    st.cx_send = tx;
    st.cy_send = ty;
    let on_air = air
        || (!snap_floor
            && st
                .map_grid
                .as_ref()
                .map(|g| g.tile_type_at_pixel(&st.tile_types, tx, ty) == 0)
                .unwrap_or(false));
    out.push(tx::char_move(on_air, tx, Some(ty)));
    true
}

fn has_enough_mp(st: &SessionState, sk: &SkillMeta) -> bool {
    let need_mp = match sk.mana_use_type {
        2 => 1,
        1 => (st.mp_max * sk.mana_use as i64) / 100,
        _ => sk.mana_use as i64,
    };
    st.mp >= need_mp
}

fn is_skill_ready_fast(
    st: &SessionState,
    sk: &SkillMeta,
    now_ms: i64,
    stale_hits: u32,
    pacer: Option<&AutoPacer>,
) -> bool {
    if !is_offensive_skill(sk) {
        return false;
    }
    if sk.template_id == 9 && st.hp_percent() <= 35 {
        return false;
    }
    if !has_enough_mp(st, sk) {
        return false;
    }
    if let Some(&last) = st.skill_last_use_ms.get(&(sk.template_id as i16)) {
        let eff_cd = match pacer {
            Some(p) => p.compute_cooldown_ms(sk.template_id, sk.skill_type, sk.cooldown_ms),
            None => compute_effective_skill_cooldown_ms_with_stale(
                sk.cooldown_ms,
                sk.skill_type,
                sk.template_id,
                stale_hits,
            ),
        };
        if now_ms - last < eff_cd {
            return false;
        }
    }
    true
}

/// Returns `(ready_skill, range_skill, any_has_mp)` mirroring `UpSmCombatHelper.ChooseCombatSkill`.
/// Never returns a cooling-down skill as `ready_skill`, preventing cooldown bypass spam.
pub fn choose_combat_skill(
    st: &SessionState,
    prof: &FarmProfile,
    world: &SharedWorld,
    target: &MobState,
    now_ms: i64,
    stale_hits: u32,
    allow_switch: bool,
    pacer: Option<&AutoPacer>,
) -> (Option<SkillMeta>, Option<SkillMeta>, bool) {
    let Ok(meta) = world.meta.read() else { return (None, None, true) };
    let learned: Vec<&SkillMeta> = st
        .skill_ids
        .iter()
        .filter_map(|sid| meta.skills.get(sid))
        .collect();
    if learned.is_empty() {
        return (None, None, true);
    }

    let mut mode = prof.attack_skill_mode.trim().to_ascii_lowercase();
    let mut range_sk: Option<SkillMeta> = None;
    let mut saw_offensive = false;
    let mut found_mp = false;

    if mode == "slots" && !prof.attack_skill_ids.is_empty() {
        let mut cur_ready: Option<&SkillMeta> = None;
        let mut best_ready: Option<&SkillMeta> = None;
        for &sk in &learned {
            if !is_offensive_skill(sk) || !prof.attack_skill_ids.contains(&(sk.template_id as i32)) {
                continue;
            }
            saw_offensive = true;
            if range_sk.as_ref().map(|r| sk.cooldown_ms < r.cooldown_ms).unwrap_or(true) {
                range_sk = Some(sk.clone());
            }
            if has_enough_mp(st, sk) {
                found_mp = true;
            }
            if is_skill_ready_fast(st, sk, now_ms, stale_hits, pacer) {
                if sk.template_id as i16 == st.selected_skill_tpl {
                    cur_ready = Some(sk);
                }
                let pick = match best_ready {
                    None => true,
                    Some(cur) => {
                        st.skill_last_use_ms.get(&(sk.template_id as i16)).copied().unwrap_or(i64::MIN)
                            < st.skill_last_use_ms.get(&(cur.template_id as i16)).copied().unwrap_or(i64::MIN)
                    }
                };
                if pick {
                    best_ready = Some(sk);
                }
            }
        }
        if saw_offensive {
            let chosen = if !allow_switch && cur_ready.is_some() { cur_ready } else { best_ready };
            if let Some(c) = chosen {
                range_sk = Some(c.clone());
            }
            return (chosen.cloned(), range_sk, found_mp);
        }
        mode = "punch_only".into();
    } else if mode == "slots" && !prof.attack_skill_slots.is_empty() {
        let mut cur_ready: Option<&SkillMeta> = None;
        let mut best_ready: Option<&SkillMeta> = None;
        for &slot in &prof.attack_skill_slots {
            let idx = (slot - 1) as usize;
            let Some(&sk) = learned.get(idx) else { continue };
            if !is_offensive_skill(sk) {
                continue;
            }
            saw_offensive = true;
            if range_sk.as_ref().map(|r| sk.cooldown_ms < r.cooldown_ms).unwrap_or(true) {
                range_sk = Some(sk.clone());
            }
            if has_enough_mp(st, sk) {
                found_mp = true;
            }
            if is_skill_ready_fast(st, sk, now_ms, stale_hits, pacer) {
                if sk.template_id as i16 == st.selected_skill_tpl {
                    cur_ready = Some(sk);
                }
                let pick = match best_ready {
                    None => true,
                    Some(cur) => {
                        st.skill_last_use_ms.get(&(sk.template_id as i16)).copied().unwrap_or(i64::MIN)
                            < st.skill_last_use_ms.get(&(cur.template_id as i16)).copied().unwrap_or(i64::MIN)
                    }
                };
                if pick {
                    best_ready = Some(sk);
                }
            }
        }
        if saw_offensive {
            let chosen = if !allow_switch && cur_ready.is_some() { cur_ready } else { best_ready };
            if let Some(c) = chosen {
                range_sk = Some(c.clone());
            }
            return (chosen.cloned(), range_sk, found_mp);
        }
        mode = "punch_only".into();
    }

    let prio: &[i8] = match mode.as_str() {
        "punch_only" => &PUNCH_PRIORITY,
        "melee_only" => &MELEE_PRIORITY,
        _ => &ALL_SKILL_PRIORITY,
    };

    let mut cur_ready: Option<&SkillMeta> = None;
    let mut first_ready: Option<&SkillMeta> = None;
    let mut punch_ready: Option<&SkillMeta> = None;

    for &want_tpl in prio {
        let Some(&sk) = learned.iter().find(|x| x.template_id == want_tpl && is_offensive_skill(x)) else {
            continue;
        };
        if mode == "melee_only" && sk.dx > 120 && !is_melee_skill(sk.template_id) {
            continue;
        }
        saw_offensive = true;
        if range_sk.is_none() {
            range_sk = Some(sk.clone());
        }
        if has_enough_mp(st, sk) {
            found_mp = true;
        }
        if !is_skill_ready_fast(st, sk, now_ms, stale_hits, pacer) {
            continue;
        }
        if is_punch_skill(sk.template_id) && punch_ready.is_none() {
            punch_ready = Some(sk);
        }
        if sk.template_id as i16 == st.selected_skill_tpl && cur_ready.is_none() {
            cur_ready = Some(sk);
        }
        if first_ready.is_none() {
            first_ready = Some(sk);
        }
    }

    if mode != "punch_only" && mode != "melee_only" {
        for &sk in &learned {
            if !is_offensive_skill(sk) {
                continue;
            }
            saw_offensive = true;
            if range_sk.is_none() {
                range_sk = Some(sk.clone());
            }
            if has_enough_mp(st, sk) {
                found_mp = true;
            }
            if !is_skill_ready_fast(st, sk, now_ms, stale_hits, pacer) {
                continue;
            }
            if sk.template_id as i16 == st.selected_skill_tpl && cur_ready.is_none() {
                cur_ready = Some(sk);
            }
            if first_ready.is_none() {
                first_ready = Some(sk);
            }
        }
    }

    if saw_offensive && !found_mp {
        return (None, range_sk, false);
    }

    if let Some(p) = punch_ready {
        if target.template_id != 0 && st.dam_goc > 0 {
            let (prx, pry) = effective_skill_range(Some(p));
            let punch_est = estimate_conservative_hit_damage(st.dam_goc, p.damage);
            let tx = if target.x_first > 0 { target.x_first } else { target.x };
            let ty = if target.y_first > 0 { target.y_first } else { target.y };
            if (st.cx - tx).abs() <= prx
                && (st.cy - ty).abs() <= pry
                && (target.hp <= 1 || target.hp <= punch_est)
            {
                return (Some(p.clone()), Some(p.clone()), true);
            }
        }
    }

    let chosen = if !allow_switch && cur_ready.is_some() { cur_ready } else { first_ready };
    if let Some(c) = chosen {
        range_sk = Some(c.clone());
    }
    (chosen.cloned(), range_sk, true)
}

pub fn is_gold_template(tid: i32, item_type: i8) -> bool {
    item_type == 9 || matches!(tid, 76 | 188 | 189 | 190)
}

pub fn is_currency_loot(tid: i32, item_type: i8) -> bool {
    is_gold_template(tid, item_type) || matches!(item_type, 10 | 34) || matches!(tid, 77 | 861)
}

pub fn is_loot_owner_accessible(item_player_id: i32, my_char_id: i32, seen_duration_ms: i64) -> bool {
    if item_player_id == -2 {
        return false;
    }
    if item_player_id == -1 || item_player_id == 0 || item_player_id == my_char_id || item_player_id == -my_char_id {
        return true;
    }
    seen_duration_ms >= 32_000
}

#[allow(clippy::too_many_arguments)]
pub fn classify_loot_priority(
    bag_full: bool,
    pick_all: bool,
    auto_drop: bool,
    drop_ids: &[i32],
    pick_ids: &[i32],
    tid: i32,
    item_type: i8,
    item_player_id: i32,
) -> u8 {
    if item_type == 22 || item_player_id == -2 {
        return 0;
    }
    let is_gold = is_gold_template(tid, item_type);
    let is_gem = matches!(item_type, 10 | 34) || matches!(tid, 77 | 861);
    let is_currency = is_currency_loot(tid, item_type);
    if bag_full && !is_currency {
        return 0;
    }
    let is_quest_drop = item_type == 21 || matches!(tid, 78 | 85);
    let is_dragon_ball = (14..=20).contains(&tid);
    let is_gear = (0..=4).contains(&item_type);
    let is_protected_rare = is_quest_drop || is_dragon_ball || is_gem || tid == 457;
    if !is_protected_rare && auto_drop && drop_ids.contains(&tid) {
        return 0;
    }
    let is_rare_or_auto = is_protected_rare || is_gear;
    let want_gold = is_gold
        && (pick_all
            || pick_ids.is_empty()
            || pick_ids.iter().any(|&id| matches!(id, 76 | 188 | 189 | 190)));
    let want = pick_all || is_rare_or_auto || want_gold || pick_ids.contains(&tid);
    if !want {
        return 0;
    }
    if is_rare_or_auto {
        3
    } else if is_gold {
        2
    } else {
        1
    }
}

pub fn compute_loot_pick_y(item_y: i16, floor_y: i16) -> (i16, bool) {
    if floor_y > 0 && (floor_y - item_y).abs() <= 36 {
        (floor_y, true)
    } else {
        (item_y, false)
    }
}

/// Chuẩn bản Up Vàng (UpSmPro): có TĐLT hoặc Bùa Thu Hút thì đứng yên gửi `pick_item` trực tiếp trước (2 lần đầu),
/// chỉ tự blink áp sát nếu đồ vẫn chưa nhặt được sau 2 lần thử từ xa.
pub fn should_try_remote_loot_pick(tdlt_active: bool, has_thu_hut: bool, dx: i16, dy: i16, item_tries: u8) -> bool {
    (dx <= 60 && dy <= 65) || has_thu_hut || (tdlt_active && item_tries < 2)
}
