//! Stage 4 Doanh Trại Combat & Survival helpers (M53 -> M58 -> M59).
//! Clean-room adaptation of verified `auto-win-dt` mechanics tailored specifically for NV #21:
//! - M53 & M58: clear all normal mobs fast (TĐLT hidden-anim + flying-mob hover-keep + anti-ghost).
//! - M59: SKIP normal mobs -> focus 2 Bulons (`tpl=22`) first (2-phase even-weaken <= 35% then finish together)
//!   -> once both Bulons are dead, ALL clan members focus Trung Úy Trắng (`char_id < 0, type_pk == 5`)!

use std::collections::HashMap;

use crate::bot::combat::CombatEngine;
use crate::bot::combat_helper::{
    can_tdlt_stand_still_for_mob, compute_combat_stand_y, compute_effective_vertical_range,
    compute_flying_stand_x, effective_skill_range_pure, instant_blink_to, is_fly_mob_type,
    is_tdlt_blink_paused, should_hover_keep_nudge, AIR_GLIDE_STEP_PX, HOVER_KEEP_PX,
    MIN_GLOBAL_ATTACK_GAP_MS,
};
use crate::bot::profile::FarmProfile;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::{MobState, OtherCharState, SessionState};
use crate::text::fold_vi;
use crate::world::shared::SharedWorld;
use crate::world::xmap::move_toward;

pub const BULON_TPL: i16 = 22;
pub const GRAPE_TPLS: [i16; 2] = [211, 212];
pub const SK_HEAL: i8 = 7;
pub const SK_TTNL: i8 = 8;
pub const SK_MONKEY: i8 = 13;
pub const SK_BOMB: i8 = 14;
pub const SK_SHIELD: i8 = 19;

pub fn is_camp_map(map_id: u16) -> bool {
    (53..=62).contains(&map_id)
}

/// True when any Lính Canh menu option offers a paid blue-gem entry (Turn 2 = 5 ngọc, Turn 3 = 10 ngọc; NEVER hồng ngọc).
pub fn has_paid_blue_gem_option(folded_opts: &[String]) -> bool {
    folded_opts.iter().any(|f| {
        (f.contains("ngoc") || f.contains("gems"))
            && !f.contains("ngocrong")
            && !f.contains("hong")
            && !f.contains("thamgia")
    })
}

/// Parse blue-gem cost (e.g. `"vaongay(5ngocxanh)"` -> `Some(5)`, `"10ngoc"` -> `Some(10)`).
pub fn parse_blue_gem_cost(folded_no_space: &str) -> Option<i32> {
    if folded_no_space.contains("mienphi") || folded_no_space.contains("0ngoc") {
        return Some(0);
    }
    let idx = folded_no_space
        .find("ngoc")
        .or_else(|| folded_no_space.find("gems"))?;
    let prefix = &folded_no_space[..idx];
    let digits: String = prefix
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    if digits.is_empty() {
        return None;
    }
    let rev: String = digits.chars().rev().collect();
    rev.parse::<i32>().ok().filter(|&v| v > 0 && v <= 50)
}

/// Parse remaining camp minutes from `"thời gian còn lại là X phút"`.
pub fn parse_camp_minutes_left(folded_no_space: &str) -> Option<u32> {
    let idx = folded_no_space.find("phut")?;
    let prefix = &folded_no_space[..idx];
    let digits: String = prefix
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    if digits.is_empty() {
        return None;
    }
    let rev: String = digits.chars().rev().collect();
    rev.parse::<u32>().ok().filter(|&m| m > 0 && m <= 60)
}

pub fn camp_room_name(map_id: u16) -> &'static str {
    match map_id {
        53 => "Tường thành 1 (M53)",
        58 => "Tường thành 2 (M58)",
        59 => "Tường thành 3 · T.Úy Trắng (M59)",
        27 => "Rừng Bamboo (M27)",
        _ => "Doanh Trại",
    }
}

pub fn is_camp_mob_alive(
    m: &MobState,
    ghosts: &HashMap<u8, i64>,
    world: &SharedWorld,
    now_ms: i64,
) -> bool {
    if m.is_die || m.hp <= 0 || m.status == 0 || m.status == 1 || m.is_boss {
        return false;
    }
    if ghosts.get(&m.mob_id).map(|&exp| now_ms < exp).unwrap_or(false) {
        return false;
    }
    !fold_vi(&world.mob_name(m.template_id)).contains("quaimoi")
}

