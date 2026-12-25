use std::time::Instant;
use base64::Engine as _;
use serde::Serialize;
use sha2::{Digest, Sha256};
use crate::winhttp::{http_request, parse_url, url_encode_component};

pub const DEFAULT_API_URL: &str = "https://antibug.online/api/solve-text";
const MAX_RESP_BYTES: usize = 64 * 1024;
const MAX_FEEDBACK_IMAGE_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Default)]
pub struct SolveMeta {
    pub answer: String,
    pub sample_id: String,
    pub latency_ms: i64,
}

pub fn is_valid_sample_id(raw: &str) -> bool {
    let s = raw.trim();
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn sha256_base64_bytes(raw_b64: &str) -> String {
    let mut s = raw_b64.trim();
    if s.is_empty() {
        return String::new();
    }
    if s.starts_with("data:") {
        if let Some(idx) = s.find(',') {
            s = &s[idx + 1..];
        }
    }
    let clean: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(clean.as_bytes())
        .or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(clean.as_bytes()));
    match decoded {
        Ok(bytes) if !bytes.is_empty() => {
            let h = Sha256::digest(&bytes);
            h.iter().map(|b| format!("{:02x}", b)).collect()
        }
        _ => String::new(),
    }
}

pub fn feedback_url(raw_solve_url: &str) -> Option<String> {
    let parsed = parse_url(&effective_url(raw_solve_url)).ok()?;
    Some(format!("{}/api/feedback", parsed.origin))
}

pub fn send_feedback(
    raw_solve_url: &str,
    api_key: &str,
    sample_id: &str,
    ok: bool,
    predicted: &str,
    image_b64: &str,
) -> Result<(), String> {
    let sid = sample_id.trim().to_ascii_lowercase();
    let key = api_key.trim();
    if !is_valid_sample_id(&sid) || key.is_empty() {
        return Ok(());
    }
    let url = feedback_url(raw_solve_url).ok_or_else(|| "URL phản hồi Captcha không hợp lệ".to_string())?;
    let mut payload = serde_json::json!({
        "sample_id": sid,
        "ok": ok,
    });
    if !ok {
        let pred = predicted.trim();
        if !pred.is_empty() {
            payload["predicted"] = serde_json::Value::String(pred.to_string());
        }
        let img = image_b64.trim();
        if !img.is_empty() && img.len() <= (MAX_FEEDBACK_IMAGE_BYTES * 4 / 3) + 64 {
            payload["image_base64"] = serde_json::Value::String(img.to_string());
        }
    }
    let body = serde_json::to_vec(&payload).map_err(|e| e.to_string())?;
    let hdrs = [
        ("Content-Type", "application/json"),
        ("X-API-Key", key),
    ];
    let resp = http_request("POST", &url, &hdrs, &body, 6_000, 4096)?;
    if resp.status_code >= 400 {
        return Err(format!("HTTP {}", resp.status_code));
    }
    Ok(())
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct CheckResult {
    pub alive: bool,
    pub status: String,
    pub message: String,
    pub detail: String,
    pub latency_ms: i64,
    pub protocol: String,
}

pub fn effective_url(raw: &str) -> String {
    let t = raw.trim();
    if t.is_empty() {
        DEFAULT_API_URL.to_string()
    } else {
        t.to_string()
    }
}

pub fn parse_answer(raw: &str) -> (String, String) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (String::new(), "phản hồi rỗng".into());
    }
    let low = trimmed.to_ascii_lowercase();
    if low.starts_with("false|") {
        return (String::new(), trimmed[6..].trim().to_string());
    }
    if trimmed.starts_with("ERROR_") {
        return (String::new(), trimmed.to_string());
    }
    let mut extracted = String::new();
    if low.starts_with("true|") {
        extracted = trimmed[5..].trim().to_string();
    } else if low.starts_with("ok|") {
        extracted = trimmed[3..].trim().to_string();
    } else if trimmed.starts_with('{') {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
            if val.get("ok").and_then(|v| v.as_bool()) == Some(false)
                || val.get("success").and_then(|v| v.as_bool()) == Some(false)
            {
                return (String::new(), first_err_text(&val));
            }
            for k in ["captcha", "text", "data", "result"] {
                if let Some(s) = val.get(k).and_then(|v| v.as_str()) {
                    if !s.trim().is_empty() {
                        extracted = s.trim().to_string();
                        break;
                    }
                }
            }
            if extracted.is_empty() {
                let err = first_err_text(&val);
                if !err.is_empty() {
                    return (String::new(), err);
                }
            }
        }
    } else {
        extracted = trimmed.to_string();
    }

    let clean: String = extracted.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    if !(4..=10).contains(&clean.len()) {
        return (String::new(), format!("mã trả về không hợp lệ ({:?})", truncate_str(trimmed, 80)));
    }
    (clean, String::new())
}

