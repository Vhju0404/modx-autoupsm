use std::collections::HashSet;

use crate::bot::clan::ClanCoordinator;
use crate::bot::fsm::BotEvent;
use crate::bot::profile::FarmProfile;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::{ClanEmblem, ItemMapState, SessionState};
use crate::text::fold_vi;
use crate::world::shared::SharedWorld;
use crate::world::xmap::{move_toward, Navigator};

pub const MANUAL_PICK_INTERVAL_MS: i64 = 2_000;
pub const MULE_HOME_ACK_TIMEOUT_MS: i64 = 65_000;

/// Mirror of `UpSmClanCreate.cs`:
/// - `gold_mule`: picks quiet map + empty zone -> waits for receiver & 0 strangers -> Black Flag (`flag=8`)
///   self-attack (`tx::attack_char(me)`) -> returns home & waits for `gold_pump_ack` (or 65s timeout).
/// - Founder (SLL Pipeline or Profile NV #12): gathers gold (via `gold_mule` 2s manual pick loop, `daily_quest`, or `farm`)
///   -> `cmd -46 action 1` loads emblems -> picks cheapest gold emblem (`luong == 0`, prefer 10k) -> `cmd -46 action 2` creates clan.
#[derive(Default)]
pub struct ClanCreateEngine {
    pub is_gold_mule: bool,

    // Gold mule state
    mule_receiver_id: String,
    mule_receiver_char: String,
    mule_spot_map: i32,
    mule_spot_zone: i8,
    mule_allowed_chars: HashSet<String>,
    mule_receiver_ready: bool,
    mule_spot_announced: bool,
    mule_waiting_ack: bool,
    mule_dropped_at_ms: i64,
    mule_zone_ask_ms: i64,
    mule_flag_ms: i64,
    mule_hit_ms: i64,
    mule_dead_ms: i64,
    mule_drop_x: i16,
    mule_drop_y: i16,
    mule_sent_drop_event: bool,

    // Auto-create founder state
    pub auto_create_active: bool,
    pub create_method: String,
    pub create_gold_need: i64,
    pub create_name_prefix: String,
    pub is_sll_pipeline_create: bool,
    pub is_squad_leader_create: bool,
    pub create_daily_override: bool,
    pub create_daily_level: i32,
    pub create_daily_mob: bool,
    pub create_daily_gold: bool,
    pub create_daily_kill: bool,
    pub create_daily_thief: bool,

    name_suffix: i32,
    last_emblem_req_ms: i64,
    last_create_send_ms: i64,
    created_event_sent: bool,

    // Receiver pump state (2s manual pick loop)
    rec_loot: crate::bot::loot_pick::LootPickState,
    rec_paired: bool,
    rec_paired_at_ms: i64,
    rec_spot_map: i32,
    rec_spot_zone: i8,
    rec_dropped: bool,
    rec_drop_x: i16,
    rec_drop_y: i16,
    rec_last_need_ms: i64,
    rec_last_ready_ms: i64,
    rec_last_pick_ms: i64,
    rec_gold_before_pick: i64,
    rec_zone_switch_ms: i64,
    rec_move_ms: i64,
}

