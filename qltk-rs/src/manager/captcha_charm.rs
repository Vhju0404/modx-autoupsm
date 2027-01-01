use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::captcha::{self, CheckResult};
use crate::hub::CaptchaPayload;
use crate::model::{now_unix_ms, Account};
use super::Manager;

const CAPTCHA_MIN_GAP_SAME_IMG: Duration = Duration::from_millis(3500);
const CAPTCHA_MIN_GAP_NEW_IMG: Duration = Duration::from_millis(350);
const CAPTCHA_FEEDBACK_TTL: Duration = Duration::from_secs(45);

#[derive(Clone)]
pub struct SolvedCaptchaRecord {
    pub sample_id: String,
    pub answer: String,
    pub image_b64: String,
    pub api_url: String,
    pub api_key: String,
    pub solved_at: Instant,
}

#[derive(Default)]
pub struct CaptchaGateState {
    pub in_flight: HashSet<String>,
    pub pending: HashMap<String, CaptchaPayload>,
    pub last_at: HashMap<String, Instant>,
    pub last_req_id: HashMap<String, String>,
    pub last_img_hash: HashMap<String, String>,
    pub last_warn: HashMap<String, Instant>,
    pub last_solved: HashMap<String, SolvedCaptchaRecord>,
}

fn short_img_hash(b64: &str) -> String {
    let h = Sha256::digest(b64.as_bytes());
    h[..8].iter().map(|b| format!("{:02x}", b)).collect()
}

impl Manager {
    pub fn handle_captcha_request(self: &Arc<Self>, account_id: &str, req: CaptchaPayload) {
        let cfg = self.store.get_settings();
        if !cfg.captcha_auto_solve {
            return;
        }
        let eff_url = captcha::effective_url(&cfg.captcha_url);
        let api_key = cfg.captcha_api_key.trim().to_string();

        if api_key.is_empty() && eff_url == captcha::DEFAULT_API_URL {
            let should_warn = {
                let mut g = self.captcha_gate.lock().unwrap();
                let ok = g
                    .last_warn
                    .get(account_id)
                    .map(|t| t.elapsed() >= Duration::from_secs(15))
                    .unwrap_or(true);
                if ok {
                    g.last_warn.insert(account_id.to_string(), Instant::now());
                }
                ok
            };
            if should_warn {
                self.add_log("WARN", account_id, "Chưa nhập API Key Captcha (Cài đặt -> Captcha)");
            }
            let _ = self.hub.send_to(
                account_id,
                "captcha_answer",
                Some(serde_json::json!({
                    "request_id": req.request_id,
                    "error": "Chưa nhập API Key Captcha"
                })),
            );
            return;
        }

        let (wait_before, replaced_wrong, cached_ans) = {
            let mut g = self.captcha_gate.lock().unwrap();
            let mut wrong_prev: Option<SolvedCaptchaRecord> = None;
            let new_sha = captcha::sha256_base64_bytes(&req.image_b64);
            if let Some(prev) = g.last_solved.get(account_id) {
                if !new_sha.is_empty()
                    && !new_sha.eq_ignore_ascii_case(&prev.sample_id)
                    && prev.solved_at.elapsed() <= CAPTCHA_FEEDBACK_TTL
                {
                    wrong_prev = g.last_solved.remove(account_id);
                }
            }
            if !req.request_id.is_empty()
                && g.last_req_id.get(account_id).map(|s| s.as_str()) == Some(req.request_id.as_str())
            {
                drop(g);
                if let Some(rec) = wrong_prev {
                    Self::spawn_captcha_feedback(rec, false);
                }
                return;
            }
            if g.in_flight.contains(account_id) {
                // Latest-wins slot: replace older pending image
                g.pending.insert(account_id.to_string(), req);
                drop(g);
                if let Some(rec) = wrong_prev {
                    Self::spawn_captcha_feedback(rec, false);
                }
                return;
            }
            let img_hash = short_img_hash(&req.image_b64);
            // Zero-quota-burn RAM cache: if we ALREADY solved this exact PNG within 45s
            // and TeaMobi did NOT report "wrong" (which removes `last_solved`), replay the
            // answer locally in 0ms instead of paying a 2nd Captcha API call!
            let cached_same = g
                .last_solved
                .get(account_id)
                .filter(|prev| {
                    !prev.answer.is_empty()
                        && prev.solved_at.elapsed() <= CAPTCHA_FEEDBACK_TTL
                        && prev.image_b64 == req.image_b64
                })
                .map(|prev| prev.answer.clone());
            if let Some(ans) = cached_same {
                g.last_at.insert(account_id.to_string(), Instant::now());
                g.last_req_id.insert(account_id.to_string(), req.request_id.clone());
                g.last_img_hash.insert(account_id.to_string(), img_hash);
                (Duration::ZERO, wrong_prev, Some(ans))
            } else {
                let mut wait = Duration::ZERO;
                if let Some(prev_at) = g.last_at.get(account_id) {
                    let elapsed = prev_at.elapsed();
                    let same = g.last_img_hash.get(account_id).map(|h| h == &img_hash).unwrap_or(false);
                    if same && elapsed < CAPTCHA_MIN_GAP_SAME_IMG {
                        drop(g);
                        if let Some(rec) = wrong_prev {
                            Self::spawn_captcha_feedback(rec, false);
                        }
                        return;
                    }
                    if !same && elapsed < CAPTCHA_MIN_GAP_NEW_IMG {
                        wait = CAPTCHA_MIN_GAP_NEW_IMG - elapsed;
                    }
                }
                g.in_flight.insert(account_id.to_string());
                g.last_at.insert(account_id.to_string(), Instant::now());
                g.last_req_id.insert(account_id.to_string(), req.request_id.clone());
                g.last_img_hash.insert(account_id.to_string(), img_hash);
                (wait, wrong_prev, None)
            }
        };
        if let Some(rec) = replaced_wrong {
            Self::spawn_captcha_feedback(rec, false);
        }
        if let Some(ans) = cached_ans {
            let _ = self.hub.send_to(
                account_id,
                "captcha_answer",
                Some(serde_json::json!({ "request_id": req.request_id, "answer": ans })),
            );
            self.add_log("INFO", account_id, &format!("Tái dùng Captcha RAM (0 API): {}", ans));
            return;
        }

        let mgr = self.clone();
        let aid = account_id.to_string();
        tokio::spawn(async move {
            if !wait_before.is_zero() {
                tokio::time::sleep(wait_before).await;
            }
            mgr.run_captcha_worker(aid, req).await;
        });
    }