/// Real Doanh Trại boss entity (`char_id < 0`, alive, non-empty name, excludes Broly & pets).
pub fn is_camp_boss_entity(c: &OtherCharState) -> bool {
    if c.char_id >= 0 || c.is_die || c.hp <= 0 {
        return false;
    }
    let trimmed = c.name.trim();
    if trimmed.is_empty() || trimmed.starts_with('$') || trimmed.starts_with('#') {
        return false;
    }
    let f = fold_vi(trimmed);
    !f.contains("broly") && !f.contains("detu")
}

pub fn find_trung_uy_boss(st: &SessionState) -> Option<OtherCharState> {
    st.others
        .iter()
        .filter(|c| is_camp_boss_entity(c) && c.type_pk == 5)
        .min_by_key(|c| {
            let f = fold_vi(&c.name);
            let prio = if f.contains("trunguy") || f.contains("trang") { 0 } else { 1 };
            (prio, (c.x - st.cx).abs() + (c.y - st.cy).abs())
        })
        .cloned()
}

/// Two-phase Bulon (`#22`) selector for M59:
/// - While boss is alive and `>= 2` Bulons are alive: chip both down to `<= 35%` HP first so both die together.
/// - Once all alive Bulons are `<= 35%` (or only 1 left): finish nearest Bulon immediately!
pub fn pick_bulon_target(
    st: &SessionState,
    has_boss: bool,
    ghosts: &HashMap<u8, i64>,
    world: &SharedWorld,
    now_ms: i64,
) -> Option<(MobState, bool)> {
    let live: Vec<&MobState> = st
        .mobs
        .iter()
        .filter(|m| m.template_id == BULON_TPL && is_camp_mob_alive(m, ghosts, world, now_ms))
        .collect();
    if live.is_empty() {
        return None;
    }
    if has_boss && live.len() >= 2 {
        let needs_weaken = |m: &&MobState| {
            let low = ((m.max_hp * 35) / 100).max(1);
            m.hp > low
        };
        if live.iter().any(needs_weaken) {
            let pick = live
                .iter()
                .filter(|m| needs_weaken(m))
                .min_by_key(|m| (m.x - st.cx).abs() + (m.y - st.cy).abs())
                .copied()?;
            return Some((pick.clone(), true));
        }
    }
    let nearest = live
        .into_iter()
        .min_by_key(|m| {
            // Law 11: finish 1 HP / already damaged Bulon first before opening full-HP target
            let dmg_prio = if m.hp <= 1 { 0 } else if m.hp < m.max_hp { 1 } else { 2 };
            (dmg_prio, (m.x - st.cx).abs() + (m.y - st.cy).abs())
        })?;
    Some((nearest.clone(), false))
}

pub fn nearest_camp_mob(
    st: &SessionState,
    ghosts: &HashMap<u8, i64>,
    world: &SharedWorld,
    now_ms: i64,
) -> Option<MobState> {
    st.mobs
        .iter()
        .filter(|m| is_camp_mob_alive(m, ghosts, world, now_ms))
        .min_by_key(|m| {
            let dmg_prio = if m.hp <= 1 { 0 } else if m.hp < m.max_hp { 1 } else { 2 };
            (dmg_prio, (m.x - st.cx).abs() + (m.y - st.cy).abs())
        })
        .cloned()
}

pub fn is_flying_camp_mob(st: &SessionState, mob: &MobState, world: &SharedWorld) -> bool {
    if is_fly_mob_type(world.mob_type(mob.template_id)) {
        return true;
    }
    let floor_y = st
        .map_grid
        .as_ref()
        .map(|g| g.find_floor_y(&st.tile_types, mob.x, mob.y))
        .unwrap_or(mob.y);
    mob.y < floor_y - 48
}

fn get_skill_meta(world: &SharedWorld, sk_id: i16) -> Option<crate::world::shared::SkillMeta> {
    world.meta.read().ok().and_then(|m| m.skills.get(&sk_id).cloned())
}