impl ClanCreateEngine {
    pub fn configure_role(&mut self, account_role: &str) {
        self.is_gold_mule = account_role.trim().eq_ignore_ascii_case("gold_mule");
        self.mule_spot_map = -1;
        self.mule_spot_zone = -1;
        self.rec_spot_map = -1;
        self.rec_spot_zone = -1;
        self.rec_gold_before_pick = -1;
        if self.create_gold_need <= 0 {
            self.create_gold_need = 10_000;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn apply_create_assign(
        &mut self,
        method: &str,
        gold_need: i64,
        prefix: &str,
        sll: bool,
        squad_leader: bool,
        d_lvl: i32,
        d_mob: bool,
        d_gold: bool,
        d_kill: bool,
        d_thief: bool,
    ) {
        self.auto_create_active = true;
        let m = method.trim().to_ascii_lowercase();
        self.create_method = if m.is_empty() { "gold_mule".into() } else { m };
        self.create_gold_need = if gold_need > 0 { gold_need } else { 10_000 };
        self.create_name_prefix = prefix.trim().to_string();
        self.is_sll_pipeline_create = sll;
        self.is_squad_leader_create = squad_leader;
        self.create_daily_override = self.create_method == "daily_quest";
        self.create_daily_level = d_lvl.clamp(0, 2);
        self.create_daily_mob = d_mob;
        self.create_daily_gold = d_gold;
        self.create_daily_kill = d_kill;
        self.create_daily_thief = d_thief;
        self.created_event_sent = false;
        self.last_emblem_req_ms = 0;
        self.last_create_send_ms = 0;
        self.reset_receiver_pump();
    }

    pub fn clear_create_assign(&mut self) {
        self.auto_create_active = false;
        self.is_sll_pipeline_create = false;
        self.is_squad_leader_create = false;
        self.create_daily_override = false;
        self.reset_receiver_pump();
    }

    pub fn apply_gold_pump_assign_mule(
        &mut self,
        rec_id: &str,
        rec_char: &str,
        spot_map: i32,
        spot_zone: i8,
        allowed: Vec<String>,
    ) {
        self.mule_receiver_id = rec_id.trim().to_string();
        self.mule_receiver_char = rec_char.trim().to_string();
        self.mule_spot_map = spot_map;
        self.mule_spot_zone = spot_zone;
        self.mule_allowed_chars.clear();
        for a in allowed {
            let norm = a.trim().to_lowercase();
            if !norm.is_empty() {
                self.mule_allowed_chars.insert(norm);
            }
        }
        if !self.mule_receiver_char.is_empty() {
            self.mule_allowed_chars.insert(self.mule_receiver_char.to_lowercase());
        }
        self.mule_receiver_ready = false;
        self.mule_spot_announced = false;
        self.mule_waiting_ack = false;
        self.mule_sent_drop_event = false;
        self.mule_dead_ms = 0;
    }

    pub fn apply_gold_receiver_ready(&mut self, rec_id: &str, rec_char: &str) {
        if self.mule_receiver_id.is_empty() || self.mule_receiver_id == rec_id.trim() {
            self.mule_receiver_ready = true;
            if !rec_char.trim().is_empty() {
                self.mule_receiver_char = rec_char.trim().to_string();
                self.mule_allowed_chars.insert(self.mule_receiver_char.to_lowercase());
            }
        }
    }

    pub fn on_reconnect(&mut self) {
        self.rec_loot.clear();
        self.mule_dead_ms = 0;
        self.last_emblem_req_ms = 0;
        self.last_create_send_ms = 0;
        self.rec_last_ready_ms = 0;
        self.rec_last_need_ms = 0;
    }

    pub fn apply_gold_pump_cancel(&mut self) {
        if self.is_gold_mule {
            self.apply_gold_pump_ack();
        } else {
            self.reset_receiver_pump();
        }
    }

    pub fn apply_gold_pump_ack(&mut self) {
        self.mule_waiting_ack = false;
        self.mule_receiver_id.clear();
        self.mule_receiver_char.clear();
        self.mule_receiver_ready = false;
        self.mule_spot_announced = false;
        self.mule_sent_drop_event = false;
        self.mule_dead_ms = 0;
    }

    pub fn apply_gold_pump_assign_receiver(&mut self, spot_map: i32, spot_zone: i8, gold_need: i64) {
        self.rec_paired = true;
        self.rec_paired_at_ms = 0;
        self.rec_spot_map = spot_map;
        self.rec_spot_zone = spot_zone;
        if gold_need > 0 {
            self.create_gold_need = gold_need;
        }
        self.rec_dropped = false;
        self.rec_last_ready_ms = 0;
    }

    pub fn apply_gold_pump_dropped(&mut self, spot_map: i32, spot_zone: i8, drop_x: i16, drop_y: i16) {
        self.rec_paired = true;
        if spot_map >= 0 {
            self.rec_spot_map = spot_map;
        }
        if spot_zone >= 0 {
            self.rec_spot_zone = spot_zone;
        }
        self.rec_dropped = true;
        self.rec_drop_x = drop_x;
        self.rec_drop_y = drop_y;
    }

    pub fn on_server_notice(&mut self, text: &str) {
        if !self.auto_create_active || text.trim().is_empty() {
            return;
        }
        let f = fold_vi(text);
        if [
            "datontai", "trungten", "tenbangkhonghople",
            "alreadyexist", "alreadyused", "invalidname", "duplicate",
            "sudahada", "namatidakvalid", "sudahdigunakan",
        ]
        .iter()
        .any(|k| f.contains(k))
        {
            self.name_suffix += 1;
            self.last_create_send_ms = 0;
        }
    }

    pub fn is_gold_item(it: &ItemMapState, world: &SharedWorld) -> bool {
        matches!(it.template_id, 76 | 188 | 189 | 190) || world.item_type(it.template_id) == 9
    }

    pub fn pick_cheapest_gold_emblem<'a>(
        emblems: &'a [ClanEmblem],
        xu: i64,
        prefer_xu: i64,
    ) -> Option<&'a ClanEmblem> {
        let mut cheapest: Option<&ClanEmblem> = None;
        for emb in emblems {
            if emb.luong > 0 || emb.xu <= 0 || (emb.xu as i64) > xu {
                continue;
            }
            if emb.xu as i64 == prefer_xu {
                return Some(emb);
            }
            if cheapest.map(|c| emb.xu < c.xu).unwrap_or(true) {
                cheapest = Some(emb);
            }
        }
        cheapest
    }

