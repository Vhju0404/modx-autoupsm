use std::path::Path;
use std::sync::Arc;

use crate::bot::combat::CombatEngine;
use crate::bot::combat_helper::{can_tdlt_stand_still, compute_loot_pick_y, should_try_remote_loot_pick};
use crate::bot::fsm::BotFsm;
use crate::bot::loot_pick::{is_in_close_pick_range, make_loot_key, LootPickState};
use crate::bot::profile::FarmProfile;
use crate::bot::quest::QuestEngine;
use crate::bot::survival::SurvivalEngine;
use crate::proto::codec::Packet;
use crate::proto::rx::handle_packet;
use crate::state::{ItemMapState, ItemSlot, MobState, ScreenPhase, SessionState};
use crate::world::graph::MapGraph;
use crate::world::shared::{ItemTemplateMeta, MapGrid, MobTemplateMeta, SharedWorld, SkillMeta};
use crate::world::xmap::Navigator;

fn test_world() -> Arc<SharedWorld> {
    let w = SharedWorld::load(Path::new("nonexistent"));
    if let Ok(mut m) = w.meta.write() {
        m.skills.insert(
            0,
            SkillMeta {
                skill_id: 0,
                template_id: 0,
                name: "Đấm Dragon".into(),
                skill_type: 1,
                mana_use_type: 0,
                mana_use: 5,
                cooldown_ms: 400,
                dx: 60,
                dy: 60,
                max_fight: 1,
                damage: 100,
                point: 1,
            },
        );
        m.items.insert(190, ItemTemplateMeta { id: 190, item_type: 9, gender: -1, name: "Vàng".into(), str_require: 0 });
        m.items.insert(20, ItemTemplateMeta { id: 20, item_type: 12, gender: -1, name: "Ngọc Rồng 7 sao".into(), str_require: 0 });
        m.mobs.insert(10, MobTemplateMeta { id: 10, mob_type: 4, hp: 1000, name: "Thằn lằn mẹ".into() });
        m.mobs.insert(9, MobTemplateMeta { id: 9, mob_type: 4, hp: 500, name: "Quỷ bay".into() });
        m.mobs.insert(3, MobTemplateMeta { id: 3, mob_type: 1, hp: 200, name: "Quỷ đất".into() });
    }
    w
}

fn flat_floor_grid(floor_tile_y: usize) -> (Arc<MapGrid>, Vec<i32>) {
    let tmw = 60usize;
    let tmh = 20usize;
    let mut maps = vec![0u8; tmw * tmh];
    let mut tile_types = vec![0i32; tmw * tmh];
    for x in 0..tmw {
        let idx = floor_tile_y * tmw + x;
        maps[idx] = 1;
        tile_types[idx] = 2; // T_TOP floor
    }
    (Arc::new(MapGrid { tmw: tmw as u16, tmh: tmh as u16, maps }), tile_types)
}

#[test]
fn elevated_7star_dragonball_never_snaps_to_floor_and_uses_2tick_pick() {
    let world = test_world();
    let (grid, types) = flat_floor_grid(15); // floor_y = 15 * 24 = 360
    assert_eq!(compute_loot_pick_y(119, 360), (119, false));
    assert_eq!(compute_loot_pick_y(356, 360), (360, true));
    assert_eq!(compute_loot_pick_y(336, 360), (336, false));

    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_id = 100;
    st.char_name = "TestNv8".into();
    st.map_id = 4;
    st.cx = 637;
    st.cy = 360; // standing on floor 241px below elevated 7-star!
    st.map_grid = Some(grid);
    st.tile_types = types;
    st.bag = vec![None; 20];
    st.task.task_id = 8;
    st.task.index = 1;
    st.task.sub_names = vec!["step0".into(), "Tìm viên ngọc rồng 7 sao".into()];
    st.task.sub_npc_ids = vec![-1, -1];
    st.task.sub_map_ids = vec![4, 4];
    st.task.sub_counts = vec![1, 1];
    st.items.push(ItemMapState {
        item_map_id: 77,
        template_id: 20,
        x: 637,
        y: 119,
        player_id: 100,
    });

    let prof = FarmProfile::default();
    let mut quest = QuestEngine::default();
    quest.giftcode_done = true;
    let mut surv = SurvivalEngine::default();
    let mut nav = Navigator::default();
    let mut shared_loot = LootPickState::default();
    let mut out = Vec::new();

    // Tick 1: must fly up toward y=119 (NOT snap to 360 and NOT send pick_item while 241px away!)
    quest.run_quest_step(&mut st, &prof, &world, &mut surv, &mut nav, &mut shared_loot, 10_000, &mut out);
    assert!(st.cy < 360, "must ascend toward elevated 7-star y=119, got cy={}", st.cy);
    assert!(!out.iter().any(|p| p.cmd == -20), "must NEVER pick from 241px below");

    // Advance hops until arriving at (637, 119)
    let mut t = 10_200;
    while (st.cy - 119).abs() > 16 && t < 15_000 {
        out.clear();
        quest.run_quest_step(&mut st, &prof, &world, &mut surv, &mut nav, &mut shared_loot, t, &mut out);
        t += 200;
    }
    assert!(is_in_close_pick_range(st.cx, st.cy, 637, 119, 119), "must reach exact elevated y=119, got ({},{})", st.cx, st.cy);

    // Next tick >= 120ms later: sends pick_item!
    out.clear();
    quest.run_quest_step(&mut st, &prof, &world, &mut surv, &mut nav, &mut shared_loot, t + 150, &mut out);
    assert!(out.iter().any(|p| p.cmd == -20), "must send pick_item once arrived at (637, 119)");
    assert_eq!(st.pick_tx, 1);
}

