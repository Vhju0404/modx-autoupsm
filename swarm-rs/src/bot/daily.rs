use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::bot::clan_create::{pick_any_attack_skill_tpl, ClanCreateEngine};
use crate::bot::combat::CombatEngine;
use crate::bot::combat_helper::is_mob_alive_for_combat;
pub use crate::bot::daily_db::try_extract_fraction;
use crate::bot::daily_db::{
    clamp_daily_pvp_attack_x, classify_quest_text, compute_daily_pvp_stand_x,
    is_daily_quest_message, is_map_accessible_for_task, pick_level_menu_option, resolve_mob_quest,
    T_GOLD, T_KILL, T_MOB, T_NONE, T_THIEF,
};
use crate::bot::fsm::BotEvent;
use crate::bot::profile::{is_clan_quest_reached, FarmProfile};
use crate::bot::quest::QuestEngine;
use crate::bot::survival::SurvivalEngine;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::text::fold_vi;
use crate::world::shared::SharedWorld;
use crate::world::xmap::{move_toward, Navigator};

pub const BO_MONG_MAP_ID: u16 = 47;
pub const BO_MONG_NPC_ID: i16 = 17;
pub const MAX_CANCEL_BURST: u32 = 5;

const G_TAKE: u8 = 0;
const G_REWARD: u8 = 1;
const G_CANCEL: u8 = 2;
const G_DETAIL: u8 = 3;

fn current_vn_day() -> u64 {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    (secs + 7 * 3600) / 86_400
}

/// Mirror of `UpSmDaily.cs`:
/// - Bò Mộng daily quests (NPC 17, map 47): auto-cancels unopened maps & disabled types (`cancel_burst = 5` fuse).
/// - Mob & Gold quests delegate combat directly to `CombatEngine::tick_combat` (unified TĐLT + AIMD engine).
/// - Kill quests coordinate Black-Flag PvP sparring targets via Go Supervisor (`daily_kill_need` / `pvp_sparring_assign`).
#[derive(Default)]
pub struct DailyEngine {
    quest_type: i32,
    quest_map: Option<u16>,
    quest_mob_tpl: Option<i16>,
    quest_mob_name: String,
    npc_goal: u8,
    cancel_burst: u32,
    backoff_until_ms: i64,
    done_day: u64,
    last_npc_act_ms: i64,
    last_attack_ms: i64,
    last_move_ms: i64,
    last_flag_ms: i64,
    last_zone_switch_ms: i64,
    no_mob_since_ms: i64,
    kill_need_sent_ms: i64,
    last_progress_ms: i64,
    pvp_entered_ms: i64,
    pvp_zero_progress_strikes: u8,
    npc_loop_since_ms: i64,
    last_menu_diag: String,
    pending_failed_reason: String,

    pub pvp_role: String, // "" | "hunter" | "target"
    pvp_map_id: i32,
    pvp_zone_id: i8,
    pvp_target_chars: HashSet<String>,
    pvp_dead_ms: i64,
    pvp_empty_since_ms: i64,
    pvp_ghost_resync: bool,
    last_pvp_victim_id: i32,
    last_pvp_victim_hp: i64,
    pvp_whiff_streak: u8,
}

impl DailyEngine {
    pub fn on_reconnect(&mut self) {
        self.npc_loop_since_ms = 0;
        self.no_mob_since_ms = 0;
        self.pvp_dead_ms = 0;
        self.pvp_empty_since_ms = 0;
        self.pvp_ghost_resync = false;
        self.pvp_whiff_streak = 0;
        self.last_pvp_victim_id = 0;
        self.last_pvp_victim_hp = 0;
    }

    pub fn is_sparring_target(&self) -> bool {
        self.pvp_role == "target"
    }

    pub fn is_pvp_active(&self) -> bool {
        self.pvp_role == "hunter" || self.pvp_role == "target"
    }

    #[cfg(test)]
    pub fn is_done_today(&self) -> bool {
        self.done_day == current_vn_day()
    }

    pub fn apply_pvp_sparring(&mut self, role: &str, map_id: i32, zone_id: i8, targets: Vec<String>) {
        self.pvp_role = role.trim().to_ascii_lowercase();
        self.pvp_map_id = map_id;
        self.pvp_zone_id = zone_id;
        self.pvp_target_chars.clear();
        for t in targets {
            let norm = crate::bot::challenge::clean_char_name(&t).to_lowercase();
            if !norm.is_empty() {
                self.pvp_target_chars.insert(norm);
            }
        }
        self.pvp_dead_ms = 0;
        self.pvp_entered_ms = 0;
        self.pvp_empty_since_ms = 0;
        self.pvp_ghost_resync = false;
    }

