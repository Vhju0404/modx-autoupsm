use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::bot::clan_create::{pick_any_attack_skill_tpl, ClanCreateEngine};
use crate::bot::combat::CombatEngine;
use crate::bot::combat_helper::is_mob_alive_for_combat;
use crate::bot::daily_db::{
    classify_quest_text, is_daily_quest_message, is_map_accessible_for_task, pick_level_menu_option,
    resolve_mob_quest, T_GOLD, T_KILL, T_MOB, T_NONE, T_THIEF,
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
    pending_failed_reason: String,

    pub pvp_role: String, // "" | "hunter" | "target"
    pvp_map_id: i32,
    pvp_zone_id: i8,
    pvp_target_chars: HashSet<String>,
    pvp_dead_ms: i64,
}

impl DailyEngine {
    pub fn is_sparring_target(&self) -> bool {
        self.pvp_role == "target"
    }

    pub fn is_pvp_active(&self) -> bool {
        self.pvp_role == "hunter" || self.pvp_role == "target"
    }

    pub fn apply_pvp_sparring(&mut self, role: &str, map_id: i32, zone_id: i8, targets: Vec<String>) {
        self.pvp_role = role.trim().to_ascii_lowercase();
        self.pvp_map_id = map_id;
        self.pvp_zone_id = zone_id;
        self.pvp_target_chars.clear();
        for t in targets {
            let norm = t.trim().to_lowercase();
            if !norm.is_empty() {
                self.pvp_target_chars.insert(norm);
            }
        }
        self.pvp_dead_ms = 0;
        self.pvp_entered_ms = 0;
    }

