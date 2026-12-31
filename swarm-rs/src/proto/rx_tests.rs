//! Unit tests for TeaMobi protocol packet decoding & CombatAnalytics/TrainStats feeding.
use super::codec::Packet;
use super::rx::handle_packet;
use crate::bot::stats::TrainStatsTracker;
use crate::state::{MobState, SessionState};
use crate::world::shared::SharedWorld;

fn put_utf(buf: &mut Vec<u8>, s: &str) {
    let b = s.as_bytes();
    buf.extend_from_slice(&(b.len() as u16).to_be_bytes());
    buf.extend_from_slice(b);
}

#[test]
fn decodes_cmd_neg47_search_clan_with_2byte_img_id() {
    let world = SharedWorld::load(std::path::Path::new("nonexistent"));
    let mut st = SessionState::default();
    let mut data = Vec::new();
    data.push(2u8);
    for (id, name, img_id, cur, max) in [
        (101i32, "BangAlpha", 512i16, 4u8, 10u8),
        (202, "BangBeta", 1024, 9, 10),
    ] {
        data.extend_from_slice(&id.to_be_bytes());
        put_utf(&mut data, name);
        put_utf(&mut data, "slogan");
        data.extend_from_slice(&img_id.to_be_bytes());
        put_utf(&mut data, "10M");
        put_utf(&mut data, "Leader");
        data.push(cur);
        data.push(max);
        data.extend_from_slice(&123456i32.to_be_bytes());
    }
    let pkt = Packet { cmd: -47, data };
    let _ = handle_packet(&pkt, &mut st, &world, 1000);
    assert_eq!(st.clan_candidates.len(), 2);
    assert_eq!(st.clan_candidates[0], (101, "BangAlpha".into(), 4, 10));
    assert_eq!(st.clan_candidates[1], (202, "BangBeta".into(), 9, 10));
}

#[test]
fn cmd33_empty_payload_loads_static_npc_template_menus_for_karin() {
    let world = SharedWorld::load(std::path::Path::new("nonexistent"));
    if let Ok(mut m) = world.meta.write() {
        m.npcs.insert(
            18,
            crate::world::shared::NpcTemplateMeta {
                id: 18,
                name: "Thần Mèo Karin".into(),
                menus: vec![
                    vec!["Nói chuyện".into()],
                    vec![
                        "Tập luyện".into(),
                        "Tập luyện với Thần Mèo".into(),
                        "Thách đấu Thần Mèo".into(),
                    ],
                ],
            },
        );
    }
    let mut st = SessionState::default();
    st.last_opened_npc_id = 18;
    let _ = handle_packet(&Packet { cmd: 33, data: Vec::new() }, &mut st, &world, 1000);
    let menu = st.menu.expect("cmd=33 len=0 must load static NpcTemplate[18] menus");
    assert_eq!(menu.npc_id, 18);
    assert!(menu.use_cmd22);
    assert_eq!(menu.options, vec!["Nói chuyện", "Tập luyện"]);
    assert_eq!(
        menu.sub_options[1],
        vec!["Tập luyện với Thần Mèo", "Thách đấu Thần Mèo"]
    );
}

fn make_mob(mob_id: u8, template_id: i16, hp: i64) -> MobState {
    MobState {
        mob_id,
        template_id,
        hp,
        max_hp: hp,
        x: 300,
        y: 288,
        x_first: 300,
        y_first: 288,
        status: 5,
        level_boss: 0,
        is_boss: false,
        is_die: false,
    }
}