    pub fn build_clan_name(prefix: &str, char_name: &str, attempt: i32) -> String {
        let mut base = if !prefix.trim().is_empty() {
            prefix.trim().to_string()
        } else {
            let cn = char_name.trim();
            if cn.is_empty() { "Clan".to_string() } else { cn.to_string() }
        };
        if base.len() < 4 {
            base.push_str("HT");
        }
        if attempt <= 0 {
            return base.chars().take(15).collect();
        }
        let suffix = attempt.to_string();
        let max_base = 15usize.saturating_sub(suffix.chars().count());
        let mut out: String = base.chars().take(max_base).collect();
        out.push_str(&suffix);
        out
    }

    pub fn should_activate_profile_auto_create(
        &self,
        _st: &SessionState,
        _prof: &FarmProfile,
        _sll_pipeline_active: bool,
    ) -> bool {
        // Swarm luôn chạy dưới Go QLTK Supervisor -> Go bầu đúng 1 Founder/10 acc để kéo cả đội vào chung 1 Bang!
        false
    }

    pub fn wants_daily_quest_for_gold(
        &self,
        st: &SessionState,
        _prof: &FarmProfile,
        _sll_pipeline_active: bool,
    ) -> bool {
        if self.is_gold_mule || st.has_clan() {
            return false;
        }
        self.auto_create_active && self.create_method == "daily_quest" && st.xu < self.create_gold_need
    }

