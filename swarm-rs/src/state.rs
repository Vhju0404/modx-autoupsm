use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use crate::world::shared::MapGrid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenPhase {
    Connecting,
    Handshake,
    LoggingIn,
    SyncingStatic,
    RegisterKyc,
    CreateChar,
    ChooseChar,
    InWorld,
}

#[derive(Clone, Debug)]
pub struct Waypoint {
    pub min_x: i16,
    pub min_y: i16,
    pub max_x: i16,
    pub max_y: i16,
    pub is_enter: bool,
    pub is_offline: bool,
    pub name: String,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct MobState {
    pub mob_id: u8,
    pub template_id: i16,
    pub hp: i64,
    pub max_hp: i64,
    pub x: i16,
    pub y: i16,
    pub x_first: i16,
    pub y_first: i16,
    pub status: i8,
    pub level_boss: i8,
    pub is_boss: bool,
    pub is_die: bool,
}

#[derive(Clone, Debug)]
pub struct NpcState {
    pub template_id: i8,
    pub status: i8,
    pub x: i16,
    pub y: i16,
}

#[derive(Clone, Debug)]
pub struct ItemMapState {
    pub item_map_id: i16,
    pub template_id: i16,
    pub x: i16,
    pub y: i16,
    pub player_id: i32,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct OtherCharState {
    pub char_id: i32,
    pub clan_id: i32,
    pub name: String,
    pub gender: i8,
    pub type_pk: i8,
    pub c_flag: i8,
    pub hp: i64,
    pub max_hp: i64,
    pub x: i16,
    pub y: i16,
    pub is_die: bool,
}

#[derive(Clone, Debug)]
pub struct ItemOption {
    pub id: i16,
    pub param: i32,
}

#[derive(Clone, Debug)]
pub struct ItemSlot {
    pub template_id: i16,
    pub quantity: i32,
    pub index_ui: i8,
    pub options: Vec<ItemOption>,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default)]
pub struct ShopItem {
    pub template_id: i16,
    pub buy_coin: i32,
    pub buy_gold: i32,
    pub buy_spec: i32,
    pub is_buy_spec: bool,
    pub power_require: i64,
    pub options: Vec<ItemOption>,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct ClanEmblem {
    pub id: i16,
    pub name: String,
    pub xu: i32,
    pub luong: i32,
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default)]
pub struct TaskState {
    pub task_id: i16,
    pub index: i8,
    pub name: String,
    pub detail: String,
    pub sub_names: Vec<String>,
    pub sub_npc_ids: Vec<i8>,
    pub sub_map_ids: Vec<i16>,
    pub sub_counts: Vec<i16>,
    pub count: i16,
}

impl TaskState {
    pub fn current_sub_name(&self) -> &str {
        if self.index >= 0 {
            self.sub_names.get(self.index as usize).map(|s| s.as_str()).unwrap_or("")
        } else {
            ""
        }
    }

    pub fn current_npc_id(&self) -> i8 {
        if self.index >= 0 {
            self.sub_npc_ids.get(self.index as usize).copied().unwrap_or(-1)
        } else {
            -1
        }
    }

    pub fn current_map_id(&self) -> i16 {
        if self.index >= 0 {
            self.sub_map_ids.get(self.index as usize).copied().unwrap_or(-1)
        } else {
            -1
        }
    }