pub fn find_skill_id(st: &SessionState, world: &SharedWorld, tpl_id: i8) -> Option<i16> {
    for &sk_id in &st.skill_ids {
        if let Some(m) = get_skill_meta(world, sk_id) {
            if m.template_id == tpl_id {
                return Some(sk_id);
            }
        }
    }
    None
}

pub fn skill_ready(st: &SessionState, world: &SharedWorld, tpl_id: i8, now_ms: i64) -> bool {
    let Some(sk_id) = find_skill_id(st, world, tpl_id) else {
        return false;
    };
    let Some(meta) = get_skill_meta(world, sk_id) else {
        return false;
    };
    let mp_need = if meta.mana_use_type == 1 {
        (st.mp_max * meta.mana_use as i64) / 100
    } else if meta.mana_use_type == 2 {
        1
    } else {
        meta.mana_use as i64
    };
    if st.mp < mp_need {
        return false;
    }
    let last = st.skill_last_use_ms.get(&sk_id).copied().unwrap_or(0);
    last == 0 || now_ms - last >= (meta.cooldown_ms as i64).max(400)
}

pub fn pick_attack_skill(
    st: &SessionState,
    prof: &FarmProfile,
    world: &SharedWorld,
    now_ms: i64,
    combat: &CombatEngine,
) -> Option<(i16, i8, i16, i16, i64)> {
    const ALL: [i8; 8] = [17, 0, 2, 4, 1, 3, 5, 9];
    const MELEE: [i8; 5] = [17, 0, 2, 4, 9];
    const PUNCH: [i8; 3] = [0, 2, 4];
    let order: &[i8] = match prof.attack_skill_mode.as_str() {
        "punch_only" => &PUNCH,
        "melee_only" => &MELEE,
        _ => &ALL,
    };
    let mut fallback: Option<(i16, i8, i16, i16, i64)> = None;
    for &tpl in order {
        let Some(sk_id) = find_skill_id(st, world, tpl) else { continue };
        let Some(meta) = get_skill_meta(world, sk_id) else { continue };
        let mp_need = if meta.mana_use_type == 1 {
            (st.mp_max * meta.mana_use as i64) / 100
        } else if meta.mana_use_type == 2 {
            1
        } else {
            meta.mana_use as i64
        };
        if st.mp < mp_need {
            continue;
        }
        let cd = combat.pacer.compute_cooldown_ms(tpl, meta.skill_type, meta.cooldown_ms).max(320);
        let last = st.skill_last_use_ms.get(&sk_id).copied().unwrap_or(0);
        if fallback.is_none() {
            fallback = Some((sk_id, tpl, meta.dx, meta.dy, cd));
        }
        if last == 0 || now_ms - last >= cd {
            return Some((sk_id, tpl, meta.dx, meta.dy, cd));
        }
    }
    fallback
}

pub fn find_capsule_slot(st: &SessionState, world: &SharedWorld) -> Option<(i8, i16)> {
    // Prefer infinite VIP Capsule (194), then normal Capsule (193)
    for target_tpl in [194i16, 193i16] {
        for (i, slot) in st.bag.iter().enumerate() {
            if let Some(it) = slot {
                if it.quantity > 0 && it.template_id == target_tpl {
                    return Some((i as i8, it.template_id));
                }
            }
        }
    }
    for (i, slot) in st.bag.iter().enumerate() {
        if let Some(it) = slot {
            if it.quantity > 0 && fold_vi(&world.item_name(it.template_id)).contains("capsule") {
                return Some((i as i8, it.template_id));
            }
        }
    }
    None
}

pub fn find_grape_bag_slot(st: &SessionState, world: &SharedWorld) -> Option<i8> {
    for (i, slot) in st.bag.iter().enumerate() {
        let Some(it) = slot else { continue };
        if it.quantity <= 0 {
            continue;
        }
        if GRAPE_TPLS.contains(&it.template_id)
            || fold_vi(&world.item_name(it.template_id)).starts_with("nho")
        {
            return Some(i as i8);
        }
    }
    None
}

