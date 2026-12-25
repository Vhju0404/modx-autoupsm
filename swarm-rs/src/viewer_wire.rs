use std::sync::Arc;

use serde::Serialize;

use crate::bot::combat_helper::is_fly_mob_type;
use crate::bot::fsm::BotFsm;
use crate::bot::quest_catalog::task_title;
use crate::bot::survival::SurvivalEngine;
use crate::ipc::base64_encode;
use crate::state::SessionState;
use crate::world::shared::SharedWorld;

#[derive(Serialize)]
struct ViewerFrameWrap<'a> {
    #[serde(rename = "type")]
    msg_type: &'static str,
    account_id: &'a str,
    username: &'a str,
    payload: ViewerFramePayload,
}

#[derive(Serialize)]
struct ViewerWaypointDto {
    min_x: i16,
    min_y: i16,
    max_x: i16,
    max_y: i16,
    name: String,
}

#[derive(Serialize)]
struct ViewerMobDto {
    id: u8,
    tpl: i16,
    name: String,
    x: i16,
    y: i16,
    hp: i64,
    max_hp: i64,
    status: i8,
    is_boss: bool,
    is_die: bool,
    fly: bool,
}

#[derive(Serialize)]
struct ViewerNpcDto {
    id: i8,
    name: String,
    head: i16,
    body: i16,
    leg: i16,
    x: i16,
    y: i16,
    status: i8,
}

#[derive(Serialize)]
struct ViewerOtherDto {
    id: i32,
    name: String,
    gender: i8,
    head: i16,
    body: i16,
    leg: i16,
    bag: i16,
    x: i16,
    y: i16,
    hp: i64,
    max_hp: i64,
    c_flag: i8,
    is_die: bool,
}

#[derive(Serialize)]
struct ViewerItemDto {
    id: i16,
    tpl: i16,
    icon_id: i16,
    name: String,
    x: i16,
    y: i16,
}

#[derive(Serialize)]
struct ViewerFramePayload {
    map_id: u16,
    map_name: String,
    zone_id: i8,
    tile_id: i8,
    bg_id: i8,
    tmw: u16,
    tmh: u16,
    map_seq: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    tiles_b64: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tile_types_b64: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    waypoints: Option<Vec<ViewerWaypointDto>>,
    char_id: i32,
    char_name: String,
    gender: i8,
    head: i16,
    body_part: i16,
    leg_part: i16,
    bag_id: i16,
    cx: i16,
    cy: i16,
    cdir: i8,
    hp: i64,
    hp_max: i64,
    mp: i64,
    mp_max: i64,
    power: i64,
    potential: i64,
    gold: i64,
    gem: i32,
    c_flag: i8,
    is_die: bool,
    task_id: i16,
    task_index: i8,
    task_title: String,
    fsm_state: String,
    status_text: String,
    paused: bool,
    eco_mode: String,
    active_skill: String,
    target_mob_id: Option<u8>,
    hits_per_min: i32,
    total_hits: u64,
    tdlt_minutes: i32,
    has_tdlt_active: bool,
    last_attack_ms: i64,
    now_ms: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    popup_text: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    menu_options: Vec<String>,
    menu_npc_id: i16,
    mobs: Vec<ViewerMobDto>,
    npcs: Vec<ViewerNpcDto>,
    others: Vec<ViewerOtherDto>,
    items: Vec<ViewerItemDto>,
}