    pub fn tick_gold_mule(
        &mut self,
        st: &mut SessionState,
        world: &SharedWorld,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
        events: &mut Vec<BotEvent>,
    ) -> String {
        let home_map = 21u16 + (st.gender.clamp(0, 2) as u16);

        if st.is_die || st.hp <= 0 {
            if !self.mule_sent_drop_event && !self.mule_receiver_id.is_empty() {
                self.mule_sent_drop_event = true;
                self.mule_waiting_ack = true;
                self.mule_dropped_at_ms = now_ms;
                events.push(BotEvent::Custom(
                    "gold_dropped".into(),
                    format!(
                        "{}|{}|{}|{}|{}|{}",
                        self.mule_receiver_id,
                        st.map_id,
                        st.zone_id,
                        self.mule_drop_x,
                        self.mule_drop_y,
                        st.char_id
                    ),
                ));
            }
            if self.mule_dead_ms == 0 {
                self.mule_dead_ms = now_ms;
            }
            if now_ms - self.mule_dead_ms >= 1_200 {
                self.mule_dead_ms = now_ms;
                out.push(tx::return_town_from_dead());
            }
            return "Nhả vàng: đã chết -> bấm về nhà chờ acc kia nhặt...".into();
        }
        self.mule_dead_ms = 0;

        if self.mule_waiting_ack {
            if now_ms - self.mule_dropped_at_ms >= MULE_HOME_ACK_TIMEOUT_MS {
                self.apply_gold_pump_ack();
                return "Nhả vàng: hết timeout chờ nhặt -> sẵn sàng lượt mới".into();
            }
            if st.map_id != home_map {
                nav.goto(home_map, st.map_id);
                return "Nhả vàng: về nhà đứng chờ acc kia nhặt...".into();
            }
            if st.c_flag != 0 && now_ms - self.mule_flag_ms >= 3_000 {
                self.mule_flag_ms = now_ms;
                out.push(tx::get_flag(1, 0));
            }
            let rem = ((MULE_HOME_ACK_TIMEOUT_MS - (now_ms - self.mule_dropped_at_ms)).max(0)) / 1000;
            return format!("Nhả vàng: đang ở nhà chờ {} nhặt ({}s)...", self.mule_receiver_char, rem);
        }

        if self.mule_receiver_id.is_empty() {
            if st.map_id != home_map {
                nav.goto(home_map, st.map_id);
            }
            return format!("Nhả vàng ({} vàng): đang trực chờ yêu cầu...", st.xu);
        }

        let dst_map = if self.mule_spot_map >= 0 {
            self.mule_spot_map as u16
        } else {
            42u16 + (st.gender.clamp(0, 2) as u16)
        };
        if st.map_id != dst_map {
            self.mule_spot_announced = false;
            nav.goto(dst_map, st.map_id);
            return format!("Nhả vàng: đi tới Map {}...", dst_map);
        }

        if self.has_stranger_in_zone(st) {
            self.mule_spot_announced = false;
            if self.try_switch_empty_zone(st, now_ms, out) {
                return "Nhả vàng: có người lạ -> đổi khu trống khác...".into();
            }
        } else if self.mule_spot_zone >= 0 && st.zone_id != self.mule_spot_zone {
            if !crate::bot::challenge::should_wait_challenge_zone_settle(now_ms, st.map_entered_ms)
                && now_ms - self.mule_zone_ask_ms >= 3_000
            {
                self.mule_zone_ask_ms = now_ms;
                out.push(tx::request_change_zone(self.mule_spot_zone));
            }
            return format!("Nhả vàng: sang khu K{}...", self.mule_spot_zone);
        } else if self.mule_spot_zone < 0 && !self.mule_spot_announced && st.zone_id <= 1 {
            if self.try_switch_empty_zone(st, now_ms, out) {
                return "Nhả vàng: tìm khu vắng 0 người...".into();
            }
        }

        if !self.mule_spot_announced {
            self.mule_spot_announced = true;
            self.mule_spot_zone = st.zone_id;
            events.push(BotEvent::Custom(
                "gold_mule_spot".into(),
                format!("{}|{}|{}", self.mule_receiver_id, st.map_id, st.zone_id),
            ));
        }

        let rec_visible = !self.mule_receiver_char.is_empty()
            && st.others.iter().any(|c| c.name.trim().eq_ignore_ascii_case(&self.mule_receiver_char));
        if !self.mule_receiver_ready && !rec_visible {
            return format!("Nhả vàng: đứng K{} chờ {} tới...", st.zone_id, self.mule_receiver_char);
        }

        if st.c_flag != 8 {
            if now_ms - self.mule_flag_ms >= 3_000 {
                self.mule_flag_ms = now_ms;
                out.push(tx::get_flag(1, 8));
            }
            return "Nhả vàng: bật cờ đen chuẩn bị tự sát...".into();
        }

        if now_ms - self.mule_hit_ms >= 950 {
            if let Some(sk_tpl) = pick_any_attack_skill_tpl(st, world) {
                self.mule_hit_ms = now_ms;
                self.mule_drop_x = st.cx;
                self.mule_drop_y = st.cy;
                if st.selected_skill_tpl != sk_tpl {
                    st.selected_skill_tpl = sk_tpl;
                    out.push(tx::select_skill(sk_tpl));
                }
                out.push(tx::attack_char(st.char_id, st.cdir));
            }
        }
        format!("Nhả vàng: đang tự đánh chết bản thân cho {}...", self.mule_receiver_char)
    }

