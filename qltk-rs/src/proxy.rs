use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine;
use rand::RngCore;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::Semaphore;
use tokio::time::timeout;

use crate::fresh_dns::{invalidate_dns_cache, resolve_cached, resolve_target_for_proxy_async};
use crate::model::{now_unix_ms, ProxyItem};

pub fn parse_line(raw: &str, default_type: &str) -> Result<ProxyItem, String> {
    parse_line_detailed(raw, default_type).map(|(p, _)| p)
}

pub fn parse_line_detailed(raw: &str, default_type: &str) -> Result<(ProxyItem, bool), String> {
    let line: String = raw
        .chars()
        .filter(|&c| !matches!(c, '\u{200b}' | '\u{feff}' | '\r' | '"' | '\''))
        .collect::<String>()
        .trim()
        .to_string();
    if line.is_empty() || line.starts_with('#') {
        return Err("dòng trống".into());
    }

    let mut p_type = if default_type.trim().eq_ignore_ascii_case("socks5") {
        "socks5".to_string()
    } else {
        "http".to_string()
    };
    let mut explicit_type = false;
    let mut work = line.trim_end_matches('/').to_string();
    let low = work.to_ascii_lowercase();

    for (pfx, ty) in [
        ("socks5h://", "socks5"),
        ("socks5://", "socks5"),
        ("socks://", "socks5"),
        ("https://", "http"),
        ("http://", "http"),
    ] {
        if low.starts_with(pfx) {
            p_type = ty.into();
            explicit_type = true;
            work = work[pfx.len()..].to_string();
            break;
        }
    }
    if !explicit_type {
        for (pfx, ty) in [
            ("socks5 ", "socks5"),
            ("socks5|", "socks5"),
            ("socks5\t", "socks5"),
            ("http ", "http"),
            ("http|", "http"),
            ("http\t", "http"),
        ] {
            if low.starts_with(pfx) {
                p_type = ty.into();
                explicit_type = true;
                work = work[pfx.len()..].trim().to_string();
                break;
            }
        }
    }

    let (host, port, user, pass);
    if let Some(at) = work.rfind('@') {
        let left = work[..at].trim();
        let right = work[at + 1..].trim();
        if let Some((h, p)) = split_host_port(right) {
            host = h;
            port = p;
            let (u, pw) = split_cred(left);
            user = u;
            pass = pw;
        } else if let Some((h, p)) = split_host_port(left) {
            host = h;
            port = p;
            let (u, pw) = split_cred(right);
            user = u;
            pass = pw;
        } else {
            return Err(format!("sai định dạng host:port trong {}", line));
        }
    } else {
        let mut fields: Vec<&str> = work
            .split(|c| matches!(c, ':' | '|' | ',' | ';' | ' ' | '\t'))
            .filter(|s| !s.is_empty())
            .collect();
        if fields.len() >= 3 {
            let f0 = fields[0].to_ascii_lowercase();
            if f0 == "socks5" || f0 == "socks" {
                p_type = "socks5".into();
                explicit_type = true;
                fields.remove(0);
            } else if f0 == "http" || f0 == "https" {
                p_type = "http".into();
                explicit_type = true;
                fields.remove(0);
            }
        }
        if fields.len() < 2 {
            return Err(format!("sai định dạng proxy: {}", line));
        }
        if let (Some(p), true) = (parse_valid_port(fields[1]), looks_like_host(fields[0])) {
            host = fields[0].trim().to_string();
            port = p;
            user = fields.get(2).map(|s| s.trim().to_string()).unwrap_or_default();
            pass = if fields.len() >= 4 {
                fields[3..].join(":").trim().to_string()
            } else {
                String::new()
            };
        } else if fields.len() >= 4 {
            let n = fields.len();
            if let (Some(p), true) = (parse_valid_port(fields[n - 1]), looks_like_host(fields[n - 2])) {
                host = fields[n - 2].trim().to_string();
                port = p;
                user = fields[0].trim().to_string();
                pass = fields[1..n - 2].join(":").trim().to_string();
            } else {
                return Err(format!("port hoặc host không hợp lệ: {}", line));
            }
        } else {
            return Err(format!("port không hợp lệ: {}", line));
        }
    }

    if host.is_empty() || !looks_like_host(&host) {
        return Err("host/IP proxy không hợp lệ".into());
    }

    Ok((
        ProxyItem {
            id: String::new(),
            raw: line,
            r#type: p_type,
            host,
            port,
            username: user,
            password: pass,
            status: "unknown".into(),
            ping_ms: 0,
            last_check_at: 0,
        },
        explicit_type,
    ))
}