#[test]
fn gold_from_flying_mob_and_50px_drop_and_2tick_separation_and_id_reuse() {
    let world = test_world();
    let (grid, types) = flat_floor_grid(16); // floor_y = 384
    let mut prof = FarmProfile::default();
    prof.pick_item_ids = vec![190];

    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_id = 42;
    st.map_id = 17;
    st.zone_id = 2;
    st.cx = 612;
    st.cy = 216; // fighting flying Quỷ bay
    st.hp = 500;
    st.hp_max = 500;
    st.mp = 500;
    st.mp_max = 500;
    st.skill_ids = vec![0];
    st.map_grid = Some(grid);
    st.tile_types = types;
    st.mobs.push(MobState {
        mob_id: 0, template_id: 9, hp: 500, max_hp: 500,
        x: 612, y: 216, x_first: 612, y_first: 216,
        status: 5, level_boss: 0, is_boss: false, is_die: false,
    });
    // Gold dropped on floor 50px right and 168px below flying mob (total dist = 218 > old 180!)
    st.items.push(ItemMapState {
        item_map_id: 5,
        template_id: 190,
        x: 662,
        y: 384,
        player_id: 42,
    });

    let mut combat = CombatEngine::default();
    let quest = QuestEngine::default();
    let mut out = Vec::new();

    // Without TĐLT & with mob near: MUST move toward floor gold (NOT skip it because dist=218 > 180!)
    combat.tick_combat(&mut st, &prof, &quest, &world, 10_000, None, &mut out);
    assert!(st.cx != 612 || st.cy != 216, "must move toward floor gold from flying mob, got ({},{})", st.cx, st.cy);
    assert!(!out.iter().any(|p| p.cmd == -20), "must not pick from 168px away");
    assert!(!out.iter().any(|p| p.cmd == 54), "must not attack while moving for loot");
    out.clear();
    combat.tick_combat(&mut st, &prof, &quest, &world, 10_200, None, &mut out);
    assert!(st.cy > 216, "must descend toward floor gold on orthogonal hop, got cy={}", st.cy);

    // 50px horizontal drop on same floor MUST move closer (<= 36px), never spam pick_item at dx=50!
    assert!(!should_try_remote_loot_pick(false, false, 50, 0, 0));
    assert!(!should_try_remote_loot_pick(true, false, 50, 0, 0));

    // Item ID reuse test: blacklisting (5, 190, 662, 384) does NOT poison a fresh (5, 190, 900, 384)
    let mut lp = LootPickState::default();
    let k1 = make_loot_key(&ItemMapState { item_map_id: 5, template_id: 190, x: 662, y: 384, player_id: 42 });
    let k2 = make_loot_key(&ItemMapState { item_map_id: 5, template_id: 190, x: 900, y: 384, player_id: 42 });
    lp.skip_until.insert(k1, 50_000);
    assert!(lp.is_skipped(&k1, 20_000));
    assert!(!lp.is_skipped(&k2, 20_000), "reused item_map_id at new coords must NOT inherit old skip!");

    // cmd=-19 (ITEM_MAP_OTHER_PICK) removes item immediately from st.items!
    let mut data19 = Vec::new();
    data19.extend_from_slice(&5i16.to_be_bytes());
    data19.extend_from_slice(&999i32.to_be_bytes());
    handle_packet(&Packet { cmd: -19, data: data19 }, &mut st, &world, 12_000);
    assert!(st.items.is_empty(), "cmd=-19 must remove item picked by other player");
}