    pub fn tick_founder(
        &mut self,
        st: &mut SessionState,
        prof: &FarmProfile,
        world: &SharedWorld,
        nav: &mut Navigator,
        clan: &mut ClanCoordinator,
        now_ms: i64,
        out: &mut Vec<Packet>,
        events: &mut Vec<BotEvent>,
    ) -> Option<(&'static str, String)> {
        if self.is_gold_mule {
            return None;
        }
        if !self.auto_create_active && self.should_activate_profile_auto_create(st, prof, clan.is_clone_pipeline_active()) {
            let method = match prof.profile_clan_mode.as_str() {
                "auto_create_gold_mule" => "gold_mule",
                "auto_create_daily" => "daily_quest",
                _ => "farm",
            };
            self.apply_create_assign(
                method,
                10_000,
                "",
                false,
                true,
                prof.daily_level,
                prof.daily_do_mob,
                prof.daily_do_gold,
                prof.daily_do_kill,
                prof.daily_do_thief,
            );
        }
        if !self.auto_create_active {
            return None;
        }

        if st.has_clan() {
            if !self.created_event_sent {
                self.created_event_sent = true;
                events.push(BotEvent::Custom(
                    "clan_created".into(),
                    format!(
                        "{}|{}|{}|{}|{}",
                        st.clan_id,
                        st.clan_name.trim(),
                        st.clan_curr_member.max(1),
                        st.clan_max_member.max(10),
                        st.char_name.trim()
                    ),
                ));
            }
            let promote = self.is_sll_pipeline_create || self.is_squad_leader_create;
            self.auto_create_active = false;
            self.is_sll_pipeline_create = false;
            self.is_squad_leader_create = false;
            self.reset_receiver_pump();
            if promote {
                clan.promote_to_auto_leader();
                return Some((
                    "CLAN_LEADER",
                    format!("Đã tạo Bang [{}] -> trực duyệt kéo cả đội vào!", st.clan_name),
                ));
            }
            return None;
        }

        if self.rec_gold_before_pick >= 0 && st.xu > self.rec_gold_before_pick {
            self.rec_gold_before_pick = st.xu;
            events.push(BotEvent::Custom("gold_picked".into(), st.xu.to_string()));
            self.rec_dropped = false;
        }

        if st.xu >= self.create_gold_need {
            self.reset_receiver_pump();
            if st.clan_emblems.is_empty() {
                if now_ms - self.last_emblem_req_ms >= 3_500 {
                    self.last_emblem_req_ms = now_ms;
                    out.push(tx::get_clan(1, -1, ""));
                }
                return Some(("CLAN", "Đủ vàng -> tải danh sách phù hiệu tạo Bang...".into()));
            }
            let Some(emb) = Self::pick_cheapest_gold_emblem(&st.clan_emblems, st.xu, self.create_gold_need).cloned() else {
                if now_ms - self.last_emblem_req_ms >= 8_000 {
                    self.last_emblem_req_ms = now_ms;
                    out.push(tx::get_clan(1, -1, ""));
                }
                return Some(("CLAN", format!("Chưa thấy phù hiệu <= {} vàng...", st.xu)));
            };
            if now_ms - self.last_create_send_ms >= 4_000 {
                self.last_create_send_ms = now_ms;
                let cname = Self::build_clan_name(&self.create_name_prefix, &st.char_name, self.name_suffix);
                out.push(tx::get_clan(2, emb.id, &cname));
                return Some(("CLAN", format!("Gửi tạo Bang [{}] (phù hiệu {} vàng)...", cname, emb.xu)));
            }
            return Some(("CLAN", "Đang chờ server xác nhận tạo Bang...".into()));
        }

        if self.create_method == "gold_mule" {
            return Some(self.tick_gold_receiver(st, world, nav, now_ms, out, events));
        }
        None
    }