pub fn solve_base64(raw_url: &str, api_key: &str, png_base64: &str) -> Result<(String, i64), (String, i64)> {
    solve_base64_with_meta(raw_url, api_key, png_base64).map(|m| (m.answer, m.latency_ms))
}

pub fn solve_base64_with_meta(
    raw_url: &str,
    api_key: &str,
    png_base64: &str,
) -> Result<SolveMeta, (String, i64)> {
    let target = effective_url(raw_url);
    if parse_url(&target).is_err() {
        return Err(("URL API Captcha không hợp lệ".into(), 0));
    }
    let img = png_base64.trim();
    if img.is_empty() {
        return Err(("thiếu dữ liệu ảnh captcha".into(), 0));
    }
    let key = api_key.trim();
    let enc_img = url_encode_component(img);
    let form = if key.is_empty() {
        format!("captcha={}&image={}", enc_img, enc_img)
    } else {
        format!("key={}&captcha={}&image={}", url_encode_component(key), enc_img, enc_img)
    };
    let mut hdrs = vec![("Content-Type", "application/x-www-form-urlencoded")];
    if !key.is_empty() {
        hdrs.push(("X-API-Key", key));
    }
    let t0 = Instant::now();
    let resp = match http_request("POST", &target, &hdrs, form.as_bytes(), 15_000, MAX_RESP_BYTES) {
        Ok(r) => r,
        Err(e) => return Err((e, t0.elapsed().as_millis() as i64)),
    };
    let ms = t0.elapsed().as_millis() as i64;
    let raw_body = String::from_utf8_lossy(&resp.body).trim().to_string();
    let (ans, err_reason) = parse_answer(&raw_body);
    if resp.status_code >= 400 {
        let msg = if !err_reason.is_empty() {
            format!("HTTP {}: {}", resp.status_code, err_reason)
        } else {
            format!("HTTP {}: {}", resp.status_code, truncate_str(&raw_body, 120))
        };
        return Err((msg, ms));
    }
    if ans.is_empty() {
        let msg = if err_reason.is_empty() {
            "không nhận được mã captcha".into()
        } else {
            err_reason
        };
        return Err((msg, ms));
    }
    let mut sample_id = resp.sample_id.trim().to_ascii_lowercase();
    if !is_valid_sample_id(&sample_id) && raw_body.starts_with('{') {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw_body) {
            if let Some(sid) = val.get("sample_id").and_then(|v| v.as_str()) {
                if is_valid_sample_id(sid) {
                    sample_id = sid.trim().to_ascii_lowercase();
                }
            }
        }
    }
    if !is_valid_sample_id(&sample_id) {
        sample_id.clear();
    }
    Ok(SolveMeta { answer: ans, sample_id, latency_ms: ms })
}

pub fn check_key(raw_url: &str, api_key: &str) -> CheckResult {
    let target = effective_url(raw_url);
    let parsed = match parse_url(&target) {
        Ok(p) => p,
        Err(_) => {
            return CheckResult {
                status: "error".into(),
                message: "Link API phải bắt đầu bằng http:// hoặc https://".into(),
                ..Default::default()
            }
        }
    };
    let key = api_key.trim();
    if key.is_empty() {
        return check_without_key(&parsed.origin);
    }
    if let Some(res) = check_key_info(&parsed.origin, key) {
        return res;
    }
    if let Some(res) = check_get_balance(&parsed.origin, key) {
        return res;
    }
    if let Some(res) = check_2captcha(&parsed.origin, key) {
        return res;
    }
    check_auth_probe(&target, key)
}