#[test]
fn combat_never_mutates_mob_is_die_locally_and_strict_quest_mob_never_relaxes() {
    let world = test_world();
    let prof = FarmProfile::default();
    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_id = 7;
    st.map_id = 4;
    st.zone_id = 1;
    st.cx = 612;
    st.cy = 144;
    st.hp = 500;
    st.hp_max = 500;
    st.mp = 500;
    st.mp_max = 500;
    st.skill_ids = vec![0];
    st.mobs.push(MobState {
        mob_id: 0, template_id: 10, hp: 1000, max_hp: 1000,
        x: 612, y: 144, x_first: 612, y_first: 144,
        status: 5, level_boss: 0, is_boss: false, is_die: false,
    });

    let mut combat = CombatEngine::default();
    let mut quest = QuestEngine::default();
    quest.giftcode_done = true;
    let mut out = Vec::new();
    // Simulate 10 unconfirmed attacks during 5s lag
    for i in 0..10 {
        out.clear();
        combat.tick_combat(&mut st, &prof, &quest, &world, 10_000 + i * 600, None, &mut out);
    }
    assert!(!st.mobs[0].is_die, "client combat MUST NEVER mutate mob.is_die = true!");
    assert_eq!(st.mobs[0].status, 5, "client combat MUST NEVER mutate mob.status = 0!");
    assert!(combat.watchdog.blacklist_count >= 1, "unconfirmed mob must be temporarily blacklisted in HitWatchdog");
    assert!(can_tdlt_stand_still(true, false, 10, 5, 200, 120, 52, 42), "TDLT stand-still stays active through whiff=5");
    assert!(!can_tdlt_stand_still(true, false, 10, 6, 200, 120, 52, 42), "TDLT stand-still must drop out at whiff >= 6");

    // Strict quest mob filter must NEVER relax after 8.5s on map 4 when only trash mobs exist!
    st.map_entered_ms = 1_000;
    st.mobs = vec![MobState {
        mob_id: 1, template_id: 3, hp: 200, max_hp: 200,
        x: 400, y: 360, x_first: 400, y_first: 360,
        status: 5, level_boss: 0, is_boss: false, is_die: false,
    }];
    st.task.task_id = 8;
    st.task.index = 1;
    st.task.sub_names = vec!["step0".into(), "Tìm viên ngọc rồng 7 sao".into()];
    st.task.sub_npc_ids = vec![-1, -1];
    st.task.sub_map_ids = vec![4, 4];
    st.task.sub_counts = vec![1, 1];
    let mut surv = SurvivalEngine::default();
    let mut nav = Navigator::default();
    out.clear();
    let (handled, want_combat, _, _) = quest.run_quest_step(&mut st, &prof, &world, &mut surv, &mut nav, &mut combat.loot, 25_000, &mut out);
    assert!(handled && want_combat);
    assert!(quest.strict_preferred_mob, "strict_preferred_mob must stay locked on NV#8.1 after 24s!");
    out.clear();
    let lbl = combat.tick_combat(&mut st, &prof, &quest, &world, 25_100, None, &mut out);
    assert!(!out.iter().any(|p| p.cmd == 54), "must NOT attack trash mob Quỷ đất on NV#8.1, status={}", lbl);
}

#[test]
fn side_features_cannot_hijack_active_main_quest_unless_bag_full() {
    let world = test_world();
    let graph = MapGraph::nro_default();
    let mut prof = FarmProfile::default();
    prof.do_main_quest = true;
    prof.target_task_id = 17;
    prof.auto_buy_tdlt = true;
    prof.auto_buy_charm = true;
    prof.charm_ids = vec![213];
    prof.auto_shop_gear_enabled = true;
    prof.auto_shop_gear_milestones = vec![10_000];
    prof.auto_sell_trash = true;
    prof.auto_daily_quest = true;

    let mut fsm = BotFsm::new(prof);
    fsm.quest.giftcode_done = true;
    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_id = 55;
    st.char_name = "TestPrio".into();
    st.gender = 2;
    st.map_id = 4;
    st.cx = 500;
    st.cy = 360;
    st.hp = 500;
    st.hp_max = 500;
    st.mp = 500;
    st.mp_max = 500;
    st.power = 50_000;
    st.xu = 50_000;
    st.luong = 50;
    st.skill_ids = vec![0];
    st.bag = vec![None; 20];
    st.bag[0] = Some(ItemSlot { template_id: 19, quantity: 1, index_ui: 0, options: vec![] });
    st.task.task_id = 8;
    st.task.index = 1;
    st.task.sub_names = vec!["step0".into(), "Tìm viên ngọc rồng 7 sao".into()];
    st.task.sub_npc_ids = vec![-1, -1];
    st.task.sub_map_ids = vec![4, 4];
    st.task.sub_counts = vec![1, 1];
    st.mobs.push(MobState {
        mob_id: 0, template_id: 10, hp: 500, max_hp: 500,
        x: 520, y: 360, x_first: 520, y_first: 360,
        status: 5, level_boss: 0, is_boss: false, is_die: false,
    });

    let (pkts, _) = fsm.tick(&mut st, &graph, &world, 10_000);
    assert_eq!(fsm.fsm_state, "QUEST", "side chores must NOT hijack active NV#8.1, got {} ({})", fsm.fsm_state, fsm.status_text);
    assert!(fsm.nav.target_map.is_none(), "side chores must NOT start shop/charm/tdlt navigation during active NV#8.1");
    let _ = pkts;

    // On a power-grind step (st.power < req_pow): is_active_main_quest_step MUST be false so side chores can run!
    st.task.task_id = 13;
    st.task.index = 0;
    st.task.sub_names = vec!["Đạt 1.500.000 sức mạnh".into()];
    assert!(!fsm.quest.is_active_main_quest_step(&st, &fsm.profile, &fsm.survival, 0, false));
}

