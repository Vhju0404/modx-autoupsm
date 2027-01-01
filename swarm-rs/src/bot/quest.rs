use std::collections::HashMap;

use crate::bot::loot_pick::LootPickState;
use crate::bot::profile::{is_clan_quest_reached, is_karin_quest_reached, is_milestone_task_reached, FarmProfile};
use crate::bot::quest_boss::find_tau_pay_pay;
use crate::bot::quest_catalog::*;
use crate::bot::survival::SurvivalEngine;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::{MobState, SessionState};
use crate::text::fold_vi;
use crate::world::shared::SharedWorld;
use crate::world::xmap::{move_toward, Navigator};

pub const STARTER_GIFTCODE: &str = "TAN THU NRO";

pub fn should_restart_stalled_quest_step(
    step_elapsed_ms: i64,
    no_exp_sec: i32,
    reset_point_count: u32,
    is_fighting_boss: bool,
    is_captcha: bool,
) -> bool {
    if is_fighting_boss || is_captcha {
        return false;
    }
    if reset_point_count >= 20 && step_elapsed_ms >= 20_000 && no_exp_sec >= 20 {
        return true;
    }
    if no_exp_sec < 90 {
        return false;
    }
    (reset_point_count >= 4 && step_elapsed_ms >= 90_000) || step_elapsed_ms >= 240_000
}

#[derive(Default)]
pub struct QuestEngine {
    pub preferred_mob_keyword: &'static str,
    pub preferred_mob_ids: &'static [i16],
    pub strict_preferred_mob: bool,
    pub was_fighting_quest_boss: bool,
    pub hold_armor_off_for_pay_pay: bool,

    pub giftcode_done: bool,
    pub giftcode_auto_filled: bool,
    pub force_giftcode: bool,
    pub force_giftcode_start_ms: i64,
    pub pending_giftcode: Option<String>,
    pub giftcode_start_ms: i64,
    pub giftcode_submitted_ms: i64,
    pub giftcode_tries: u32,

    pub need_reequip_armor_at_karin: bool,
    pub pay_pay_removed_armor_id: i16,
    pub pay_pay_armor_start_ms: i64,
    pub pay_pay_last_act_ms: i64,
    pub pay_pay_seen_at_ms: i64,

    pub last_action_ms: i64,
    pub last_move_ms: i64,
    pub last_npc_open_ms: i64,
    pub last_menu_click_ms: i64,
    pub last_clan_join_ms: i64,
    pub clan_join_attempts: usize,
    pub last_friend_switch_ms: i64,
    pub sao_bang_right: bool,
    pub sao_bang_flip_ms: i64,
    pub last_step_sig: String,
    pub step_entered_ms: i64,
    pub friend_tried_until: HashMap<i32, i64>,
    pub last_equip_ms: i64,
    pub last_boss_bean_ms: i64,
}

impl QuestEngine {
    pub fn clear_mob_filter(&mut self) {
        self.preferred_mob_keyword = "";
        self.preferred_mob_ids = &[];
        self.strict_preferred_mob = false;
    }

    pub fn matches_preferred_mob(&self, mob: &MobState, world: &SharedWorld) -> bool {
        let has_ids = !self.preferred_mob_ids.is_empty();
        let has_kw = !self.preferred_mob_keyword.is_empty();
        if !has_ids && !has_kw {
            return true;
        }
        if has_ids && self.preferred_mob_ids.contains(&mob.template_id) {
            return true;
        }
        if has_kw {
            let mname = fold_vi(&world.mob_name(mob.template_id));
            if !mname.is_empty() && mname.contains(&fold_vi(self.preferred_mob_keyword)) {
                return true;
            }
        }
        false
    }