pub fn normalize_raw(p: &ProxyItem) -> String {
    if p.host.is_empty() || p.port <= 0 {
        return String::new();
    }
    let scheme = if p.r#type.eq_ignore_ascii_case("socks5") {
        "socks5"
    } else {
        "http"
    };
    if !p.username.is_empty() {
        format!("{}://{}:{}@{}:{}", scheme, p.username, p.password, p.host, p.port)
    } else {
        format!("{}://{}:{}", scheme, p.host, p.port)
    }
}

pub fn format_for_client(p: &ProxyItem) -> String {
    if p.host.is_empty() || p.port <= 0 {
        return "home".into();
    }
    if !p.username.is_empty() {
        format!("{}:{}:{}:{}", p.host, p.port, p.username, p.password)
    } else {
        format!("{}:{}", p.host, p.port)
    }
}

pub fn format_proxy_uri(proxy_str: &str, proxy_type: &str) -> String {
    let s = proxy_str.trim();
    if s.is_empty() || s.eq_ignore_ascii_case("home") || s.eq_ignore_ascii_case("direct") {
        return String::new();
    }
    if s.contains("://") {
        return s.to_string();
    }
    let scheme = if proxy_type.eq_ignore_ascii_case("socks5") {
        "socks5"
    } else {
        "http"
    };
    let parts: Vec<&str> = s.split(':').collect();
    if parts.len() >= 4 {
        let pass = parts[3..].join(":");
        format!("{}://{}:{}@{}:{}", scheme, parts[2], pass, parts[0], parts[1])
    } else if parts.len() == 2 {
        format!("{}://{}:{}", scheme, parts[0], parts[1])
    } else {
        format!("{}://{}", scheme, s)
    }
}

fn parse_valid_port(s: &str) -> Option<i32> {
    let p: i32 = s.trim().parse().ok()?;
    if (1..=65535).contains(&p) { Some(p) } else { None }
}

fn split_host_port(s: &str) -> Option<(String, i32)> {
    let parts: Vec<&str> = s
        .split(|c| matches!(c, ':' | '|' | ',' | ';' | ' '))
        .filter(|x| !x.is_empty())
        .collect();
    if parts.len() != 2 {
        return None;
    }
    let p = parse_valid_port(parts[1])?;
    if !looks_like_host(parts[0]) {
        return None;
    }
    Some((parts[0].trim().to_string(), p))
}

fn split_cred(s: &str) -> (String, String) {
    if let Some(idx) = s.find(|c| matches!(c, ':' | '|' | ',' | ';')) {
        (s[..idx].trim().to_string(), s[idx + 1..].trim().to_string())
    } else {
        (s.trim().to_string(), String::new())
    }
}

fn looks_like_host(h: &str) -> bool {
    let h = h.trim();
    if h.is_empty() || h.contains(|c| matches!(c, ' ' | '\t' | '/' | '\\')) {
        return false;
    }
    if h.parse::<IpAddr>().is_ok() {
        return true;
    }
    h.contains('.') || h.eq_ignore_ascii_case("localhost")
}

// --- Async Proxy Dial & Check ---