    pub fn current_sub_count(&self) -> i16 {
        if self.index >= 0 {
            self.sub_counts.get(self.index as usize).copied().unwrap_or(-1)
        } else {
            -1
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ZoneEntry {
    pub zone_id: i8,
    pub num_players: i8,
    pub max_players: i8,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct MenuState {
    pub npc_id: i16,
    pub chat: String,
    pub options: Vec<String>,
    pub sub_options: Vec<Vec<String>>,
    pub is_magic_tree: bool,
    pub use_cmd22: bool,
}

#[derive(Clone, Debug)]
pub struct ClientInputState {
    pub title: String,
    pub fields: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct CaptchaState {
    pub png_bytes: Vec<u8>,
    pub challenge: String,
    pub seq: u64,
    pub received_at_ms: i64,
}

#[derive(Clone, Debug)]
pub struct ClanJoinRequest {
    pub id: i32,
    pub player_id: i32,
    pub player_name: String,
}

#[derive(Clone, Debug)]
pub struct ClanBeanRequest {
    pub id: i32,
    pub player_id: i32,
    pub player_name: String,
    pub recieve: i8,
    pub max_cap: i8,
}

#[derive(Clone, Debug, Default)]
pub struct CapsuleState {
    pub open: bool,
    pub maps: Vec<(String, String)>,
    pub opened_ms: i64,
}

#[derive(Clone, Debug, Default)]
pub struct TextTimerEntry {
    pub id: i8,
    pub text: String,
    pub secs: i32,
    pub updated_ms: i64,
}

#[derive(Clone, Debug, Default)]
pub struct MagicTreeState {
    pub level: i8,
    pub curr_peas: i16,
    pub max_peas: i16,
    pub x: i16,
    pub y: i16,
    pub seconds: i32,
    pub is_update: bool,
    pub present: bool,
}

/// Compact per-account runtime state (~15-35 KB live heap).
pub struct SessionState {
    pub phase: ScreenPhase,
    pub key_ready: bool,
    pub client_info_ok: bool,
    pub login_retry_after_ms: i64,
    pub pending_data: bool,
    pub pending_map: bool,
    pub pending_skill: bool,
    pub pending_item: bool,
    pub client_ok_sent: bool,

    // Pending map packet waiting for map template (`cmd=-28 sub=10`)
    pub pending_map_info_raw: Option<Vec<u8>>,
    pub pending_map_id: u16,
    pub pending_tile_id: i8,
    pub pending_bg_id: i8,
    pub pending_zone_id: i8,
    pub pending_map_name: String,
    pub pending_map_template_queue: VecDeque<u16>,

    // Character identity & stats
    pub char_id: i32,
    pub char_name: String,
    pub gender: i8,
    pub head: i16,
    pub bag_id: i16,
    pub cdir: i8,
    pub cx: i16,
    pub cy: i16,
    pub cx_send: i16,
    pub cy_send: i16,
    pub is_die: bool,
    pub type_pk: i8,
    pub c_flag: i8,
    pub can_auto_play: bool,
    pub tdlt_item_time_sec: i32,
    pub tdlt_item_time_at_ms: i64,
    pub item_times: HashMap<i16, (i32, i64)>,
    pub text_timers: HashMap<i8, TextTimerEntry>,
    pub capsule: CapsuleState,
    pub power: i64,
    pub potential: i64,
    pub hp: i64,
    pub hp_max: i64,
    pub mp: i64,
    pub mp_max: i64,
    pub hp_goc: i32,
    pub mp_goc: i32,
    pub dam_goc: i32,
    pub stamina: i16,
    pub max_stamina: i16,
    pub exp_for_one_add: i16,
    pub def_goc: i32,
    pub crit_goc: i8,
    pub xu: i64,
    pub luong: i32,
    pub luong_khoa: i32,
    pub clan_id: i32,
    pub clan_name: String,
    pub clan_info_received: bool,
    pub clan_leader_name: String,
    pub clan_curr_member: i32,
    pub clan_max_member: i32,
    pub clan_role: i8,
    pub clan_join_requests: Vec<ClanJoinRequest>,
    pub clan_bean_requests: Vec<ClanBeanRequest>,
    pub registered_user: Option<String>,
    pub hp_potion: i32,

    // Equipment, bag, box, skills
    pub skill_ids: Vec<i16>,
    pub selected_skill_tpl: i16,
    pub skill_last_use_ms: HashMap<i16, i64>,
    pub key_skill: [i8; 10],
    pub key_skill_loaded: bool,
    pub is_charge: bool,
    pub body: Vec<Option<ItemSlot>>,
    pub bag: Vec<Option<ItemSlot>>,
    pub box_items: Vec<Option<ItemSlot>>,

    // Current map
    pub map_id: u16,
    pub tile_id: i8,
    pub bg_id: i8,
    pub zone_id: i8,
    pub map_name: String,
    pub map_seq: u64,
    pub map_entered_ms: i64,
    pub map_grid: Option<Arc<MapGrid>>,
    pub tile_types: Vec<i32>,
    pub waypoints: Vec<Waypoint>,
    pub mobs: Vec<MobState>,
    pub mob_dead_at_ms: HashMap<u8, i64>,
    pub npcs: Vec<NpcState>,
    pub items: Vec<ItemMapState>,
    pub others: Vec<OtherCharState>,
    pub zones: Vec<ZoneEntry>,
    pub zones_updated_ms: i64,
    pub magic_tree: MagicTreeState,

    // Task & UI overlays
    pub task: TaskState,
    pub menu: Option<MenuState>,
    pub popup_text: Option<(i16, String)>,
    pub last_opened_npc_id: i16,
    pub shop_open: bool,
    pub shop_type: i8,
    pub shop_items: Vec<ShopItem>,
    pub clan_emblems: Vec<ClanEmblem>,
    pub other_flags: HashMap<i32, i8>,
    pub other_parts: HashMap<i32, (i16, i16, i16, i16)>,
    pub pending_sale_confirm: Option<(i8, i16)>,
    pub pending_item_confirm: Option<(i8, i8, i8, String)>,
    /// `(type_pk, player_id, xu, info)` received from server `cmd=-59`.
    pub pending_pvp_invite: Option<(i8, i32, i32, String)>,
    pub client_input: Option<ClientInputState>,
    pub captcha: Option<CaptchaState>,
    pub achievements: Vec<crate::bot::achievement::AchievementItem>,
    pub achievements_loaded: bool,
    pub captcha_seq: u64,
    pub captcha_verdict: Option<(i8, i64)>,
    pub captcha_answer_started_seq: u64,
    pub captcha_answer_sent_seq: u64,
    pub choose_chars: Vec<(i32, String)>,
    pub clan_candidates: Vec<(i32, String, i32, i32)>,

    // Diagnostics / notices
    pub last_dialog: Option<String>,
    pub last_info: Option<String>,
    pub pending_dialog_queue: Vec<String>,
    pub pending_info_queue: Vec<String>,
    pub pending_npc_texts: Vec<String>,
    pub kyc_have_name: i8,
    pub is_loading_map: bool,
    pub total_hits: u64,
    pub mobs_killed: u64,
    pub deaths: u32,
    pub gained_power_accum: i64,
    pub gained_potential_accum: i64,
    pub gained_gold_accum: i64,
    pub pick_tx: u64,
    pub pick_ok: u64,
    pub last_attack_sent_ms: i64,
    pub last_hit_confirm_ms: i64,
    pub hit_confirm_count: u64,
    pub last_attack_mob_ids: Vec<u8>,
    pub analytics: crate::bot::stats_combat::CombatAnalytics,
    pub last_exp_ms: i64,
    pub last_power_seen: i64,
    pub reset_point_count: u32,
    pub last_reset_point_ms: i64,
    pub transport_pending: bool,
    pub transport_max_time: i16,
    pub transport_sent_ms: i64,
}

impl Default for SessionState {
    fn default() -> Self {
        Self {
            phase: ScreenPhase::Connecting,
            key_ready: false,
            client_info_ok: false,
            login_retry_after_ms: 0,
            pending_data: false,
            pending_map: false,
            pending_skill: false,
            pending_item: false,
            client_ok_sent: false,
            pending_map_info_raw: None,
            pending_map_id: 0,
            pending_tile_id: 0,
            pending_bg_id: 0,
            pending_zone_id: 0,
            pending_map_name: String::new(),
            pending_map_template_queue: VecDeque::new(),
            char_id: 0,
            char_name: String::new(),
            gender: 0,
            head: -1,
            bag_id: -1,
            cdir: 1,
            cx: 0,
            cy: 0,
            cx_send: 0,
            cy_send: 0,
            is_die: false,
            type_pk: 0,
            c_flag: 0,
            can_auto_play: false,
            tdlt_item_time_sec: 0,
            tdlt_item_time_at_ms: 0,
            item_times: HashMap::new(),
            text_timers: HashMap::new(),
            capsule: CapsuleState::default(),
            power: 0,
            potential: 0,
            hp: 0,
            hp_max: 0,
            mp: 0,
            mp_max: 0,
            hp_goc: 0,
            mp_goc: 0,
            dam_goc: 0,
            stamina: 1000,
            max_stamina: 1000,
            exp_for_one_add: 0,
            def_goc: 0,
            crit_goc: 0,
            xu: 0,
            luong: 0,
            luong_khoa: 0,
            clan_id: -1,
            clan_name: String::new(),
            clan_info_received: false,
            clan_leader_name: String::new(),
            clan_curr_member: 0,
            clan_max_member: 0,
            clan_role: -1,
            clan_join_requests: Vec::new(),
            clan_bean_requests: Vec::new(),
            registered_user: None,
            hp_potion: 0,
            skill_ids: Vec::new(),
            selected_skill_tpl: -1,
            skill_last_use_ms: HashMap::new(),
            key_skill: [-1; 10],
            key_skill_loaded: false,
            is_charge: false,
            body: Vec::new(),
            bag: Vec::new(),
            box_items: Vec::new(),
            map_id: 0,
            tile_id: 0,
            bg_id: 0,
            zone_id: 0,
            map_name: String::new(),
            map_seq: 0,
            map_entered_ms: 0,
            map_grid: None,
            tile_types: Vec::new(),
            waypoints: Vec::new(),
            mobs: Vec::new(),
            mob_dead_at_ms: HashMap::new(),
            npcs: Vec::new(),
            items: Vec::new(),
            others: Vec::new(),
            zones: Vec::new(),
            zones_updated_ms: 0,
            magic_tree: MagicTreeState::default(),
            task: TaskState::default(),
            menu: None,
            popup_text: None,
            last_opened_npc_id: -1,
            shop_open: false,
            shop_type: -1,
            shop_items: Vec::new(),
            clan_emblems: Vec::new(),
            other_flags: HashMap::new(),
            other_parts: HashMap::new(),
            pending_sale_confirm: None,
            pending_item_confirm: None,
            pending_pvp_invite: None,
            client_input: None,
            captcha: None,
            achievements: Vec::new(),
            achievements_loaded: false,
            captcha_seq: 0,
            captcha_verdict: None,
            captcha_answer_started_seq: 0,
            captcha_answer_sent_seq: 0,
            choose_chars: Vec::new(),
            clan_candidates: Vec::new(),
            last_dialog: None,
            last_info: None,
            pending_dialog_queue: Vec::new(),
            pending_info_queue: Vec::new(),
            pending_npc_texts: Vec::new(),
            kyc_have_name: 0,
            is_loading_map: false,
            total_hits: 0,
            mobs_killed: 0,
            deaths: 0,
            gained_power_accum: 0,
            gained_potential_accum: 0,
            gained_gold_accum: 0,
            pick_tx: 0,
            pick_ok: 0,
            last_attack_sent_ms: 0,
            last_hit_confirm_ms: 0,
            hit_confirm_count: 0,
            last_attack_mob_ids: Vec::new(),
            analytics: crate::bot::stats_combat::CombatAnalytics::default(),
            last_exp_ms: 0,
            last_power_seen: 0,
            reset_point_count: 0,
            last_reset_point_ms: 0,
            transport_pending: false,
            transport_max_time: 0,
            transport_sent_ms: 0,
        }
    }
}

impl SessionState {
    pub fn in_world(&self) -> bool {
        self.phase == ScreenPhase::InWorld && !self.char_name.is_empty() && !self.is_loading_map
    }

    pub fn has_clan(&self) -> bool {
        self.clan_id > 0
    }

    pub fn is_training_map(&self) -> bool {
        matches!(self.map_id, 39 | 40 | 41)
    }

    pub fn is_offline_map(&self) -> bool {
        matches!(self.map_id, 21 | 22 | 23 | 39 | 40 | 41)
    }

    pub fn hp_percent(&self) -> i32 {
        if self.hp_max <= 0 {
            100
        } else {
            ((self.hp.max(0) * 100) / self.hp_max) as i32
        }
    }

    pub fn mp_percent(&self) -> i32 {
        if self.mp_max <= 0 {
            100
        } else {
            ((self.mp.max(0) * 100) / self.mp_max) as i32
        }
    }

    pub fn has_bean_in_bag(&self) -> bool {
        self.hp_potion > 0
    }

    pub fn count_beans_in_bag(&self, world: &crate::world::shared::SharedWorld) -> i32 {
        let mut total = 0i32;
        for it in self.bag.iter().flatten() {
            if it.quantity > 0 && world.item_type(it.template_id) == 6 {
                total += it.quantity;
            }
        }
        total
    }

    /// TeaMobi NRO cho đậu Bang (`cmd -54`) lấy đậu từ RƯƠNG NHÀ (`box_items`), không lấy từ hành trang.
    pub fn count_beans_in_box(&self, world: &crate::world::shared::SharedWorld) -> i32 {
        let mut total = 0i32;
        for it in self.box_items.iter().flatten() {
            if it.quantity > 0 && world.item_type(it.template_id) == 6 {
                total += it.quantity;
            }
        }
        total
    }

    /// Return the actual item template ID of the first usable Magic Bean (type 6) in bag.
    pub fn find_bean_template_id(&self, world: &crate::world::shared::SharedWorld) -> Option<i16> {
        self.bag
            .iter()
            .flatten()
            .find(|it| it.quantity > 0 && world.item_type(it.template_id) == 6)
            .map(|it| it.template_id)
    }

    pub fn free_bag_slots(&self) -> usize {
        self.bag.iter().filter(|s| s.is_none()).count()
    }

    pub fn count_other_players(&self) -> usize {
        self.others
            .iter()
            .filter(|c| c.char_id > 0 && c.char_id != self.char_id && !c.is_die)
            .count()
    }

    pub fn has_item_icon(&self, icon_id: i16, now_ms: i64) -> bool {
        let Some(&(secs, at_ms)) = self.item_times.get(&icon_id) else {
            return false;
        };
        if secs <= 0 {
            return false;
        }
        let elapsed = (now_ms - at_ms).max(0) / 1000;
        (secs as i64) > elapsed
    }

    /// TeaMobi icon `3784` (`Khiên Năng Lượng` via `cmd=-106`).
    pub fn has_energy_shield(&self, now_ms: i64) -> bool {
        self.has_item_icon(3784, now_ms)
    }

    /// Remaining Doanh Trại countdown seconds from `cmd=65` (`TextTimer`), if active.
    pub fn camp_timer_left_secs(&self, now_ms: i64) -> Option<i32> {
        let mut best: Option<i32> = None;
        for entry in self.text_timers.values() {
            let f = crate::text::fold_vi(&entry.text);
            if !(f.contains("doanhtrai") || f.contains("docnhan") || f.contains("trai")) {
                continue;
            }
            let elapsed = (now_ms - entry.updated_ms).max(0) / 1000;
            let rem = (entry.secs as i64) - elapsed;
            if rem > 0 {
                let r = rem as i32;
                best = Some(best.map(|b| b.max(r)).unwrap_or(r));
            }
        }
        best
    }
}