#[test]
fn clan_founder_at_nv12_enters_daily_quest_for_10k_gold_and_ignores_ngocrong_reward_log() {
    let world = test_world();
    let graph = MapGraph::nro_default();
    let mut prof = FarmProfile::default();
    prof.do_main_quest = true;
    prof.target_task_id = 17;
    prof.profile_clan_mode = "auto_create_daily".into();
    prof.auto_daily_quest = true;
    prof.daily_do_mob = true;
    prof.daily_do_kill = true;
    prof.auto_buy_tdlt = false;
    prof.auto_buy_charm = false;
    prof.auto_shop_gear_enabled = false;
    prof.auto_learn_skills = false;
    prof.auto_sell_trash = false;

    let mut fsm = BotFsm::new(prof);
    fsm.quest.giftcode_done = true;
    fsm.clan_create.apply_create_assign("daily_quest", 10_000, "", false, true, 0, true, false, true, false);

    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_id = 99;
    st.char_name = "FounderTest".into();
    st.gender = 2;
    st.map_id = 18;
    st.cx = 400;
    st.cy = 336;
    st.hp = 500;
    st.hp_max = 500;
    st.mp = 500;
    st.mp_max = 500;
    st.power = 310_000;
    st.xu = 1_700;
    st.skill_ids = vec![4];
    st.bag = vec![None; 20];
    st.task.task_id = 12;
    st.task.index = 0;
    st.task.name = "Nhiệm vụ vào bang".into();
    st.task.sub_names = vec!["Xin vào 1 bang hội".into()];
    st.task.sub_npc_ids = vec![-1];
    st.task.sub_map_ids = vec![-1];
    st.task.sub_counts = vec![1];

    // Founder must NOT be blocked by `side_blocked` from entering `daily.tick_daily` (navigates to Map 47 Bò Mộng)
    let _ = fsm.tick(&mut st, &graph, &world, 20_000);
    assert_eq!(
        fsm.nav.target_map,
        Some(47),
        "NV#12 Clan Founder with xu<10k must route to Map 47 Bò Mộng, got state={} status={}",
        fsm.fsm_state,
        fsm.status_text
    );

    // Quest boss fight keeps combat.last_exp_ms fresh so 95s no-exp restart never kills Karin/PayPay!
    fsm.nav.cancel();
    fsm.combat.last_exp_ms = 1_000;
    fsm.quest.was_fighting_quest_boss = true;
    let _ = fsm.tick(&mut st, &graph, &world, 120_000);
    assert_eq!(fsm.combat.last_exp_ms, 120_000, "was_fighting_quest_boss must keep combat.last_exp_ms fresh");

    // NV#10/11 reward "Bạn vừa nhận được Ngọc Rồng 6 sao" at Map 47 must NOT trigger Bò Mộng reward log!
    let mut notice_evs = Vec::new();
    fsm.daily.on_server_notice("Bạn vừa nhận được Ngọc Rồng 6 sao", 47, 125_000, &mut notice_evs);
    assert!(notice_evs.is_empty(), "Ngọc Rồng 6 sao at map 47 must not mislog as Bò Mộng reward, got {:?}", notice_evs);

    // Skill-learn "Chúc mừng bạn đã học thành Trị thương cấp 1" must NOT trigger Bò Mộng reward log!
    fsm.daily.on_server_notice("Chúc mừng bạn đã học thành Trị thương cấp 1", 12, 126_000, &mut notice_evs);
    assert!(notice_evs.is_empty(), "Trị thương skill learn must not mislog as Bò Mộng reward, got {:?}", notice_evs);
}

