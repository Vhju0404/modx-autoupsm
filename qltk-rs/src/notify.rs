use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::winhttp::http_request;

pub struct TelegramClient {
    last_sent: Mutex<HashMap<String, Instant>>,
}

impl TelegramClient {
    pub fn new() -> Self {
        Self {
            last_sent: Mutex::new(HashMap::new()),
        }
    }

    pub fn send(
        &self,
        token: &str,
        chat_id: &str,
        dedup_key: &str,
        cooldown: Duration,
        html_message: &str,
    ) -> Result<(), String> {
        let token = token.trim();
        let chat_id = chat_id.trim();
        if token.is_empty() || chat_id.is_empty() {
            return Err("chưa cấu hình Bot Token hoặc Chat ID".into());
        }
        if !dedup_key.is_empty() && !cooldown.is_zero() {
            let mut g = self.last_sent.lock().unwrap();
            if let Some(prev) = g.get(dedup_key) {
                if prev.elapsed() < cooldown {
                    return Ok(());
                }
            }
            g.insert(dedup_key.to_string(), Instant::now());
        }
        let body = serde_json::json!({
            "chat_id": chat_id,
            "text": html_message,
            "parse_mode": "HTML",
            "disable_web_page_preview": true,
        })
        .to_string();
        let url = format!("https://api.telegram.org/bot{}/sendMessage", token);
        let resp = http_request(
            "POST",
            &url,
            &[("Content-Type", "application/json")],
            body.as_bytes(),
            8_000,
            16 * 1024,
        )?;
        if resp.status_code >= 300 {
            return Err(format!("telegram trả về mã {}", resp.status_code));
        }
        Ok(())
    }
}