/// Pure read-only world snapshot for the attached native Rust 2D Live Viewer (`nro-viewer.exe`).
/// Never mutates combat/quest/movement state; only emits tile bytes when `map_seq` changes.
#[allow(clippy::too_many_arguments)]
pub fn build_viewer_frame_json(
    account_id: &str,
    username: &str,
    st: &SessionState,
    fsm: &mut BotFsm,
    world: &Arc<SharedWorld>,
    eco_mode: &str,
    now_ms: i64,
    last_sent_map_seq: &mut u64,
) -> Option<String> {
    let send_map_data = st.map_seq != *last_sent_map_seq && st.map_grid.is_some();
    let (tmw, tmh, tiles_b64, tile_types_b64, waypoints) = if let Some(g) = st.map_grid.as_ref() {
        if send_map_data {
            *last_sent_map_seq = st.map_seq;
            let wps = st
                .waypoints
                .iter()
                .map(|w| ViewerWaypointDto {
                    min_x: w.min_x,
                    min_y: w.min_y,
                    max_x: w.max_x,
                    max_y: w.max_y,
                    name: w.name.clone(),
                })
                .collect();
            let tt_b64 = if !st.tile_types.is_empty() {
                let mut raw = Vec::with_capacity(st.tile_types.len() * 4);
                for &v in &st.tile_types {
                    raw.extend_from_slice(&v.to_le_bytes());
                }
                Some(base64_encode(&raw))
            } else {
                None
            };
            (g.tmw, g.tmh, Some(base64_encode(&g.maps)), tt_b64, Some(wps))
        } else {
            (g.tmw, g.tmh, None, None, None)
        }
    } else {
        (0, 0, None, None, None)
    };

    let mobs = st
        .mobs
        .iter()
        .map(|m| ViewerMobDto {
            id: m.mob_id,
            tpl: m.template_id,
            name: world.mob_name(m.template_id),
            x: m.x,
            y: m.y,
            hp: m.hp,
            max_hp: m.max_hp,
            status: m.status,
            is_boss: m.is_boss,
            is_die: m.is_die,
            fly: is_fly_mob_type(world.mob_type(m.template_id)),
        })
        .collect();

    let npcs = st
        .npcs
        .iter()
        .map(|n| {
            let name = world
                .meta
                .read()
                .ok()
                .and_then(|m| m.npcs.get(&n.template_id).map(|t| t.name.clone()))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| format!("NPC#{}", n.template_id));
            let (nh, nb, nl) = world.npc_parts(n.template_id);
            ViewerNpcDto {
                id: n.template_id,
                name,
                head: nh,
                body: nb,
                leg: nl,
                x: n.x,
                y: n.y,
                status: n.status,
            }
        })
        .collect();

    let others = st
        .others
        .iter()
        .map(|o| {
            let (oh, ob, ol, obag) = st
                .other_parts
                .get(&o.char_id)
                .copied()
                .unwrap_or((-1, -1, -1, -1));
            ViewerOtherDto {
                id: o.char_id,
                name: o.name.clone(),
                gender: o.gender,
                head: oh,
                body: ob,
                leg: ol,
                bag: obag,
                x: o.x,
                y: o.y,
                hp: o.hp,
                max_hp: o.max_hp,
                c_flag: o.c_flag,
                is_die: o.is_die,
            }
        })
        .collect();

    let items = st
        .items
        .iter()
        .map(|it| ViewerItemDto {
            id: it.item_map_id,
            tpl: it.template_id,
            icon_id: world.item_icon(it.template_id),
            name: world.item_name(it.template_id),
            x: it.x,
            y: it.y,
        })
        .collect();

    let body_part = st
        .body
        .first()
        .and_then(|s| s.as_ref())
        .map(|it| world.item_part(it.template_id))
        .filter(|&p| p > 0)
        .unwrap_or(-1);
    let leg_part = st
        .body
        .get(1)
        .and_then(|s| s.as_ref())
        .map(|it| world.item_part(it.template_id))
        .filter(|&p| p > 0)
        .unwrap_or(-1);

    let (menu_npc_id, menu_options) = match st.menu.as_ref() {
        Some(m) => (m.npc_id, m.options.clone()),
        None => (-1, Vec::new()),
    };

    let payload = ViewerFramePayload {
        map_id: st.map_id,
        map_name: st.map_name.clone(),
        zone_id: st.zone_id,
        tile_id: st.tile_id,
        bg_id: st.bg_id,
        tmw,
        tmh,
        map_seq: st.map_seq,
        tiles_b64,
        tile_types_b64,
        waypoints,
        char_id: st.char_id,
        char_name: st.char_name.clone(),
        gender: st.gender,
        head: st.head,
        body_part,
        leg_part,
        bag_id: st.bag_id,
        cx: st.cx,
        cy: st.cy,
        cdir: st.cdir,
        hp: st.hp,
        hp_max: st.hp_max,
        mp: st.mp,
        mp_max: st.mp_max,
        power: st.power,
        potential: st.potential,
        gold: st.xu,
        gem: st.luong,
        c_flag: st.c_flag,
        is_die: st.is_die,
        task_id: st.task.task_id,
        task_index: st.task.index,
        task_title: task_title(st),
        fsm_state: fsm.fsm_state.clone(),
        status_text: fsm.status_text.clone(),
        paused: fsm.paused,
        eco_mode: eco_mode.to_string(),
        active_skill: fsm.combat.active_skill_name.clone(),
        target_mob_id: fsm.combat.locked_mob_id,
        hits_per_min: fsm.combat.hits_per_min(now_ms),
        total_hits: st.total_hits,
        tdlt_minutes: SurvivalEngine::total_tdlt_minutes(st, now_ms),
        has_tdlt_active: SurvivalEngine::is_tdlt_active(st, now_ms),
        last_attack_ms: fsm.combat.last_attack_ms,
        now_ms,
        popup_text: st.popup_text.as_ref().map(|(_, s)| s.clone()),
        menu_options,
        menu_npc_id,
        mobs,
        npcs,
        others,
        items,
    };

    let wrap = ViewerFrameWrap {
        msg_type: "viewer_frame",
        account_id,
        username,
        payload,
    };
    serde_json::to_string(&wrap).ok()
}