pub fn pick_safe_heal_spot(
    st: &SessionState,
    boss: Option<&OtherCharState>,
    ghosts: &HashMap<u8, i64>,
    world: &SharedWorld,
    now_ms: i64,
) -> (i16, i16) {
    let pxw = st.map_grid.as_ref().map(|g| g.pxw()).unwrap_or(1400);
    let left_x = 48i16;
    let right_x = (pxw - 48).max(48);
    let mut best = (left_x, st.cy);
    let mut best_score = i64::MIN;
    let mut x = left_x;
    loop {
        let y = st
            .map_grid
            .as_ref()
            .map(|g| g.find_floor_y(&st.tile_types, x, 24))
            .unwrap_or(st.cy);
        let mut min_sq = i64::MAX;
        if let Some(b) = boss {
            if b.hp > 0 && !b.is_die {
                let (dx, dy) = ((b.x - x) as i64, (b.y - y) as i64);
                min_sq = min_sq.min(dx * dx + dy * dy);
            }
        }
        for m in &st.mobs {
            if !is_camp_mob_alive(m, ghosts, world, now_ms) {
                continue;
            }
            let (dx, dy) = ((m.x - x) as i64, (m.y - y) as i64);
            min_sq = min_sq.min(dx * dx + dy * dy);
        }
        let dist = if min_sq == i64::MAX { 100_000 } else { (min_sq as f64).sqrt() as i64 };
        if dist > best_score {
            best_score = dist;
            best = (x, y);
        }
        if x >= right_x {
            break;
        }
        x = (x + 140).min(right_x);
    }
    best
}

/// Safe bounded movement inside Doanh Trại (TĐLT blink if enabled, else <= 96px step / 30px air glide).
pub fn move_camp_to(
    st: &mut SessionState,
    x: i16,
    y: i16,
    allow_air: bool,
    exact: bool,
    now_ms: i64,
    last_move_ms: &mut i64,
    out: &mut Vec<Packet>,
) -> bool {
    let pxw = st.map_grid.as_ref().map(|g| g.pxw()).unwrap_or(1600);
    let nx = x.clamp(36, (pxw - 36).max(36));
    let floor_y = st
        .map_grid
        .as_ref()
        .map(|g| g.find_floor_y(&st.tile_types, nx, y))
        .unwrap_or(y);
    let ny = compute_combat_stand_y(y, floor_y, allow_air);
    let snap_floor = !allow_air || ny == floor_y;
    let tol = if exact { 12 } else if allow_air { 18 } else { 36 };
    if (st.cx - nx).abs() <= tol && (st.cy - ny).abs() <= tol {
        return true;
    }
    if st.can_auto_play && !is_tdlt_blink_paused(st, now_ms) {
        instant_blink_to(st, nx, ny, snap_floor, now_ms, out);
        return true;
    }
    if !snap_floor {
        let cur_air = st
            .map_grid
            .as_ref()
            .map(|g| g.tile_type_at_pixel(&st.tile_types, st.cx, st.cy) == 0)
            .unwrap_or(false);
        let gfy = st
            .map_grid
            .as_ref()
            .map(|g| g.find_floor_y(&st.tile_types, nx, st.cy))
            .unwrap_or(st.cy);
        if !cur_air && (st.cx - nx).abs() > 48 && gfy <= st.cy + 48 {
            move_toward(st, nx, gfy, 72, false, now_ms, last_move_ms, out);
            return false;
        }
        return move_toward(st, nx, ny, AIR_GLIDE_STEP_PX, true, now_ms, last_move_ms, out);
    }
    move_toward(st, nx, ny, 96, exact, now_ms, last_move_ms, out)
}

#[derive(Default)]
pub struct CampCombatTracker {
    pub last_hit_ms: i64,
    pub last_move_ms: i64,
    pub last_air_move_ms: i64,
    pub last_air_x: i16,
    pub last_air_y: i16,
    pub hover_dir: i16,
    pub probe_mob_id: Option<u8>,
    pub probe_mob_hp: i64,
    pub probe_since_ms: i64,
    pub probe_hits: u8,
    pub ghost_mobs: HashMap<u8, i64>,
    pub boss_zero_hits: u8,
    pub last_boss_id: i32,
    pub last_boss_hp: i64,
}

