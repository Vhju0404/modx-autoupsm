use std::collections::{HashMap, HashSet};

use crate::bot::fsm::BotEvent;
use crate::bot::profile::{FarmProfile, SkillLearnRule};
use crate::bot::skill3::extract_book_level;
use crate::bot::survival::SurvivalEngine;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::text::{fold_vi, fold_vi_spaces};
use crate::world::graph::MapGraph;
use crate::world::shared::SharedWorld;
use crate::world::xmap::Navigator;

pub struct SkillMetaRow {
    pub skill_id: i32,
    pub gender: i8, // 0=TD, 1=NM, 2=XD, 3=All
    pub min_power: i64,
    pub tn_costs: &'static [i64; 7],
    pub book_hints: &'static [&'static str],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LearnTarget {
    pub skill_id: i32,
    pub next_level: i32,
    pub required_tn: i64,
    pub min_power: i64,
}

const TN_PUNCH: [i64; 7] = [1_000, 10_000, 22_000, 66_000, 200_000, 600_000, 1_800_000];
const TN_BLAST: [i64; 7] = [10_000, 20_000, 60_000, 180_000, 540_000, 1_600_000, 4_800_000];
const TN_SKILL3: [i64; 7] = [60_000, 120_000, 360_000, 1_000_000, 3_200_000, 10_000_000, 30_000_000];
const TN_MID150M: [i64; 7] = [150_000_000, 200_000_000, 250_000_000, 300_000_000, 350_000_000, 400_000_000, 450_000_000];
const TN_MID250M: [i64; 7] = [250_000_000, 300_000_000, 350_000_000, 400_000_000, 450_000_000, 500_000_000, 550_000_000];
const TN_MONKEY: [i64; 7] = [250_000_000, 350_000_000, 450_000_000, 550_000_000, 650_000_000, 750_000_000, 850_000_000];
const TN_MID500M: [i64; 7] = [500_000_000, 600_000_000, 700_000_000, 800_000_000, 900_000_000, 1_000_000_000, 1_100_000_000];
const TN_LATE10M: [i64; 7] = [10_000_000, 25_000_000, 50_000_000, 125_000_000, 625_000_000, 3_125_000_000, 15_625_000_000];