fn check_without_key(origin: &str) -> CheckResult {
    let t0 = Instant::now();
    let url = format!("{}/api/health", origin);
    match http_request("GET", &url, &[], &[], 8_000, MAX_RESP_BYTES) {
        Err(e) => CheckResult {
            status: "error".into(),
            message: e,
            latency_ms: t0.elapsed().as_millis() as i64,
            protocol: "health".into(),
            ..Default::default()
        },
        Ok(resp) => {
            let ms = t0.elapsed().as_millis() as i64;
            if resp.status_code == 200 {
                if let Ok(m) = serde_json::from_slice::<serde_json::Value>(&resp.body) {
                    if m.get("require_key").is_some() {
                        let req_k = as_bool(m.get("require_key")) || as_bool(m.get("api_key_required"));
                        if !req_k && as_bool(m.get("ready")) {
                            return CheckResult {
                                alive: true,
                                status: "alive".into(),
                                message: format!("Server sống · Không yêu cầu Key ({}ms)", ms),
                                latency_ms: ms,
                                protocol: "health".into(),
                                ..Default::default()
                            };
                        }
                        return CheckResult {
                            status: "dead".into(),
                            message: "Chưa nhập API Key (server đang bắt buộc key)".into(),
                            latency_ms: ms,
                            protocol: "health".into(),
                            ..Default::default()
                        };
                    }
                }
            }
            CheckResult {
                status: "error".into(),
                message: "Chưa nhập API Key để kiểm tra".into(),
                latency_ms: ms,
                ..Default::default()
            }
        }
    }
}

fn check_key_info(origin: &str, key: &str) -> Option<CheckResult> {
    let t0 = Instant::now();
    let url = format!("{}/api/key-info?key={}", origin, url_encode_component(key));
    let resp = match http_request("GET", &url, &[("X-API-Key", key)], &[], 8_000, MAX_RESP_BYTES) {
        Ok(r) => r,
        Err(e) => {
            return Some(CheckResult {
                status: "error".into(),
                message: e,
                latency_ms: t0.elapsed().as_millis() as i64,
                protocol: "key-info".into(),
                ..Default::default()
            })
        }
    };
    let ms = t0.elapsed().as_millis() as i64;
    let m: serde_json::Value = serde_json::from_slice(&resp.body).ok()?;
    let ok_val = m.get("ok")?.as_bool()?;
    if !ok_val {
        let mut err_txt = first_err_text(&m);
        if err_txt.is_empty() {
            err_txt = format!("HTTP {}", resp.status_code);
        }
        return Some(CheckResult {
            status: if resp.status_code >= 500 { "error" } else { "dead" }.into(),
            message: if resp.status_code >= 500 { err_txt } else { format!("Key ngủm: {}", err_txt) },
            latency_ms: ms,
            protocol: "key-info".into(),
            ..Default::default()
        });
    }
    let enabled = m.get("enabled").map(|v| as_bool(Some(v))).unwrap_or(true);
    let expired = as_bool(m.get("expired"));
    let daily = m.get("daily_limit").and_then(|v| v.as_i64()).unwrap_or(0);
    let used = m.get("today_used").and_then(|v| v.as_i64()).unwrap_or(0);
    let rpm = m.get("rpm_limit").and_then(|v| v.as_i64()).unwrap_or(0);
    let label = m.get("label").and_then(|v| v.as_str()).unwrap_or("").trim();
    let mut parts = Vec::new();
    if !label.is_empty() { parts.push(label.to_string()); }
    if daily > 0 { parts.push(format!("Hôm nay {}/{}", used, daily)); }
    else { parts.push(format!("Hôm nay {}/∞", used)); }
    if rpm > 0 { parts.push(format!("{}/phút", rpm)); }
    let detail = parts.join(" · ");
    if !enabled {
        Some(CheckResult { status: "dead".into(), message: "Key đã bị khóa".into(), detail, latency_ms: ms, protocol: "key-info".into(), alive: false })
    } else if expired {
        Some(CheckResult { status: "dead".into(), message: "Key đã hết hạn".into(), detail, latency_ms: ms, protocol: "key-info".into(), alive: false })
    } else if daily > 0 && used >= daily {
        Some(CheckResult { status: "dead".into(), message: "Key đã hết lượt hôm nay".into(), detail, latency_ms: ms, protocol: "key-info".into(), alive: false })
    } else {
        Some(CheckResult { alive: true, status: "alive".into(), message: format!("Key sống ({}ms)", ms), detail, latency_ms: ms, protocol: "key-info".into() })
    }
}