impl CampCombatTracker {
    pub fn reset_map(&mut self) {
        self.probe_mob_id = None;
        self.probe_hits = 0;
        self.ghost_mobs.clear();
        self.boss_zero_hits = 0;
        self.last_boss_id = 0;
        self.last_boss_hp = -1;
        self.last_air_move_ms = 0;
    }

    pub fn tick_hover_keep(&mut self, st: &mut SessionState, now_ms: i64, out: &mut Vec<Packet>) {
        let airborne_now = !crate::world::shared::is_air_map(st.map_id)
            && st
                .map_grid
                .as_ref()
                .map(|g| {
                    g.tile_type_at_pixel(&st.tile_types, st.cx, st.cy) == 0
                        && st.cy < g.find_floor_y(&st.tile_types, st.cx, st.cy) - 12
                })
                .unwrap_or(false);
        if !airborne_now || st.cx != self.last_air_x || st.cy != self.last_air_y || self.last_air_move_ms <= 0 {
            self.last_air_x = st.cx;
            self.last_air_y = st.cy;
            self.last_air_move_ms = if airborne_now { now_ms } else { 0 };
            return;
        }
        if should_hover_keep_nudge(true, st.cx, st.cy, self.last_air_x, self.last_air_y, self.last_air_move_ms, now_ms) {
            if self.hover_dir == 0 {
                self.hover_dir = HOVER_KEEP_PX;
            }
            let max_w = st.map_grid.as_ref().map(|g| (g.pxw() - 2).max(20)).unwrap_or(2000);
            let mut nx = (st.cx + self.hover_dir).clamp(2, max_w);
            if nx == st.cx {
                nx = (st.cx - self.hover_dir).clamp(2, max_w);
            }
            let ny = st.map_grid.as_ref()
                .map(|g| crate::world::ground_guard::clamp_safe_move_y(g, &st.tile_types, st.map_id, st.cx, st.cy, nx, st.cy))
                .unwrap_or(st.cy);
            self.hover_dir = -self.hover_dir;
            st.cdir = if nx >= st.cx { 1 } else { -1 };
            st.cx = nx;
            st.cy = ny;
            st.cx_send = nx;
            st.cy_send = ny;
            self.last_air_x = nx;
            self.last_air_y = ny;
            self.last_air_move_ms = now_ms;
            out.push(tx::char_move(true, nx, Some(ny)));
        }
    }

    /// Attack one regular camp mob or Bulon with TĐLT hidden-anim / flying glide / anti-ghost probe.
    #[allow(clippy::too_many_arguments)]
    pub fn attack_mob(
        &mut self,
        st: &mut SessionState,
        prof: &FarmProfile,
        mob: &MobState,
        combat: &mut CombatEngine,
        world: &SharedWorld,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) {
        let Some((sk_id, tpl_id, sk_dx, sk_dy, eff_cd)) = pick_attack_skill(st, prof, world, now_ms, combat) else {
            return;
        };
        let is_fly = is_flying_camp_mob(st, mob, world);
        let (range_x, range_y) = effective_skill_range_pure(tpl_id, sk_dx, sk_dy);
        let eff_dy = compute_effective_vertical_range(range_y, is_fly);
        let same_probe = self.probe_mob_id == Some(mob.mob_id);
        let whiff_n = if same_probe { self.probe_hits as u32 } else { 0 };
        let use_anchor = whiff_n < 2 && mob.x_first > 0 && mob.y_first > 0;
        let (ax, ay) = if use_anchor { (mob.x_first, mob.y_first) } else { (mob.x, mob.y) };
        let dx = (st.cx - ax).abs();
        let dy = (st.cy - ay).abs();

        let tdlt_stand = can_tdlt_stand_still_for_mob(
            st.can_auto_play, false, mob.template_id, is_fly,
            if whiff_n >= 3 { 6 } else { whiff_n }, dx, dy, range_x, range_y,
        );
        if !tdlt_stand && (dx > range_x || dy > eff_dy) {
            let pxw = st.map_grid.as_ref().map(|g| g.pxw()).unwrap_or(1600);
            let tx_x = if is_fly {
                compute_flying_stand_x(st.cx, ax, pxw, whiff_n % 2 == 1)
            } else if st.cx < ax {
                ax - 14
            } else {
                ax + 14
            };
            move_camp_to(st, tx_x, ay, is_fly, is_fly, now_ms, &mut self.last_move_ms, out);
            if (st.cx - ax).abs() > range_x || (st.cy - ay).abs() > eff_dy {
                return;
            }
        }
        self.tick_hover_keep(st, now_ms, out);

        let min_gap = MIN_GLOBAL_ATTACK_GAP_MS.min(eff_cd).max(240);
        if self.last_hit_ms > 0 && now_ms - self.last_hit_ms < min_gap {
            return;
        }
        if st.selected_skill_tpl != tpl_id as i16 {
            out.push(tx::select_skill(tpl_id as i16));
            st.selected_skill_tpl = tpl_id as i16;
        }
        let dir = if ax >= st.cx { 1 } else { -1 };
        out.push(tx::attack_mob(mob.mob_id, dir));
        st.skill_last_use_ms.insert(sk_id, now_ms);
        st.total_hits += 1;
        self.last_hit_ms = now_ms;

        // Track ghost mob (8 hits / 6s with zero HP drop -> resync, then 25s ghost skip)
        if !same_probe || mob.hp != self.probe_mob_hp {
            self.probe_mob_id = Some(mob.mob_id);
            self.probe_mob_hp = mob.hp;
            self.probe_since_ms = now_ms;
            self.probe_hits = 1;
        } else {
            self.probe_hits = self.probe_hits.saturating_add(1);
            if self.probe_hits >= 8 && now_ms - self.probe_since_ms >= 5_500 {
                self.ghost_mobs.insert(mob.mob_id, now_ms + 25_000);
                self.probe_mob_id = None;
                self.probe_hits = 0;
            }
        }
    }