    pub fn toggle_force_giftcode(&mut self, now_ms: i64) -> String {
        if self.force_giftcode {
            self.force_giftcode = false;
            self.pending_giftcode = None;
            return "Đã hủy lệnh về nhà nhập mã tân thủ".into();
        }
        self.force_giftcode = true;
        self.force_giftcode_start_ms = now_ms;
        self.giftcode_done = false;
        self.giftcode_auto_filled = false;
        self.pending_giftcode = None;
        self.giftcode_start_ms = 0;
        self.giftcode_submitted_ms = 0;
        self.giftcode_tries = 0;
        format!("Kích hoạt về nhà nhập mã {}", STARTER_GIFTCODE)
    }

    pub fn on_server_info(&mut self, text: &str, st: &SessionState) -> Option<String> {
        let in_home = st.map_id == (st.gender as u16 + 21);
        if self.giftcode_submitted_ms <= 0 && !in_home {
            return None;
        }
        let f = fold_vi(text);
        if f.contains("maqua")
            || f.contains("giftcode")
            || f.contains("danhanqua")
            || f.contains("hethan")
            || (self.giftcode_submitted_ms > 0 && (f.contains("nhanduoc") || f.contains("vuanhan")))
        {
            self.giftcode_done = true;
            self.pending_giftcode = None;
            return Some(format!("Phản hồi mã tân thủ: {}", text));
        }
        None
    }

    pub fn tick_client_input(&mut self, st: &mut SessionState, now_ms: i64, out: &mut Vec<Packet>) -> Option<String> {
        let ci = st.client_input.take()?;
        let first = ci.fields.first().map(|s| s.as_str()).unwrap_or("");
        if let Some(code) = self.pending_giftcode.take() {
            self.giftcode_auto_filled = true;
            self.giftcode_done = true;
            self.giftcode_submitted_ms = now_ms;
            out.push(tx::send_client_input(&[&code]));
            return Some(format!("Tự điền mã tân thủ: {}", code));
        }
        if !self.giftcode_auto_filled && is_giftcode_input_title(&ci.title, first) {
            self.giftcode_auto_filled = true;
            self.giftcode_done = true;
            self.giftcode_submitted_ms = now_ms;
            out.push(tx::send_client_input(&[STARTER_GIFTCODE]));
            return Some(format!("Tự điền mã tân thủ: {}", STARTER_GIFTCODE));
        }
        None
    }

    pub fn should_run_quest_now_with_override(
        &self,
        st: &SessionState,
        prof: &FarmProfile,
        task_ov: i32,
    ) -> bool {
        if prof.milestone_mode == "free_farm" {
            return st.is_training_map() || st.task.task_id == 0;
        }
        if task_ov <= 0 {
            return self.should_run_quest_now(st, prof);
        }
        if st.is_training_map() || st.task.task_id <= 2 {
            return true;
        }
        let sub = st.task.current_sub_name().to_lowercase();
        let main = st.task.name.to_lowercase();
        let cur = st.task.task_id as i32;
        if prof.profile_clan_mode.starts_with("auto_create_")
            && !st.has_clan()
            && is_clan_quest_reached(cur, 12, &sub, &main)
        {
            return false;
        }
        if task_ov == 10 {
            return !is_karin_quest_reached(cur, 10, &sub, &main);
        }
        if task_ov == 12 {
            return !is_clan_quest_reached(cur, 12, &sub, &main);
        }
        !is_milestone_task_reached(cur, task_ov, &sub, &main)
    }

    pub fn should_run_quest_now(&self, st: &SessionState, prof: &FarmProfile) -> bool {
        if prof.milestone_mode == "free_farm" {
            return st.is_training_map() || st.task.task_id == 0;
        }
        if st.is_training_map() || st.task.task_id <= 2 {
            return true;
        }
        let sub = st.task.current_sub_name().to_lowercase();
        let main = st.task.name.to_lowercase();
        let cur = st.task.task_id as i32;
        if prof.profile_clan_mode.starts_with("auto_create_")
            && !st.has_clan()
            && is_clan_quest_reached(cur, 12, &sub, &main)
        {
            return false;
        }
        if prof.milestone_mode == "moc_1_karin" {
            return !is_karin_quest_reached(cur, prof.effective_target_task_id(), &sub, &main);
        }
        if prof.milestone_mode == "moc_2_clan" {
            return !is_clan_quest_reached(cur, prof.effective_target_task_id(), &sub, &main);
        }
        if !prof.do_main_quest {
            return false;
        }
        let eff = prof.effective_target_task_id();
        eff > 0 && !is_milestone_task_reached(cur, eff, &sub, &main)
    }