    pub fn clear_pvp_sparring(&mut self) {
        self.pvp_role.clear();
        self.pvp_map_id = -1;
        self.pvp_zone_id = -1;
        self.pvp_target_chars.clear();
        self.pvp_dead_ms = 0;
        self.pvp_entered_ms = 0;
        self.pvp_empty_since_ms = 0;
        self.pvp_ghost_resync = false;
    }

    pub fn on_server_notice(
        &mut self,
        text: &str,
        map_id: u16,
        now_ms: i64,
        events: &mut Vec<BotEvent>,
    ) {
        if text.trim().is_empty() {
            return;
        }
        let f = fold_vi(text);

        if f.contains("haygiuptatieudiethan") || (f.contains("giupta") && f.contains("tieudiethan")) {
            self.backoff_until_ms = now_ms + 120_000;
            self.quest_type = T_NONE;
            return;
        }

        if ["hetnhiemvu", "dahetluot", "sonhiemvuconlai0", "nomorequest", "outofquest", "noquestleft", "comebacktomorrow", "misihabis", "kembalibesok", "habishariini"].iter().any(|k| f.contains(k))
            || (f.contains("conlai0") && f.contains("nhiemvu"))
            || (f.contains("quaylai") && f.contains("ngaymai"))
            || (f.contains("homnay") && f.contains("het") && f.contains("nhiemvu"))
        {
            self.done_day = current_vn_day();
            self.quest_type = T_NONE;
            self.pending_failed_reason = "exhausted".into();
            events.push(BotEvent::QuestInfo("Bò Mộng: đã hết lượt nhiệm vụ hôm nay".into()));
            return;
        }
        if ["hoanthanhnhiemvu", "questcompleted", "missioncompleted", "misiselesai"].iter().any(|k| f.contains(k))
            || (["bomong", "bora"].iter().any(|k| f.contains(k)) && ["nhanthuong", "reward", "hadiah"].iter().any(|k| f.contains(k)))
            || (["nhiemvuhangngay", "dailyquest", "misiharian"].iter().any(|k| f.contains(k)) && ["hoanthanh", "complete", "finish", "selesai"].iter().any(|k| f.contains(k)))
        { self.npc_goal = G_REWARD; return; }

        let is_gold_or_reward = ["vang", "thuong", "ngoc", "hongngoc", "gold", "gem", "reward", "emas", "hadiah"].iter().any(|k| f.contains(k));
        let not_other_item = !["tudongluyentap", "autotrain", "ngocrong", "dragonball", "bolanaga", "bua", "charm", "jimat", "trithuong", "rescure", "dahoc", "learnt"].iter().any(|k| f.contains(k));
        let reward_by_congrats = (self.quest_type != T_NONE || self.npc_goal == G_REWARD || map_id == BO_MONG_MAP_ID)
            && ["chucmung", "congrat", "selamat"].iter().any(|k| f.contains(k))
            && not_other_item
            && (is_gold_or_reward || ["hoanthanh", "complete", "selesai"].iter().any(|k| f.contains(k)));
        let reward_at_bomong = (map_id == BO_MONG_MAP_ID || self.npc_goal == G_REWARD)
            && crate::bot::i18n::is_received_gift_text(&f) && is_gold_or_reward && not_other_item;
        if reward_by_congrats || reward_at_bomong {
            self.quest_type = T_NONE; self.npc_goal = G_TAKE; self.cancel_burst = 0; self.pvp_zero_progress_strikes = 0;
            events.push(BotEvent::QuestInfo(format!("Bò Mộng nhận thưởng: {}", text)));
            return;
        }
        if ["khongconhiemvu", "chuaconhiemvu", "noquest", "havenoquest", "tidakadamisi", "tidakpunyamisi", "belumadamisi"].iter().any(|k| f.contains(k)) {
            self.quest_type = T_NONE; self.npc_goal = G_TAKE; self.pvp_zero_progress_strikes = 0;
            return;
        }
        if ["dahuy", "cancelled", "canceled", "dibatalkan"].iter().any(|k| f.contains(k))
            && ["nhiemvu", "quest", "mission", "misi"].iter().any(|k| f.contains(k))
        {
            self.quest_type = T_NONE; self.npc_goal = G_TAKE; self.pvp_zero_progress_strikes = 0;
            self.cancel_burst += 1;
            if self.cancel_burst >= MAX_CANCEL_BURST {
                self.backoff_until_ms = now_ms + 600_000; self.cancel_burst = 0; self.pending_failed_reason = "backoff".into();
                events.push(BotEvent::QuestInfo("Bò Mộng: hủy 5 NV liên tiếp (map khóa/loại tắt) -> tạm nghỉ 10p để cày mở map".into()));
            }
            return;
        }
        if self.quest_type == T_MOB && crate::bot::i18n::is_locked_map_notice(&f) {
            self.npc_goal = G_CANCEL;
            events.push(BotEvent::QuestInfo(format!("Bò Mộng: Map {:?} chưa mở -> quay lại hủy NV", self.quest_map)));
            return;
        }
        let daily_relevant = is_daily_quest_message(&f)
            || (self.quest_type != T_NONE
                && (["nhiemvu", "tieudiet", "nhat", "vang", "nguoichoi", "quest", "kill", "defeat", "pick", "gold", "player", "misi", "habisi", "kalahkan", "emas", "pemain"].iter().any(|k| f.contains(k))
                    || (!self.quest_mob_name.is_empty() && f.contains(&self.quest_mob_name))));
        if daily_relevant {
            if let Some((done, total)) = try_extract_fraction(text) {
                if total > 0 {
                    if done > 0 { self.last_progress_ms = now_ms; }
                    if done >= total { self.npc_goal = G_REWARD; return; }
                }
            }
        }
        if map_id == BO_MONG_MAP_ID || is_daily_quest_message(&f) {
            if ["bandanglamnhiemvu", "alreadyhavequest", "onquest", "sedangmenjalankanmisi"].iter().any(|k| f.contains(k)) && self.quest_type == T_NONE {
                self.npc_goal = G_DETAIL;
            }
            if is_daily_quest_message(&f) {
                let cls = classify_quest_text(text);
                if cls != T_NONE {
                    let changed = cls != self.quest_type;
                    self.quest_type = cls;
                    self.quest_map = None;
                    self.quest_mob_tpl = None;
                    self.quest_mob_name.clear();
                    if cls == T_MOB {
                        if let Some((m, tpl, mn)) = resolve_mob_quest(text) {
                            self.quest_map = Some(m);
                            self.quest_mob_tpl = Some(tpl);
                            self.quest_mob_name = mn.to_string();
                        }
                    }
                    if changed {
                        self.last_progress_ms = now_ms;
                        self.pvp_zero_progress_strikes = 0;
                        let msg = match cls {
                            T_MOB => format!("Bò Mộng giao NV đánh {} (Map {})", self.quest_mob_name, self.quest_map.unwrap_or(0)),
                            T_KILL => "Bò Mộng giao NV Đánh người".into(),
                            T_GOLD => "Bò Mộng giao NV Nhặt vàng".into(),
                            _ => "Bò Mộng giao NV mới".into(),
                        };
                        events.push(BotEvent::QuestInfo(msg));
                    }
                    if self.npc_goal == G_DETAIL {
                        self.npc_goal = G_TAKE;
                    }
                }
            }
        }
    }