    /// Gang-attack Trung Úy Trắng (`char_id < 0, type_pk == 5`) after both Bulons are down.
    /// Returns `true` if boss stayed immune for >= 4 hits (signals caller to clear Bulon ghosts & resync).
    #[allow(clippy::too_many_arguments)]
    pub fn attack_boss(
        &mut self,
        st: &mut SessionState,
        prof: &FarmProfile,
        boss: &OtherCharState,
        combat: &mut CombatEngine,
        world: &SharedWorld,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> bool {
        let same = boss.char_id == self.last_boss_id;
        if !same || boss.hp != self.last_boss_hp {
            self.last_boss_id = boss.char_id;
            self.last_boss_hp = boss.hp;
            self.boss_zero_hits = 0;
        }

        let Some((sk_id, tpl_id, sk_dx, _sk_dy, eff_cd)) = pick_attack_skill(st, prof, world, now_ms, combat) else {
            return false;
        };
        let b_floor = st
            .map_grid
            .as_ref()
            .map(|g| g.find_floor_y(&st.tile_types, boss.x, boss.y))
            .unwrap_or(boss.y);
        let boss_air = boss.y < b_floor - 48;
        let range_x = sk_dx.clamp(48, 220);
        if (st.cx - boss.x).abs() > range_x.min(52) || (st.cy - boss.y).abs() > 70 {
            let tx_x = if st.cx < boss.x { boss.x - 24 } else { boss.x + 24 };
            move_camp_to(st, tx_x, boss.y, boss_air, true, now_ms, &mut self.last_move_ms, out);
            if (st.cx - boss.x).abs() > range_x || (st.cy - boss.y).abs() > 85 {
                return false;
            }
        }
        let min_gap = MIN_GLOBAL_ATTACK_GAP_MS.min(eff_cd).max(240);
        if self.last_hit_ms > 0 && now_ms - self.last_hit_ms < min_gap {
            return false;
        }
        if st.selected_skill_tpl != tpl_id as i16 {
            out.push(tx::select_skill(tpl_id as i16));
            st.selected_skill_tpl = tpl_id as i16;
        }
        let dir = if boss.x >= st.cx { 1 } else { -1 };
        out.push(tx::attack_char(boss.char_id, dir));
        st.skill_last_use_ms.insert(sk_id, now_ms);
        st.total_hits += 1;
        self.last_hit_ms = now_ms;
        self.boss_zero_hits = self.boss_zero_hits.saturating_add(1);
        if self.boss_zero_hits >= 6 {
            self.boss_zero_hits = 0;
            return true;
        }
        false
    }
}