#[test]
fn sub7_player_load_all_preserves_cflag_and_daily_pvp_matches_clan_prefixed_target() {
    use crate::proto::codec::{Packet, Writer};
    use crate::proto::rx::handle_packet;
    use crate::state::OtherCharState;

    let world = test_world();
    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_id = 10;
    st.map_id = 15;
    st.zone_id = 7;
    st.cx = 400;
    st.cy = 264;
    st.hp = 500;
    st.hp_max = 500;
    st.mp = 500;
    st.mp_max = 500;
    st.clan_id = 1217981;
    st.c_flag = 8;
    st.skill_ids = vec![0];
    st.selected_skill_tpl = -1;
    st.others.push(OtherCharState {
        char_id: 222,
        clan_id: 1217981,
        name: "[hy7hr0hx] aauekx33".into(),
        gender: 0,
        type_pk: 0,
        c_flag: 8,
        hp: 480,
        max_hp: 480,
        x: 400,
        y: 264,
        is_die: false,
    });
    st.other_flags.insert(222, 8);

    // Simulate cmd=-30 sub=7 (PLAYER_LOAD_ALL) with trailing idAuraEff(0), idEff_Set_Item(0), idHat(0)
    let mut w = Writer::with_capacity(96);
    w.write_i8(7); // sub=7 PLAYER_LOAD_ALL
    w.write_i32(222); // cid
    w.write_i32(1217981); // clan_id
    w.write_i8(10); // lvl
    w.write_bool(false); // inv
    w.write_i8(0); // type_pk
    w.write_i8(0); // nclass
    w.write_i8(0); // gender
    w.write_i16(64); // head
    w.write_utf("[hy7hr0hx] aauekx33"); // name
    w.write_i32(0); w.write_i32(480); // hp (i64 BE)
    w.write_i32(0); w.write_i32(480); // max_hp (i64 BE)
    w.write_i16(65); // body
    w.write_i16(66); // leg
    w.write_i16(-1); // bag
    w.write_i8(0); // b
    w.write_i16(400); // x
    w.write_i16(264); // y
    w.write_i16(0); // e1
    w.write_i16(0); // e2
    w.write_u8(0); // n_eff
    w.write_i16(0); // idAuraEff
    w.write_i8(0); // idEff_Set_Item
    w.write_i16(0); // idHat -> previously parsed as c_flag = 0!
    let pkt = Packet { cmd: -30, data: w.into_bytes() };
    let _ = handle_packet(&pkt, &mut st, &world, 10_000);
    assert_eq!(st.others[0].c_flag, 8, "sub=7 PLAYER_LOAD_ALL MUST preserve existing c_flag=8!");

    // Verify Daily PvP matches clan-prefixed victim "[hy7hr0hx] aauekx33" and separates select_skill / attack_char
    let mut daily = crate::bot::daily::DailyEngine::default();
    let mut surv = SurvivalEngine::default();
    let cc = crate::bot::clan_create::ClanCreateEngine::default();
    let mut combat = CombatEngine::default();
    let quest = QuestEngine::default();
    let mut nav = Navigator::default();
    let mut prof = FarmProfile::default();
    prof.auto_daily_quest = true;
    prof.daily_do_kill = true;
    st.task.task_id = 12;
    let mut evs = Vec::new();
    daily.on_server_notice("Nhiệm vụ hằng ngày: Tiêu diệt 1 người chơi", 47, 10_000, &mut evs);
    daily.apply_pvp_sparring("hunter", 15, 7, vec!["aauekx33".into()]);
    let mut out1 = Vec::new();
    let res1 = daily.tick_daily(&mut st, &prof, &mut surv, &cc, &mut combat, &quest, &world, &mut nav, false, false, 11_000, &mut out1, &mut evs);
    assert!(res1.as_ref().map(|(_, s)| s.contains("đấm")).unwrap_or(false), "must match clan-prefixed target, got {:?}", res1);
    assert!(out1.iter().any(|p| p.cmd == 34), "tick 1 selects skill");
    assert!(!out1.iter().any(|p| p.cmd == -60), "tick 1 must NOT send attack_char in same tick as select_skill");
    let mut out2 = Vec::new();
    let _ = daily.tick_daily(&mut st, &prof, &mut surv, &cc, &mut combat, &quest, &world, &mut nav, false, false, 11_300, &mut out2, &mut evs);
    assert!(out2.iter().any(|p| p.cmd == -60), "tick 2 sends attack_char after skill settle");
}

#[test]
fn daily_runs_on_nv14_power_grind_step_and_flag_death_breaker_does_not_spam() {
    let world = test_world();
    let graph = MapGraph::nro_default();
    let mut prof = FarmProfile::default();
    prof.do_main_quest = true;
    prof.target_task_id = 22;
    prof.profile_clan_mode = "auto_create_daily".into();
    prof.auto_daily_quest = true;
    prof.daily_do_mob = true;
    prof.auto_buy_tdlt = false;
    prof.auto_buy_charm = false;
    prof.auto_shop_gear_enabled = false;
    prof.auto_learn_skills = false;
    prof.auto_sell_trash = false;

    let mut fsm = BotFsm::new(prof);
    fsm.quest.giftcode_done = true;

    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_id = 77;
    st.char_name = "GrindDaily".into();
    st.gender = 2;
    st.clan_id = 1217981;
    st.map_id = 37;
    st.cx = 500;
    st.cy = 360;
    st.hp = 500;
    st.hp_max = 500;
    st.mp = 500;
    st.mp_max = 500;
    st.power = 750_000;
    st.skill_ids = vec![0];
    st.bag = vec![None; 20];
    st.task.task_id = 14;
    st.task.index = 0;
    st.task.name = "Nhiệm vụ sức mạnh".into();
    st.task.sub_names = vec!["Đạt 1.000.000 sức mạnh".into()];
    st.task.sub_npc_ids = vec![-1];
    st.task.sub_map_ids = vec![-1];
    st.task.sub_counts = vec![1];

    // On power-grind gate NV#14.0 (750k < 1M SM), Bò Mộng MUST run (navigates to Map 47)
    let _ = fsm.tick(&mut st, &graph, &world, 10_000);
    assert_eq!(fsm.nav.target_map, Some(47), "NV#14.0 power-grind step must enter Bò Mộng when auto_daily_quest=true");

    // Once FlagDeath breaker trips, further deaths during the 10m pause MUST NOT re-trip or spam!
    let mut surv = SurvivalEngine::default();
    st.c_flag = 8;
    let mut trips = 0;
    for i in 0..12 {
        st.is_die = true;
        st.hp = 0;
        if surv.track_flag_death(&st, 10_000 + i * 2_000, false).is_some() {
            trips += 1;
        }
        st.is_die = false;
        st.hp = 500;
        let _ = surv.track_flag_death(&st, 11_000 + i * 2_000, false);
    }
    assert_eq!(trips, 1, "FlagDeath breaker must trip exactly ONCE during 10-min pause");

    // Bò Mộng menu.chat reporting "Bạn còn lại 0 nhiệm vụ chưa nhận" MUST mark exhausted and exit DAILY!
    let mut daily2 = crate::bot::daily::DailyEngine::default();
    st.map_id = 47;
    st.hp = 500;
    st.is_die = false;
    st.menu = Some(crate::state::MenuState {
        npc_id: 17,
        chat: "Bạn còn lại 0 nhiệm vụ chưa nhận. Quay lại vào ngày mai".into(),
        options: vec!["Đóng".into()],
        sub_options: vec![],
        is_magic_tree: false,
        use_cmd22: false,
    });
    let cc = crate::bot::clan_create::ClanCreateEngine::default();
    let mut combat = CombatEngine::default();
    let quest = QuestEngine::default();
    let mut nav = Navigator::default();
    let mut out = Vec::new();
    let mut evs = Vec::new();
    let _ = daily2.tick_daily(&mut st, &fsm.profile, &mut surv, &cc, &mut combat, &quest, &world, &mut nav, false, false, 50_000, &mut out, &mut evs);
    let next = daily2.tick_daily(&mut st, &fsm.profile, &mut surv, &cc, &mut combat, &quest, &world, &mut nav, false, false, 51_000, &mut out, &mut evs);
    assert!(next.is_none(), "after menu.chat reports 0 quests left, tick_daily MUST return None and resume FARM!");
}