pub async fn dial_target(
    p: &ProxyItem,
    target_host: &str,
    target_port: u16,
    dur: Duration,
) -> Result<TcpStream, String> {
    let dur = if dur.is_zero() { Duration::from_secs(6) } else { dur };
    let proxy_addr = timeout(dur, resolve_cached(&p.host, p.port as u16))
        .await
        .map_err(|_| "proxy dns timeout".to_string())?
        .map_err(|e| format!("proxy dns err: {}", e))?;
    let mut stream = timeout(dur, TcpStream::connect(proxy_addr))
        .await
        .map_err(|_| {
            invalidate_dns_cache(&p.host);
            "proxy connect timeout".to_string()
        })?
        .map_err(|e| {
            invalidate_dns_cache(&p.host);
            format!("proxy connect err: {}", e)
        })?;
    let _ = stream.set_nodelay(true);

    let dial_target = resolve_target_for_proxy_async(target_host, target_port).await;
    let is_socks5 = p.r#type.eq_ignore_ascii_case("socks5");
    let res = timeout(dur, async {
        if is_socks5 {
            handshake_socks5(&mut stream, p, &dial_target, target_port).await
        } else {
            handshake_http_connect(&mut stream, p, &dial_target, target_port).await
        }
    })
    .await
    .map_err(|_| {
        invalidate_dns_cache(target_host);
        "proxy handshake timeout".to_string()
    })?;
    if let Err(e) = res {
        invalidate_dns_cache(target_host);
        let acl_reject = dial_target != target_host
            && ((is_socks5 && e.contains("rep=2")) || (!is_socks5 && e.contains(" 403")));
        if acl_reject {
            let mut s2 = timeout(dur, TcpStream::connect(proxy_addr))
                .await
                .map_err(|_| "proxy connect timeout".to_string())?
                .map_err(|err| format!("proxy connect err: {}", err))?;
            let _ = s2.set_nodelay(true);
            let res2 = timeout(dur, async {
                if is_socks5 {
                    handshake_socks5(&mut s2, p, target_host, target_port).await
                } else {
                    handshake_http_connect(&mut s2, p, target_host, target_port).await
                }
            })
            .await
            .map_err(|_| "proxy handshake timeout".to_string())?;
            res2?;
            return Ok(s2);
        }
        return Err(e);
    }
    Ok(stream)
}

async fn handshake_http_connect(
    stream: &mut TcpStream,
    p: &ProxyItem,
    target_host: &str,
    target_port: u16,
) -> Result<(), String> {
    let mut req = format!(
        "CONNECT {}:{} HTTP/1.1\r\nHost: {}:{}\r\nProxy-Connection: Keep-Alive\r\n",
        target_host, target_port, target_host, target_port
    );
    if !p.username.is_empty() {
        let cred = format!("{}:{}", p.username, p.password);
        let b64 = base64::engine::general_purpose::STANDARD.encode(cred.as_bytes());
        req.push_str(&format!("Proxy-Authorization: Basic {}\r\n", b64));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).await.map_err(|e| format!("http write: {}", e))?;

    // Read 1 byte at a time until \r\n\r\n to avoid over-reading NRO -27 bytes
    let mut resp = Vec::with_capacity(256);
    let mut b = [0u8; 1];
    while resp.len() < 8192 {
        let n = stream.read(&mut b).await.map_err(|e| format!("http read: {}", e))?;
        if n == 0 {
            return Err("proxy đóng kết nối sớm".into());
        }
        resp.push(b[0]);
        let len = resp.len();
        if len >= 4 && &resp[len - 4..] == b"\r\n\r\n" {
            break;
        }
    }
    let text = String::from_utf8_lossy(&resp);
    let first_line = text.lines().next().unwrap_or("");
    if !first_line.contains(" 200") {
        return Err(format!("HTTP proxy từ chối: {}", first_line));
    }
    Ok(())
}