    fn tick_gold_receiver(
        &mut self,
        st: &mut SessionState,
        world: &SharedWorld,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
        events: &mut Vec<BotEvent>,
    ) -> (&'static str, String) {
        if self.rec_gold_before_pick >= 0 && st.xu > self.rec_gold_before_pick {
            self.rec_gold_before_pick = st.xu;
            events.push(BotEvent::Custom("gold_picked".into(), st.xu.to_string()));
            self.rec_dropped = false;
            if st.xu >= self.create_gold_need {
                self.reset_receiver_pump();
                return ("CLAN", "Đã nhặt đủ vàng tạo Bang!".into());
            }
        }

        if self.rec_paired {
            if self.rec_paired_at_ms == 0 {
                self.rec_paired_at_ms = now_ms;
            } else if now_ms - self.rec_paired_at_ms >= 125_000 {
                self.reset_receiver_pump();
            }
        }
        if !self.rec_paired {
            if now_ms - self.rec_last_need_ms >= 8_000 {
                self.rec_last_need_ms = now_ms;
                events.push(BotEvent::Custom(
                    "gold_need".into(),
                    format!("{}|{}|{}", self.create_gold_need, st.gender, st.char_name.trim()),
                ));
            }
            return (
                "CLAN",
                format!("Thiếu vàng tạo Bang ({}/{}) -> gọi Acc Nhả Vàng...", st.xu, self.create_gold_need),
            );
        }

        if self.rec_spot_map >= 0 && st.map_id != self.rec_spot_map as u16 {
            nav.goto(self.rec_spot_map as u16, st.map_id);
            return ("TRAVEL", format!("Chạy tới Map {} nhận vàng tạo Bang...", self.rec_spot_map));
        }

        if self.rec_spot_zone >= 0 && st.zone_id != self.rec_spot_zone {
            if !crate::bot::challenge::should_wait_challenge_zone_settle(now_ms, st.map_entered_ms)
                && now_ms - self.rec_zone_switch_ms >= 3_000
            {
                self.rec_zone_switch_ms = now_ms;
                out.push(tx::request_change_zone(self.rec_spot_zone));
            }
            return ("ZONE", format!("Vào K{} nhận vàng tạo Bang...", self.rec_spot_zone));
        }

        if !self.rec_dropped && now_ms - self.rec_last_ready_ms >= 5_000 {
            self.rec_last_ready_ms = now_ms;
            events.push(BotEvent::Custom(
                "gold_spot_ready".into(),
                format!("{}|{}|{}", st.map_id, st.zone_id, st.char_name.trim()),
            ));
        }

        let nearest_gold = st
            .items
            .iter()
            .filter(|it| {
                !self.rec_loot.is_skipped(&crate::bot::loot_pick::make_loot_key(it), now_ms)
                    && Self::is_gold_item(it, world)
            })
            .min_by_key(|it| (st.cx - it.x).abs() as i32 + (st.cy - it.y).abs() as i32)
            .cloned();
        if let Some(gold) = nearest_gold {
            if self.rec_gold_before_pick < 0 {
                self.rec_gold_before_pick = st.xu;
            }
            let res = self.rec_loot.step_pick_item(
                st, &gold, now_ms, false, false, 120, MANUAL_PICK_INTERVAL_MS, 500, 12, 10_000, out,
            );
            if res == crate::bot::loot_pick::LootStepResult::Moved {
                return ("CLAN", "Đáp sát bãi vàng để nhặt...".into());
            }
            return ("CLAN", format!("Đang nhặt vàng thủ công (2s/lần, hiện có {})...", st.xu));
        }

        if self.rec_dropped && self.rec_drop_x > 0 && (st.cx - self.rec_drop_x).abs() > 48 {
            let gy = st
                .map_grid
                .as_ref()
                .map(|g| g.find_floor_y(&st.tile_types, self.rec_drop_x, self.rec_drop_y))
                .unwrap_or(self.rec_drop_y);
            let _ = move_toward(st, self.rec_drop_x, gy, 180, true, now_ms, &mut self.rec_move_ms, out);
        }
        (
            "CLAN",
            if self.rec_dropped {
                "Chờ bãi vàng hiện ra để nhặt (2s/lần)...".into()
            } else {
                format!("Đứng K{} chờ Acc Nhả Vàng tự sát...", st.zone_id)
            },
        )
    }