fn check_get_balance(origin: &str, key: &str) -> Option<CheckResult> {
    let t0 = Instant::now();
    let payload = serde_json::json!({ "clientKey": key }).to_string();
    let url = format!("{}/getBalance", origin);
    let resp = http_request("POST", &url, &[("Content-Type", "application/json")], payload.as_bytes(), 8_000, MAX_RESP_BYTES).ok()?;
    let ms = t0.elapsed().as_millis() as i64;
    let m: serde_json::Value = serde_json::from_slice(&resp.body).ok()?;
    let err_id = m.get("errorId")?.as_i64()?;
    if err_id != 0 {
        let mut txt = first_err_text(&m);
        if txt.is_empty() { txt = "API Key không hợp lệ".into(); }
        return Some(CheckResult { status: "dead".into(), message: format!("Key ngủm: {}", txt), latency_ms: ms, protocol: "anticaptcha".into(), ..Default::default() });
    }
    let bal = m.get("balance").and_then(|v| v.as_f64()).unwrap_or(0.0);
    if bal <= 0.0 {
        return Some(CheckResult { status: "dead".into(), message: "Key hết số dư (0)".into(), latency_ms: ms, protocol: "anticaptcha".into(), ..Default::default() });
    }
    Some(CheckResult { alive: true, status: "alive".into(), message: format!("Key sống ({}ms)", ms), detail: format!("Số dư: {:.2}", bal), latency_ms: ms, protocol: "anticaptcha".into() })
}

fn check_2captcha(origin: &str, key: &str) -> Option<CheckResult> {
    let t0 = Instant::now();
    let url = format!("{}/res.php?action=getbalance&json=1&key={}", origin, url_encode_component(key));
    let resp = http_request("GET", &url, &[], &[], 8_000, MAX_RESP_BYTES).ok()?;
    let ms = t0.elapsed().as_millis() as i64;
    let m: serde_json::Value = serde_json::from_slice(&resp.body).ok()?;
    let status = m.get("status")?.as_i64()?;
    let req_val = m.get("request").and_then(|v| v.as_str()).unwrap_or("").trim();
    if status != 1 {
        let msg = if req_val.is_empty() { "KEY_INVALID" } else { req_val };
        return Some(CheckResult { status: "dead".into(), message: format!("Key ngủm: {}", msg), latency_ms: ms, protocol: "2captcha".into(), ..Default::default() });
    }
    Some(CheckResult { alive: true, status: "alive".into(), message: format!("Key sống ({}ms)", ms), detail: format!("Số dư: {}", req_val), latency_ms: ms, protocol: "2captcha".into() })
}

fn check_auth_probe(target: &str, key: &str) -> CheckResult {
    let t0 = Instant::now();
    let form = format!("key={}", url_encode_component(key));
    let resp = match http_request(
        "POST",
        target,
        &[("Content-Type", "application/x-www-form-urlencoded"), ("X-API-Key", key)],
        form.as_bytes(),
        8_000,
        MAX_RESP_BYTES,
    ) {
        Ok(r) => r,
        Err(e) => {
            return CheckResult {
                status: "error".into(),
                message: e,
                latency_ms: t0.elapsed().as_millis() as i64,
                protocol: "probe".into(),
                ..Default::default()
            }
        }
    };
    let ms = t0.elapsed().as_millis() as i64;
    let txt = String::from_utf8_lossy(&resp.body).trim().to_string();
    let low = txt.to_ascii_lowercase();
    if matches!(resp.status_code, 401 | 403 | 429) {
        return CheckResult { status: "dead".into(), message: format!("Key bị từ chối (HTTP {})", resp.status_code), detail: truncate_str(&txt, 100), latency_ms: ms, protocol: "probe".into(), alive: false };
    }
    if resp.status_code == 404 {
        return CheckResult { status: "error".into(), message: "Sai đường dẫn API (HTTP 404)".into(), latency_ms: ms, protocol: "probe".into(), ..Default::default() };
    }
    if resp.status_code >= 500 {
        return CheckResult { status: "error".into(), message: format!("Server Captcha lỗi HTTP {}", resp.status_code), latency_ms: ms, protocol: "probe".into(), ..Default::default() };
    }
    if low.contains("thiếu ảnh") || low.contains("missing image") || matches!(resp.status_code, 400 | 422) {
        return CheckResult { alive: true, status: "alive".into(), message: format!("Key sống ({}ms)", ms), detail: "Xác thực thành công".into(), latency_ms: ms, protocol: "probe".into() };
    }
    CheckResult { alive: true, status: "alive".into(), message: format!("Server phản hồi HTTP {} ({}ms)", resp.status_code, ms), latency_ms: ms, protocol: "probe".into(), detail: String::new() }
}