pub const CATALOG: &[SkillMetaRow] = &[
    SkillMetaRow { skill_id: 0, gender: 0, min_power: 1, tn_costs: &TN_PUNCH, book_hints: &["damdragon", "bookofdragon", "bukudragon"] },
    SkillMetaRow { skill_id: 1, gender: 0, min_power: 0, tn_costs: &TN_BLAST, book_hints: &["kamejoko"] },
    SkillMetaRow { skill_id: 6, gender: 0, min_power: 0, tn_costs: &TN_SKILL3, book_hints: &["thaiduonghasan", "solarflare"] },
    SkillMetaRow { skill_id: 9, gender: 0, min_power: 10_000_000, tn_costs: &TN_MID150M, book_hints: &["kaioken"] },
    SkillMetaRow { skill_id: 10, gender: 0, min_power: 10_000_000, tn_costs: &TN_MID500M, book_hints: &["quacaukenhkhi", "genkidama"] },
    SkillMetaRow { skill_id: 20, gender: 0, min_power: 150_000_000, tn_costs: &TN_LATE10M, book_hints: &["dichchuyen", "bookofjumper", "bukupelompat"] },
    SkillMetaRow { skill_id: 22, gender: 0, min_power: 150_000_000, tn_costs: &TN_LATE10M, book_hints: &["thoimien", "hypnosis", "hipnosis"] },
    SkillMetaRow { skill_id: 2, gender: 1, min_power: 1, tn_costs: &TN_PUNCH, book_hints: &["damdemon", "bookofdemon", "bukudemon"] },
    SkillMetaRow { skill_id: 3, gender: 1, min_power: 0, tn_costs: &TN_BLAST, book_hints: &["masenko"] },
    SkillMetaRow { skill_id: 7, gender: 1, min_power: 0, tn_costs: &TN_SKILL3, book_hints: &["trithuong", "rescure", "rescue"] },
    SkillMetaRow { skill_id: 11, gender: 1, min_power: 10_000_000, tn_costs: &TN_MID150M, book_hints: &["makankosappo"] },
    SkillMetaRow { skill_id: 12, gender: 1, min_power: 10_000_000, tn_costs: &TN_MID500M, book_hints: &["detrung", "summon"] },
    SkillMetaRow { skill_id: 17, gender: 1, min_power: 150_000_000, tn_costs: &TN_LATE10M, book_hints: &["lienhoan", "newcombo", "combobaru"] },
    SkillMetaRow { skill_id: 18, gender: 1, min_power: 150_000_000, tn_costs: &TN_LATE10M, book_hints: &["biensocola", "bookofchocolate", "bukucoklat"] },
    SkillMetaRow { skill_id: 4, gender: 2, min_power: 1, tn_costs: &TN_PUNCH, book_hints: &["damgalick", "bookofgalick", "bukugalick"] },
    SkillMetaRow { skill_id: 5, gender: 2, min_power: 0, tn_costs: &TN_BLAST, book_hints: &["antomic"] },
    SkillMetaRow { skill_id: 8, gender: 2, min_power: 0, tn_costs: &TN_SKILL3, book_hints: &["taitaonangluong", "bookofenergy", "bukuenergy"] },
    SkillMetaRow { skill_id: 13, gender: 2, min_power: 10_000_000, tn_costs: &TN_MONKEY, book_hints: &["hoakhikhonglo", "bienhinh", "supermonkey"] },
    SkillMetaRow { skill_id: 14, gender: 2, min_power: 10_000_000, tn_costs: &TN_MID250M, book_hints: &["bomhisinh", "tuphatno", "suicidebomb"] },
    SkillMetaRow { skill_id: 21, gender: 2, min_power: 150_000_000, tn_costs: &TN_LATE10M, book_hints: &["huytsao", "whisle", "whistle"] },
    SkillMetaRow { skill_id: 23, gender: 2, min_power: 150_000_000, tn_costs: &TN_LATE10M, book_hints: &["sachtroi", "troi", "bookoftie", "bukudasi"] },
    SkillMetaRow { skill_id: 19, gender: 3, min_power: 150_000_000, tn_costs: &TN_LATE10M, book_hints: &["khiennangluong", "energyshield"] },
];

const SESSION_TIMEOUT_MS: i64 = 60_000;
const TRAVEL_TIMEOUT_MS: i64 = 120_000;

pub fn find_meta(skill_id: i32) -> Option<&'static SkillMetaRow> {
    CATALOG.iter().find(|r| r.skill_id == skill_id)
}

pub fn build_effective_plan(prof: &FarmProfile, gender: i8) -> Vec<SkillLearnRule> {
    let mut res = Vec::new();
    if !(0..=2).contains(&gender) {
        return res;
    }
    let mut seen = HashSet::new();
    if prof.auto_learn_skills {
        for r in &prof.learn_skill_plan {
            if r.target_level <= 0 || seen.contains(&r.skill_id) {
                continue;
            }
            let Some(meta) = find_meta(r.skill_id) else { continue };
            if meta.gender != 3 && meta.gender != gender {
                continue;
            }
            seen.insert(r.skill_id);
            res.push(SkillLearnRule {
                skill_id: r.skill_id,
                target_level: r.target_level.clamp(1, 7),
            });
        }
    }
    if prof.auto_upgrade_punch_lv2 {
        let punch_id = match gender {
            1 => 2,
            2 => 4,
            _ => 0,
        };
        if let Some(ex) = res.iter_mut().find(|x| x.skill_id == punch_id) {
            if ex.target_level < 2 {
                ex.target_level = 2;
            }
        } else {
            res.push(SkillLearnRule {
                skill_id: punch_id,
                target_level: 2,
            });
        }
    }
    res
}

pub fn pick_next_learn_target(
    plan: &[SkillLearnRule],
    current_levels: &HashMap<i32, i32>,
    char_power: i64,
) -> Option<LearnTarget> {
    for r in plan {
        let Some(meta) = find_meta(r.skill_id) else { continue };
        let cur_lv = current_levels.get(&r.skill_id).copied().unwrap_or(0);
        if cur_lv >= r.target_level {
            continue;
        }
        let next_lv = (cur_lv + 1).clamp(1, 7);
        if char_power < meta.min_power {
            continue;
        }
        return Some(LearnTarget {
            skill_id: r.skill_id,
            next_level: next_lv,
            required_tn: meta.tn_costs[(next_lv - 1) as usize],
            min_power: meta.min_power,
        });
    }
    None
}

