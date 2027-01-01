use std::collections::{HashMap, HashSet};
use crate::model::{AppSettings, FarmProfile, ServerConfig, TimeWindow};

pub fn default_official_servers() -> Vec<ServerConfig> {
    let rows = [
        ("sv1", "Vũ trụ 1", "dragon1.teamobi.com", 14445),
        ("sv2", "Vũ trụ 2", "dragon2.teamobi.com", 14445),
        ("sv3", "Vũ trụ 3", "dragon3.teamobi.com", 14445),
        ("sv4", "Vũ trụ 4", "dragon4.teamobi.com", 14445),
        ("sv5", "Vũ trụ 5", "dragon5.teamobi.com", 14445),
        ("sv6", "Vũ trụ 6", "dragon6.teamobi.com", 14445),
        ("sv7", "Vũ trụ 7", "dragon7.teamobi.com", 14445),
        ("sv8", "Vũ trụ 8", "dragon10.teamobi.com", 14446),
        ("sv9", "Vũ trụ 9", "dragon10.teamobi.com", 14447),
        ("sv10", "Vũ trụ 10", "dragon10.teamobi.com", 14445),
        ("sv11", "Vũ trụ 11", "dragon11.teamobi.com", 14445),
        ("sv12", "Vũ trụ 12", "dragon12.teamobi.com", 14445),
        ("sv13", "Vũ trụ 13", "dragon13.teamobi.com", 14446),
        ("sv14", "Vũ trụ 14", "dragon14.teamobi.com", 18001),
        ("sv15", "Vũ trụ 15", "dragon15.teamobi.com", 14445),
        ("super1", "Super 1", "dragon11.teamobi.com", 14446),
        ("super2", "Super 2", "dragonsuper.teamobi.com", 17001),
        ("super3", "Super 3", "dragonsuper3.teamobi.com", 17001),
        ("vip2", "VIP 2", "dragon11.teamobi.com", 18001),
        ("u1", "Universe 1", "dragon.indonaga.com", 14445),
        ("naga", "Naga", "dragon.indonaga.com", 14446),
    ];
    rows.iter()
        .map(|&(id, name, host, port)| ServerConfig {
            id: id.into(),
            name: name.into(),
            host: host.into(),
            port,
        })
        .collect()
}

pub fn sync_official_servers(servers: &mut Vec<ServerConfig>) -> bool {
    let official = default_official_servers();
    let by_id: HashMap<&str, &ServerConfig> = official.iter().map(|s| (s.id.as_str(), s)).collect();
    let legacy_broken = [
        ("sv8", "dragon8.teamobi.com", 14445),
        ("sv9", "dragon9.teamobi.com", 14445),
        ("sv13", "dragon13.teamobi.com", 14445),
        ("sv14", "dragon14.teamobi.com", 14445),
        ("super1", "super1.teamobi.com", 14445),
        ("super2", "super2.teamobi.com", 14445),
    ];
    let mut dirty = false;
    let mut existing = HashSet::new();
    for s in servers.iter_mut() {
        existing.insert(s.id.clone());
        for &(id, old_host, old_port) in &legacy_broken {
            if s.id == id && s.host.eq_ignore_ascii_case(old_host) && s.port == old_port {
                if let Some(off) = by_id.get(id) {
                    s.host = off.host.clone();
                    s.port = off.port;
                    dirty = true;
                }
            }
        }
    }
    for off in official {
        if !existing.contains(&off.id) {
            servers.push(off);
            dirty = true;
        }
    }
    dirty
}