#[test]
fn rx_feeds_combat_analytics_and_preserves_gained_gold_potential_on_spend() {
    let world = SharedWorld::load(std::path::Path::new("nonexistent"));
    let mut st = SessionState::default();
    st.phase = crate::state::ScreenPhase::InWorld;
    st.char_id = 1001;
    st.char_name = "testchar".into();
    st.power = 100_000;
    st.potential = 10_000;
    st.xu = 10_000;
    st.mobs.push(make_mob(0, 7, 1000));
    st.mobs.push(make_mob(1, 7, 1000));
    st.mobs.push(make_mob(2, 7, 1000)); // killed by our pet (-1001)

    let mut tracker = TrainStatsTracker::default();
    tracker.ensure_baseline(1000, st.power, st.potential, st.xu);

    // 1) Mob #0: 1-shot kill via cmd=-12 (idx=0, dmg: i64, crit: u8, b76: i8)
    st.last_attack_sent_ms = 1950;
    st.last_attack_mob_ids = vec![0];
    let mut d12 = vec![0u8];
    d12.extend_from_slice(&1200i64.to_be_bytes());
    d12.push(0);
    d12.push(0);
    let _ = handle_packet(&Packet { cmd: -12, data: d12 }, &mut st, &world, 2000);

    // 2) Mob #1: 2-hit kill -> cmd=-9 (idx=1, hp: i64=400, dmg: i64=600) then cmd=-12 (idx=1)
    st.last_attack_sent_ms = 2350;
    st.last_attack_mob_ids = vec![1];
    let mut d9 = vec![1u8];
    d9.extend_from_slice(&400i64.to_be_bytes());
    d9.extend_from_slice(&600i64.to_be_bytes());
    let _ = handle_packet(&Packet { cmd: -9, data: d9 }, &mut st, &world, 2400);
    st.last_attack_sent_ms = 2750;
    st.last_attack_mob_ids = vec![1];
    let mut d12b = vec![1u8];
    d12b.extend_from_slice(&400i64.to_be_bytes());
    d12b.push(1);
    d12b.push(0);
    let _ = handle_packet(&Packet { cmd: -12, data: d12b }, &mut st, &world, 2800);

    // 3) Mob #2: Pet (-char_id = -1001) attacks via cmd=-4 and finishes via cmd=-12
    let mut d_pet = Vec::new();
    d_pet.extend_from_slice(&(-1001i32).to_be_bytes());
    d_pet.push(0u8); // skill_id
    d_pet.push(1u8); // 1 mob
    d_pet.push(2u8); // mob_id=2
    let _ = handle_packet(&Packet { cmd: -4, data: d_pet }, &mut st, &world, 3900);
    let mut d12p = vec![2u8];
    d12p.extend_from_slice(&1000i64.to_be_bytes());
    d12p.push(0);
    d12p.push(0);
    let _ = handle_packet(&Packet { cmd: -12, data: d12p }, &mut st, &world, 4000);

    // 4) Power & Potential gain via cmd=-3 (type=2 adds both, delta is i32), then spending potential directly must NOT reduce gained_potential_accum
    let mut d3 = vec![2u8];
    d3.extend_from_slice(&5000i32.to_be_bytes());
    let _ = handle_packet(&Packet { cmd: -3, data: d3 }, &mut st, &world, 4100);
    st.potential = 0; // simulated upgrade spend

    // 5) Gold sync via cmd=6: +2_500 then spend -5_000
    let mut d6a = Vec::new();
    d6a.extend_from_slice(&12_500i64.to_be_bytes());
    d6a.extend_from_slice(&0i32.to_be_bytes());
    d6a.extend_from_slice(&0i32.to_be_bytes());
    let _ = handle_packet(&Packet { cmd: 6, data: d6a }, &mut st, &world, 4200);
    let mut d6b = Vec::new();
    d6b.extend_from_slice(&7_500i64.to_be_bytes());
    d6b.extend_from_slice(&0i32.to_be_bytes());
    d6b.extend_from_slice(&0i32.to_be_bytes());
    let _ = handle_packet(&Packet { cmd: 6, data: d6b }, &mut st, &world, 4300);

    tracker.ensure_baseline(61_000, st.power, st.potential, st.xu);
    tracker.gained_power_accum = st.gained_power_accum;
    tracker.gained_potential_accum = st.gained_potential_accum;
    tracker.gained_gold_accum = st.gained_gold_accum;
    tracker.mobs_killed = st.mobs_killed as i64;
    let wire = tracker.snapshot(61_000, &st.analytics);

    assert_eq!(st.mobs_killed, 2);
    assert_eq!(wire.mobs_killed, 2);
    assert_eq!(wire.mob_touches, 2);
    assert_eq!(wire.mob_lasthits, 2);
    assert_eq!(wire.pet_touches, 1);
    assert_eq!(wire.pet_lasthits, 1);
    assert_eq!(wire.one_shot_kills, 1);
    assert_eq!(wire.gained_power, 5000);
    assert_eq!(wire.gained_potential, 5000);
    assert_eq!(wire.gained_gold, 2500);
    assert_eq!(wire.mob_breakdown.len(), 1);
    assert_eq!(wire.mob_breakdown[0].touches, 2);
    assert_eq!(wire.mob_breakdown[0].lasthits, 2);
}