    fn reset_receiver_pump(&mut self) {
        self.rec_paired = false;
        self.rec_paired_at_ms = 0;
        self.rec_loot.clear();
        self.rec_spot_map = -1;
        self.rec_spot_zone = -1;
        self.rec_dropped = false;
        self.rec_drop_x = 0;
        self.rec_drop_y = 0;
        self.rec_gold_before_pick = -1;
        self.rec_last_need_ms = 0;
        self.rec_last_ready_ms = 0;
        self.rec_last_pick_ms = 0;
    }

    fn has_stranger_in_zone(&self, st: &SessionState) -> bool {
        st.others.iter().any(|c| {
            c.char_id > 0
                && c.char_id != st.char_id
                && !self.mule_allowed_chars.contains(&c.name.trim().to_lowercase())
        })
    }

    fn try_switch_empty_zone(&mut self, st: &SessionState, now_ms: i64, out: &mut Vec<Packet>) -> bool {
        if crate::bot::challenge::should_wait_challenge_zone_settle(now_ms, st.map_entered_ms)
            || now_ms - self.mule_zone_ask_ms < 3_500
        {
            return true;
        }
        self.mule_zone_ask_ms = now_ms;
        if now_ms - st.zones_updated_ms > 5_000 || st.zones.is_empty() {
            out.push(tx::open_ui_zone());
            return true;
        }
        let best = st
            .zones
            .iter()
            .filter(|z| z.zone_id != st.zone_id && z.num_players < z.max_players.max(15))
            .min_by_key(|z| (z.num_players, z.zone_id));
        if let Some(z) = best {
            out.push(tx::request_change_zone(z.zone_id));
            return true;
        }
        false
    }
}

