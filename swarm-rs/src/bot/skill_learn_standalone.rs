//! Dedicated Standalone Auto Học Skill driver (Zone 4 — `milestone_mode == "skill_learn_standalone"`).
//! Reuses `SkillLearnEngine::tick_learn_skills_at` with 0 gem spend, 0 quest/farm interference,
//! clean timer-sleep signaling, short-TN stop reporting, and all-done completion.

use crate::bot::fsm::BotEvent;
use crate::bot::profile::FarmProfile;
use crate::bot::skill_learn::{
    build_effective_plan, find_meta, pick_next_learn_target, skill_short_name, SkillLearnEngine,
};
use crate::bot::survival::SurvivalEngine;
use crate::proto::codec::Packet;
use crate::state::SessionState;
use crate::world::graph::MapGraph;
use crate::world::shared::SharedWorld;
use crate::world::xmap::Navigator;

fn fmt_short_num(n: i64) -> String {
    if n >= 1_000_000_000 {
        format!("{:.1}B", (n as f64) / 1e9)
    } else if n >= 1_000_000 {
        format!("{:.1}M", (n as f64) / 1e6)
    } else if n >= 1_000 {
        format!("{}K", n / 1_000)
    } else {
        n.to_string()
    }
}

impl SkillLearnEngine {
    #[allow(clippy::too_many_arguments)]
    pub fn tick_standalone(
        &mut self,
        st: &mut SessionState,
        prof: &FarmProfile,
        surv: &mut SurvivalEngine,
        graph: &MapGraph,
        world: &SharedWorld,
        nav: &mut Navigator,
        now_ms: i64,
        world_ms: i64,
        out: &mut Vec<Packet>,
        events: &mut Vec<BotEvent>,
    ) -> Option<(&'static str, String)> {
        self.tick_standalone_at(
            st,
            prof,
            surv,
            graph,
            world,
            nav,
            now_ms,
            world_ms,
            crate::bot::charm::now_unix_ms(),
            out,
            events,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn tick_standalone_at(
        &mut self,
        st: &mut SessionState,
        prof: &FarmProfile,
        surv: &mut SurvivalEngine,
        graph: &MapGraph,
        world: &SharedWorld,
        nav: &mut Navigator,
        now_ms: i64,
        world_ms: i64,
        now_unix_ms: i64,
        out: &mut Vec<Packet>,
        events: &mut Vec<BotEvent>,
    ) -> Option<(&'static str, String)> {
        if st.captcha.is_some() {
            return Some(("BUFF", "Học Skill: đang chờ QLTK giải Captcha...".into()));
        }
        if world_ms < 2_000 {
            return Some(("SKILL", "Học Skill: đang đọc danh sách kỹ năng & TN...".into()));
        }
        if st.task.task_id > 0 && st.task.task_id < 11 {
            let msg = format!("Acc mới NV #{} — cần đạt NV #11 để gặp Sư Phụ học kỹ năng", st.task.task_id);
            if !self.standalone_done_emitted {
                self.standalone_done_emitted = true;
                events.push(BotEvent::Custom("skill_blocked".into(), msg.clone()));
                events.push(BotEvent::RequestExit);
            }
            return Some(("ERROR", msg));
        }

        // 1. Active waiting timer (server is teaching a skill -> emit sleep signal to QLTK)
        if self.learn_ready_unix_ms > now_unix_ms {
            let rem_min = ((self.learn_ready_unix_ms - now_unix_ms + 59_999) / 60_000).max(1);
            let lbl = if self.learning_skill_label.is_empty() {
                "Kỹ năng".to_string()
            } else {
                self.learning_skill_label.clone()
            };
            if self.last_timer_emitted_ms != self.learn_ready_unix_ms {
                self.last_timer_emitted_ms = self.learn_ready_unix_ms;
                let payload = serde_json::json!({
                    "ready_at": self.learn_ready_unix_ms,
                    "label": lbl,
                    "master_map": self.learning_master_map.map(|v| v as i32).unwrap_or(-1),
                    "master_npc": self.learning_master_npc.map(|v| v as i32).unwrap_or(-1),
                });
                events.push(BotEvent::Custom("skill_timer_wait".into(), payload.to_string()));
            }
            return Some(("WAIT", format!("⏳ Đang học {} — còn ~{} phút", lbl, rem_min)));
        }

        // 2. Claim finished skill or buy/confirm next book in plan
        if let Some(msg) = self.tick_learn_skills_at(st, prof, surv, graph, world, nav, now_ms, now_unix_ms, out, events) {
            return Some(("SKILL", msg));
        }

        // 3. Re-check if tick_learn_skills_at just scheduled a new timer!
        if self.learn_ready_unix_ms > now_unix_ms {
            let rem_min = ((self.learn_ready_unix_ms - now_unix_ms + 59_999) / 60_000).max(1);
            let lbl = if self.learning_skill_label.is_empty() { "Kỹ năng".to_string() } else { self.learning_skill_label.clone() };
            if self.last_timer_emitted_ms != self.learn_ready_unix_ms {
                self.last_timer_emitted_ms = self.learn_ready_unix_ms;
                let payload = serde_json::json!({
                    "ready_at": self.learn_ready_unix_ms,
                    "label": lbl,
                    "master_map": self.learning_master_map.map(|v| v as i32).unwrap_or(-1),
                    "master_npc": self.learning_master_npc.map(|v| v as i32).unwrap_or(-1),
                });
                events.push(BotEvent::Custom("skill_timer_wait".into(), payload.to_string()));
            }
            return Some(("WAIT", format!("⏳ Đã đặt học {} — chờ ~{} phút", lbl, rem_min)));
        }

        // 4. Inspect why nothing was started: plan empty / all learned / short SM / short TN
        let plan = build_effective_plan(prof, st.gender);
        if plan.is_empty() {
            let msg = "Chưa chọn kỹ năng nào cho hành tinh này trong bảng Học Skill!".to_string();
            if !self.standalone_done_emitted {
                self.standalone_done_emitted = true;
                events.push(BotEvent::Custom("skill_blocked".into(), msg.clone()));
                events.push(BotEvent::RequestExit);
            }
            return Some(("IDLE", msg));
        }

        let levels = Self::read_current_skill_levels(st, world);
        if let Some(tgt) = pick_next_learn_target(&plan, &levels, st.power) {
            if st.potential < tgt.required_tn {
                let msg = format!(
                    "Thiếu TN cho {} Lv{} (có {} / cần {} TN)",
                    skill_short_name(tgt.skill_id),
                    tgt.next_level,
                    fmt_short_num(st.potential),
                    fmt_short_num(tgt.required_tn),
                );
                if !self.standalone_done_emitted {
                    self.standalone_done_emitted = true;
                    events.push(BotEvent::Custom("skill_short_tn".into(), msg.clone()));
                    events.push(BotEvent::RequestExit);
                }
                return Some(("IDLE", msg));
            }
            return Some(("SKILL", format!("Chuẩn bị học {} Lv{}...", skill_short_name(tgt.skill_id), tgt.next_level)));
        }

        // Distinguish between all planned levels reached vs remaining skill gated by min_power
        for r in &plan {
            let cur_lv = levels.get(&r.skill_id).copied().unwrap_or(0);
            if cur_lv < r.target_level {
                if let Some(meta) = find_meta(r.skill_id) {
                    if st.power < meta.min_power {
                        let msg = format!(
                            "Thiếu SM để học {} (có {} / cần {} SM)",
                            skill_short_name(r.skill_id),
                            fmt_short_num(st.power),
                            fmt_short_num(meta.min_power),
                        );
                        if !self.standalone_done_emitted {
                            self.standalone_done_emitted = true;
                            events.push(BotEvent::Custom("skill_short_tn".into(), msg.clone()));
                            events.push(BotEvent::RequestExit);
                        }
                        return Some(("IDLE", msg));
                    }
                }
            }
        }

        let msg = format!("Hoàn thành học toàn bộ {} kỹ năng trong bảng!", plan.len());
        if !self.standalone_done_emitted {
            self.standalone_done_emitted = true;
            events.push(BotEvent::Custom("skill_all_done".into(), msg.clone()));
            events.push(BotEvent::RequestExit);
        }
        Some(("DONE", msg))
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use super::*;
    use crate::bot::fsm::BotFsm;
    use crate::bot::potential::resolve_effective_potential_config_for_task;
    use crate::bot::profile::SkillLearnRule;
    use crate::world::shared::SkillMeta;

    fn mk_world_with_skill(skill_id: i16, template_id: i8, level: i8) -> Arc<SharedWorld> {
        let w = SharedWorld::load(Path::new("nonexistent"));
        if let Ok(mut m) = w.meta.write() {
            m.skills.insert(
                skill_id,
                SkillMeta {
                    skill_id,
                    template_id,
                    point: level,
                    name: format!("Skill#{}", template_id),
                    skill_type: 1,
                    mana_use_type: 0,
                    mana_use: 10,
                    cooldown_ms: 500,
                    dx: 100,
                    dy: 100,
                    max_fight: 1,
                    damage: 100,
                },
            );
        }
        w
    }

    fn standalone_prof(plan: Vec<SkillLearnRule>) -> FarmProfile {
        FarmProfile {
            milestone_mode: "skill_learn_standalone".into(),
            auto_learn_skills: true,
            learn_skill_mode: "prioritize_skill".into(),
            learn_skill_plan: plan,
            ..Default::default()
        }
    }

    #[test]
    fn standalone_blocks_task_below_11() {
        let mut eng = SkillLearnEngine::default();
        let mut st = SessionState::default();
        st.gender = 2;
        st.task.task_id = 8;
        let prof = standalone_prof(vec![SkillLearnRule { skill_id: 5, target_level: 2 }]);
        let mut surv = SurvivalEngine::default();
        let graph = MapGraph::nro_default();
        let world = SharedWorld::load(Path::new("nonexistent"));
        let mut nav = Navigator::default();
        let (mut out, mut evs) = (Vec::new(), Vec::new());

        let res = eng.tick_standalone_at(&mut st, &prof, &mut surv, &graph, &world, &mut nav, 5_000, 3_000, 1_700_000_000_000, &mut out, &mut evs);
        assert_eq!(res.unwrap().0, "ERROR");
        assert!(evs.iter().any(|e| matches!(e, BotEvent::Custom(k, _) if k == "skill_blocked")));
        assert!(evs.iter().any(|e| matches!(e, BotEvent::RequestExit)));
    }

    #[test]
    fn standalone_reports_short_tn_and_exits() {
        let mut eng = SkillLearnEngine::default();
        let mut st = SessionState::default();
        st.gender = 2; // XD
        st.task.task_id = 15;
        st.power = 5_000_000;
        st.potential = 500; // Antomic Lv1 needs 10,000 TN
        let prof = standalone_prof(vec![SkillLearnRule { skill_id: 5, target_level: 1 }]);
        let mut surv = SurvivalEngine::default();
        let graph = MapGraph::nro_default();
        let world = SharedWorld::load(Path::new("nonexistent"));
        let mut nav = Navigator::default();
        let (mut out, mut evs) = (Vec::new(), Vec::new());

        let res = eng.tick_standalone_at(&mut st, &prof, &mut surv, &graph, &world, &mut nav, 5_000, 3_000, 1_700_000_000_000, &mut out, &mut evs);
        assert!(res.unwrap().1.contains("Thiếu TN"));
        assert!(evs.iter().any(|e| matches!(e, BotEvent::Custom(k, m) if k == "skill_short_tn" && m.contains("Thiếu TN"))));
        assert!(evs.iter().any(|e| matches!(e, BotEvent::RequestExit)));
    }

    #[test]
    fn standalone_emits_timer_wait_once_when_master_teaching() {
        let mut eng = SkillLearnEngine::default();
        let now_u = 1_700_000_000_000i64;
        eng.apply_synced_learn_state(now_u + 300_000, "Antomic Lv2", 7, 15);
        let mut st = SessionState::default();
        st.gender = 2;
        st.task.task_id = 19;
        let prof = standalone_prof(vec![SkillLearnRule { skill_id: 5, target_level: 2 }]);
        let mut surv = SurvivalEngine::default();
        let graph = MapGraph::nro_default();
        let world = SharedWorld::load(Path::new("nonexistent"));
        let mut nav = Navigator::default();
        let (mut out, mut evs) = (Vec::new(), Vec::new());

        let r1 = eng.tick_standalone_at(&mut st, &prof, &mut surv, &graph, &world, &mut nav, 5_000, 3_000, now_u, &mut out, &mut evs);
        assert_eq!(r1.unwrap().0, "WAIT");
        assert_eq!(evs.iter().filter(|e| matches!(e, BotEvent::Custom(k, _) if k == "skill_timer_wait")).count(), 1);

        // Second tick with same ready_at MUST NOT spam duplicate skill_timer_wait events
        evs.clear();
        let _ = eng.tick_standalone_at(&mut st, &prof, &mut surv, &graph, &world, &mut nav, 6_000, 4_000, now_u + 1_000, &mut out, &mut evs);
        assert!(evs.is_empty());
    }

    #[test]
    fn standalone_reports_all_done_when_target_levels_reached() {
        let mut eng = SkillLearnEngine::default();
        let mut st = SessionState::default();
        st.gender = 2;
        st.task.task_id = 19;
        st.power = 20_000_000;
        st.skill_ids.push(502);
        let world = mk_world_with_skill(502, 5, 2);
        let prof = standalone_prof(vec![SkillLearnRule { skill_id: 5, target_level: 2 }]);
        let mut surv = SurvivalEngine::default();
        let graph = MapGraph::nro_default();
        let mut nav = Navigator::default();
        let (mut out, mut evs) = (Vec::new(), Vec::new());

        let res = eng.tick_standalone_at(&mut st, &prof, &mut surv, &graph, &world, &mut nav, 5_000, 3_000, 1_700_000_000_000, &mut out, &mut evs);
        assert_eq!(res.unwrap().0, "DONE");
        assert!(evs.iter().any(|e| matches!(e, BotEvent::Custom(k, _) if k == "skill_all_done")));
        assert!(evs.iter().any(|e| matches!(e, BotEvent::RequestExit)));
    }

    #[test]
    fn windt_stage2_separate_stats_and_map_respects_toggle() {
        let mut prof = FarmProfile {
            milestone_mode: "windt_nv17".into(),
            potential_mode: "custom".into(),
            farm_map_id: 37,
            target_hp: 10_000,
            target_ki: 1_000,
            target_sd: 300,
            stage2_use_stage1: true,
            stage2_farm_map_id: 19,
            stage2_target_hp: 25_000,
            stage2_target_ki: 2_500,
            stage2_target_sd: 600,
            ..Default::default()
        };
        // Default shared: task 20 still uses Stage 1 stats & map 37
        assert_eq!(resolve_effective_potential_config_for_task(&prof, 20), ("custom", 10_000, 1_000, 300));
        let mut st = SessionState::default();
        st.gender = 2;
        st.task.task_id = 20;
        let mut fsm_shared = BotFsm::new(prof.clone());
        assert_eq!(fsm_shared.resolve_grind_map(&st), 37);

        // Unchecked stage2_use_stage1: task 19 stays on Stage 1, task 20 switches to Stage 2 stats & map 19!
        prof.stage2_use_stage1 = false;
        assert_eq!(resolve_effective_potential_config_for_task(&prof, 19), ("custom", 10_000, 1_000, 300));
        assert_eq!(resolve_effective_potential_config_for_task(&prof, 20), ("custom", 25_000, 2_500, 600));
        let mut fsm_split = BotFsm::new(prof);
        st.task.task_id = 19;
        assert_eq!(fsm_split.resolve_grind_map(&st), 37);
        st.task.task_id = 20;
        assert_eq!(fsm_split.resolve_grind_map(&st), 19);
    }
}