pub fn match_skill_book_item(item_name: &str, skill_id: i32, level: i32) -> bool {
    if item_name.trim().is_empty() || !(1..=7).contains(&level) {
        return false;
    }
    let Some(meta) = find_meta(skill_id) else { return false };
    let f = fold_vi(item_name);
    if !meta.book_hints.iter().any(|h| f.contains(h)) {
        return false;
    }
    extract_book_level(item_name) == level
}

/// Kiểm tra thoại xác nhận `cmd=32` đặt học skill: cấm tuyệt đối ngọc / lượng / cấp tốc (VN + EN + ID).
pub fn is_safe_learn_confirm_chat(chat: &str) -> bool {
    let f = fold_vi(chat);
    if f.is_empty() || crate::bot::i18n::is_gem_or_fast_word(&f) {
        return false;
    }
    ["tiemnang", "muonhockynang", "potential", "learnskill", "potensial", "belajarketerampilan", "pelajari"]
        .iter()
        .any(|k| f.contains(k))
}

pub fn skill_short_name(skill_id: i32) -> &'static str {
    match skill_id {
        0 => "Đấm Dragon",
        1 => "Kame",
        2 => "Đấm Demon",
        3 => "Masenko",
        4 => "Đấm Galick",
        5 => "Antomic",
        6 => "TDHS",
        7 => "Trị thương",
        8 => "TTNL",
        9 => "Kaioken",
        10 => "QCKK",
        11 => "Makanko",
        12 => "Đẻ trứng",
        13 => "Biến khỉ",
        14 => "Tự sát",
        17 => "Liên hoàn",
        18 => "Socola",
        19 => "Khiên NL",
        20 => "Dịch chuyển",
        21 => "Huýt sáo",
        22 => "Thôi miên",
        23 => "Trói",
        _ => "Kỹ năng",
    }
}

pub fn build_skill_label(skill_id: i32, level: i32, server_text: Option<&str>) -> String {
    if skill_id >= 0 && level > 0 {
        return format!("{} Lv{}", skill_short_name(skill_id), level);
    }
    if let Some(txt) = server_text {
        let f = fold_vi(txt);
        for row in CATALOG {
            if row.book_hints.iter().any(|h| f.contains(h)) {
                let lv = extract_book_level(txt);
                return if lv > 0 {
                    format!("{} Lv{}", skill_short_name(row.skill_id), lv)
                } else {
                    skill_short_name(row.skill_id).into()
                };
            }
        }
    }
    "Kỹ năng".into()
}

pub fn find_safe_confirm_index(options: &[String]) -> Option<usize> {
    for (i, raw) in options.iter().enumerate() {
        let f = fold_vi(raw);
        if f.is_empty() || crate::bot::i18n::is_gem_or_fast_word(&f) || crate::bot::i18n::is_decline_option(&f) {
            continue;
        }
        if crate::bot::i18n::is_agree_option(&f) {
            return Some(i);
        }
    }
    None
}

/// Giải mã thời gian học TeaMobi (VN `ngày/giờ/phút/giây`, EN `day/hour/min/sec`, ID `hari/jam/menit/detik`).
pub fn parse_vietnamese_duration_ms(text: &str, truncated_minutes: bool) -> i64 {
    let s = fold_vi_spaces(text);
    if s.is_empty() {
        return 0;
    }
    let toks: Vec<&str> = s.split_whitespace().collect();
    let mut total_sec: i64 = 0;
    let mut saw_min_only = false;
    let mut saw_sec = false;
    for i in 0..toks.len().saturating_sub(1) {
        let Ok(val) = toks[i].parse::<i64>() else { continue };
        if val < 0 { continue; }
        let u = toks[i + 1];
        if u.starts_with("ngay") || u.starts_with("day") || u.starts_with("hari") {
            total_sec += val * 86_400; saw_min_only = true;
        } else if u.starts_with("gio") || u.starts_with("hour") || u.starts_with("hr") || u.starts_with("jam") {
            total_sec += val * 3_600; saw_min_only = true;
        } else if u.starts_with("phut") || u.starts_with("min") || u.starts_with("menit") {
            total_sec += val * 60; saw_min_only = true;
        } else if u.starts_with("giay") || u.starts_with("sec") || u.starts_with("detik") {
            total_sec += val; saw_sec = true;
        }
    }
    if total_sec <= 0 {
        return 0;
    }
    let pad_sec = if truncated_minutes && saw_min_only && !saw_sec { 65 } else { 12 };
    (total_sec + pad_sec) * 1_000
}