pub fn default_farm_profiles() -> Vec<FarmProfile> {
    vec![FarmProfile {
        id: "prof_moc2_clan".into(),
        name: "Mốc 3 · Hết NV #16 (Tự Nạp Win DT)".into(),
        description: "Cày từ acc trắng tới xong NV #16 (Thách Đấu 10 người) rồi tự nạp sang Tab Win DT".into(),
        farm_mode: "sp_tdlt".into(),
        milestone_mode: "moc_3_map12k".into(),
        target_power: 0,
        target_task_id: 17,
        do_main_quest: true,
        dynamic_power_map: true,
        on_milestone_done: "stop_rotate".into(),
        preferred_gender: -1,
        char_name_prefix: String::new(),
        auto_equip_gear: true,
        auto_harvest_pea: true,
        auto_upgrade_punch_lv2: true,
        auto_upgrade_pea_lv2: true,
        pea_upgrade_target_level: 2,
        auto_join_clan: true,
        target_clan_name: String::new(),
        max_clones_per_clan: 9,
        profile_clan_mode: "auto_create_daily".into(),
        auto_daily_quest: true,
        auto_claim_bo_mong_gems: true,
        daily_level: 0,
        daily_do_mob: true,
        daily_do_gold: false,
        daily_do_kill: true,
        daily_do_thief: false,
        daily_gold_target: 0,
        challenge_quest_mode: String::new(),
        challenge_helper_accounts: Vec::new(),
        farm_map_id: 38,
        post_quest_map_id: 0,
        farm_zone_id: 13,
        group_farm_enabled: true,
        group_by_clan: true,
        clan_farm_spots: Vec::new(),
        group_quest_mode: "quest_first".into(),
        group_farm_target_power_enabled: false,
        group_farm_target_power: 0,
        auto_satellite: true,
        satellite_item_id: 343,
        satellite_target_count: 3,
        default_map_td: 2,
        default_map_nm: 9,
        default_map_xd: 16,
        zone_strategy: "fixed".into(),
        fixed_zone_id: 13,
        max_players_zone: 1,
        no_exp_switch_sec: 35,
        no_exp_restart_sec: 95,
        auto_buy_tdlt: true,
        tdlt_item_id: 521,
        tdlt_min_minutes: 60,
        auto_buy_lucky: false,
        lucky_grass_qty: 0,
        auto_buy_ticket: false,
        auto_buy_goldbar: false,
        auto_get_title: false,
        pet_wiggle: false,
        min_gem_keep: 0,
        auto_buy_charm: true,
        charm_duration: "1h".into(),
        charm_ids: vec![214, 218],
        auto_bean_hp: 30,
        auto_bean_mp: 20,
        auto_purple_grape: 10,
        auto_ask_clan_bean: true,
        auto_donate_clan_bean: true,
        auto_flag_type: 8,
        auto_up_potential: true,
        potential_mode: "stage3_auto".into(),
        target_hp: 10_000,
        target_ki: 1_000,
        target_sd: 300,
        keep_all_skh: true,
        keep_skh_sets: vec![
            "Songoku", "Kirin", "Thiên Xin Hăng", "Thần Vũ Trụ Kaio",
            "Ốc Tiêu", "Pikkoro Daimao", "Picolo", "Nail Chiến Binh Namếc",
            "Kakarot", "Cadic M", "Cadic", "Nappa", "Gohan", "Thần Hủy Diệt Champa",
        ].into_iter().map(String::from).collect(),
        min_keep_stars: 3,
        auto_store_house: true,
        on_box_full: "keep_farming".into(),
        auto_sell_trash: true,
        auto_shop_gear_enabled: false,
        auto_shop_gear_milestones: Vec::new(),
        auto_shop_gear_min_power: 0,
        auto_shop_gear_max_power: 0,
        auto_shop_gear_slot_order: Vec::new(),
        auto_drop_items: false,
        drop_speed_ms: 1000,
        pick_all: false,
        pick_item_ids: vec![73, 74, 77, 78, 85, 190, 861],
        sell_item_ids: Vec::new(),
        drop_item_ids: Vec::new(),
        game_speed: 3.0,
        char_speed: 7,
        target_fps: 30,
        black_screen_vps: false,
        show_mob_graphics: true,
        show_char_graphics: true,
        fast_attack_no_anim: true,
        attack_skill_mode: "slots".into(),
        attack_skill_slots: vec![1, 3],
        attack_skill_ids: vec![0, 2, 17, 4, 8],
        auto_use_punch_book: false,
        auto_use_blast_book: false,
        auto_skill3: true,
        skill3_hp_ki_pct: 30,
        nm_heal_team: true,
        nm_heal_team_pct: 55,
        auto_learn_skills: false,
        learn_skill_mode: "excess_tn".into(),
        learn_skill_plan: Vec::new(),
        tele_to_mob_tdlt: false,
        freeze_mobs: true,
        horizontal_inventory: false,
        headless_mode: false,
        ..Default::default()
    }]
}