    /// Hard Priority Rule (Law 14): returns `true` when an actual non-grind Main Quest step is active
    /// (tutorial, mob kills, quest drops, NPC turn-ins, Karin/PayPay, NV#16 Challenge),
    /// so optional side features (shop_gear, skill_learn, daily, charm, tdlt, non-full sell) never hijack the wheel.
    pub fn is_active_main_quest_step(
        &self,
        st: &SessionState,
        prof: &FarmProfile,
        surv: &SurvivalEngine,
        task_ov: i32,
        hold_quest_for_group: bool,
    ) -> bool {
        if hold_quest_for_group {
            return false;
        }
        if prof.milestone_mode == "free_farm" {
            return st.is_training_map() || st.task.task_id == 0;
        }
        if st.is_training_map() || st.task.task_id <= 2 || self.was_fighting_quest_boss {
            return true;
        }
        let sub_low = st.task.current_sub_name().to_lowercase();
        let sub_fold = fold_vi(&sub_low);
        if prof.do_main_quest
            && crate::bot::challenge::is_challenge_quest_step(st.task.task_id, st.task.index, &sub_fold)
        {
            return true;
        }
        if prof.is_windt_dhvt_enabled()
            && crate::bot::dhvt_rules::is_on_task20_dhvt(st.task.task_id, st.task.index, st.task.current_sub_name())
        {
            return false;
        }
        if prof.is_windt_stage4_enabled()
            && crate::bot::windt_s4::WinDtStage4Engine::is_nv21_kill_step(st)
        {
            return false;
        }
        if !self.should_run_quest_now_with_override(st, prof, task_ov) {
            return false;
        }
        if surv.boss_power_gate > 0 && st.power < surv.boss_power_gate {
            return false;
        }
        let task_map_id = st.task.current_map_id();
        let task_npc_id = st.task.current_npc_id();
        let is_report = task_npc_id >= 0
            || ["xinphep", "baocao", "noichuyen"].iter().any(|k| sub_fold.contains(k));
        let is_clan_step = !is_report && (sub_fold.contains("banghoi") || sub_fold.contains("gianhapbang"));
        if is_clan_step && !st.has_clan() && prof.profile_clan_mode.starts_with("auto_create_") {
            return false;
        }
        let req_pow = extract_power_requirement(&sub_low);
        if (req_pow > 0 && st.power < req_pow) || (task_map_id == -3 && req_pow <= 0) {
            return false;
        }
        let is_boss_battle = (task_map_id == 46
            || ["thanmeo", "karin", "pay"].iter().any(|k| sub_fold.contains(k)))
            && ["thachdau", "tapluyen", "danhbai", "tieudiet"].iter().any(|k| sub_fold.contains(k));
        if is_boss_battle && st.power < 95_000 && st.task.task_id >= 8 {
            return false;
        }
        true
    }