async fn handshake_socks5(
    stream: &mut TcpStream,
    p: &ProxyItem,
    target_host: &str,
    target_port: u16,
) -> Result<(), String> {
    if !p.username.is_empty() {
        stream.write_all(&[0x05, 0x02, 0x00, 0x02]).await.map_err(|e| e.to_string())?;
    } else {
        stream.write_all(&[0x05, 0x01, 0x00]).await.map_err(|e| e.to_string())?;
    }
    let mut greeting = [0u8; 2];
    stream.read_exact(&mut greeting).await.map_err(|e| e.to_string())?;
    if greeting[0] != 0x05 {
        return Err("không phải SOCKS5".into());
    }
    if greeting[1] == 0x02 {
        let ub = p.username.as_bytes();
        let pb = p.password.as_bytes();
        if ub.len() > 255 || pb.len() > 255 {
            return Err("tài khoản/mật khẩu proxy quá dài".into());
        }
        let mut auth = Vec::with_capacity(3 + ub.len() + pb.len());
        auth.push(0x01);
        auth.push(ub.len() as u8);
        auth.extend_from_slice(ub);
        auth.push(pb.len() as u8);
        auth.extend_from_slice(pb);
        stream.write_all(&auth).await.map_err(|e| e.to_string())?;
        let mut ares = [0u8; 2];
        stream.read_exact(&mut ares).await.map_err(|e| e.to_string())?;
        if ares[1] != 0x00 {
            return Err("sai tài khoản/mật khẩu SOCKS5".into());
        }
    } else if greeting[1] != 0x00 {
        return Err(format!("SOCKS5 auth không hỗ trợ: {}", greeting[1]));
    }

    let mut req = Vec::with_capacity(10 + target_host.len());
    req.extend_from_slice(&[0x05, 0x01, 0x00]);
    if let Ok(ip4) = target_host.parse::<Ipv4Addr>() {
        req.push(0x01);
        req.extend_from_slice(&ip4.octets());
    } else {
        let hb = target_host.as_bytes();
        if hb.len() > 255 {
            return Err("target host quá dài".into());
        }
        req.push(0x03);
        req.push(hb.len() as u8);
        req.extend_from_slice(hb);
    }
    req.extend_from_slice(&target_port.to_be_bytes());
    stream.write_all(&req).await.map_err(|e| e.to_string())?;

    let mut hdr = [0u8; 4];
    stream.read_exact(&mut hdr).await.map_err(|e| e.to_string())?;
    if hdr[0] != 0x05 || hdr[1] != 0x00 {
        return Err(format!("SOCKS5 connect thất bại (rep={})", hdr[1]));
    }
    match hdr[3] {
        0x01 => {
            let mut rest = [0u8; 6];
            stream.read_exact(&mut rest).await.map_err(|e| e.to_string())?;
        }
        0x03 => {
            let mut l = [0u8; 1];
            stream.read_exact(&mut l).await.map_err(|e| e.to_string())?;
            let mut rest = vec![0u8; l[0] as usize + 2];
            stream.read_exact(&mut rest).await.map_err(|e| e.to_string())?;
        }
        0x04 => {
            let mut rest = [0u8; 18];
            stream.read_exact(&mut rest).await.map_err(|e| e.to_string())?;
        }
        _ => return Err("SOCKS5 ATYP không hợp lệ".into()),
    }
    Ok(())
}

pub async fn check_one(p: &ProxyItem, target_host: &str, target_port: u16, dur: Duration) -> (bool, i64, Option<String>) {
    let t0 = Instant::now();
    match dial_target(p, target_host, target_port, dur).await {
        Ok(mut s) => {
            let ms = t0.elapsed().as_millis() as i64;
            let _ = s.shutdown().await;
            (true, ms, None)
        }
        Err(e) => (false, 0, Some(e)),
    }
}

pub async fn check_one_auto(
    raw: &str,
    target_host: &str,
    target_port: u16,
    dur: Duration,
) -> Result<(ProxyItem, bool, i64, Option<String>), String> {
    let (mut p, explicit) = parse_line_detailed(raw, "http")?;
    let (ok, ping, err) = check_one(&p, target_host, target_port, dur).await;
    if ok {
        p.status = "live".into();
        p.ping_ms = ping;
        p.last_check_at = now_unix_ms();
        return Ok((p, true, ping, None));
    }
    if !explicit {
        let mut alt = p.clone();
        alt.r#type = if alt.r#type == "http" { "socks5".into() } else { "http".into() };
        let (ok2, ping2, err2) = check_one(&alt, target_host, target_port, dur).await;
        if ok2 {
            alt.status = "live".into();
            alt.ping_ms = ping2;
            alt.last_check_at = now_unix_ms();
            return Ok((alt, true, ping2, None));
        }
        p.status = "die".into();
        p.ping_ms = 0;
        p.last_check_at = now_unix_ms();
        return Ok((p, false, 0, err.or(err2)));
    }
    p.status = "die".into();
    p.ping_ms = 0;
    p.last_check_at = now_unix_ms();
    Ok((p, false, 0, err))
}