pub fn migrate_loaded_profile(p: &mut FarmProfile) -> bool {
    let mut dirty = false;
    if p.milestone_mode.is_empty() {
        p.milestone_mode = "moc_1_karin".into();
        p.target_power = 340_000;
        p.target_task_id = 10;
        p.do_main_quest = true;
        p.dynamic_power_map = true;
        p.on_milestone_done = "stop_rotate".into();
        dirty = true;
    }
    if p.attack_skill_mode.is_empty() {
        p.attack_skill_mode = "auto_all".into();
        if p.attack_skill_slots.is_empty() {
            p.attack_skill_slots = vec![1];
        }
        dirty = true;
    }
    if p.attack_skill_ids.is_empty() {
        p.attack_skill_ids = vec![0, 2, 4, 17];
        dirty = true;
    }
    if p.charm_duration.is_empty() {
        p.charm_duration = "1h".into();
        dirty = true;
    }
    if p.skill3_hp_ki_pct <= 0 {
        p.skill3_hp_ki_pct = 30;
        p.auto_skill3 = true;
        dirty = true;
    }
    if p.group_quest_mode != "farm_first_sync" && p.group_quest_mode != "quest_first" {
        p.group_quest_mode = "quest_first".into();
        dirty = true;
    }
    if p.satellite_item_id == 0 && p.drop_speed_ms == 0 {
        p.farm_map_id = -1;
        p.farm_zone_id = -1;
        p.satellite_item_id = 343;
        p.satellite_target_count = 3;
        p.drop_speed_ms = 1000;
        p.auto_donate_clan_bean = true;
        dirty = true;
    }
    if matches!(
        p.id.as_str(),
        "prof_moc1_karin" | "prof_moc2_clan" | "prof_moc3_1m5" | "prof_vps_headless"
    ) && !p.auto_buy_tdlt
        && p.tdlt_min_minutes == 0
    {
        p.auto_buy_tdlt = true;
        p.tdlt_item_id = 521;
        p.tdlt_min_minutes = if p.id == "prof_moc3_1m5" { 120 } else { 60 };
        p.min_gem_keep = 0;
        dirty = true;
    }
    if p.pea_upgrade_target_level == 0 && p.auto_upgrade_pea_lv2 {
        p.pea_upgrade_target_level = 2;
        dirty = true;
    }
    dirty
}

pub fn normalize_profile(p: &mut FarmProfile) {
    if p.pea_upgrade_target_level < 2 {
        if p.pea_upgrade_target_level == 0 && p.auto_upgrade_pea_lv2 {
            p.pea_upgrade_target_level = 2;
        } else {
            p.pea_upgrade_target_level = 0;
        }
    } else if p.pea_upgrade_target_level > 10 {
        p.pea_upgrade_target_level = 10;
    }
    p.auto_upgrade_pea_lv2 = p.pea_upgrade_target_level >= 2;
    if p.charm_duration.is_empty() {
        p.charm_duration = "1h".into();
    }
    if p.attack_skill_mode.is_empty() {
        p.attack_skill_mode = "auto_all".into();
    }
    if p.attack_skill_slots.is_empty() {
        p.attack_skill_slots = vec![1];
    }
    if p.skill3_hp_ki_pct < 10 || p.skill3_hp_ki_pct > 95 {
        p.skill3_hp_ki_pct = 30;
    }
    if p.farm_map_id < -1 {
        p.farm_map_id = -1;
    }
    if p.farm_zone_id < -1 {
        p.farm_zone_id = -1;
    }
    if p.group_quest_mode != "farm_first_sync" {
        p.group_quest_mode = "quest_first".into();
    }
    if p.group_farm_target_power < 0 {
        p.group_farm_target_power = 0;
    }
    if !matches!(p.satellite_item_id, 342 | 343 | 344 | 345) {
        p.satellite_item_id = 343;
    }
    if p.satellite_target_count < 1 || p.satellite_target_count > 3 {
        p.satellite_target_count = 3;
    }
    if p.drop_speed_ms < 300 || p.drop_speed_ms > 60_000 {
        p.drop_speed_ms = 1000;
    }
    if p.auto_shop_gear_min_power < 0 {
        p.auto_shop_gear_min_power = 0;
    }
    if p.auto_shop_gear_max_power < 0 {
        p.auto_shop_gear_max_power = 0;
    }
    if p.auto_shop_gear_max_power > 0 && p.auto_shop_gear_min_power > p.auto_shop_gear_max_power {
        std::mem::swap(&mut p.auto_shop_gear_min_power, &mut p.auto_shop_gear_max_power);
    }
    let mut ms: Vec<i64> = p.auto_shop_gear_milestones.iter().copied().filter(|&v| v > 0).collect();
    ms.sort_unstable();
    ms.dedup();
    p.auto_shop_gear_milestones = ms;

    let mut seen_slots = HashSet::new();
    let mut clean_slots = Vec::new();
    for &s in &p.auto_shop_gear_slot_order {
        if (0..=4).contains(&s) && seen_slots.insert(s) {
            clean_slots.push(s);
        }
    }
    p.auto_shop_gear_slot_order = clean_slots;

    if p.game_speed < 1.0 {
        p.game_speed = 1.0;
    } else if p.game_speed > 4.0 {
        p.game_speed = 4.0;
    }
    if p.target_fps < 6 {
        p.target_fps = 12;
    }
}