#[test]
fn pass6_self_satellite_drop_farm_filter_clear_and_guest_1m5_wall() {
    use crate::bot::group_drop::GroupDropEngine;
    use crate::proto::codec::{Packet, Writer};
    use crate::proto::rx::handle_packet;

    let world = test_world();
    let graph = MapGraph::nro_default();
    let mut st = SessionState::default();
    st.phase = ScreenPhase::InWorld;
    st.char_id = 4242;
    st.char_name = "TestFarm".into();
    st.map_id = 37;
    st.zone_id = 13;
    st.cx = 500;
    st.cy = 360;
    st.hp = 500;
    st.hp_max = 500;
    st.mp = 500;
    st.mp_max = 500;
    st.power = 1_533_000;
    st.skill_ids = vec![4];
    st.task.task_id = 15;

    // 1. cmd=-14 (ITEM_MAP_PLAYER_DROP) with cid == st.char_id MUST add our planted satellite to st.items!
    let mut w = Writer::with_capacity(20);
    w.write_i32(4242); // own char_id!
    w.write_i16(901);  // item_map_id
    w.write_i16(343);  // Vệ tinh trí tuệ
    w.write_i16(500);
    w.write_i16(360);
    let _ = handle_packet(&Packet { cmd: -14, data: w.into_bytes() }, &mut st, &world, 1_000);
    assert_eq!(GroupDropEngine::count_planted_satellites_in_map(&st, &world), 1, "cmd=-14 from self must be counted as planted satellite");

    // 2. Generic FARM MUST clear stale quest mob filter (so Map 37 doesn't starve after NV#13 Heo Xayda)!
    let mut prof = FarmProfile::default();
    prof.milestone_mode = "custom".into();
    prof.target_task_id = 22;
    prof.target_power = 0;
    prof.do_main_quest = false;
    prof.auto_daily_quest = false;
    prof.auto_buy_tdlt = false;
    prof.auto_buy_charm = false;
    prof.auto_shop_gear_enabled = false;
    prof.auto_learn_skills = false;
    prof.auto_sell_trash = false;
    prof.auto_join_clan = false;
    prof.auto_store_house = false;
    prof.auto_harvest_pea = false;
    prof.auto_flag_type = 0;
    prof.farm_map_id = 37;
    prof.farm_zone_id = 13;
    let mut fsm = BotFsm::new(prof);
    fsm.quest.giftcode_done = true;
    fsm.quest.preferred_mob_keyword = "heo xayda";
    fsm.quest.preferred_mob_ids = &[18];
    fsm.quest.strict_preferred_mob = true;
    let _ = fsm.tick(&mut st, &graph, &world, 20_000);
    assert!(
        !fsm.quest.strict_preferred_mob && fsm.quest.preferred_mob_ids.is_empty(),
        "FARM must clear stale quest mob filter (state={} status={})",
        fsm.fsm_state,
        fsm.status_text
    );

    // 3. Guest 1.5M SM wall ("Hãy vào menu chọn đăng ký để bảo vệ tài khoản") cancels nav & emits fatal_error!
    fsm.nav.goto(47, 37);
    let mut evs = Vec::new();
    fsm.on_server_notice("Hãy vào menu chọn đăng ký để bảo vệ tài khoản", &st, 25_000, &mut evs);
    assert!(!fsm.nav.is_busy(), "guest 1.5M lock notice must cancel nav immediately");
    assert!(evs.iter().any(|e| matches!(e, crate::bot::fsm::BotEvent::FatalExit(_))));
    assert!(!evs.iter().any(|e| matches!(e, crate::bot::fsm::BotEvent::RequestExit)));
    assert!(!crate::text::is_guest_protect_wall_notice("Bạn vừa nhận được 1000 vàng"));

    // 4. Pass 8: Daily zone rotation skips boss-blacklisted empty zones & adaptive TDLT blink pause on cliff RP
    let zones = vec![
        crate::state::ZoneEntry { zone_id: 1, num_players: 2, max_players: 15 },
        crate::state::ZoneEntry { zone_id: 2, num_players: 0, max_players: 15 }, // boss zone!
        crate::state::ZoneEntry { zone_id: 3, num_players: 1, max_players: 15 },
    ];
    assert_eq!(crate::bot::daily_db::pick_alternate_daily_zone(1, &zones, |z| z == 2), 3);
    assert_eq!(crate::bot::daily_db::pick_alternate_daily_zone(1, &[], |z| z == 2), 3);
    assert!(crate::bot::combat_helper::is_tdlt_blink_paused_pure(2, 10_000, 15_000));
    assert!(!crate::bot::combat_helper::is_tdlt_blink_paused_pure(2, 10_000, 20_000));
    assert!(crate::bot::combat_helper::is_tdlt_blink_paused_pure(6, 10_000, 40_000));
    assert!(!crate::bot::combat_helper::is_tdlt_blink_paused_pure(6, 10_000, 60_000));
    // 5. Pass 9: Never burn clan-creation 10k gold on Magic Tree Lv2 while awaiting auto_create_* clan
    assert!(crate::bot::survival::should_upgrade_pea_lv2(true, 1, false, 5_000, 1_000, 0, false));
    assert!(!crate::bot::survival::should_upgrade_pea_lv2(true, 1, false, 9_999, 1_000, 0, true));
    assert!(crate::bot::survival::should_upgrade_pea_lv2(true, 1, false, 15_000, 1_000, 0, true));

    // 6. Pass 10: Super-mob skip (<15k HP), low-HP 60% floor (420 HP), unblacklisted zone fallback,
    //    2-consecutive-zone-death blacklist (Map 30 K0), and clan-bean zero-progress dedup!
    assert!(crate::bot::combat_helper::should_skip_super_mob(1, 420));
    assert!(!crate::bot::combat_helper::should_skip_super_mob(0, 420));
    assert!(!crate::bot::combat_helper::should_skip_super_mob(1, 20_000));
    assert_eq!(crate::bot::combat_helper::effective_low_hp_threshold_pct(30, 420), 60);
    assert_eq!(crate::bot::combat_helper::effective_low_hp_threshold_pct(30, 5_000), 30);
    assert_eq!(crate::bot::combat_helper::pick_fallback_unblacklisted_zone(2, |z| z == 3 || z == 4), 5);

    let mut zsurv = crate::bot::survival::SurvivalEngine::default();
    assert!(zsurv.record_zone_death_and_check_blacklist(30, 0, 23, 10_000).is_none());
    assert!(!zsurv.is_zone_blacklisted(30, 0, 15_000));
    assert!(zsurv.record_zone_death_and_check_blacklist(30, 0, 23, 45_000).is_some());
    assert!(zsurv.is_zone_blacklisted(30, 0, 50_000));
    assert!(zsurv.record_zone_death_and_check_blacklist(23, 0, 23, 60_000).is_none()); // home map never blacklisted
    assert!(zsurv.record_zone_death_and_check_blacklist(46, 0, 23, 65_000).is_none()); // quest boss map never blacklisted

    // Clan-bean zero-progress dedup: 2nd tick after 25s with unchanged recieve=0 MUST NOT re-send donate!
    let mut cb = crate::bot::clan_bean::ClanBeanEngine::default();
    let mut cbst = SessionState::default();
    cbst.char_id = 100;
    cbst.clan_id = 1;
    cbst.hp = 500;
    cbst.clan_bean_requests.push(crate::state::ClanBeanRequest {
        id: 777, player_id: 200, player_name: "mate".into(), recieve: 0, max_cap: 5,
    });
    let mut cbprof = FarmProfile::default();
    cbprof.auto_ask_clan_bean = false;
    cbprof.auto_donate_clan_bean = true;
    let world = test_world();
    let (mut cb_out, mut cb_ev) = (Vec::new(), Vec::new());
    cb.tick(&cbst, &cbprof, &world, 10_000, &mut cb_out, &mut cb_ev);
    assert_eq!(cb_out.len(), 1, "first donate attempt sends once");
    cb_out.clear();
    cb.tick(&cbst, &cbprof, &world, 40_000, &mut cb_out, &mut cb_ev);
    assert!(cb_out.is_empty(), "unchanged recieve=0 after 30s must NOT spam 5 identical donate attempts");

    // 7. Pass 11: Emergency survival gear rescue for <1500 HP builds dying on NV#14+ while holding >= 5k gold
    assert!(crate::bot::shop_gear::should_trigger_survival_gear_rescue(true, 15, 420, 30_000, 1, 50_000, 0));
    assert!(!crate::bot::shop_gear::should_trigger_survival_gear_rescue(true, 15, 420, 30_000, 0, 50_000, 0)); // not dying
    assert!(!crate::bot::shop_gear::should_trigger_survival_gear_rescue(true, 15, 2_500, 30_000, 1, 50_000, 0)); // already tanky
    assert!(!crate::bot::shop_gear::should_trigger_survival_gear_rescue(true, 13, 420, 30_000, 1, 50_000, 0)); // pre-NV#14
    assert!(!crate::bot::shop_gear::should_trigger_survival_gear_rescue(true, 15, 420, 4_999, 1, 50_000, 0)); // insufficient gold
    assert!(!crate::bot::shop_gear::should_trigger_survival_gear_rescue(false, 15, 420, 30_000, 1, 50_000, 0)); // disabled

    // 8. Pass 12: Safe-distance kite before Xayda TTNL so melee mobs (Bulon/Ukulele) cannot interrupt charge!
    assert_eq!(crate::bot::combat_helper::pick_safe_ttnl_spot(500, 1200, &[520, 650, 800]), Some(84));
    assert_eq!(crate::bot::combat_helper::pick_safe_ttnl_spot(84, 1200, &[520, 650, 800]), None); // already > 180px safe

    // 9. Pass 14: Passive TĐLT TN tick MUST NOT reset NoExp watchdog; ghost-item blacklist escalates 30s -> 120s -> 600s;
    //    and Wild Boss (Broly) MUST kite + request zone evacuation even when pinned!
    let mut ce = crate::bot::combat::CombatEngine::default();
    let mut est = SessionState::default();
    est.power = 2_600_000;
    est.potential = 1_000;
    ce.track_exp_progress(&est, 10_000);
    est.potential = 2_500; // passive TĐLT TN only (SM unchanged!)
    ce.track_exp_progress(&est, 70_000);
    assert_eq!(ce.last_exp_sec(70_000), 60, "passive TN must NOT reset NoExp watchdog");
    est.power = 2_600_500; // real combat SM gain
    ce.track_exp_progress(&est, 72_000);
    assert_eq!(ce.last_exp_sec(72_000), 0, "real SM gain resets NoExp watchdog");

    let mut lp = LootPickState::default();
    let mut lst = SessionState::default();
    lst.cx = 300; lst.cy = 312;
    let ghost = ItemMapState { item_map_id: 99, template_id: 190, x: 300, y: 312, player_id: -1 };
    lst.items.push(ghost.clone());
    let mut lout = Vec::new();
    let gkey = crate::bot::loot_pick::make_loot_key(&ghost);
    for cycle in 0..3i64 {
        let base = 10_000 + cycle * 200_000;
        for t in 0..4i64 {
            let _ = lp.step_pick_item(&mut lst, &ghost, base + t * 1_000, false, false, 108, 200, 300, 4, 12_000, &mut lout);
        }
        let until = lp.skip_until.get(&gkey).copied().unwrap_or(0);
        let dur = until - (base + 3_000);
        if cycle == 0 { assert!(dur >= 30_000, "strike 1 >= 30s, got {}", dur); }
        if cycle == 1 { assert!(dur >= 120_000, "strike 2 >= 120s, got {}", dur); }
        if cycle == 2 { assert!(dur >= 600_000, "strike 3 >= 600s, got {}", dur); }
    }

    let mut bsurv = crate::bot::survival::SurvivalEngine::default();
    let mut bst = SessionState::default();
    bst.map_id = 37; bst.zone_id = 13; bst.cx = 500; bst.cy = 360; bst.task.task_id = 15; bst.char_id = 50;
    bst.others.push(crate::state::OtherCharState { char_id: -999, clan_id: -1, name: "Broly 3".into(), gender: 2, type_pk: 5, c_flag: 0, hp: 500_000, max_hp: 500_000, x: 540, y: 360, is_die: false });
    let nav = crate::world::xmap::Navigator::default();
    let mut bout = Vec::new();
    let dodge = bsurv.handle_wild_boss_dodge(&mut bst, &nav, true, 20_000, &mut bout);
    assert!(matches!(dodge, Some((_, true))), "Broly in pinned zone MUST still kite and evacuate!");

    // 10. Pass 15: cmd=-11 (NPC_ATTACK_ME) never drops st.hp below 1 without cmd=-17 (ME_DIE) so Bùa Bất tử never false-dies!
    let mut imm = SessionState::default();
    imm.hp = 120; imm.hp_max = 2700; imm.is_die = false;
    let mut d11 = vec![0u8];
    d11.extend_from_slice(&500i64.to_be_bytes());
    let _ = handle_packet(&Packet { cmd: -11, data: d11 }, &mut imm, &world, 10_000);
    assert_eq!(imm.hp, 1, "cmd=-11 must clamp HP to 1 (Bùa Bất tử survival until ME_DIE -17)");
    assert!(!imm.is_die);
}

#[test]
fn architecture_invariant_no_client_mob_is_die_mutation_in_bot_modules() {
    let bot_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join("bot");
    for entry in std::fs::read_dir(&bot_dir).expect("read src/bot") {
        let p = entry.expect("dir entry").path();
        let Some(fname) = p.file_name().and_then(|s| s.to_str()) else { continue };
        if !fname.ends_with(".rs") || fname.ends_with("_tests.rs") {
            continue;
        }
        let body = std::fs::read_to_string(&p).expect("read bot rs");
        for (idx, line) in body.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.starts_with("//") || trimmed.starts_with('#') {
                continue;
            }
            // Only proto/rx*.rs may ever set mob.is_die = true!
            assert!(
                !trimmed.contains(".is_die = true") || trimmed.starts_with("st.is_die"),
                "Law 14 VIOLATION: {}:{} mutates mob/char is_die outside proto/rx*.rs: {}",
                fname,
                idx + 1,
                trimmed
            );
        }
    }
}