    /// Returns `(handled, want_quest_combat, status_label, want_switch_zone)`.
    #[allow(clippy::too_many_arguments)]
    pub fn run_quest_step(
        &mut self,
        st: &mut SessionState,
        prof: &FarmProfile,
        world: &SharedWorld,
        surv: &mut SurvivalEngine,
        nav: &mut Navigator,
        shared_loot: &mut LootPickState,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> (bool, bool, String, bool) {
        self.clear_mob_filter();

        if st.is_training_map() {
            st.popup_text = None;
            let home = st.gender as u16 + 21;
            nav.goto(home, st.map_id);
            return (true, false, "Vào Nhà nhận nhiệm vụ đầu".into(), false);
        }

        if let Some(msg) = self.handle_pay_pay_armor_reequip(st, world, now_ms, out) {
            return (true, false, msg, false);
        }

        if let Some(msg) = self.try_attack_quest_boss(st, world, now_ms, out) {
            return (true, false, msg, false);
        }

        if surv.boss_power_gate > 0 && st.power < surv.boss_power_gate {
            return (false, false, String::new(), false);
        }

        let sig = format!("{}:{}:{}:{}", st.task.task_id, st.task.index, st.map_id, st.task.count);
        if sig != self.last_step_sig {
            self.last_step_sig = sig;
            self.step_entered_ms = now_ms;
        }

        if st.task.task_id == 0 {
            let msg = self.run_tutorial_zero(st, nav, world, now_ms, out);
            return (true, false, msg, false);
        }

        if let Some(msg) = self.run_giftcode_step(st, world, nav, now_ms, false, out) {
            return (true, false, msg, false);
        }

        let sub_low = st.task.current_sub_name().to_lowercase();
        let sub_fold = fold_vi(&sub_low);
        let task_map_id = st.task.current_map_id();
        let task_npc_id = st.task.current_npc_id();

        let is_report = task_npc_id >= 0
            || ["xinphep", "baocao", "noichuyen"].iter().any(|k| sub_fold.contains(k));
        let is_clan_step = !is_report && (sub_fold.contains("banghoi") || sub_fold.contains("gianhapbang"));
        if is_clan_step
            || (prof.milestone_mode == "moc_2_clan"
                && st.task.task_id > 12
                && prof.auto_join_clan
                && !prof.target_clan_name.is_empty()
                && !st.has_clan())
        {
            if st.has_clan() {
                let (m_map, m_npc): (u16, i8) = match st.gender {
                    1 => (13, 14),
                    2 => (20, 15),
                    _ => (5, 13),
                };
                if st.map_id != m_map {
                    nav.goto(m_map, st.map_id);
                    return (true, false, "Về gặp Sư phụ trả NV Bang hội".into(), false);
                }
                let msg = self.interact_npc(st, m_npc, now_ms, out);
                return (true, false, msg, false);
            }
            if prof.profile_clan_mode.starts_with("auto_create_") {
                return (false, false, String::new(), false);
            }
            if prof.auto_join_clan || prof.effective_target_task_id() > 12 {
                let q = if !prof.target_clan_name.is_empty() {
                    prof.target_clan_name.clone()
                } else {
                    ["a", "n", "t", "h"][(self.clan_join_attempts / 2) % 4].to_string()
                };
                let msg = self.run_auto_join_clan(st, &q, now_ms, out);
                return (true, false, msg, false);
            }
            return (false, false, String::new(), false);
        }

        let req_pow = extract_power_requirement(&sub_low);
        if (req_pow > 0 && st.power < req_pow) || (task_map_id == -3 && req_pow <= 0) {
            return (false, false, String::new(), false);
        }
        // Yield NV #20.1 (Đại hội võ thuật) to integrated `DhvtEngine` (so `"farm"` wait mode falls through to FARM cleanly)
        if prof.is_windt_dhvt_enabled()
            && crate::bot::dhvt_rules::is_on_task20_dhvt(st.task.task_id, st.task.index, st.task.current_sub_name())
        {
            return (false, false, String::new(), false);
        }
        // Yield NV #21.0 (Trung Úy Trắng · Doanh Trại) to integrated `WinDtStage4Engine`
        if prof.is_windt_stage4_enabled()
            && crate::bot::windt_s4::WinDtStage4Engine::is_nv21_kill_step(st)
        {
            return (false, false, String::new(), false);
        }

        if task_npc_id < 0 && sub_fold.contains("ketban") {
            let (msg, sw) = self.run_make_friend(st, &sub_fold, nav, now_ms, out);
            return (true, false, msg, sw);
        }

        if st.map_id != 47 {
            self.pay_pay_seen_at_ms = 0;
        }
        if is_pay_pay_encounter_step(st.task.task_id, st.task.index, &sub_fold) {
            if st.map_id != 47 && st.map_id != 46 {
                nav.goto(47, st.map_id);
                return (true, false, "Tới Rừng Karin gặp Bò Mộng".into(), false);
            }
            if st.map_id == 47 {
                let tau_vis = find_tau_pay_pay(st).is_some();
                if tau_vis {
                    self.pay_pay_seen_at_ms = now_ms;
                }
                if !tau_vis && (self.pay_pay_seen_at_ms == 0 || now_ms - self.pay_pay_seen_at_ms >= 12_000) {
                    let msg = self.interact_npc(st, 17, now_ms, out);
                    return (true, false, msg, false);
                }
                nav.goto(46, st.map_id);
                return (true, false, "Leo Tháp Karin tránh Tàu 77".into(), false);
            }
            let msg = self.interact_npc(st, 18, now_ms, out);
            return (true, false, msg, false);
        }

        let is_boss_battle = (task_map_id == 46
            || ["thanmeo", "karin", "pay"].iter().any(|k| sub_fold.contains(k)))
            && ["thachdau", "tapluyen", "danhbai", "tieudiet"].iter().any(|k| sub_fold.contains(k));
        if is_boss_battle && st.power < 95_000 && st.task.task_id >= 8 {
            surv.set_boss_power_gate(140_000);
            return (false, false, String::new(), false);
        }

        let Some(dst_map) = resolve_effective_map_id(
            st,
            task_map_id,
            task_npc_id,
            &sub_low,
            &sub_fold,
            now_ms,
            self.step_entered_ms,
            surv,
        ) else {
            return (false, false, String::new(), false);
        };

        if st.map_id != dst_map {
            if matches!(st.map_id, 46 | 1) && dst_map == 47 && Self::is_pay_pay_battle_step(st) {
                if let Some(msg) = self.try_unequip_armor_at_karin(st, world, now_ms, out) {
                    return (true, false, msg, false);
                }
            }
            nav.goto(dst_map, st.map_id);
            return (true, false, format!("Đi map {} làm NV", dst_map), false);
        }

        nav.cancel();

        if let Some(q_item) = self.find_quest_ground_item(st, world, shared_loot, &sub_fold, task_npc_id, now_ms) {
            let tdlt_active = SurvivalEngine::is_tdlt_active(st, now_ms);
            let _ = shared_loot.step_pick_item(
                st,
                &q_item,
                now_ms,
                tdlt_active,
                false,
                96,
                420,
                500,
                6,
                20_000,
                out,
            );
            return (true, false, format!("Nhặt vật phẩm NV #{}", q_item.template_id), false);
        }

        if task_npc_id >= 0
            || (matches!(st.map_id, 5 | 13 | 20)
                && ((st.task.task_id == 20 && st.task.index >= 2)
                    || (st.task.task_id == 21 && st.task.index == 2)))
        {
            let mut eff_npc = task_npc_id;
            if (eff_npc < 0 || (st.task.task_id >= 11 && eff_npc <= 2)) && matches!(st.map_id, 5 | 13 | 20) {
                eff_npc = match st.map_id { 13 => 14, 20 => 15, _ => 13 };
            }
            let msg = self.interact_npc(st, eff_npc, now_ms, out);
            return (true, false, msg, false);
        }

        if should_use_combat(st.task.task_id, st.task.index, st.task.current_sub_count(), dst_map, &sub_fold) {
            self.configure_mob_filter(st.task.task_id, st.task.index, dst_map, &sub_low, &sub_fold);
            let has_match = st.mobs.iter().any(|m| self.matches_preferred_mob(m, world));
            if self.strict_preferred_mob && !st.mobs.is_empty() && !has_match {
                let on_map = now_ms - st.map_entered_ms;
                if let Some(hm) = get_hint_map_for_mob(self.preferred_mob_keyword, st.gender) {
                    if on_map >= 3800 && hm != st.map_id && !surv.is_map_locked(hm, st.task.task_id as i32) {
                        nav.goto(hm, st.map_id);
                        return (true, false, format!("Sang map {} tìm {}", hm, self.preferred_mob_keyword), false);
                    }
                }
                // Rule 14: NEVER disable strict_preferred_mob on a known mob-specific quest!
                // Wait for respawn or switch zone; never farm trash mobs.
            }
            return (true, true, format!("Làm {}", task_title(st)), false);
        }

        let msg = self.run_explore_at_map(st, &sub_fold, now_ms, out);
        (true, false, msg, false)
    }

    fn configure_mob_filter(&mut self, task_id: i16, index: i8, dst_map: u16, sub_low: &str, sub_fold: &str) {
        self.clear_mob_filter();
        let kw = extract_mob_keyword(sub_low);
        if !kw.is_empty() {
            self.preferred_mob_keyword = kw;
            self.preferred_mob_ids = get_mob_template_ids(kw);
            self.strict_preferred_mob = true;
            return;
        }
        if sub_fold.contains("7sao") || sub_fold.contains("ngocrong") || (task_id == 8 && index == 1) {
            self.preferred_mob_ids = &[10, 11, 12];
            self.preferred_mob_keyword = match dst_map { 12 => "phi long mẹ", 18 => "quỷ bay mẹ", _ => "thằn lằn mẹ" };
            self.strict_preferred_mob = true;
        }
    }

    pub fn run_tutorial_zero(
        &mut self,
        st: &mut SessionState,
        nav: &mut Navigator,
        world: &SharedWorld,
        now_ms: i64,
        out: &mut Vec<Packet>,
    ) -> String {
        let home_map = st.gender as u16 + 21;
        let idx = st.task.index;
        st.popup_text = None;
        if idx == 0 && st.map_id == home_map {
            nav.goto(st.gender as u16 * 7, st.map_id);
            return "NV [0.0]: Ra làng".into();
        }
        if idx == 0 {
            let map_w = st.map_grid.as_ref().map(|g| g.pxw()).unwrap_or(600);
            let fy = st.map_grid.as_ref().map(|g| g.find_floor_y(&st.tile_types, map_w / 2, st.cy)).unwrap_or(st.cy);
            move_toward(st, map_w / 2, fy, 180, true, now_ms, &mut self.last_move_ms, out);
            return "NV [0.0]: Chạy tới cửa nhà".into();
        }
        if st.map_id != home_map {
            nav.goto(home_map, st.map_id);
            return "NV [0.1]: Vào Nhà gặp Ông".into();
        }
        let elder = {
            let n = st.task.current_npc_id();
            if n >= 0 { n } else { home_elder_npc_id(st.gender) }
        };
        if idx == 3 {
            // Take Radar (type 4) or first box item
            let box_idx = st.box_items.iter().flatten()
                .find(|it| world.item_type(it.template_id) == 4)
                .or_else(|| st.box_items.iter().flatten().next())
                .map(|it| it.index_ui);
            if let Some(bi) = box_idx {
                if now_ms - self.last_action_ms >= 750 {
                    self.last_action_ms = now_ms;
                    out.push(tx::get_item(0, bi));
                }
                return "NV [0.3]: Lấy Rađa từ rương đồ".into();
            }
            let has_radar_body = st.body.get(4).and_then(|o| o.as_ref()).is_some();
            if !has_radar_body {
                if let Some(ri) = st.bag.iter().flatten().find(|it| world.item_type(it.template_id) == 4).map(|it| it.index_ui) {
                    if now_ms - self.last_action_ms >= 750 {
                        self.last_action_ms = now_ms;
                        out.push(tx::get_item(4, ri));
                    }
                    return "NV [0.3]: Mang Rađa".into();
                }
            }
            return self.interact_npc(st, elder, now_ms, out);
        }
        if idx == 4 && st.menu.is_none() && st.magic_tree.curr_peas > 0 && now_ms - self.last_action_ms >= 1000 {
            self.last_action_ms = now_ms;
            out.push(tx::magic_tree(1));
            return "NV [0.4]: Hái đậu thần".into();
        }
        self.interact_npc(st, elder, now_ms, out)
    }

    pub fn interact_npc(&mut self, st: &mut SessionState, npc_id: i8, now_ms: i64, out: &mut Vec<Packet>) -> String {
        if let Some(menu) = st.menu.clone() {
            if now_ms - self.last_menu_click_ms >= 850 {
                self.last_menu_click_ms = now_ms;
                self.last_npc_open_ms = now_ms + 800;
                let idx = choose_quest_menu_index(&menu.options);
                let sub_idx = menu
                    .sub_options
                    .get(idx as usize)
                    .filter(|s| !s.is_empty())
                    .map(|s| choose_quest_menu_index(s))
                    .unwrap_or(0);
                st.menu = None;
                out.push(if menu.use_cmd22 || menu.is_magic_tree {
                    tx::menu(menu.npc_id as i8, idx, sub_idx)
                } else {
                    tx::confirm_menu(menu.npc_id, idx)
                });
            }
            return format!("Chọn menu NPC#{}", menu.npc_id);
        }
        st.popup_text = None;
        let Some(npc) = st.npcs.iter().find(|n| n.template_id == npc_id).cloned() else {
            return format!("Chờ NPC#{}...", npc_id);
        };
        if st.map_id == 46 && npc.status == 15 {
            return "Chờ Thần Mèo vào thế...".into();
        }
        if move_toward(st, npc.x, npc.y, 180, false, now_ms, &mut self.last_move_ms, out)
            && now_ms - self.last_npc_open_ms >= 1300
        {
            self.last_npc_open_ms = now_ms;
            st.last_opened_npc_id = npc_id as i16;
            out.push(tx::open_menu(npc_id as i16));
        }
        format!("Đối thoại NPC#{}", npc_id)
    }

    fn run_explore_at_map(&mut self, st: &mut SessionState, sub_fold: &str, now_ms: i64, out: &mut Vec<Packet>) -> String {
        if st.map_id == 46 && now_ms - self.step_entered_ms >= 1200 {
            return self.interact_npc(st, 18, now_ms, out);
        }
        let map_w = st.map_grid.as_ref().map(|g| g.pxw()).unwrap_or(1000);
        if matches!(st.map_id, 42..=44) && (sub_fold.contains("saobang") || sub_fold.contains("duabe") || st.task.task_id == 3) {
            let left_x = (map_w / 6).clamp(48, 120);
            let right_x = (map_w - 110).max(left_x + 120);
            let mut dst_x = if self.sao_bang_right { right_x } else { left_x };
            if (st.cx - dst_x).abs() <= 56 || (self.sao_bang_flip_ms > 0 && now_ms - self.sao_bang_flip_ms >= 7000) {
                self.sao_bang_right = !self.sao_bang_right;
                self.sao_bang_flip_ms = now_ms;
                dst_x = if self.sao_bang_right { right_x } else { left_x };
            } else if self.sao_bang_flip_ms == 0 {
                self.sao_bang_flip_ms = now_ms;
            }
            let fy = st.map_grid.as_ref().map(|g| g.find_floor_y(&st.tile_types, dst_x, st.cy)).unwrap_or(st.cy);
            move_toward(st, dst_x, fy, 180, false, now_ms, &mut self.last_move_ms, out);
            return "Quét vách núi tìm Đứa bé / Sao băng...".into();
        }
        let tx = (map_w / 2).max(60);
        let fy = st.map_grid.as_ref().map(|g| g.find_floor_y(&st.tile_types, tx, st.cy)).unwrap_or(st.cy);
        move_toward(st, tx, fy, 180, false, now_ms, &mut self.last_move_ms, out);
        format!("Hoàn tất bước {}", task_title(st))
    }
}
