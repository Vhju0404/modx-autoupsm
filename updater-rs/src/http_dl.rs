//! Native WinHTTP client for `update.exe` (TLS 1.2/1.3 on Win Server 2012 R2 – Win 11,
//! zero OpenSSL/rustls, HTTPS-only download with progress callback and size cap).
//! Targets the Pure Rust v3+ track (`1 Click Tạo Acc → Qua Nappa`) on `antibug.online`
//! and `Vhju0404/modx-autoupsm` — strictly never downgrading to legacy Go/.NET `v2.x`.

use std::ffi::c_void;
use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::ptr;

use serde_json::Value;

pub const PORTAL_ORIGIN: &str = "https://antibug.online";
pub const PORTAL_BOOTSTRAP_URL: &str = "https://antibug.online/api/bootstrap";
pub const GITHUB_RELEASES_API_URL: &str =
    "https://api.github.com/repos/Vhju0404/modx-autoupsm/releases?per_page=15";
const MIN_RUST_MAJOR: u32 = 3;
const MAX_UPDATE_BYTES: u64 = 250 * 1024 * 1024;
const BROWSER_UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

#[cfg(windows)]
#[link(name = "winhttp")]
extern "system" {
    fn WinHttpOpen(
        agent: *const u16,
        access: u32,
        proxy: *const u16,
        bypass: *const u16,
        flags: u32,
    ) -> *mut c_void;
    fn WinHttpSetTimeouts(h: *mut c_void, res: i32, con: i32, snd: i32, rcv: i32) -> i32;
    fn WinHttpConnect(h: *mut c_void, host: *const u16, port: u16, reserved: u32) -> *mut c_void;
    fn WinHttpOpenRequest(
        h: *mut c_void,
        verb: *const u16,
        obj: *const u16,
        ver: *const u16,
        ref_w: *const u16,
        accept: *const *const u16,
        flags: u32,
    ) -> *mut c_void;
    fn WinHttpSendRequest(
        h: *mut c_void,
        hdrs: *const u16,
        hdr_len: u32,
        opt: *const c_void,
        opt_len: u32,
        total_len: u32,
        ctx: usize,
    ) -> i32;
    fn WinHttpReceiveResponse(h: *mut c_void, reserved: *mut c_void) -> i32;
    fn WinHttpQueryHeaders(
        h: *mut c_void,
        level: u32,
        name: *const u16,
        buf: *mut c_void,
        buf_len: *mut u32,
        idx: *mut u32,
    ) -> i32;
    fn WinHttpQueryDataAvailable(h: *mut c_void, avail: *mut u32) -> i32;
    fn WinHttpReadData(
        h: *mut c_void,
        buf: *mut c_void,
        to_read: u32,
        read_n: *mut u32,
    ) -> i32;
    fn WinHttpCloseHandle(h: *mut c_void) -> i32;
    fn WinHttpSetOption(h: *mut c_void, opt: u32, buf: *const c_void, len: u32) -> i32;
}

#[cfg(windows)]
extern "system" {
    fn GetLastError() -> u32;
}

const WINHTTP_FLAG_SECURE: u32 = 0x0080_0000;
const WINHTTP_QUERY_STATUS_CODE: u32 = 19;
const WINHTTP_QUERY_CONTENT_LENGTH: u32 = 5;
const WINHTTP_QUERY_LOCATION: u32 = 33;
const WINHTTP_QUERY_FLAG_NUMBER: u32 = 0x2000_0000;
const WINHTTP_OPTION_SECURE_PROTOCOLS: u32 = 84;
const WINHTTP_OPTION_REDIRECT_POLICY: u32 = 88;
const WINHTTP_OPTION_REDIRECT_POLICY_NEVER: u32 = 0;
const WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2: u32 = 0x0000_0800;
const WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3: u32 = 0x0000_2000;

