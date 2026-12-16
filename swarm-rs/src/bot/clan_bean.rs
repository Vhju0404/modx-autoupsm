use std::collections::HashMap;

use crate::bot::fsm::BotEvent;
use crate::bot::profile::FarmProfile;
use crate::proto::codec::Packet;
use crate::proto::tx;
use crate::state::SessionState;
use crate::text::fold_vi;
use crate::world::shared::SharedWorld;

pub const ASK_COOLDOWN_MS: i64 = 305_000;
pub const DONATE_GLOBAL_GAP_MS: i64 = 5_500;
pub const DONATE_PER_MSG_COOLDOWN_MS: i64 = 25_000;

/// Mirror 1-1 `UpSmClanBean.cs`:
/// - Tự xin đậu Bang (`cmd -51 type=1`) mỗi 5 phút khi có Bang & hành trang < 10 đậu.
/// - Tự cho đậu Bang (`cmd -54 clanDonate`) CHỈ KHI túi thực sự có đậu (`count_beans_in_bag > 0`),
///   hết đậu dừng tuyệt đối không gửi bất kỳ gói nào (chống spam).
#[derive(Default)]
pub struct ClanBeanEngine {
    last_ask_ms: i64,
    last_donate_ms: i64,
    donate_backoff_until_ms: i64,
    box_confirmed_empty: bool,
    last_donated_msg_id: i32,
    last_seen_box_beans: i32,
    msg_cooldown_until: HashMap<i32, i64>,
    msg_attempts: HashMap<i32, i32>,
    msg_last_recieve: HashMap<i32, i32>,
}

impl ClanBeanEngine {
    pub fn notify_home_bean_activity(&mut self) {
        self.box_confirmed_empty = false;
        self.donate_backoff_until_ms = 0;
        self.msg_cooldown_until.clear();
        self.msg_attempts.clear();
        self.msg_last_recieve.clear();
    }

    pub fn on_server_notice(&mut self, text: &str, now_ms: i64) {
        let f = fold_vi(text);
        let is_bean = ["dau", "bean", "senzu", "kacang"].iter().any(|k| f.contains(k));
        if is_bean
            && [
                "khongco", "het", "khongdu", "khongtimthay", "ruong",
                "noban", "nobean", "outof", "notenough", "chest", "box",
                "tidakada", "habis", "tidakcukup", "peti",
            ]
            .iter()
            .any(|k| f.contains(k))
        {
            self.box_confirmed_empty = true;
            self.donate_backoff_until_ms = now_ms + 900_000;
            return;
        }
        let is_wait = ["phut", "giay", "cho", "doi", "min", "sec", "wait", "menit", "detik", "tunggu"]
            .iter()
            .any(|k| f.contains(k));
        if (is_bean || f.contains("xindau") || f.contains("daunhan") || f.contains("askbean") || f.contains("mintakacang")) && is_wait {
            self.last_ask_ms = now_ms;
            return;
        }
        if self.last_donated_msg_id > 0
            && (["dadu", "khongthecho", "alreadyfull", "cannotdonate", "sudahcukup", "tidakbisamemberi"]
                .iter()
                .any(|k| f.contains(k))
                || (is_bean && ["du", "full", "cukup"].iter().any(|k| f.contains(k))))
        {
            self.msg_cooldown_until
                .insert(self.last_donated_msg_id, now_ms + 120_000);
            self.donate_backoff_until_ms = now_ms + 8_000;
            return;
        }
        if self.last_donate_ms > 0 && now_ms - self.last_donate_ms < 4000 && is_wait {
            self.donate_backoff_until_ms = now_ms + 10_000;
        }
    }