pub async fn check_batch(
    list: Vec<ProxyItem>,
    target_host: String,
    target_port: u16,
    concurrency: usize,
) -> Vec<ProxyItem> {
    let sem = Arc::new(Semaphore::new(concurrency.clamp(1, 32)));
    let mut handles = Vec::with_capacity(list.len());
    for mut item in list {
        let sem_c = sem.clone();
        let host_c = target_host.clone();
        handles.push(tokio::spawn(async move {
            let _permit = sem_c.acquire().await.ok();
            let dur = Duration::from_secs(6);
            let explicit = item.raw.contains("://");
            let (ok, ping, _) = check_one(&item, &host_c, target_port, dur).await;
            if ok {
                item.status = "live".into();
                item.ping_ms = ping;
                item.last_check_at = now_unix_ms();
                return item;
            }
            if !explicit {
                let mut alt = item.clone();
                alt.r#type = if alt.r#type == "http" { "socks5".into() } else { "http".into() };
                let (ok2, ping2, _) = check_one(&alt, &host_c, target_port, dur).await;
                if ok2 {
                    alt.status = "live".into();
                    alt.ping_ms = ping2;
                    alt.last_check_at = now_unix_ms();
                    return alt;
                }
            }
            item.status = "die".into();
            item.ping_ms = 0;
            item.last_check_at = now_unix_ms();
            item
        }));
    }
    let mut out = Vec::with_capacity(handles.len());
    for h in handles {
        if let Ok(item) = h.await {
            out.push(item);
        }
    }
    out
}

// --- Sticky Session Support ---

const SESSION_ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";

pub fn is_sticky_template(username: &str) -> bool {
    let low = username.trim().to_ascii_lowercase();
    low.contains("-session-") || low.contains("_session_") || low.contains("{session}")
}

pub fn new_session_id() -> String {
    let mut raw = [0u8; 8];
    rand::thread_rng().fill_bytes(&mut raw);
    raw.iter()
        .map(|&v| SESSION_ALPHABET[(v as usize) % SESSION_ALPHABET.len()] as char)
        .collect()
}

pub fn with_sticky_session(mut item: ProxyItem, session_id: &str) -> ProxyItem {
    let sid = session_id.trim().to_ascii_lowercase();
    if sid.is_empty() || !is_sticky_template(&item.username) {
        return item;
    }
    let low = item.username.to_ascii_lowercase();
    if let Some(pos) = low.find("{session}") {
        let mut rebuilt = String::with_capacity(item.username.len() + sid.len());
        rebuilt.push_str(&item.username[..pos]);
        rebuilt.push_str(&sid);
        rebuilt.push_str(&item.username[pos + "{session}".len()..]);
        item.username = rebuilt;
        return item;
    }
    for marker in ["-session-", "_session_"] {
        if let Some(pos) = low.find(marker) {
            let val_start = pos + marker.len();
            let mut val_end = val_start;
            let bytes = item.username.as_bytes();
            while val_end < bytes.len() && bytes[val_end].is_ascii_alphanumeric() {
                val_end += 1;
            }
            let mut rebuilt = String::with_capacity(item.username.len() + sid.len());
            rebuilt.push_str(&item.username[..val_start]);
            rebuilt.push_str(&sid);
            rebuilt.push_str(&item.username[val_end..]);
            item.username = rebuilt;
            return item;
        }
    }
    item
}

pub fn extract_sticky_session(username: &str) -> String {
    let low = username.to_ascii_lowercase();
    for marker in ["-session-", "_session_"] {
        if let Some(pos) = low.find(marker) {
            let val_start = pos + marker.len();
            let mut val_end = val_start;
            let bytes = username.as_bytes();
            while val_end < bytes.len() && bytes[val_end].is_ascii_alphanumeric() {
                val_end += 1;
            }
            if val_end > val_start {
                return username[val_start..val_end].to_string();
            }
        }
    }
    String::new()
}

pub fn sticky_label(item: &ProxyItem) -> String {
    let sess = extract_sticky_session(&item.username);
    if sess.is_empty() {
        format!("{}:{}", item.host, item.port)
    } else {
        let short = &sess[..sess.len().min(4)];
        format!("{}:{} [s:{}]", item.host, item.port, short)
    }
}