/// Chọn Sư Phụ gần nhất (3 hành tinh đều học được tại Quy Lão `M5:13` hoặc Sư Phụ hành tinh mình).
pub fn pick_nearest_master_npc(current_map_id: u16, gender: i8, graph: &MapGraph) -> (u16, i16) {
    let (own_map, own_npc) = match gender {
        1 => (13u16, 14i16),
        2 => (20u16, 15i16),
        _ => (5u16, 13i16),
    };
    if gender == 0 || current_map_id == own_map {
        return (own_map, own_npc);
    }
    if current_map_id == 5 {
        return (5, 13);
    }
    let empty = HashMap::new();
    let d_own = graph.find_path(current_map_id, own_map, gender, &empty, 0).map(|p| p.len());
    let d_ql = graph.find_path(current_map_id, 5, gender, &empty, 0).map(|p| p.len());
    if let Some(ql) = d_ql {
        if d_own.map(|o| ql + 1 < o).unwrap_or(true) {
            return (5, 13);
        }
    }
    (own_map, own_npc)
}

#[derive(Default)]
pub struct SkillLearnEngine {
    pub learn_ready_unix_ms: i64,
    pub learning_skill_id: i32,
    pub learning_skill_label: String,
    pub learning_master_map: Option<u16>,
    pub learning_master_npc: Option<i16>,
    pub session_started_ms: i64,
    pub travel_started_ms: i64,
    pub last_action_ms: i64,
    pub last_move_ms: i64,
    pub buy_sent_ms: i64,
    pub backoff_until_ms: i64,
    pub active_session: bool,
}

impl SkillLearnEngine {
    pub fn on_reconnect(&mut self) {
        self.session_started_ms = 0;
        self.travel_started_ms = 0;
        self.buy_sent_ms = 0;
        self.active_session = false;
    }

    pub fn is_valid_master_pair(master_map: i32, master_npc: i32) -> bool {
        matches!((master_map, master_npc), (5, 13) | (13, 14) | (20, 15))
    }

    pub fn apply_synced_learn_state(&mut self, ready_unix_ms: i64, label: &str, master_map: i32, master_npc: i32) {
        if ready_unix_ms <= 0 {
            return;
        }
        if self.learn_ready_unix_ms <= 0 || ready_unix_ms > self.learn_ready_unix_ms {
            self.learn_ready_unix_ms = ready_unix_ms;
            if !label.trim().is_empty() {
                self.learning_skill_label = label.trim().to_string();
            }
            if Self::is_valid_master_pair(master_map, master_npc) {
                self.learning_master_map = Some(master_map as u16);
                self.learning_master_npc = Some(master_npc as i16);
            }
        }
    }

    pub fn has_pending_claim(&self, now_unix_ms: i64) -> bool {
        self.learn_ready_unix_ms > 0 && now_unix_ms >= self.learn_ready_unix_ms
    }