struct Handle(*mut c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        #[cfg(windows)]
        if !self.0.is_null() {
            unsafe {
                WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Parse `"v3.2.3"`, `"v3.2.2-beta"`, `"3.2.3"` into `(major, minor, patch)`.
pub fn parse_semver(raw: &str) -> Option<(u32, u32, u32)> {
    let s = raw.trim().trim_start_matches(|c: char| c == 'v' || c == 'V');
    let core = s.split(|c: char| c == '-' || c == '+' || c.is_whitespace()).next()?;
    let mut parts = core.split('.');
    let maj: u32 = parts.next()?.parse().ok()?;
    let min: u32 = parts.next().unwrap_or("0").parse().ok()?;
    let pat: u32 = parts.next().unwrap_or("0").parse().ok()?;
    Some((maj, min, pat))
}

fn is_rust_v3_tag(tag: &str) -> bool {
    parse_semver(tag)
        .map(|(maj, _, _)| maj >= MIN_RUST_MAJOR)
        .unwrap_or(false)
}

fn resolve_abs_https(raw: &str) -> Option<String> {
    let t = raw.trim();
    if t.starts_with("https://") {
        Some(t.to_string())
    } else if t.starts_with('/') {
        Some(format!("{}{}", PORTAL_ORIGIN, t))
    } else {
        None
    }
}

fn parse_https_url(raw: &str) -> Result<(String, u16, String), String> {
    let trimmed = raw.trim();
    let rest = trimmed
        .strip_prefix("https://")
        .ok_or_else(|| "URL cập nhật bắt buộc phải là https://".to_string())?;
    let (auth, path) = match rest.find('/') {
        Some(i) => (&rest[..i], rest[i..].to_string()),
        None => (rest, "/".to_string()),
    };
    let (host, port) = match auth.rsplit_once(':') {
        Some((h, p)) => match p.parse::<u16>() {
            Ok(pv) => (h.to_string(), pv),
            Err(_) => (auth.to_string(), 443),
        },
        None => (auth.to_string(), 443),
    };
    if host.trim().is_empty() {
        return Err("URL thiếu tên miền".into());
    }
    Ok((host, port, path))
}

#[cfg(windows)]
unsafe fn open_session(timeout_ms: i32) -> Result<Handle, String> {
    let ua = wide(BROWSER_UA);
    let h = WinHttpOpen(ua.as_ptr(), 0, ptr::null(), ptr::null(), 0);
    if h.is_null() {
        return Err(format!("WinHttpOpen lỗi {}", GetLastError()));
    }
    let t = timeout_ms.max(3_000);
    WinHttpSetTimeouts(h, t, t, t, t);
    let mut protos = WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2 | WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3;
    if WinHttpSetOption(
        h,
        WINHTTP_OPTION_SECURE_PROTOCOLS,
        &protos as *const u32 as *const c_void,
        4,
    ) == 0
    {
        protos = WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2;
        let _ = WinHttpSetOption(
            h,
            WINHTTP_OPTION_SECURE_PROTOCOLS,
            &protos as *const u32 as *const c_void,
            4,
        );
    }
    Ok(Handle(h))
}

#[cfg(windows)]
unsafe fn query_header_string(h_req: *mut c_void, level: u32) -> Option<String> {
    let mut buf = [0u16; 2048];
    let mut byte_len = (buf.len() * 2) as u32;
    if WinHttpQueryHeaders(
        h_req,
        level,
        ptr::null(),
        buf.as_mut_ptr() as *mut c_void,
        &mut byte_len,
        ptr::null_mut(),
    ) == 0
    {
        return None;
    }
    let n = (byte_len as usize / 2).min(buf.len());
    Some(
        String::from_utf16_lossy(&buf[..n])
            .trim_end_matches('\0')
            .trim()
            .to_string(),
    )
}

#[cfg(windows)]
unsafe fn query_header_u32(h_req: *mut c_void, level: u32) -> u32 {
    let mut val: u32 = 0;
    let mut sz: u32 = 4;
    WinHttpQueryHeaders(
        h_req,
        level | WINHTTP_QUERY_FLAG_NUMBER,
        ptr::null(),
        &mut val as *mut u32 as *mut c_void,
        &mut sz,
        ptr::null_mut(),
    );
    val
}

/// Download an HTTPS URL (manually following up to 8 HTTPS-only redirects) into `dest_path`.
pub fn download_https_to_file<F>(
    initial_url: &str,
    dest_path: &Path,
    mut on_progress: F,
) -> Result<u64, String>
where
    F: FnMut(u64, u64),
{
    #[cfg(not(windows))]
    {
        let _ = (initial_url, dest_path, &mut on_progress);
        return Err("WinHTTP chỉ chạy trên Windows".into());
    }

    #[cfg(windows)]
    unsafe {
        let sess = open_session(30_000)?;
        let mut current_url = initial_url.trim().to_string();

        for _hop in 0..8 {
            let (host, port, path) = parse_https_url(&current_url)?;
            let w_host = wide(&host);
            let h_conn = Handle(WinHttpConnect(sess.0, w_host.as_ptr(), port, 0));
            if h_conn.0.is_null() {
                return Err(format!("Không nối được {}:{}", host, port));
            }
            let w_get = wide("GET");
            let w_path = wide(&path);
            let h_req = Handle(WinHttpOpenRequest(
                h_conn.0,
                w_get.as_ptr(),
                w_path.as_ptr(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                WINHTTP_FLAG_SECURE,
            ));
            if h_req.0.is_null() {
                return Err("WinHttpOpenRequest lỗi".into());
            }
            let never = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
            let _ = WinHttpSetOption(
                h_req.0,
                WINHTTP_OPTION_REDIRECT_POLICY,
                &never as *const u32 as *const c_void,
                4,
            );
            let hdrs = wide("Accept: */*\r\n");
            if WinHttpSendRequest(
                h_req.0,
                hdrs.as_ptr(),
                (hdrs.len() - 1) as u32,
                ptr::null(),
                0,
                0,
                0,
            ) == 0
            {
                return Err(format!("Lỗi gửi yêu cầu tải ({})", GetLastError()));
            }
            if WinHttpReceiveResponse(h_req.0, ptr::null_mut()) == 0 {
                return Err(format!("Không nhận được phản hồi ({})", GetLastError()));
            }
            let status = query_header_u32(h_req.0, WINHTTP_QUERY_STATUS_CODE);
            if matches!(status, 301 | 302 | 303 | 307 | 308) {
                let loc = query_header_string(h_req.0, WINHTTP_QUERY_LOCATION)
                    .ok_or_else(|| "Thiếu header Location khi redirect".to_string())?;
                if !loc.starts_with("https://") {
                    return Err("Từ chối redirect ra ngoài https://".into());
                }
                current_url = loc;
                continue;
            }
            if status != 200 {
                return Err(format!("Máy chủ tải trả HTTP {}", status));
            }
            let total = query_header_string(h_req.0, WINHTTP_QUERY_CONTENT_LENGTH)
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            if total > MAX_UPDATE_BYTES {
                return Err("Gói cập nhật vượt giới hạn 250 MB".into());
            }

            let mut file = File::create(dest_path)
                .map_err(|e| format!("Không tạo được file tạm: {}", e))?;
            let mut downloaded: u64 = 0;
            let mut buf = vec![0u8; 32 * 1024];
            loop {
                let mut avail: u32 = 0;
                if WinHttpQueryDataAvailable(h_req.0, &mut avail) == 0 {
                    return Err(format!("Lỗi đọc dữ liệu ({})", GetLastError()));
                }
                if avail == 0 {
                    break;
                }
                let to_read = (avail as usize).min(buf.len());
                let mut read_n: u32 = 0;
                if WinHttpReadData(
                    h_req.0,
                    buf.as_mut_ptr() as *mut c_void,
                    to_read as u32,
                    &mut read_n,
                ) == 0
                {
                    return Err(format!("Ngắt kết nối giữa chừng ({})", GetLastError()));
                }
                if read_n == 0 {
                    break;
                }
                downloaded = downloaded.saturating_add(read_n as u64);
                if downloaded > MAX_UPDATE_BYTES {
                    return Err("Tải vượt quá 250 MB (chặn an toàn)".into());
                }
                file.write_all(&buf[..read_n as usize])
                    .map_err(|e| format!("Lỗi ghi file tạm: {}", e))?;
                on_progress(downloaded, total);
            }
            let _ = file.flush();
            return Ok(downloaded);
        }
        Err("Quá nhiều lần chuyển hướng (redirect)".into())
    }
}

pub fn http_get_json_bytes(url: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
    let tmp = std::env::temp_dir().join(format!("modx_upsm_meta_{}.tmp", std::process::id()));
    let res = download_https_to_file(url, &tmp, |_, _| {});
    let out = match res {
        Ok(_) => std::fs::read(&tmp).map_err(|e| e.to_string()),
        Err(e) => Err(e),
    };
    let _ = std::fs::remove_file(&tmp);
    let data = out?;
    if data.len() > max_bytes {
        return Err("Phản hồi metadata quá lớn".into());
    }
    Ok(data)
}

/// Extract the highest Pure Rust (`v3+`) release `(tag, download_url)` from `antibug.online/api/bootstrap`.
pub fn parse_portal_bootstrap_download(bytes: &[u8]) -> Option<(String, String)> {
    let val: Value = serde_json::from_slice(bytes).ok()?;
    let tools = val.get("tools")?.as_array()?;
    let tool = tools
        .iter()
        .find(|x| x.get("id").and_then(|v| v.as_str()) == Some("auto-up-sm"))?;

    let mut best: Option<((u32, u32, u32), String, String)> = None;
    let mut consider = |tag: &str, url: Option<String>| {
        let Some(ver) = parse_semver(tag) else { return };
        if ver.0 < MIN_RUST_MAJOR {
            return;
        }
        let Some(u) = url else { return };
        if best.as_ref().map(|(bv, _, _)| ver > *bv).unwrap_or(true) {
            best = Some((ver, tag.trim().to_string(), u));
        }
    };

    // 1. Dedicated Pure Rust v3 track (`betaRelease`, e.g. `1 Click Tạo Acc → Qua Nappa` v3.2.3+)
    if let Some(beta) = tool.get("betaRelease").and_then(|v| v.as_object()) {
        let locked = beta.get("locked").and_then(|v| v.as_bool()).unwrap_or(false);
        if !locked {
            if let Some(tag) = beta.get("tag").and_then(|v| v.as_str()) {
                let mut dl = tool
                    .get("releases")
                    .and_then(|v| v.as_array())
                    .and_then(|arr| {
                        arr.iter().find(|r| r.get("tag").and_then(|v| v.as_str()) == Some(tag))
                    })
                    .and_then(|r| r.get("asset"))
                    .and_then(|a| a.get("downloadUrl"))
                    .and_then(|v| v.as_str())
                    .and_then(resolve_abs_https);
                if dl.is_none() {
                    dl = beta
                        .get("downloadUrl")
                        .or_else(|| beta.get("downloadPath"))
                        .and_then(|v| v.as_str())
                        .and_then(resolve_abs_https);
                }
                if dl.is_none() && is_rust_v3_tag(tag) {
                    dl = Some(format!("{}/dl/auto-up-sm/{}", PORTAL_ORIGIN, tag.trim()));
                }
                consider(tag, dl);
            }
        }
    }

    // 2. If `latestVersion` itself is promoted to v3+
    if let Some(tag) = tool.get("latestVersion").and_then(|v| v.as_str()) {
        let dl = tool
            .get("latestAsset")
            .and_then(|a| a.get("downloadUrl"))
            .and_then(|v| v.as_str())
            .and_then(resolve_abs_https)
            .or_else(|| Some(format!("{}/dl/auto-up-sm", PORTAL_ORIGIN)));
        consider(tag, dl);
    }

    // 3. Any published v3+ entry inside `releases[]`
    if let Some(rels) = tool.get("releases").and_then(|v| v.as_array()) {
        for r in rels {
            let Some(tag) = r.get("tag").and_then(|v| v.as_str()) else { continue };
            let dl = r
                .get("asset")
                .and_then(|a| a.get("downloadUrl"))
                .and_then(|v| v.as_str())
                .and_then(resolve_abs_https);
            consider(tag, dl);
        }
    }

    best.map(|(_, tag, url)| (tag, url))
}

/// Extract the highest Pure Rust (`v3+`) release `(tag, zip_url)` from GitHub `/releases` array.
pub fn parse_github_releases_download(bytes: &[u8]) -> Option<(String, String)> {
    let arr = serde_json::from_slice::<Value>(bytes).ok()?;
    let rels = arr.as_array()?;
    let mut best: Option<((u32, u32, u32), String, String)> = None;

    for r in rels {
        if r.get("draft").and_then(|v| v.as_bool()).unwrap_or(false) {
            continue;
        }
        let Some(tag) = r.get("tag_name").and_then(|v| v.as_str()) else { continue };
        let Some(ver) = parse_semver(tag) else { continue };
        if ver.0 < MIN_RUST_MAJOR {
            continue;
        }
        let Some(assets) = r.get("assets").and_then(|v| v.as_array()) else { continue };
        let mut chosen_url: Option<String> = None;
        for a in assets {
            let name = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let url = a
                .get("browser_download_url")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let low = name.to_ascii_lowercase();
            if low.ends_with(".zip") && url.starts_with("https://") {
                if low.contains("fullrust") || low.contains("v3") {
                    chosen_url = Some(url.to_string());
                    break;
                }
                if chosen_url.is_none() {
                    chosen_url = Some(url.to_string());
                }
            }
        }
        if let Some(u) = chosen_url {
            if best.as_ref().map(|(bv, _, _)| ver > *bv).unwrap_or(true) {
                best = Some((ver, tag.trim().to_string(), u));
            }
        }
    }
    best.map(|(_, tag, url)| (tag, url))
}

/// Resolve latest Pure Rust v3+ `(version_tag, download_url)` from `antibug.online` or GitHub Releases.
pub fn resolve_latest_download() -> Result<(String, String), String> {
    if let Ok(bytes) = http_get_json_bytes(PORTAL_BOOTSTRAP_URL, 1024 * 1024) {
        if let Some(pair) = parse_portal_bootstrap_download(&bytes) {
            return Ok(pair);
        }
    }
    let bytes = http_get_json_bytes(GITHUB_RELEASES_API_URL, 1024 * 1024)?;
    parse_github_releases_download(&bytes)
        .ok_or_else(|| "Không tìm thấy bản phát hành Pure Rust (v3+) hợp lệ trên máy chủ".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portal_prefers_v3_beta_track_and_never_downgrades_to_v2() {
        let payload = br#"{
          "tools": [
            {
              "id": "auto-up-sm",
              "latestVersion": "v2.6.2",
              "latestAsset": { "downloadUrl": "https://github.com/Vhju0404/modx-autoupsm/releases/download/v2.6.2/old.zip" },
              "betaRelease": {
                "tag": "v3.2.3",
                "downloadPath": "/dl/auto-up-sm/v3.2.3",
                "locked": false
              },
              "releases": [
                { "tag": "v2.6.2", "asset": { "downloadUrl": "https://github.com/Vhju0404/modx-autoupsm/releases/download/v2.6.2/old.zip" } },
                { "tag": "v3.2.3", "asset": { "downloadUrl": "https://github.com/Vhju0404/modx-autoupsm/releases/download/v3.2.3/ModX_HTeam_AutoUpSM_v323_FullRust_Public.zip" } }
              ]
            }
          ]
        }"#;
        let (tag, url) = parse_portal_bootstrap_download(payload).expect("v3 resolve");
        assert_eq!(tag, "v3.2.3");
        assert!(url.contains("v3.2.3"));
        assert!(!url.contains("v2.6.2"));
    }

    #[test]
    fn portal_rejects_v2_only_payload() {
        let payload = br#"{"tools":[{"id":"auto-up-sm","latestVersion":"v2.6.2","releases":[]}]}"#;
        assert!(parse_portal_bootstrap_download(payload).is_none());
    }

    #[test]
    fn github_releases_picks_highest_v3_fullrust_zip() {
        let payload = br#"[
          {"tag_name":"v2.6.2","draft":false,"assets":[{"name":"legacy.zip","browser_download_url":"https://github.com/x/v2.6.2/legacy.zip"}]},
          {"tag_name":"v3.2.2-beta","draft":false,"assets":[{"name":"ModX_HTeam_AutoUpSM_v322_FullRust_Beta.zip","browser_download_url":"https://github.com/x/v3.2.2-beta/beta.zip"}]},
          {"tag_name":"v3.2.3","draft":false,"assets":[{"name":"ModX_HTeam_AutoUpSM_v323_FullRust_Public.zip","browser_download_url":"https://github.com/x/v3.2.3/public.zip"}]}
        ]"#;
        let (tag, url) = parse_github_releases_download(payload).expect("gh v3 resolve");
        assert_eq!(tag, "v3.2.3");
        assert!(url.ends_with("/public.zip"));
    }
}