pub fn pick_any_attack_skill_tpl(st: &SessionState, world: &SharedWorld) -> Option<i16> {
    let Ok(meta) = world.meta.read() else { return None };
    for &sid in &st.skill_ids {
        if let Some(sk) = meta.skills.get(&sid) {
            if sk.skill_type == 1 {
                return Some(sk.template_id as i16);
            }
        }
    }
    st.skill_ids.first().and_then(|sid| meta.skills.get(sid).map(|s| s.template_id as i16))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_cheapest_10k_gold_emblem_and_builds_valid_name() {
        let embs = vec![
            ClanEmblem { id: 1, name: "Ngọc".into(), xu: 0, luong: 10 },
            ClanEmblem { id: 2, name: "50k".into(), xu: 50_000, luong: 0 },
            ClanEmblem { id: 3, name: "10k".into(), xu: 10_000, luong: 0 },
        ];
        assert_eq!(ClanCreateEngine::pick_cheapest_gold_emblem(&embs, 12_000, 10_000).unwrap().id, 3);
        assert!(ClanCreateEngine::pick_cheapest_gold_emblem(&embs, 5_000, 10_000).is_none());
        assert_eq!(ClanCreateEngine::build_clan_name("HT", "abc", 0), "HTHT");
        assert_eq!(ClanCreateEngine::build_clan_name("BangSuper", "abc", 2), "BangSuper2");
    }

    #[test]
    fn receiver_manually_picks_gold_every_2s_until_xu_increases() {
        let world = SharedWorld::load(std::path::Path::new("nonexistent"));
        let mut cc = ClanCreateEngine::default();
        cc.configure_role("clone");
        cc.apply_create_assign("gold_mule", 10_000, "HT", true, false, 0, true, false, true, false);
        cc.apply_gold_pump_assign_receiver(42, 7, 10_000);
        cc.apply_gold_pump_dropped(42, 7, 300, 336);

        let mut st = SessionState::default();
        st.char_name = "Founder1".into();
        st.map_id = 42;
        st.zone_id = 7;
        st.cx = 300;
        st.cy = 336;
        st.xu = 500;
        st.items.push(ItemMapState { item_map_id: 88, template_id: 76, x: 300, y: 336, player_id: -1 });

        let prof = FarmProfile::default();
        let mut nav = Navigator::default();
        let mut clan = ClanCoordinator::default();
        let mut out = Vec::new();
        let mut evs = Vec::new();

        // T=2000ms: picks item 88
        let _ = cc.tick_founder(&mut st, &prof, &world, &mut nav, &mut clan, 2_000, &mut out, &mut evs);
        assert_eq!(out.iter().filter(|p| p.cmd == -20).count(), 1);

        // T=3000ms (< 2000ms interval): does NOT spam pick
        out.clear();
        let _ = cc.tick_founder(&mut st, &prof, &world, &mut nav, &mut clan, 3_000, &mut out, &mut evs);
        assert_eq!(out.iter().filter(|p| p.cmd == -20).count(), 0);

        // T=4000ms (2000ms elapsed): retries pick manually!
        out.clear();
        let _ = cc.tick_founder(&mut st, &prof, &world, &mut nav, &mut clan, 4_000, &mut out, &mut evs);
        assert_eq!(out.iter().filter(|p| p.cmd == -20).count(), 1);

        // Server grants gold -> emits gold_picked & requests clan emblems (-46 action 1)
        st.xu = 15_000;
        out.clear();
        evs.clear();
        let _ = cc.tick_founder(&mut st, &prof, &world, &mut nav, &mut clan, 4_500, &mut out, &mut evs);
        assert!(out.iter().any(|p| p.cmd == -46 && p.data == vec![1]));
    }

    #[test]
    fn receiver_unpairs_after_timeout_or_cancel_and_re_emits_gold_need() {
        let world = SharedWorld::load(std::path::Path::new("nonexistent"));
        let mut cc = ClanCreateEngine::default();
        cc.configure_role("clone");
        cc.apply_create_assign("gold_mule", 10_000, "HT", true, false, 0, true, false, true, false);
        cc.apply_gold_pump_assign_receiver(42, 7, 10_000);

        let mut st = SessionState::default();
        st.char_name = "Founder2".into();
        st.map_id = 42;
        st.zone_id = 7;
        st.xu = 500;
        let prof = FarmProfile::default();
        let mut nav = Navigator::default();
        let mut clan = ClanCoordinator::default();
        let mut out = Vec::new();
        let mut evs = Vec::new();

        let _ = cc.tick_founder(&mut st, &prof, &world, &mut nav, &mut clan, 10_000, &mut out, &mut evs);
        assert!(evs.iter().any(|e| matches!(e, BotEvent::Custom(k, _) if k == "gold_spot_ready")));
        assert!(!evs.iter().any(|e| matches!(e, BotEvent::Custom(k, _) if k == "gold_need")));
        evs.clear();

        // Past 125s timeout -> auto resets rec_paired and emits gold_need again
        let _ = cc.tick_founder(&mut st, &prof, &world, &mut nav, &mut clan, 140_000, &mut out, &mut evs);
        assert!(evs.iter().any(|e| matches!(e, BotEvent::Custom(k, _) if k == "gold_need")));

        // Cancel command also immediately unpairs
        cc.apply_gold_pump_assign_receiver(42, 7, 10_000);
        cc.apply_gold_pump_cancel();
        evs.clear();
        let _ = cc.tick_founder(&mut st, &prof, &world, &mut nav, &mut clan, 150_000, &mut out, &mut evs);
        assert!(evs.iter().any(|e| matches!(e, BotEvent::Custom(k, _) if k == "gold_need")));
    }
}