fn first_err_text(m: &serde_json::Value) -> String {
    for k in ["error", "message", "errorDescription", "errorCode"] {
        if let Some(v) = m.get(k) {
            if let Some(s) = v.as_str() {
                if !s.trim().is_empty() {
                    return s.trim().to_string();
                }
            }
        }
    }
    String::new()
}

fn truncate_str(s: &str, max_len: usize) -> String {
    if s.chars().count() <= max_len {
        s.to_string()
    } else {
        format!("{}...", s.chars().take(max_len).collect::<String>())
    }
}

fn as_bool(v: Option<&serde_json::Value>) -> bool {
    match v {
        Some(serde_json::Value::Bool(b)) => *b,
        Some(serde_json::Value::Number(n)) => n.as_i64().unwrap_or(0) != 0,
        Some(serde_json::Value::String(s)) => matches!(s.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"),
        _ => false,
    }
}

#[cfg(test)]
mod feedback_tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn sample_id_sha256_and_feedback_url_helpers() {
        let img = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
        let sid = sha256_base64_bytes(img);
        assert!(is_valid_sample_id(&sid));
        assert!(!is_valid_sample_id("short"));
        assert_eq!(
            feedback_url("https://antibug.online/api/solve-text").as_deref(),
            Some("https://antibug.online/api/feedback")
        );
        // Empty sample_id must silently no-op (never contact third-party hosts)
        assert!(send_feedback("http://127.0.0.1:1/api/solve-text", "ab_k", "", true, "13579", img).is_ok());
    }

    #[test]
    fn winhttp_roundtrip_reads_x_sample_id_and_posts_feedback() {
        let img = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
        let sid = sha256_base64_bytes(img);
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().unwrap().port();
        let sid_srv = sid.clone();

        let srv = std::thread::spawn(move || {
            let mut captured_fb = String::new();
            for _ in 0..2 {
                if let Ok((mut s, _)) = listener.accept() {
                    let _ = s.set_read_timeout(Some(std::time::Duration::from_millis(500)));
                    let mut raw = Vec::new();
                    let mut buf = [0u8; 4096];
                    let mut want_total: Option<usize> = None;
                    while let Ok(n) = s.read(&mut buf) {
                        if n == 0 { break; }
                        raw.extend_from_slice(&buf[..n]);
                        if want_total.is_none() {
                            if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                                let hdr_end = pos + 4;
                                let hdrs = String::from_utf8_lossy(&raw[..hdr_end]).to_ascii_lowercase();
                                let cl = hdrs.lines()
                                    .find_map(|l| l.strip_prefix("content-length:").and_then(|v| v.trim().parse::<usize>().ok()))
                                    .unwrap_or(0);
                                want_total = Some(hdr_end + cl);
                            }
                        }
                        if let Some(tot) = want_total {
                            if raw.len() >= tot { break; }
                        }
                    }
                    let req = String::from_utf8_lossy(&raw).to_string();
                    if req.starts_with("POST /api/solve-text ") {
                        let body = "true|13579";
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nX-Sample-Id: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            sid_srv, body.len(), body
                        );
                        let _ = s.write_all(resp.as_bytes());
                    } else if req.starts_with("POST /api/feedback ") {
                        captured_fb = req;
                        let body = r#"{"ok":true,"recorded":true}"#;
                        let resp = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            body.len(), body
                        );
                        let _ = s.write_all(resp.as_bytes());
                    }
                }
            }
            captured_fb
        });

        let url = format!("http://127.0.0.1:{}/api/solve-text", port);
        let meta = solve_base64_with_meta(&url, "ab_test", img).expect("solve ok");
        assert_eq!(meta.answer, "13579");
        assert_eq!(meta.sample_id, sid);

        send_feedback(&url, "ab_test", &meta.sample_id, false, &meta.answer, img).expect("feedback ok");
        let fb_raw = srv.join().unwrap();
        assert!(fb_raw.contains("X-API-Key: ab_test") || fb_raw.to_ascii_lowercase().contains("x-api-key: ab_test"));
        assert!(fb_raw.contains(&sid));
        assert!(fb_raw.contains("\"ok\":false"));
        assert!(fb_raw.contains(img));
    }
}