    pub fn clear_pvp_sparring(&mut self) {
        self.pvp_role.clear();
        self.pvp_map_id = -1;
        self.pvp_zone_id = -1;
        self.pvp_target_chars.clear();
        self.pvp_dead_ms = 0;
        self.pvp_entered_ms = 0;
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

        if f.contains("hetnhiemvu")
            || f.contains("dahetluot")
            || f.contains("sonhiemvuconlai0")
            || (f.contains("conlai0") && f.contains("nhiemvu"))
            || (f.contains("homnay") && f.contains("het") && f.contains("nhiemvu"))
        {
            self.done_day = current_vn_day();
            self.quest_type = T_NONE;
            self.pending_failed_reason = "exhausted".into();
            events.push(BotEvent::QuestInfo("Bò Mộng: đã hết lượt nhiệm vụ hôm nay".into()));
            return;
        }

        if f.contains("hoanthanhnhiemvu")
            || (f.contains("bomong") && f.contains("nhanthuong"))
            || (f.contains("nhiemvuhangngay") && f.contains("hoanthanh"))
        {
            self.npc_goal = G_REWARD;
            return;
        }

        let reward_by_congrats = f.contains("chucmung")
            && (f.contains("vang") || f.contains("thuong") || f.contains("ngoc") || f.contains("hoanthanh"));
        let reward_at_bomong = (map_id == BO_MONG_MAP_ID || self.npc_goal == G_REWARD)
            && (f.contains("nhanduoc") || f.contains("bandanhan"))
            && (f.contains("vang") || f.contains("ngoc") || f.contains("hongngoc") || f.contains("thuong"))
            && !f.contains("tudongluyentap")
            && !f.contains("bua");
        if reward_by_congrats || reward_at_bomong {
            self.quest_type = T_NONE;
            self.npc_goal = G_TAKE;
            self.cancel_burst = 0;
            self.pvp_zero_progress_strikes = 0;
            events.push(BotEvent::QuestInfo(format!("Bò Mộng nhận thưởng: {}", text)));
            return;
        }

        if f.contains("khongconhiemvu") || f.contains("chuaconhiemvu") {
            self.quest_type = T_NONE;
            self.npc_goal = G_TAKE;
            self.pvp_zero_progress_strikes = 0;
            return;
        }

        if f.contains("dahuy") && f.contains("nhiemvu") {
            self.quest_type = T_NONE;
            self.npc_goal = G_TAKE;
            self.pvp_zero_progress_strikes = 0;
            self.cancel_burst += 1;
            if self.cancel_burst >= MAX_CANCEL_BURST {
                self.backoff_until_ms = now_ms + 600_000;
                self.cancel_burst = 0;
                self.pending_failed_reason = "backoff".into();
                events.push(BotEvent::QuestInfo(
                    "Bò Mộng: hủy 5 NV liên tiếp (map khóa/loại tắt) -> tạm nghỉ 10p để cày mở map".into(),
                ));
            }
            return;
        }

        if self.quest_type == T_MOB && (f.contains("chuatheden") || f.contains("khongthevao")) {
            self.npc_goal = G_CANCEL;
            events.push(BotEvent::QuestInfo(format!(
                "Bò Mộng: Map {:?} chưa mở -> quay lại hủy NV",
                self.quest_map
            )));
            return;
        }

        let daily_relevant = is_daily_quest_message(&f)
            || (self.quest_type != T_NONE
                && (f.contains("nhiemvu")
                    || f.contains("tieudiet")
                    || f.contains("nhat")
                    || f.contains("vang")
                    || f.contains("nguoichoi")
                    || (!self.quest_mob_name.is_empty() && f.contains(&self.quest_mob_name))));
        if daily_relevant {
            if let Some((done, total)) = try_extract_fraction(text) {
                if total > 0 {
                    if done > 0 {
                        self.last_progress_ms = now_ms;
                    }
                    if done >= total {
                        self.npc_goal = G_REWARD;
                        return;
                    }
                }
            }
        }

        if map_id == BO_MONG_MAP_ID || is_daily_quest_message(&f) {
            if f.contains("bandanglamnhiemvu") && self.quest_type == T_NONE {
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
        st: &SessionState,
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
            if now_ms - self.last_zone_switch_ms >= 3_000 {
                self.last_zone_switch_ms = now_ms;
                out.push(tx::request_change_zone(self.pvp_zone_id));
            }
            return Some(format!("Bạn đấu cờ đen: sang khu K{}...", self.pvp_zone_id));
        }
        if st.c_flag != 8 && now_ms - self.last_flag_ms >= 3_000 {
            self.last_flag_ms = now_ms;
            out.push(tx::get_flag(1, 8));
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

        // Consume Bò Mộng cmd=38 npcChat popup on map 47 so quest text is parsed immediately
        if st.map_id == BO_MONG_MAP_ID {
            if let Some((_, ptxt)) = st.popup_text.take() {
                self.on_server_notice(&ptxt, st.map_id, now_ms, events);
            }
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
            return Some(("DAILY", self.tick_bo_mong_npc(st, level, nav, now_ms, out)));
        }

        if self.quest_type == T_MOB {
            return Some(("DAILY", self.tick_mob_quest(st, prof, combat, quest, world, nav, now_ms, out)));
        }
        if self.quest_type == T_KILL {
            return Some(("DAILY", self.tick_kill_quest(st, world, nav, now_ms, out, events)));
        }
        if self.quest_type == T_GOLD {
            return Some(("DAILY", self.tick_gold_quest(st, prof, combat, quest, world, nav, now_ms, out)));
        }

        self.npc_goal = G_CANCEL;
        Some(("DAILY", self.tick_bo_mong_npc(st, level, nav, now_ms, out)))
    }

    fn tick_bo_mong_npc(
        &mut self,
        st: &mut SessionState,
        level: i32,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> String {
        if st.map_id != BO_MONG_MAP_ID {
            nav.goto(BO_MONG_MAP_ID, st.map_id);
            return "Bay tới Rừng Karin gặp Bò Mộng...".into();
        }

        if let Some(menu) = st.menu.clone() {
            if now_ms - self.last_npc_act_ms < 550 {
                return "Đối thoại Bò Mộng...".into();
            }
            self.last_npc_act_ms = now_ms;
            let folded: Vec<String> = menu.options.iter().map(|o| fold_vi(o)).collect();
            let chat_fold = fold_vi(&menu.chat);
            let idx = select_bo_mong_menu_option_with_prompt(
                &folded,
                &chat_fold,
                level,
                &mut self.npc_goal,
                &mut self.quest_type,
                &mut self.cancel_burst,
                &mut self.pvp_zero_progress_strikes,
            );
            st.menu = None;
            if let Some(i) = idx {
                out.push(if menu.use_cmd22 {
                    tx::menu(menu.npc_id as i8, i as i8, 0)
                } else {
                    tx::confirm_menu(menu.npc_id, i as i8)
                });
            }
            return match self.npc_goal {
                G_CANCEL => "Bò Mộng: hủy nhiệm vụ...".into(),
                G_REWARD => "Bò Mộng: nhận thưởng...".into(),
                _ => "Bò Mộng: nhận nhiệm vụ hằng ngày...".into(),
            };
        }

        if let Some(npc) = st.npcs.iter().find(|n| n.template_id as i16 == BO_MONG_NPC_ID).cloned() {
            let arrived = move_toward(st, npc.x, npc.y, 180, true, now_ms, &mut self.last_move_ms, out);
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
    fn tick_mob_quest(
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
            if self.no_mob_since_ms == 0 {
                self.no_mob_since_ms = now_ms;
            }
            if now_ms - self.no_mob_since_ms >= 15_000 && now_ms - self.last_zone_switch_ms >= 5_000 {
                self.last_zone_switch_ms = now_ms;
                self.no_mob_since_ms = now_ms;
                let next_z = st
                    .zones
                    .iter()
                    .filter(|z| z.zone_id != st.zone_id && z.num_players < z.max_players.max(15))
                    .min_by_key(|z| z.num_players)
                    .map(|z| z.zone_id)
                    .unwrap_or_else(|| (st.zone_id.max(0) + 1) % 15);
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
            if now_ms - self.last_zone_switch_ms >= 3_000 {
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
        if now_ms - ref_ms >= 60_000 {
            events.push(BotEvent::Custom("daily_kill_done".into(), "timeout".into()));
            self.clear_pvp_sparring();
            self.pvp_zero_progress_strikes = self.pvp_zero_progress_strikes.saturating_add(1);
            self.npc_goal = if self.pvp_zero_progress_strikes >= 2 { G_CANCEL } else { G_DETAIL };
            events.push(BotEvent::QuestInfo(
                "Bò Mộng Đánh người: 60s không tăng tiến độ -> về gặp Bò Mộng kiểm tra/hủy".into(),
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
                let flag_ok = st.other_flags.get(&c.char_id).copied().unwrap_or(0) == 8;
                if self.pvp_target_chars.is_empty() {
                    flag_ok
                } else {
                    self.pvp_target_chars.contains(&c.name.trim().to_lowercase())
                        && (flag_ok || !st.other_flags.contains_key(&c.char_id))
                }
            })
            .cloned();
        if let Some(v) = victim {
            let gy = st.map_grid.as_ref().map(|g| g.find_floor_y(&st.tile_types, v.x, v.y)).unwrap_or(v.y);
            if (st.cx - v.x).abs() > 24 || (st.cy - gy).abs() > 28 {
                let _ = move_toward(st, v.x, gy, 120, true, now_ms, &mut self.last_move_ms, out);
            } else if now_ms - self.last_attack_ms >= 420 {
                if let Some(sk_tpl) = pick_any_attack_skill_tpl(st, world) {
                    self.last_attack_ms = now_ms;
                    st.selected_skill_tpl = sk_tpl;
                    out.push(tx::select_skill(sk_tpl));
                    st.cdir = if v.x >= st.cx { 1 } else { -1 };
                    out.push(tx::attack_char(v.char_id, st.cdir));
                }
            }
            return format!("Bò Mộng: đấm {} (K{})...", v.name, st.zone_id);
        }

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
                ClanCreateEngine::is_gold_item(it, world)
                    && (it.player_id == -1 || it.player_id == 0 || it.player_id == st.char_id || it.player_id == -st.char_id)
            })
            .cloned()
        {
            let gy = st
                .map_grid
                .as_ref()
                .map(|g| g.find_floor_y(&st.tile_types, gold.x, gold.y))
                .unwrap_or(gold.y);
            if (st.cx - gold.x).abs() > 36 || (st.cy - gy).abs() > 8 {
                let _ = move_toward(st, gold.x, gy, 180, true, now_ms, &mut self.last_move_ms, out);
            } else if now_ms - self.last_attack_ms >= 700 {
                self.last_attack_ms = now_ms;
                out.push(tx::pick_item(gold.item_map_id));
            }
            return "Bò Mộng: nhặt vàng...".into();
        }
        let _ = combat.tick_combat(st, prof, quest, world, now_ms, None, out);
        format!("Bò Mộng Nhặt vàng (M{} K{})", farm_map, st.zone_id)
    }
}

fn is_unsafe_bo_mong_option(f: &str) -> bool {
    ["hoanthanhnhanh", "nhanh", "ngoc", "thanhtich", "nhiemvuthanh", "cuahang", "shop"]
        .iter()
        .any(|k| f.contains(k))
}

fn is_unsafe_bo_mong_prompt(f: &str) -> bool {
    f.contains("hoanthanhnhanh")
        || f.contains("200ngoc")
        || f.contains("giangoc")
        || (f.contains("ngocxanh") && f.contains("buocnhiemvu"))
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
    if is_unsafe_bo_mong_prompt(prompt_fold) {
        return find_key_raw(folded, &["tuchoi", "khong", "dong"]);
    }
    if let Some(i) = find_key(folded, &["nhiemvuhangngay", "nhiemvubomong"]) {
        return Some(i);
    }
    match *npc_goal {
        G_REWARD => {
            if let Some(i) = find_key(folded, &["nhanthuong", "tranhiemvu", "hoanthanh", "dongy"]) {
                return Some(i);
            }
            if let Some(i) = pick_level_menu_option(folded, level) {
                *quest_type = T_NONE; *npc_goal = G_TAKE; *cancel_burst = 0; *pvp_strikes = 0;
                return Some(i);
            }
            if let Some(i) = find_key(folded, &["chitiet"]) { *npc_goal = G_DETAIL; return Some(i); }
            None
        }
        G_CANCEL => {
            if let Some(i) = find_key(folded, &["dongy", "huynhiemvu", "huy"]) { return Some(i); }
            if let Some(i) = pick_level_menu_option(folded, level) { *quest_type = T_NONE; *npc_goal = G_TAKE; return Some(i); }
            None
        }
        G_DETAIL => {
            if let Some(i) = find_key(folded, &["chitiet"]) { return Some(i); }
            if let Some(i) = find_key(folded, &["nhanthuong", "tranhiemvu", "hoanthanh", "dongy"]) { *npc_goal = G_REWARD; return Some(i); }
            if let Some(i) = pick_level_menu_option(folded, level) { *quest_type = T_NONE; *npc_goal = G_TAKE; return Some(i); }
            None
        }
        _ => {
            if let Some(i) = find_key(folded, &["nhannhiemvu"]).or_else(|| pick_level_menu_option(folded, level)) { return Some(i); }
            if let Some(i) = find_key(folded, &["nhanthuong", "tranhiemvu", "hoanthanh", "dongy"]) { *npc_goal = G_REWARD; return Some(i); }
            if let Some(i) = find_key(folded, &["chitiet"]) { *npc_goal = G_DETAIL; return Some(i); }
            None
        }
    }
}

pub fn try_extract_fraction(text: &str) -> Option<(i32, i32)> {
    let bytes = text.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if b != b'/' {
            continue;
        }
        let mut l = i;
        while l > 0 && bytes[l - 1].is_ascii_digit() {
            l -= 1;
        }
        let mut r = i + 1;
        while r < bytes.len() && bytes[r].is_ascii_digit() {
            r += 1;
        }
        if (l > 0 && (bytes[l - 1] == b'/' || bytes[l - 1] == b':'))
            || (r < bytes.len() && (bytes[r] == b'/' || bytes[r] == b':'))
        {
            continue;
        }
        if l < i && r > i + 1 && (i - l) <= 7 && (r - (i + 1)) <= 7 {
            if let (Ok(a), Ok(b)) = (text[l..i].parse::<i32>(), text[i + 1..r].parse::<i32>()) {
                if a >= 0 && b > 0 && a <= b && b <= 1_000_000 {
                    return Some((a, b));
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fraction_rejects_dates_and_accepts_progress() {
        assert_eq!(try_extract_fraction("Thời gian tìm set kích hoạt đến 2027/01/13 01:50:05"), None);
        assert_eq!(try_extract_fraction("Tiêu diệt Khủng long mẹ 10/10"), Some((10, 10)));
        assert_eq!(try_extract_fraction("Hạ 3/5 người chơi"), Some((3, 5)));
    }

    #[test]
    fn bo_mong_tier1_enters_daily_for_reward_and_cancel() {
        let tier1 = vec!["nhiemvuthanh".into(), "nhiemvuhangngay".into(), "hoanthanhnhanh".into(), "dong".into()];
        let mut g = G_REWARD;
        let mut qt = T_MOB;
        let mut cb = 0;
        let mut ps = 0;
        assert_eq!(select_bo_mong_menu_option(&tier1, 0, &mut g, &mut qt, &mut cb, &mut ps), Some(1));
        assert_eq!(select_bo_mong_menu_option_with_prompt(&["dongy".into(), "tuchoi".into()], "hoanthanhnhanh1buocnhiemvu200ngocxanh", 0, &mut g, &mut qt, &mut cb, &mut ps), Some(1));

        let tier2_rew = vec!["nhanthuong".into(), "dong".into()];
        assert_eq!(select_bo_mong_menu_option(&tier2_rew, 0, &mut g, &mut qt, &mut cb, &mut ps), Some(0));

        // Already claimed -> Tier 2 shows Dễ/Khó -> resets to G_TAKE and picks level 0!
        let tier2_lvl = vec!["de".into(), "kho".into(), "sieukho".into()];
        assert_eq!(select_bo_mong_menu_option(&tier2_lvl, 0, &mut g, &mut qt, &mut cb, &mut ps), Some(0));
        assert_eq!(g, G_TAKE);
        assert_eq!(qt, T_NONE);

        // Cancel enters Tier 1 first
        g = G_CANCEL;
        assert_eq!(select_bo_mong_menu_option(&tier1, 0, &mut g, &mut qt, &mut cb, &mut ps), Some(1));
    }
}