    pub fn on_server_notice(&mut self, text: &str, now_ms: i64, events: &mut Vec<BotEvent>) {
        let f = fold_vi(text);
        if f.is_empty() {
            return;
        }
        if crate::bot::i18n::is_need_potential_notice(&f) || f.contains("khongdutiemnang") || f.contains("chuadutiemnang") {
            self.backoff_until_ms = self.backoff_until_ms.max(now_ms + 45_000);
            self.end_session();
        } else if ["danghockynang", "currentlylearning", "alreadylearning", "sedangbelajar"].iter().any(|k| f.contains(k)) {
            let rem = parse_vietnamese_duration_ms(text, true);
            self.learn_ready_unix_ms = crate::bot::charm::now_unix_ms() + if rem > 0 { rem } else { 120_000 };
            if self.learning_skill_label.is_empty() {
                self.learning_skill_label = build_skill_label(self.learning_skill_id, 0, Some(text));
            }
            self.end_session();
        } else if ["chucmung", "congrat", "selamat"].iter().any(|k| f.contains(k))
            && ["hocthanhcong", "learnt", "learned", "berhasil", "dipelajari"].iter().any(|k| f.contains(k))
        {
            self.learn_ready_unix_ms = 0;
            self.learning_skill_id = -1;
            self.learning_skill_label.clear();
            events.push(BotEvent::QuestInfo("Đã nhận thành công kỹ năng tại Sư Phụ!".into()));
        }
    }

    pub fn abort_timed_out_travel(&mut self, nav: &mut Navigator, now_ms: i64) -> Option<String> {
        if self.active_session && self.travel_started_ms > 0 && now_ms - self.travel_started_ms > TRAVEL_TIMEOUT_MS {
            nav.cancel();
            self.backoff_until_ms = now_ms + 60_000;
            self.end_session();
            return Some("Di chuyển gặp Sư Phụ quá hạn -> thử lại sau 60s".into());
        }
        None
    }

    fn read_current_skill_levels(st: &SessionState, world: &SharedWorld) -> HashMap<i32, i32> {
        let mut map = HashMap::new();
        let Ok(meta) = world.meta.read() else { return map };
        for sid in &st.skill_ids {
            if let Some(sk) = meta.skills.get(sid) {
                let tid = sk.template_id as i32;
                let lv = (sk.point as i32).max(0);
                let ent = map.entry(tid).or_insert(0);
                if lv > *ent {
                    *ent = lv;
                }
            }
        }
        map
    }

    pub fn should_reserve_potential(
        &self,
        st: &SessionState,
        prof: &FarmProfile,
        world: &SharedWorld,
        _now_ms: i64,
    ) -> bool {
        self.should_reserve_potential_at(st, prof, world, crate::bot::charm::now_unix_ms())
    }