    async fn run_captcha_worker(self: Arc<Self>, account_id: String, mut cur: CaptchaPayload) {
        loop {
            let cfg = self.store.get_settings();
            let raw_url = cfg.captcha_url.clone();
            let api_key = cfg.captcha_api_key.clone();
            let img = cur.image_b64.clone();
            let req_id = cur.request_id.clone();

            let raw_url_req = raw_url.clone();
            let api_key_req = api_key.clone();
            let img_req = img.clone();
            let res = tokio::task::spawn_blocking(move || {
                captcha::solve_base64_with_meta(&raw_url_req, &api_key_req, &img_req)
            })
            .await
            .unwrap_or_else(|_| Err(("worker lỗi nội bộ".into(), 0)));

            let next_pending = {
                let mut g = self.captcha_gate.lock().unwrap();
                if let Some(p) = g.pending.remove(&account_id) {
                    g.last_at.insert(account_id.clone(), Instant::now());
                    g.last_req_id.insert(account_id.clone(), p.request_id.clone());
                    g.last_img_hash.insert(account_id.clone(), short_img_hash(&p.image_b64));
                    Some(p)
                } else {
                    g.in_flight.remove(&account_id);
                    if let Ok(ref meta) = res {
                        if !meta.sample_id.is_empty() {
                            g.last_solved.insert(
                                account_id.clone(),
                                SolvedCaptchaRecord {
                                    sample_id: meta.sample_id.clone(),
                                    answer: meta.answer.clone(),
                                    image_b64: img.clone(),
                                    api_url: raw_url.clone(),
                                    api_key: api_key.clone(),
                                    solved_at: Instant::now(),
                                },
                            );
                        }
                    }
                    None
                }
            };

            match res {
                Ok(meta) => {
                    if next_pending.is_none() {
                        let _ = self.hub.send_to(
                            &account_id,
                            "captcha_answer",
                            Some(serde_json::json!({ "request_id": req_id, "answer": meta.answer })),
                        );
                        self.add_log("INFO", &account_id, &format!("Giải Captcha OK: {} ({}ms)", meta.answer, meta.latency_ms));
                    }
                }
                Err((err_msg, ms)) => {
                    let _ = self.hub.send_to(
                        &account_id,
                        "captcha_answer",
                        Some(serde_json::json!({ "request_id": req_id, "error": err_msg })),
                    );
                    self.add_log("WARN", &account_id, &format!("Giải Captcha lỗi ({}ms): {}", ms, err_msg));
                }
            }

            if let Some(p) = next_pending {
                tokio::time::sleep(Duration::from_millis(150)).await;
                cur = p;
            } else {
                break;
            }
        }
    }