    pub fn tick(
        &mut self,
        st: &SessionState,
        prof: &FarmProfile,
        world: &SharedWorld,
        now_ms: i64,
        out: &mut Vec<Packet>,
        events: &mut Vec<BotEvent>,
    ) {
        if st.is_die || st.hp <= 0 || !st.has_clan() {
            return;
        }

        let bag_beans = st.count_beans_in_bag(world);
        let box_loaded = !st.box_items.is_empty();
        let box_beans = st.count_beans_in_box(world);
        if box_beans > self.last_seen_box_beans {
            self.box_confirmed_empty = false;
            self.donate_backoff_until_ms = 0;
            self.msg_cooldown_until.clear();
            self.msg_attempts.clear();
            self.msg_last_recieve.clear();
        }
        self.last_seen_box_beans = box_beans;

        // 1. Xin đậu Bang (cmd -51 type=1)
        if should_ask_clan_bean(prof.auto_ask_clan_bean, true, bag_beans, now_ms, self.last_ask_ms) {
            self.last_ask_ms = now_ms;
            out.push(tx::clan_message(1, None, -1));
            events.push(BotEvent::QuestInfo("Đã gửi xin đậu Bang hội".into()));
            return;
        }

        // 2. Cho đậu Bang: thử 1 lần nếu chưa tải rương, báo không có đậu hoặc rương đã biết rỗng -> dừng hẳn không spam!
        if !prof.auto_donate_clan_bean {
            return;
        }
        if self.box_confirmed_empty || now_ms < self.donate_backoff_until_ms {
            return;
        }
        if box_loaded && box_beans <= 0 {
            self.box_confirmed_empty = true;
            return;
        }
        if self.last_donate_ms > 0 && now_ms - self.last_donate_ms < DONATE_GLOBAL_GAP_MS {
            return;
        }
        if self.msg_cooldown_until.len() > 64 {
            self.msg_cooldown_until.clear();
            self.msg_attempts.clear();
            self.msg_last_recieve.clear();
        }

        for req in &st.clan_bean_requests {
            if req.player_id == st.char_id || req.max_cap <= 0 || req.recieve >= req.max_cap {
                continue;
            }
            if self.msg_cooldown_until.get(&req.id).copied().unwrap_or(0) > now_ms {
                continue;
            }
            let tries = self.msg_attempts.get(&req.id).copied().unwrap_or(0);
            if tries >= req.max_cap as i32 {
                continue;
            }
            if tries >= 1 {
                if let Some(&prev_r) = self.msg_last_recieve.get(&req.id) {
                    if req.recieve as i32 <= prev_r {
                        self.msg_cooldown_until.insert(req.id, now_ms + 180_000);
                        continue;
                    }
                }
            }
            self.last_donate_ms = now_ms;
            self.last_donated_msg_id = req.id;
            self.msg_cooldown_until
                .insert(req.id, now_ms + DONATE_PER_MSG_COOLDOWN_MS);
            self.msg_attempts.insert(req.id, tries + 1);
            self.msg_last_recieve.insert(req.id, req.recieve as i32);
            out.push(tx::clan_donate(req.id));
            events.push(BotEvent::QuestInfo(format!(
                "Đã cho đậu Bang cho {} ({}/{})",
                req.player_name,
                req.recieve + 1,
                req.max_cap
            )));
            return;
        }
    }
}

pub fn should_ask_clan_bean(enabled: bool, has_clan: bool, bag_beans: i32, now_ms: i64, last_ask_ms: i64) -> bool {
    if !enabled || !has_clan || bag_beans >= 10 {
        return false;
    }
    last_ask_ms == 0 || now_ms - last_ask_ms >= ASK_COOLDOWN_MS
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{ClanBeanRequest, ItemSlot};
    use crate::world::shared::ItemTemplateMeta;

    #[test]
    fn clan_bean_ask_and_zero_spam_donate() {
        let world = SharedWorld::load(std::path::Path::new("nonexistent"));
        {
            let mut meta = world.meta.write().unwrap();
            meta.items.insert(
                60,
                ItemTemplateMeta {
                    id: 60,
                    item_type: 6,
                    gender: 3,
                    name: "Đậu thần cấp 1".into(),
                    str_require: 0,
                },
            );
        }
        let mut prof = FarmProfile::default();
        prof.auto_ask_clan_bean = false;
        prof.auto_donate_clan_bean = true;

        let mut st = SessionState::default();
        st.char_id = 999;
        st.hp = 100;
        st.clan_id = 77;
        st.clan_bean_requests.push(ClanBeanRequest {
            id: 501,
            player_id: 123,
            player_name: "mate".into(),
            recieve: 1,
            max_cap: 5,
        });

        let mut eng = ClanBeanEngine::default();
        let mut out = Vec::new();
        let mut evs = Vec::new();

        // Rương chưa tải -> bấm thử 1 cái; server báo không có đậu trong rương -> dừng hẳn không spam!
        eng.tick(&st, &prof, &world, 10_000, &mut out, &mut evs);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].cmd, -54);

        eng.on_server_notice("Không tìm thấy đậu trong rương", 10_200);
        out.clear();
        eng.tick(&st, &prof, &world, 40_000, &mut out, &mut evs);
        assert!(out.is_empty());

        // Về nhà thu đậu xong & rương có đậu -> mở khóa lại và cho đúng 1 gói (sau đó giữ cooldown)
        eng.notify_home_bean_activity();
        st.box_items.push(Some(ItemSlot {
            index_ui: 0,
            template_id: 60,
            quantity: 3,
            options: Vec::new(),
        }));
        eng.tick(&st, &prof, &world, 41_000, &mut out, &mut evs);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].cmd, -54);

        out.clear();
        eng.tick(&st, &prof, &world, 43_000, &mut out, &mut evs);
        assert!(out.is_empty());
    }
}