    pub fn should_reserve_potential_at(
        &self,
        st: &SessionState,
        prof: &FarmProfile,
        world: &SharedWorld,
        now_unix_ms: i64,
    ) -> bool {
        if (st.task.task_id as i32) < 11 {
            return false;
        }
        let want_prio = (prof.auto_learn_skills && prof.learn_skill_mode == "prioritize_skill")
            || (!prof.auto_learn_skills && prof.auto_upgrade_punch_lv2);
        if !want_prio || (self.learn_ready_unix_ms > 0 && now_unix_ms < self.learn_ready_unix_ms) {
            return false;
        }
        let plan = build_effective_plan(prof, st.gender);
        if plan.is_empty() {
            return false;
        }
        let levels = Self::read_current_skill_levels(st, world);
        pick_next_learn_target(&plan, &levels, st.power).is_some()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn tick_learn_skills(
        &mut self,
        st: &mut SessionState,
        prof: &FarmProfile,
        surv: &mut SurvivalEngine,
        graph: &MapGraph,
        world: &SharedWorld,
        nav: &mut Navigator,
        now_ms: i64,
        out: &mut Vec<Packet>,
        events: &mut Vec<BotEvent>,
    ) -> Option<String> {
        self.tick_learn_skills_at(
            st, prof, surv, graph, world, nav, now_ms, crate::bot::charm::now_unix_ms(), out, events,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn tick_learn_skills_at(
        &mut self,
        st: &mut SessionState,
        prof: &FarmProfile,
        surv: &mut SurvivalEngine,
        graph: &MapGraph,
        world: &SharedWorld,
        nav: &mut Navigator,
        now_ms: i64,
        now_unix_ms: i64,
        out: &mut Vec<Packet>,
        events: &mut Vec<BotEvent>,
    ) -> Option<String> {
        if st.is_die || st.hp <= 0 || st.is_loading_map || (st.task.task_id as i32) < 11 {
            return None;
        }
        if now_ms < self.backoff_until_ms && !self.active_session {
            return None;
        }

        let need_claim = self.has_pending_claim(now_unix_ms);
        let mut target_opt: Option<LearnTarget> = None;
        if !need_claim {
            if self.learn_ready_unix_ms > 0 && now_unix_ms < self.learn_ready_unix_ms {
                if self.active_session {
                    self.end_session();
                }
                return None;
            }
            let plan = build_effective_plan(prof, st.gender);
            if plan.is_empty() {
                if self.active_session {
                    self.end_session();
                }
                return None;
            }
            let levels = Self::read_current_skill_levels(st, world);
            let Some(tgt) = pick_next_learn_target(&plan, &levels, st.power) else {
                if self.active_session {
                    self.end_session();
                }
                return None;
            };
            if st.potential < tgt.required_tn && !self.active_session {
                return None;
            }
            target_opt = Some(tgt);
        }

        let (master_map, master_npc) = match (need_claim, self.learning_master_map, self.learning_master_npc) {
            (true, Some(mm), Some(mn)) => (mm, mn),
            _ => pick_nearest_master_npc(st.map_id, st.gender, graph),
        };
        if surv.is_map_locked(master_map, st.task.task_id as i32) {
            self.backoff_until_ms = now_ms + 60_000;
            self.end_session();
            return None;
        }

        self.active_session = true;
        if st.map_id != master_map {
            if self.travel_started_ms == 0 {
                self.travel_started_ms = now_ms;
            }
            if now_ms - self.travel_started_ms > TRAVEL_TIMEOUT_MS {
                nav.cancel();
                self.backoff_until_ms = now_ms + 60_000;
                self.end_session();
                return None;
            }
            nav.goto(master_map, st.map_id);
            return Some(if need_claim {
                format!("Về Sư Phụ (M{}) nhận kỹ năng học xong...", master_map)
            } else {
                let t = target_opt.unwrap();
                format!("Qua Sư Phụ (M{}) học Skill #{} Lv{}...", master_map, t.skill_id, t.next_level)
            });
        }

        self.travel_started_ms = 0;
        if self.session_started_ms == 0 {
            self.session_started_ms = now_ms;
        }
        if now_ms - self.session_started_ms > SESSION_TIMEOUT_MS {
            self.backoff_until_ms = now_ms + 60_000;
            self.close_ui(st);
            self.end_session();
            return None;
        }

        // 1. Đọc thoại NPC (cmd=38) khi không có menu mở
        if st.menu.is_none() {
            if let Some((_, raw)) = st.popup_text.take() {
                let f = fold_vi(&raw);
                if ["chucmung", "congrat", "selamat"].iter().any(|k| f.contains(k))
                    && ["hocthanhcong", "learnt", "learned", "berhasil", "dipelajari"].iter().any(|k| f.contains(k))
                {
                    self.learn_ready_unix_ms = 0;
                    self.learning_skill_id = -1;
                    self.learning_skill_label.clear();
                    self.buy_sent_ms = 0;
                    self.session_started_ms = now_ms;
                    events.push(BotEvent::QuestInfo(format!("Đã nhận xong kỹ năng: {}", raw.trim())));
                    return Some("Đã nhận xong kỹ năng tại Sư Phụ!".into());
                }
                if ["tasedaycon", "trongvong", "willteach", "teachyou", "within", "akanmengajar", "dalamwaktu"]
                    .iter()
                    .any(|k| f.contains(k))
                {
                    let dur = parse_vietnamese_duration_ms(&raw, false);
                    let eff = if dur > 0 { dur } else { 312_000 };
                    self.learn_ready_unix_ms = now_unix_ms + eff;
                    if let Some(t) = target_opt {
                        self.learning_skill_id = t.skill_id;
                        self.learning_skill_label = build_skill_label(t.skill_id, t.next_level, Some(&raw));
                    } else {
                        self.learning_skill_label = build_skill_label(self.learning_skill_id, 0, Some(&raw));
                    }
                    self.learning_master_map = Some(master_map);
                    self.learning_master_npc = Some(master_npc);
                    events.push(BotEvent::QuestInfo(format!(
                        "Đặt học {} thành công ({}) — quay lại bãi train chờ nhận",
                        self.learning_skill_label,
                        raw.trim()
                    )));
                    self.close_ui(st);
                    self.end_session();
                    return None;
                }
                if ["danghockynang", "currentlylearning", "alreadylearning", "sedangbelajar"].iter().any(|k| f.contains(k)) {
                    let rem = parse_vietnamese_duration_ms(&raw, true);
                    let eff = if rem > 0 { rem } else { 120_000 };
                    self.learn_ready_unix_ms = now_unix_ms + eff;
                    self.learning_skill_label = build_skill_label(-1, 0, Some(&raw));
                    self.learning_master_map = Some(master_map);
                    self.learning_master_npc = Some(master_npc);
                    self.close_ui(st);
                    self.end_session();
                    return None;
                }
            }
        }

        // 2. Xử lý menu Sư Phụ (cmd=32): phát hiện đang học (CẤM Cấp tốc ngọc) / xác nhận Đồng ý / mở Học Kỹ năng
        if let Some(menu) = st.menu.clone() {
            let chat_fold = fold_vi(&menu.chat);
            let chat_learning = ["danghockynang", "currentlylearning", "alreadylearning", "sedangbelajar"]
                .iter()
                .any(|k| chat_fold.contains(k));
            let has_captoc = menu.options.iter().any(|o| {
                let of = fold_vi(o);
                ["captoc", "fastlearn", "speedup", "belajarcepat", "kilat"]
                    .iter()
                    .any(|k| of.contains(k))
            });
            if chat_learning || has_captoc {
                let rem = parse_vietnamese_duration_ms(&menu.chat, true);
                let eff = if rem > 0 { rem } else { 120_000 };
                self.learn_ready_unix_ms = now_unix_ms + eff;
                self.learning_skill_label = build_skill_label(-1, 0, Some(&menu.chat));
                self.learning_master_map = Some(master_map);
                self.learning_master_npc = Some(master_npc);
                events.push(BotEvent::QuestInfo(format!(
                    "Sư Phụ đang dạy {} — hẹn quay lại nhận sau {} phút",
                    self.learning_skill_label,
                    (eff / 60_000).max(1)
                )));
                self.close_ui(st);
                self.end_session();
                return None;
            }
            if self.buy_sent_ms > 0
                && now_ms - self.buy_sent_ms <= 8_000
                && is_safe_learn_confirm_chat(&menu.chat)
            {
                if let Some(yes_idx) = find_safe_confirm_index(&menu.options) {
                    if now_ms - self.last_action_ms >= 350 {
                        self.last_action_ms = now_ms + 2_000;
                        self.buy_sent_ms = 0;
                        self.learning_master_map = Some(master_map);
                        self.learning_master_npc = Some(master_npc);
                        self.close_ui(st);
                        out.push(tx::confirm_menu(menu.npc_id, yes_idx as i8));
                        return Some("Xác nhận học kỹ năng bằng TN...".into());
                    }
                }
                return Some("Chờ xác nhận học kỹ năng...".into());
            }
            if need_claim {
                // Quy Lão (M5:13) bước 0 mở menu sự kiện ("Nói chuyện"/"Chat"/"Mengobrol") -> phải bấm trước khi nhận skill!
                if let Some(talk_idx) = menu.options.iter().position(|o| crate::bot::i18n::is_talk_option(&fold_vi(o))) {
                    if now_ms - self.last_action_ms >= 450 {
                        self.last_action_ms = now_ms;
                        st.menu = None;
                        out.push(tx::confirm_menu(menu.npc_id, talk_idx as i8));
                    }
                    return Some("Mở thoại Sư Phụ nhận kỹ năng...".into());
                }
                self.learn_ready_unix_ms = 0;
                self.learning_skill_id = -1;
                self.learning_skill_label.clear();
                st.menu = None;
                return Some("Kiểm tra trạng thái nhận kỹ năng...".into());
            }
            if now_ms - self.last_action_ms >= 450 {
                let idx = menu
                    .options
                    .iter()
                    .position(|o| {
                        let fo = fold_vi(o);
                        ["hockynang", "learnskill", "belajarkemampuan", "belajarketerampilan", "belajarskill", "pelajari"]
                            .iter()
                            .any(|k| fo.contains(k))
                    })
                    .or_else(|| menu.options.iter().position(|o| crate::bot::i18n::is_talk_option(&fold_vi(o))));
                if let Some(i) = idx {
                    self.last_action_ms = now_ms;
                    st.menu = None;
                    out.push(tx::confirm_menu(menu.npc_id, i as i8));
                    return Some("Mở danh sách Học Kỹ năng...".into());
                }
                self.backoff_until_ms = now_ms + 60_000;
                self.close_ui(st);
                self.end_session();
                return None;
            }
            return Some("Đang đối thoại với Sư Phụ...".into());
        }

        // 3. Shop Học Kỹ năng (`cmd=-44`, `shop_type == 1`) đang mở -> gửi `buy_item(3, id, 0)`
        if let Some(tgt) = target_opt {
            if !need_claim && st.shop_open && st.shop_type == 1 {
                if self.buy_sent_ms > 0 && now_ms - self.buy_sent_ms < 2_500 {
                    return Some(format!("Chờ Sư Phụ xác nhận học Skill #{} Lv{}...", tgt.skill_id, tgt.next_level));
                }
                let book = st.shop_items.iter().find(|it| {
                    let nm = world.item_name(it.template_id);
                    let tid_ok = crate::bot::i18n::skill_id_from_book_template_id(it.template_id)
                        .map(|sid| sid as i32 == tgt.skill_id && extract_book_level(&nm) == tgt.next_level)
                        .unwrap_or(false);
                    tid_ok || match_skill_book_item(&nm, tgt.skill_id, tgt.next_level)
                }).cloned();
                let Some(it) = book else {
                    self.backoff_until_ms = now_ms + 60_000;
                    self.close_ui(st);
                    self.end_session();
                    return None;
                };
                let str_req = world
                    .meta
                    .read()
                    .ok()
                    .and_then(|m| m.items.get(&it.template_id).map(|t| t.str_require as i64))
                    .unwrap_or(0);
                if it.power_require <= 0 || st.potential < it.power_require || st.power < str_req {
                    self.backoff_until_ms = now_ms + 60_000;
                    self.close_ui(st);
                    self.end_session();
                    return None;
                }
                if now_ms - self.last_action_ms >= 500 {
                    self.last_action_ms = now_ms;
                    self.buy_sent_ms = now_ms;
                    out.push(tx::buy_item(3, it.template_id, 0));
                    return Some(format!("Đặt học {} ({} TN)...", world.item_name(it.template_id), it.power_require));
                }
                return Some("Chuẩn bị đặt học kỹ năng...".into());
            }
        }

        // 4. Tiếp cận và mở thoại Sư Phụ (chờ tối đa 5s nếu vừa vào map chưa kịp nạp NPC)
        let Some(npc) = st.npcs.iter().find(|n| n.template_id as i16 == master_npc).cloned() else {
            if now_ms - self.session_started_ms < 5_000 {
                return Some("Chờ tải NPC Sư Phụ...".into());
            }
            self.backoff_until_ms = now_ms + 60_000;
            self.close_ui(st);
            self.end_session();
            return None;
        };
        let arrived = crate::world::move_helper::move_toward_npc(st, npc.x, npc.y, now_ms, &mut self.last_move_ms, out);
        if (arrived || (st.cx - npc.x).abs() + (st.cy - npc.y).abs() <= 60) && now_ms - self.last_action_ms >= 1_000 {
            self.last_action_ms = now_ms;
            st.last_opened_npc_id = master_npc;
            out.push(tx::open_menu(master_npc));
        }
        Some(if need_claim {
            "Gặp Sư Phụ nhận kỹ năng học xong...".into()
        } else {
            let t = target_opt.unwrap();
            format!("Gặp Sư Phụ học Skill #{} Lv{}...", t.skill_id, t.next_level)
        })
    }

    fn close_ui(&self, st: &mut SessionState) {
        st.menu = None;
        st.shop_open = false;
        st.shop_type = -1;
        st.shop_items.clear();
    }

    fn end_session(&mut self) {
        self.active_session = false;
        self.session_started_ms = 0;
        self.travel_started_ms = 0;
        self.buy_sent_ms = 0;
    }
}