    pub fn clear_captcha_feedback(&self, account_id: &str) {
        let mut g = self.captcha_gate.lock().unwrap();
        g.last_solved.remove(account_id);
    }

    pub fn handle_captcha_result_event(&self, account_id: &str, message: &str) {
        let msg = message.trim().to_ascii_lowercase();
        let ok = match msg.as_str() {
            "ok" | "true" => true,
            "wrong" | "false" => false,
            _ => return,
        };
        let rec = {
            let mut g = self.captcha_gate.lock().unwrap();
            g.last_solved.remove(account_id)
        };
        if let Some(r) = rec {
            if r.solved_at.elapsed() <= CAPTCHA_FEEDBACK_TTL && !r.sample_id.is_empty() {
                Self::spawn_captcha_feedback(r, ok);
            }
        }
    }

    fn spawn_captcha_feedback(rec: SolvedCaptchaRecord, ok: bool) {
        tokio::task::spawn_blocking(move || {
            let _ = captcha::send_feedback(
                &rec.api_url,
                &rec.api_key,
                &rec.sample_id,
                ok,
                &rec.answer,
                &rec.image_b64,
            );
        });
    }

    pub async fn check_captcha_key(&self, raw_url: String, api_key: String) -> CheckResult {
        tokio::task::spawn_blocking(move || captcha::check_key(&raw_url, &api_key))
            .await
            .unwrap_or_else(|_| CheckResult {
                status: "error".into(),
                message: "Kiểm tra Captcha bị ngắt".into(),
                ..Default::default()
            })
    }

    // --- Charm & Skill-Learn Persistence ---
    pub fn send_charm_sync_on_hello(&self, acc: &Account) {
        if acc.charm_expiries.is_empty() {
            return;
        }
        let cutoff = now_unix_ms() + 30_000;
        let active: HashMap<String, i64> = acc
            .charm_expiries
            .iter()
            .filter(|(_, &exp)| exp > cutoff)
            .map(|(k, &v)| (k.clone(), v))
            .collect();
        if !active.is_empty() {
            let _ = self.hub.send_to(&acc.id, "charm_sync", Some(serde_json::json!({ "expiries": active })));
        }
    }

    pub fn persist_charm_expiries_if_changed(&self, account_id: &str, incoming: &HashMap<String, i64>) {
        if incoming.is_empty() {
            return;
        }
        let cutoff = now_unix_ms() + 30_000;
        let clean: HashMap<String, i64> = incoming
            .iter()
            .filter(|(_, &exp)| exp > cutoff)
            .map(|(k, &v)| (k.clone(), v))
            .collect();
        if clean.is_empty() {
            return;
        }
        let update_list = |accs: &mut Vec<Account>| -> bool {
            for a in accs.iter_mut() {
                if a.id == account_id {
                    let mut changed = a.charm_expiries.len() != clean.len();
                    if !changed {
                        for (k, &v) in &clean {
                            match a.charm_expiries.get(k) {
                                Some(&old) if (old - v).abs() < 90_000 => {}
                                _ => { changed = true; break; }
                            }
                        }
                    }
                    if changed {
                        a.charm_expiries = clean.clone();
                        return true;
                    }
                    return false;
                }
            }
            false
        };
        if super::windt::is_windt_session_id(account_id) {
            let _ = self.store.mutate_windt_accounts(update_list);
        } else {
            let _ = self.store.mutate_accounts(update_list);
        }
    }

    pub fn send_skill_learn_sync_on_hello(&self, acc: &Account) {
        if acc.skill_learn_ready_at <= 0 {
            return;
        }
        let _ = self.hub.send_to(
            &acc.id,
            "skill_learn_sync",
            Some(serde_json::json!({
                "ready_at": acc.skill_learn_ready_at,
                "label": acc.skill_learn_label,
                "master_map": acc.skill_learn_master_map,
                "master_npc": acc.skill_learn_master_npc,
            })),
        );
    }