pub fn default_schedule_windows() -> Vec<TimeWindow> {
    vec![
        TimeWindow { start: "04:30".into(), end: "12:30".into() },
        TimeWindow { start: "16:30".into(), end: "00:30".into() },
    ]
}

pub fn default_app_settings() -> AppSettings {
    AppSettings {
        socket_port: 20278,
        ui_port: 20279,
        game_exe_path: r"game\nro-swarm.exe".into(),
        max_tabs: 5,
        window_width: 380,
        window_height: 240,
        auto_arrange_grid: true,
        login_delay_min_ms: 2000,
        login_delay_max_ms: 4000,
        max_acc_per_proxy: 2,
        auto_rotate_proxy: true,
        startup_timeout_sec: 45,
        max_restarts_10min: 5,
        max_tab_ram_mb: 380,
        schedule_enabled: false,
        schedule_windows: default_schedule_windows(),
        maintenance_enabled: false,
        maintenance_start: "03:30".into(),
        maintenance_end: "04:00".into(),
        maint_exit_before_min: 5,
        maint_relogin_after_min: 30,
        maint_auto_probe_relogin: true,
        maint_login_on_maint: true,
        maint_notify_telegram: true,
        telegram_enabled: false,
        telegram_bot_token: String::new(),
        telegram_chat_id: String::new(),
        notify_on_milestone: true,
        notify_on_skh: true,
        notify_on_full_set: true,
        notify_on_box_full: true,
        notify_on_low_gem: true,
        notify_on_proxy_die: true,
        privacy_mode: false,
        captcha_auto_solve: true,
        captcha_url: String::new(),
        captcha_api_key: String::new(),
        accessories: Default::default(),
    }
}

pub fn normalize_settings(cfg: &mut AppSettings) {
    if cfg.socket_port <= 0 || cfg.socket_port > 65535 {
        cfg.socket_port = 20278;
    }
    if cfg.ui_port <= 0 || cfg.ui_port > 65535 {
        cfg.ui_port = 20279;
    }
    if cfg.max_tabs <= 0 {
        cfg.max_tabs = 5;
    } else if cfg.max_tabs > 2000 {
        cfg.max_tabs = 2000;
    }
    if cfg.max_tab_ram_mb < 0 {
        cfg.max_tab_ram_mb = 0;
    }
    if cfg.window_width <= 0 {
        cfg.window_width = 380;
    } else {
        cfg.window_width = cfg.window_width.clamp(160, 1280);
    }
    if cfg.window_height <= 0 {
        cfg.window_height = 240;
    } else {
        cfg.window_height = cfg.window_height.clamp(120, 768);
    }
    if cfg.maint_exit_before_min <= 0 {
        cfg.maint_exit_before_min = 5;
    } else {
        cfg.maint_exit_before_min = cfg.maint_exit_before_min.clamp(1, 60);
    }
    if cfg.maint_relogin_after_min < 0 {
        cfg.maint_relogin_after_min = 30;
    } else if cfg.maint_relogin_after_min > 240 {
        cfg.maint_relogin_after_min = 240;
    }
    cfg.accessories.normalize();
}