    pub fn tick_sparring_target(
        &mut self,
        st: &mut SessionState,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> Option<String> {
        if self.pvp_role != "target" {
            return None;
        }
        if st.is_die || st.hp <= 0 {
            if self.pvp_dead_ms == 0 {
                self.pvp_dead_ms = now_ms;
            }
            if now_ms - self.pvp_dead_ms >= 1_200 {
                self.pvp_dead_ms = now_ms;
                out.push(tx::return_town_from_dead());
            }
            return Some("Bạn đấu cờ đen: đã bị hạ -> về nhà chạy ra lại...".into());
        }
        self.pvp_dead_ms = 0;

        if self.pvp_map_id >= 0 && st.map_id != self.pvp_map_id as u16 {
            nav.goto(self.pvp_map_id as u16, st.map_id);
            return Some(format!("Bạn đấu cờ đen: chạy tới Map {}...", self.pvp_map_id));
        }
        if self.pvp_zone_id >= 0 && st.zone_id != self.pvp_zone_id {
            if !crate::bot::challenge::should_wait_challenge_zone_settle(now_ms, st.map_entered_ms)
                && now_ms - self.last_zone_switch_ms >= 3_000
            {
                self.last_zone_switch_ms = now_ms;
                out.push(tx::request_change_zone(self.pvp_zone_id));
            }
            return Some(format!("Bạn đấu cờ đen: sang khu K{}...", self.pvp_zone_id));
        }
        if st.c_flag != 8 && now_ms - self.last_flag_ms >= 3_000 {
            self.last_flag_ms = now_ms;
            out.push(tx::get_flag(1, 8));
        }
        let map_w = st.map_grid.as_ref().map(|g| g.pxw()).unwrap_or(1200);
        let stand_x = compute_daily_pvp_stand_x(map_w);
        if (st.cx - stand_x).abs() > 24 {
            let fy = st.map_grid.as_ref().map(|g| g.find_floor_y(&st.tile_types, stand_x, st.cy)).unwrap_or(st.cy);
            let _ = move_toward(st, stand_x, fy, 96, false, now_ms, &mut self.last_move_ms, out);
        }
        Some(format!("Bạn đấu cờ đen: đứng im tại K{} cho đồng đội đấm...", st.zone_id))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn tick_daily(
        &mut self,
        st: &mut SessionState,
        prof: &FarmProfile,
        survival: &mut SurvivalEngine,
        clan_create: &ClanCreateEngine,
        combat: &mut CombatEngine,
        quest: &QuestEngine,
        world: &SharedWorld,
        nav: &mut Navigator,
        sll_pipeline_active: bool,
        main_quest_pending: bool,
        now_ms: i64,
        out: &mut Vec<Packet>,
        events: &mut Vec<BotEvent>,
    ) -> Option<(&'static str, String)> {
        if st.is_die || st.hp <= 0 {
            return None;
        }
        if self.pvp_role == "target" {
            return self.tick_sparring_target(st, nav, now_ms, out).map(|s| ("PVP", s));
        }

        let tid = st.task.task_id as i32;
        let sub_low = st.task.current_sub_name().to_lowercase();
        let main_low = st.task.name.to_lowercase();
        // Ground-truth TeaMobi: Bò Mộng chỉ mở menu NV hằng ngày từ NV #12 (Vào 1 Bang hội) trở đi!
        if !is_clan_quest_reached(tid, 12, &sub_low, &main_low)
            || survival.is_map_locked(BO_MONG_MAP_ID, tid)
        {
            return None;
        }
        if !self.pending_failed_reason.is_empty() {
            let rsn = std::mem::take(&mut self.pending_failed_reason);
            if clan_create.auto_create_active && st.xu < clan_create.create_gold_need {
                events.push(BotEvent::Custom("daily_gold_failed".into(), format!("{}|{}", rsn, st.xu)));
            }
        }
        if self.done_day > 0 && self.done_day == current_vn_day() {
            return None;
        }
        if now_ms < self.backoff_until_ms {
            return None;
        }

        let for_gold = clan_create.wants_daily_quest_for_gold(st, prof, sll_pipeline_active);
        let wait_squad_clan = !sll_pipeline_active && !st.has_clan() && prof.profile_clan_mode == "auto_create_daily";
        let by_prof = !wait_squad_clan
            && (!main_quest_pending || self.is_pvp_active())
            && prof.auto_daily_quest
            && (prof.daily_gold_target <= 0 || st.xu < prof.daily_gold_target);
        if !for_gold && !by_prof {
            return None;
        }
        // Consume Bò Mộng cmd=38 npcChat popup on map 47 only when daily quest is actually active
        if st.map_id == BO_MONG_MAP_ID {
            if let Some((_, ptxt)) = st.popup_text.take() {
                self.on_server_notice(&ptxt, st.map_id, now_ms, events);
            }
        }

        let ov = for_gold && clan_create.create_daily_override;
        let level = if ov { clan_create.create_daily_level } else { prof.daily_level };
        let do_mob = if ov { clan_create.create_daily_mob } else { prof.daily_do_mob };
        let do_gold = if ov { clan_create.create_daily_gold } else { prof.daily_do_gold };
        let do_kill = if ov { clan_create.create_daily_kill } else { prof.daily_do_kill };
        let do_thief = if ov { clan_create.create_daily_thief } else { prof.daily_do_thief };

        if self.quest_type != T_NONE && self.npc_goal == G_TAKE {
            let allowed = (self.quest_type == T_MOB && do_mob)
                || (self.quest_type == T_GOLD && do_gold)
                || (self.quest_type == T_KILL && do_kill)
                || (self.quest_type == T_THIEF && do_thief);
            let map_blocked = self.quest_type == T_MOB
                && match self.quest_map {
                    None => true,
                    Some(m) => !is_map_accessible_for_task(m, tid) || survival.is_map_locked(m, tid),
                };
            if !allowed || map_blocked {
                self.npc_goal = G_CANCEL;
                events.push(BotEvent::QuestInfo(if map_blocked {
                    format!("Bò Mộng: Map {:?} chưa mở (NV #{}) -> tự hủy nhận NV khác", self.quest_map, tid)
                } else {
                    "Bò Mộng: loại NV đã tắt -> tự hủy nhận NV khác".into()
                }));
            }
        }

        if matches!(self.npc_goal, G_REWARD | G_CANCEL | G_DETAIL) || self.quest_type == T_NONE {
            if self.pvp_role == "hunter" && matches!(self.npc_goal, G_REWARD | G_CANCEL) {
                events.push(BotEvent::Custom("daily_kill_done".into(), "ok".into()));
                self.clear_pvp_sparring();
            }
            return Some(("DAILY", self.tick_bo_mong_npc(st, level, nav, now_ms, out, events)));
        }
        self.npc_loop_since_ms = 0;

        if self.quest_type == T_MOB {
            return Some(("DAILY", self.tick_mob_quest(st, prof, survival, combat, quest, world, nav, now_ms, out)));
        }
        if self.quest_type == T_KILL {
            return Some(("DAILY", self.tick_kill_quest(st, world, nav, now_ms, out, events)));
        }
        if self.quest_type == T_GOLD {
            return Some(("DAILY", self.tick_gold_quest(st, prof, combat, quest, world, nav, now_ms, out)));
        }

        self.npc_goal = G_CANCEL;
        Some(("DAILY", self.tick_bo_mong_npc(st, level, nav, now_ms, out, events)))
    }

    fn tick_bo_mong_npc(
        &mut self,
        st: &mut SessionState,
        level: i32,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
        events: &mut Vec<BotEvent>,
    ) -> String {
        if st.map_id != BO_MONG_MAP_ID {
            self.npc_loop_since_ms = 0;
            nav.goto(BO_MONG_MAP_ID, st.map_id);
            return "Bay tới Rừng Karin gặp Bò Mộng...".into();
        }
        if self.npc_loop_since_ms == 0 { self.npc_loop_since_ms = now_ms; }
        if now_ms - self.npc_loop_since_ms >= 40_000 {
            self.npc_loop_since_ms = 0; self.backoff_until_ms = now_ms + 600_000;
            self.quest_type = T_NONE; self.npc_goal = G_TAKE; st.menu = None;
            let diag = if self.last_menu_diag.is_empty() { "no-menu".to_string() } else { self.last_menu_diag.clone() };
            events.push(BotEvent::QuestInfo(format!("Bò Mộng: treo thoại 40s tại Map 47 ({}) -> tạm nghỉ 10p để cày SM", diag)));
            return "Bò Mộng: tạm nghỉ 10p...".into();
        }

        if let Some(menu) = st.menu.clone() {
            if now_ms - self.last_npc_act_ms < 550 { return "Đối thoại Bò Mộng...".into(); }
            self.last_npc_act_ms = now_ms;
            self.last_menu_diag = format!("chat='{}' opts=[{}]", menu.chat.trim().replace('\n', " "), menu.options.join("|"));
            if !menu.chat.trim().is_empty() {
                self.on_server_notice(&menu.chat, st.map_id, now_ms, events);
            }
            if (self.done_day > 0 && self.done_day == current_vn_day()) || now_ms < self.backoff_until_ms {
                st.menu = None; self.npc_loop_since_ms = 0;
                return "Bò Mộng: đã hết lượt / tạm nghỉ...".into();
            }
            let folded: Vec<String> = menu.options.iter().map(|o| fold_vi(o)).collect();
            let chat_fold = fold_vi(&menu.chat);
            let idx = select_bo_mong_menu_option_with_prompt(
                &folded, &chat_fold, level, &mut self.npc_goal, &mut self.quest_type,
                &mut self.cancel_burst, &mut self.pvp_zero_progress_strikes,
            );
            st.menu = None;
            if let Some(i) = idx {
                out.push(if menu.use_cmd22 { tx::menu(menu.npc_id as i8, i as i8, 0) } else { tx::confirm_menu(menu.npc_id, i as i8) });
            }
            return match self.npc_goal {
                G_CANCEL => "Bò Mộng: hủy nhiệm vụ...".into(),
                G_REWARD => "Bò Mộng: nhận thưởng...".into(),
                _ => "Bò Mộng: nhận nhiệm vụ hằng ngày...".into(),
            };
        }

        if let Some(npc) = st.npcs.iter().find(|n| n.template_id as i16 == BO_MONG_NPC_ID).cloned() {
            let arrived = crate::world::move_helper::move_toward_npc(st, npc.x, npc.y, now_ms, &mut self.last_move_ms, out);
            if (arrived || (st.cx - npc.x).abs() + (st.cy - npc.y).abs() <= 48)
                && now_ms - self.last_npc_act_ms >= 1_000
            {
                self.last_npc_act_ms = now_ms;
                st.last_opened_npc_id = BO_MONG_NPC_ID;
                out.push(tx::open_menu(BO_MONG_NPC_ID));
            }
        }
        "Gặp Bò Mộng (Rừng Karin)...".into()
    }

    #[allow(clippy::too_many_arguments)]
    #[allow(clippy::too_many_arguments)]
    fn tick_mob_quest(
        &mut self,
        st: &mut SessionState,
        prof: &FarmProfile,
        survival: &mut SurvivalEngine,
        combat: &mut CombatEngine,
        quest: &QuestEngine,
        world: &SharedWorld,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> String {
        let Some(qmap) = self.quest_map else {
            self.npc_goal = G_CANCEL;
            return "Bò Mộng: thiếu map mục tiêu -> hủy".into();
        };
        if st.map_id != qmap {
            self.no_mob_since_ms = 0;
            nav.goto(qmap, st.map_id);
            return format!("Bò Mộng: đi Map {} đánh {}...", qmap, self.quest_mob_name);
        }
        let has_mob = st.mobs.iter().any(|m| {
            is_mob_alive_for_combat(m) && self.quest_mob_tpl.map(|t| m.template_id == t).unwrap_or(true)
        });
        if !has_mob {
            if self.no_mob_since_ms == 0 { self.no_mob_since_ms = now_ms; }
            if now_ms - self.no_mob_since_ms >= 15_000 && now_ms - self.last_zone_switch_ms >= 5_000 {
                self.last_zone_switch_ms = now_ms;
                self.no_mob_since_ms = now_ms;
                let next_z = crate::bot::daily_db::pick_alternate_daily_zone(st.zone_id, &st.zones, |z| survival.is_zone_blacklisted(st.map_id, z, now_ms));
                out.push(tx::request_change_zone(next_z));
            }
            return format!("Bò Mộng: chờ quái {} (Map {})...", self.quest_mob_name, qmap);
        }
        self.no_mob_since_ms = 0;
        let _ = combat.tick_combat(st, prof, quest, world, now_ms, self.quest_mob_tpl, out);
        format!("Bò Mộng: đánh {} (M{} K{})", self.quest_mob_name, qmap, st.zone_id)
    }

    fn tick_kill_quest(
        &mut self,
        st: &mut SessionState,
        world: &SharedWorld,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
        events: &mut Vec<BotEvent>,
    ) -> String {
        if self.pvp_role != "hunter" || self.pvp_map_id < 0 {
            if self.pvp_entered_ms == 0 { self.pvp_entered_ms = now_ms; }
            if now_ms - self.pvp_entered_ms >= 35_000 {
                self.pvp_entered_ms = 0; self.npc_goal = G_CANCEL;
                events.push(BotEvent::QuestInfo("Bò Mộng Đánh người: 35s không có bạn đấu -> tự hủy nhận NV khác".into()));
                return "Bò Mộng Đánh người: không có bạn đấu -> tự hủy...".into();
            }
            if now_ms - self.kill_need_sent_ms >= 6_000 {
                self.kill_need_sent_ms = now_ms;
                events.push(BotEvent::Custom(
                    "daily_kill_need".into(),
                    format!("1|{}|{}", st.gender, st.char_name.trim()),
                ));
            }
            return "Bò Mộng Đánh người: chờ QLTK gom đồng đội cờ đen...".into();
        }

        if st.map_id != self.pvp_map_id as u16 {
            nav.goto(self.pvp_map_id as u16, st.map_id);
            return format!("Bò Mộng Đánh người: tới Map {}...", self.pvp_map_id);
        }
        if self.pvp_zone_id >= 0 && st.zone_id != self.pvp_zone_id {
            if !crate::bot::challenge::should_wait_challenge_zone_settle(now_ms, st.map_entered_ms)
                && now_ms - self.last_zone_switch_ms >= 3_000
            {
                self.last_zone_switch_ms = now_ms;
                out.push(tx::request_change_zone(self.pvp_zone_id));
            }
            return format!("Bò Mộng Đánh người: vào khu K{}...", self.pvp_zone_id);
        }
        if st.c_flag != 8 && now_ms - self.last_flag_ms >= 3_000 {
            self.last_flag_ms = now_ms;
            out.push(tx::get_flag(1, 8));
            return "Bò Mộng Đánh người: bật Cờ Đen...".into();
        }

        if self.pvp_entered_ms == 0 {
            self.pvp_entered_ms = now_ms;
        }
        let ref_ms = self.pvp_entered_ms.max(self.last_progress_ms);
        if now_ms - ref_ms >= 95_000 {
            events.push(BotEvent::Custom("daily_kill_done".into(), "timeout".into()));
            self.clear_pvp_sparring();
            self.pvp_zero_progress_strikes = self.pvp_zero_progress_strikes.saturating_add(1);
            self.npc_goal = if self.pvp_zero_progress_strikes >= 2 { G_CANCEL } else { G_DETAIL };
            events.push(BotEvent::QuestInfo(
                "Bò Mộng Đánh người: 95s không tăng tiến độ -> về gặp Bò Mộng kiểm tra/hủy".into(),
            ));
            return "Bò Mộng Đánh người: kiểm tra lại tiến độ...".into();
        }

        let victim = st
            .others
            .iter()
            .find(|c| {
                if c.char_id <= 0 || c.char_id == st.char_id || c.is_die || c.hp <= 0 {
                    return false;
                }
                let cflag = st.other_flags.get(&c.char_id).copied().unwrap_or(c.c_flag);
                let clean = crate::bot::challenge::clean_char_name(&c.name).to_lowercase();
                if self.pvp_target_chars.is_empty() {
                    cflag == 8
                } else {
                    self.pvp_target_chars.contains(&clean)
                }
            })
            .cloned();
        if let Some(v) = victim {
            self.pvp_empty_since_ms = 0; self.pvp_ghost_resync = false;
            let map_w = st.map_grid.as_ref().map(|g| g.pxw()).unwrap_or(1200);
            let safe_x = clamp_daily_pvp_attack_x(v.x, map_w);
            let gy = st.map_grid.as_ref().map(|g| g.find_floor_y(&st.tile_types, safe_x, v.y)).unwrap_or(v.y);
            if (st.cx - safe_x).abs() > 24 || (st.cy - gy).abs() > 28 {
                let _ = move_toward(st, safe_x, gy, 96, true, now_ms, &mut self.last_move_ms, out);
            } else if now_ms - self.last_attack_ms >= 420 {
                if v.char_id == self.last_pvp_victim_id && v.hp == self.last_pvp_victim_hp {
                    self.pvp_whiff_streak = self.pvp_whiff_streak.saturating_add(1);
                    if self.pvp_whiff_streak >= 2 {
                        self.pvp_whiff_streak = 0;
                        st.selected_skill_tpl = -1;
                        if now_ms - self.last_flag_ms >= 2_500 { self.last_flag_ms = now_ms; out.push(tx::get_flag(1, 8)); }
                    }
                } else {
                    if v.char_id == self.last_pvp_victim_id && v.hp < self.last_pvp_victim_hp { self.last_progress_ms = now_ms; }
                    self.last_pvp_victim_id = v.char_id; self.last_pvp_victim_hp = v.hp; self.pvp_whiff_streak = 0;
                }
                if let Some(sk_tpl) = pick_any_attack_skill_tpl(st, world) {
                    st.cdir = if v.x >= st.cx { 1 } else { -1 };
                    if st.selected_skill_tpl != sk_tpl {
                        st.selected_skill_tpl = sk_tpl;
                        self.last_attack_ms = now_ms - 180;
                        out.push(tx::select_skill(sk_tpl));
                    } else {
                        self.last_attack_ms = now_ms;
                        out.push(tx::attack_char(v.char_id, st.cdir));
                    }
                }
            }
            return format!("Bò Mộng: đấm {} (K{})...", v.name, st.zone_id);
        }

        let map_w = st.map_grid.as_ref().map(|g| g.pxw()).unwrap_or(1200);
        let wait_x = compute_daily_pvp_stand_x(map_w);
        if (st.cx - wait_x).abs() > 36 {
            let fy = st.map_grid.as_ref().map(|g| g.find_floor_y(&st.tile_types, wait_x, st.cy)).unwrap_or(st.cy);
            let _ = move_toward(st, wait_x, fy, 96, false, now_ms, &mut self.last_move_ms, out);
        }
        if st.others.is_empty() {
            if self.pvp_empty_since_ms == 0 { self.pvp_empty_since_ms = now_ms; self.pvp_ghost_resync = false; }
            match crate::bot::challenge::classify_challenge_ghost_recovery(self.pvp_empty_since_ms, self.pvp_ghost_resync, now_ms) {
                1 => { self.pvp_ghost_resync = true; out.push(tx::finish_load_map()); }
                2 => { self.pvp_empty_since_ms = 0; self.pvp_ghost_resync = false; self.last_zone_switch_ms = now_ms; out.push(tx::request_change_zone(if self.pvp_zone_id == 0 { 1 } else { 0 })); }
                _ => {}
            }
        } else { self.pvp_empty_since_ms = 0; self.pvp_ghost_resync = false; }
        format!("Bò Mộng Đánh người: chờ bạn đấu cờ đen tại K{}...", st.zone_id)
    }

    #[allow(clippy::too_many_arguments)]
    fn tick_gold_quest(
        &mut self,
        st: &mut SessionState,
        prof: &FarmProfile,
        combat: &mut CombatEngine,
        quest: &QuestEngine,
        world: &SharedWorld,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> String {
        let farm_map: u16 = match st.gender {
            1 => 9,
            2 => 16,
            _ => 2,
        };
        if st.map_id != farm_map {
            nav.goto(farm_map, st.map_id);
            return format!("Bò Mộng Nhặt vàng: sang Map {}...", farm_map);
        }
        if let Some(gold) = st
            .items
            .iter()
            .find(|it| {
                !combat.loot.is_skipped(&crate::bot::loot_pick::make_loot_key(it), now_ms)
                    && ClanCreateEngine::is_gold_item(it, world)
                    && (it.player_id == -1 || it.player_id == 0 || it.player_id == st.char_id || it.player_id == -st.char_id)
            })
            .cloned()
        {
            let tdlt_active = SurvivalEngine::is_tdlt_active(st, now_ms);
            let _ = combat.loot.step_pick_item(
                st, &gold, now_ms, tdlt_active, combat.has_thu_hut_active, 120, 450, 450, 4, 12_000, out,
            );
            return "Bò Mộng: nhặt vàng...".into();
        }
        let _ = combat.tick_combat(st, prof, quest, world, now_ms, None, out);
        format!("Bò Mộng Nhặt vàng (M{} K{})", farm_map, st.zone_id)
    }
}

fn is_unsafe_bo_mong_option(f: &str) -> bool {
    crate::bot::i18n::is_gem_or_fast_word(f)
        || [
            "hoanthanhnhanh", "thanhtich", "nhiemvuthanh", "cuahang", "shop", "store", "toko",
            "achievement", "prestasi",
        ]
        .iter()
        .any(|k| f.contains(k))
}

fn is_unsafe_bo_mong_prompt(f: &str) -> bool {
    [
        "hoanthanhnhanh", "200ngoc", "giangoc", "fastcomplete", "200gem", "selesaicepat", "200permata",
    ]
    .iter()
    .any(|k| f.contains(k))
        || (["ngocxanh", "gem", "permata"].iter().any(|k| f.contains(k))
            && ["buocnhiemvu", "skipquest", "lewati"].iter().any(|k| f.contains(k)))
}

fn find_key(folded: &[String], keys: &[&str]) -> Option<usize> {
    for &k in keys {
        if let Some(pos) = folded.iter().position(|f| !is_unsafe_bo_mong_option(f) && f.contains(k)) {
            return Some(pos);
        }
    }
    None
}

fn find_key_raw(folded: &[String], keys: &[&str]) -> Option<usize> {
    keys.iter().find_map(|&k| folded.iter().position(|f| f.contains(k)))
}

#[allow(dead_code)]
pub fn select_bo_mong_menu_option(
    folded: &[String],
    level: i32,
    npc_goal: &mut u8,
    quest_type: &mut i32,
    cancel_burst: &mut u32,
    pvp_strikes: &mut u8,
) -> Option<usize> {
    select_bo_mong_menu_option_with_prompt(folded, "", level, npc_goal, quest_type, cancel_burst, pvp_strikes)
}

pub fn select_bo_mong_menu_option_with_prompt(
    folded: &[String],
    prompt_fold: &str,
    level: i32,
    npc_goal: &mut u8,
    quest_type: &mut i32,
    cancel_burst: &mut u32,
    pvp_strikes: &mut u8,
) -> Option<usize> {
    const DAILY_ROOT: &[&str] = &["nhiemvuhangngay", "nhiemvubomong", "dailyquest", "daily", "misiharian", "harian"];
    const REWARD_KEYS: &[&str] = &["nhanthuong", "tranhiemvu", "hoanthanh", "dongy", "reward", "complete", "claim", "hadiah", "selesai", "setuju", "yes", "ya"];
    const CANCEL_KEYS: &[&str] = &["dongy", "huynhiemvu", "huy", "cancel", "batal", "yes", "ya", "setuju"];
    const DETAIL_KEYS: &[&str] = &["chitiet", "detail", "info", "rincian"];
    const TAKE_KEYS: &[&str] = &["nhannhiemvu", "acceptquest", "takequest", "receivequest", "ambilmisi", "terimamisi"];

    if is_unsafe_bo_mong_prompt(prompt_fold) {
        return find_key_raw(folded, &["tuchoi", "khong", "dong", "no", "cancel", "close", "tidak", "batal", "tutup"]);
    }
    if let Some(i) = find_key(folded, DAILY_ROOT) { return Some(i); }
    match *npc_goal {
        G_REWARD => {
            if let Some(i) = find_key(folded, REWARD_KEYS) { return Some(i); }
            if let Some(i) = pick_level_menu_option(folded, level) {
                *quest_type = T_NONE; *npc_goal = G_TAKE; *cancel_burst = 0; *pvp_strikes = 0;
                return Some(i);
            }
            if let Some(i) = find_key(folded, DETAIL_KEYS) { *npc_goal = G_DETAIL; return Some(i); }
            None
        }
        G_CANCEL => {
            if let Some(i) = find_key(folded, CANCEL_KEYS) { return Some(i); }
            if let Some(i) = pick_level_menu_option(folded, level) { *quest_type = T_NONE; *npc_goal = G_TAKE; return Some(i); }
            None
        }
        G_DETAIL => {
            if let Some(i) = find_key(folded, DETAIL_KEYS) { return Some(i); }
            if let Some(i) = find_key(folded, REWARD_KEYS) { *npc_goal = G_REWARD; return Some(i); }
            if let Some(i) = pick_level_menu_option(folded, level) { *quest_type = T_NONE; *npc_goal = G_TAKE; return Some(i); }
            None
        }
        _ => {
            if let Some(i) = find_key(folded, TAKE_KEYS).or_else(|| pick_level_menu_option(folded, level)) { return Some(i); }
            if let Some(i) = find_key(folded, REWARD_KEYS) { *npc_goal = G_REWARD; return Some(i); }
            if let Some(i) = find_key(folded, DETAIL_KEYS) { *npc_goal = G_DETAIL; return Some(i); }
            None
        }
    }
}