    pub fn persist_skill_learn_if_changed(
        &self,
        account_id: &str,
        ready_at: i64,
        label: &str,
        master_map: i32,
        master_npc: i32,
    ) {
        // Guard against invalid (0,0) master pairs (GEMINI.md Rule #7.2)
        let valid_pair = matches!((master_map, master_npc), (5, 13) | (13, 14) | (20, 15));
        let (clean_ready, clean_label, clean_map, clean_npc) = if ready_at > 0 && valid_pair {
            (ready_at, label.to_string(), master_map, master_npc)
        } else {
            (0, String::new(), 0, 0)
        };
        let _ = self.store.mutate_accounts(|accs| {
            for a in accs.iter_mut() {
                if a.id == account_id {
                    let changed = if clean_ready <= 0 {
                        a.skill_learn_ready_at > 0 || !a.skill_learn_label.is_empty()
                    } else {
                        (a.skill_learn_ready_at - clean_ready).abs() >= 30_000
                            || a.skill_learn_label != clean_label
                            || a.skill_learn_master_map != clean_map
                    };
                    if changed {
                        a.skill_learn_ready_at = clean_ready;
                        a.skill_learn_label = clean_label.clone();
                        a.skill_learn_master_map = clean_map;
                        a.skill_learn_master_npc = clean_npc;
                        return true;
                    }
                    return false;
                }
            }
            false
        });
    }

    // --- Guest User Auto-Registration (-101) ---
    pub fn try_commit_pending_reg_on_hello(&self, account_id: &str, username: &str) {
        let u = username.trim();
        if !u.to_ascii_lowercase().starts_with("user") {
            return;
        }
        let Some(acc) = self.store.get_account_by_id(account_id) else { return };
        if !acc.pending_reg {
            return;
        }
        if let Ok((Some(updated), _)) = self.store.commit_registered_user(account_id, u) {
            let _ = self.hub.send_to(
                account_id,
                "user_registered_ack",
                Some(serde_json::json!({ "username": updated.username })),
            );
            self.add_log("INFO", &updated.username, "Đã nhận & lưu acc User (-101)");
            self.notify_ui();
        }
    }

    pub fn handle_user_registered_event(&self, account_id: &str, real_user: &str) {
        let clean = real_user.trim();
        if clean.is_empty() {
            return;
        }
        if let Ok((Some(updated), changed)) = self.store.commit_registered_user(account_id, clean) {
            let _ = self.hub.send_to(
                account_id,
                "user_registered_ack",
                Some(serde_json::json!({ "username": updated.username })),
            );
            if changed {
                let sv_name = self.store.get_server_by_id(&updated.server_id).map(|s| s.name).unwrap_or_default();
                let cfg = self.store.get_settings();
                let title = self.build_window_title(&updated, &sv_name, cfg.privacy_mode);
                self.viewers.set_title(account_id, &title);
                self.add_log("INFO", &updated.username, &format!("[AUTO-REG] Đã tạo acc User: {}", updated.username));
                self.notify_ui();
            }
        }
    }
}

#[cfg(test)]
mod captcha_cache_tests {
    use super::*;

    #[tokio::test]
    async fn same_image_captcha_replays_from_ram_cache_without_second_api_call_and_evicts_on_wrong() {
        let dir = std::env::temp_dir().join(format!(
            "upsm_cap_cache_{}",
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let store = Arc::new(crate::store::Store::new(dir.clone()).unwrap());
        let mut cfg = store.get_settings();
        cfg.captcha_auto_solve = true;
        cfg.captcha_api_key = "test_key".into();
        store.save_settings(cfg).unwrap();
        let mgr = Manager::new(dir.clone(), store, Arc::new(|| {}));

        // Seed solved record for exact image_b64
        let img = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAAB".to_string();
        {
            let mut g = mgr.captcha_gate.lock().unwrap();
            g.last_solved.insert(
                "wdt_cap_1".into(),
                SolvedCaptchaRecord {
                    sample_id: captcha::sha256_base64_bytes(&img),
                    answer: "37111".into(),
                    image_b64: img.clone(),
                    api_url: String::new(),
                    api_key: "test_key".into(),
                    solved_at: Instant::now(),
                },
            );
        }

        // Duplicate request for the EXACT same image_b64 MUST replay from RAM (NOT insert into in_flight!)
        mgr.handle_captcha_request(
            "wdt_cap_1",
            CaptchaPayload {
                request_id: "req_2".into(),
                image_b64: img.clone(),
                hint: String::new(),
            },
        );
        assert!(
            !mgr.captcha_gate.lock().unwrap().in_flight.contains("wdt_cap_1"),
            "same-image retry must replay cached RAM answer without spawning a 2nd paid HTTP API worker!"
        );
        let logs = mgr.get_logs();
        assert!(
            logs.iter().any(|l| l.message.contains("Tái dùng Captcha RAM (0 API): 37111")),
            "expected RAM cache log entry, got {:?}",
            logs
        );

        // Wrong verdict MUST evict RAM cache so subsequent request does NOT replay wrong answer
        mgr.handle_captcha_result_event("wdt_cap_1", "wrong");
        assert!(!mgr.captcha_gate.lock().unwrap().last_solved.contains_key("wdt_cap_1"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
