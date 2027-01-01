//! Startup & on-demand update checker + launcher for `update.exe`.
//! Checks `antibug.online/api/bootstrap` (`auto-up-sm` Pure Rust `v3+` track) first,
//! falling back to `api.github.com/repos/Vhju0404/modx-autoupsm/releases?per_page=15`.

use std::path::Path;
use std::process::{Command, Stdio};

use serde::Serialize;
use serde_json::Value;

use crate::winhttp::http_request;

pub const APP_VERSION: &str = "3.2.4";
pub const PORTAL_ORIGIN: &str = "https://antibug.online";
pub const PORTAL_BOOTSTRAP_URL: &str = "https://antibug.online/api/bootstrap";
pub const GITHUB_RELEASES_API_URL: &str =
    "https://api.github.com/repos/Vhju0404/modx-autoupsm/releases?per_page=15";
const MIN_RUST_MAJOR: u32 = 3;
const BROWSER_UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UpdateInfo {
    pub latest_tag: String,
    pub download_url: String,
    pub notes: String,
    pub size_mb: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateCheckResponse {
    pub current_version: String,
    pub has_update: bool,
    pub latest_tag: String,
    pub download_url: String,
    pub notes: String,
    pub size_mb: String,
    pub has_updater_exe: bool,
    pub error: String,
}

pub fn parse_semver(raw: &str) -> Option<(u32, u32, u32)> {
    let s = raw.trim().trim_start_matches(|c: char| c == 'v' || c == 'V');
    let core = s.split(|c: char| c == '-' || c == '+' || c.is_whitespace()).next()?;
    let mut parts = core.split('.');
    let maj: u32 = parts.next()?.parse().ok()?;
    let min: u32 = parts.next().unwrap_or("0").parse().ok()?;
    let pat: u32 = parts.next().unwrap_or("0").parse().ok()?;
    Some((maj, min, pat))
}

pub fn is_newer_version(current_ver: &str, remote_tag: &str) -> bool {
    match (parse_semver(current_ver), parse_semver(remote_tag)) {
        (Some(cur), Some(rem)) => rem > cur,
        _ => false,
    }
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

pub fn parse_portal_bootstrap_update(body: &[u8]) -> Option<UpdateInfo> {
    let val: Value = serde_json::from_slice(body).ok()?;
    let tools = val.get("tools")?.as_array()?;
    let tool = tools
        .iter()
        .find(|t| t.get("id").and_then(|v| v.as_str()) == Some("auto-up-sm"))?;

    let mut best: Option<((u32, u32, u32), UpdateInfo)> = None;
    let mut consider = |tag: &str, url: Option<String>, notes: String, size_mb: String| {
        let Some(ver) = parse_semver(tag) else { return };
        if ver.0 < MIN_RUST_MAJOR {
            return;
        }
        let Some(dl) = url else { return };
        if best.as_ref().map(|(bv, _)| ver > *bv).unwrap_or(true) {
            best = Some((
                ver,
                UpdateInfo {
                    latest_tag: tag.trim().to_string(),
                    download_url: dl,
                    notes,
                    size_mb,
                },
            ));
        }
    };

    if let Some(beta) = tool.get("betaRelease").and_then(|v| v.as_object()) {
        let locked = beta.get("locked").and_then(|v| v.as_bool()).unwrap_or(false);
        if !locked {
            if let Some(tag) = beta.get("tag").and_then(|v| v.as_str()) {
                let matched_rel = tool
                    .get("releases")
                    .and_then(|v| v.as_array())
                    .and_then(|arr| {
                        arr.iter().find(|r| r.get("tag").and_then(|v| v.as_str()) == Some(tag))
                    });
                let dl = matched_rel
                    .and_then(|r| r.get("asset"))
                    .and_then(|a| a.get("downloadUrl"))
                    .and_then(|v| v.as_str())
                    .and_then(resolve_abs_https)
                    .or_else(|| {
                        beta.get("downloadUrl")
                            .or_else(|| beta.get("downloadPath"))
                            .and_then(|v| v.as_str())
                            .and_then(resolve_abs_https)
                    })
                    .or_else(|| Some(format!("{}/dl/auto-up-sm/{}", PORTAL_ORIGIN, tag.trim())));
                let notes = beta
                    .get("note")
                    .or_else(|| beta.get("label"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let size_mb = matched_rel
                    .and_then(|r| r.get("asset"))
                    .and_then(|a| a.get("sizeMB"))
                    .or_else(|| beta.get("sizeMB"))
                    .and_then(|v| v.as_f64())
                    .map(|m| format!("{:.1} MB", m))
                    .unwrap_or_default();
                consider(tag, dl, notes, size_mb);
            }
        }
    }

    if let Some(tag) = tool.get("latestVersion").and_then(|v| v.as_str()) {
        let dl = tool
            .get("latestAsset")
            .and_then(|a| a.get("downloadUrl"))
            .and_then(|v| v.as_str())
            .and_then(resolve_abs_https)
            .or_else(|| Some(format!("{}/dl/auto-up-sm", PORTAL_ORIGIN)));
        let notes = tool
            .get("tagline")
            .or_else(|| tool.get("summary"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let size_mb = tool
            .get("latestAsset")
            .and_then(|a| a.get("sizeMB"))
            .or_else(|| tool.get("fallbackSizeMB"))
            .and_then(|v| v.as_f64())
            .map(|m| format!("{:.1} MB", m))
            .unwrap_or_default();
        consider(tag, dl, notes, size_mb);
    }

    if let Some(rels) = tool.get("releases").and_then(|v| v.as_array()) {
        for r in rels {
            let Some(tag) = r.get("tag").and_then(|v| v.as_str()) else { continue };
            let dl = r
                .get("asset")
                .and_then(|a| a.get("downloadUrl"))
                .and_then(|v| v.as_str())
                .and_then(resolve_abs_https);
            let notes = r
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let size_mb = r
                .get("asset")
                .and_then(|a| a.get("sizeMB"))
                .and_then(|v| v.as_f64())
                .map(|m| format!("{:.1} MB", m))
                .unwrap_or_default();
            consider(tag, dl, notes, size_mb);
        }
    }

    best.map(|(_, info)| info)
}

pub fn parse_github_releases_update(body: &[u8]) -> Option<UpdateInfo> {
    let arr: Value = serde_json::from_slice(body).ok()?;
    let rels = arr.as_array()?;
    let mut best: Option<((u32, u32, u32), UpdateInfo)> = None;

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
        let mut chosen: Option<(String, String)> = None;
        for a in assets {
            let name = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let url = a
                .get("browser_download_url")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let low = name.to_ascii_lowercase();
            if low.ends_with(".zip") && url.starts_with("https://") {
                let sz = a
                    .get("size")
                    .and_then(|v| v.as_u64())
                    .map(|b| format!("{:.1} MB", (b as f64) / (1024.0 * 1024.0)))
                    .unwrap_or_default();
                if low.contains("fullrust") || low.contains("v3") {
                    chosen = Some((url.to_string(), sz));
                    break;
                }
                if chosen.is_none() {
                    chosen = Some((url.to_string(), sz));
                }
            }
        }
        if let Some((dl, size_mb)) = chosen {
            let notes = r
                .get("name")
                .or_else(|| r.get("body"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .lines()
                .next()
                .unwrap_or("")
                .trim()
                .to_string();
            if best.as_ref().map(|(bv, _)| ver > *bv).unwrap_or(true) {
                best = Some((
                    ver,
                    UpdateInfo {
                        latest_tag: tag.trim().to_string(),
                        download_url: dl,
                        notes,
                        size_mb,
                    },
                ));
            }
        }
    }
    best.map(|(_, info)| info)
}

pub fn fetch_latest_release() -> Result<UpdateInfo, String> {
    let hdrs = [("Accept", "application/json"), ("User-Agent", BROWSER_UA)];
    if let Ok(resp) = http_request("GET", PORTAL_BOOTSTRAP_URL, &hdrs, &[], 5_000, 1024 * 1024) {
        if resp.status_code == 200 {
            if let Some(info) = parse_portal_bootstrap_update(&resp.body) {
                return Ok(info);
            }
        }
    }
    let gh_hdrs = [
        ("Accept", "application/vnd.github+json"),
        ("User-Agent", BROWSER_UA),
    ];
    let resp = http_request("GET", GITHUB_RELEASES_API_URL, &gh_hdrs, &[], 6_000, 1024 * 1024)?;
    if resp.status_code != 200 {
        return Err(format!("Máy chủ trả HTTP {}", resp.status_code));
    }
    parse_github_releases_update(&resp.body)
        .ok_or_else(|| "Không đọc được thông tin phiên bản Pure Rust mới".to_string())
}

pub fn check_update_status(base_dir: &Path) -> UpdateCheckResponse {
    let has_updater_exe = base_dir.join("update.exe").is_file();
    match fetch_latest_release() {
        Ok(info) => {
            let has_update = is_newer_version(APP_VERSION, &info.latest_tag);
            UpdateCheckResponse {
                current_version: format!("v{}", APP_VERSION),
                has_update,
                latest_tag: info.latest_tag,
                download_url: info.download_url,
                notes: info.notes,
                size_mb: info.size_mb,
                has_updater_exe,
                error: String::new(),
            }
        }
        Err(e) => UpdateCheckResponse {
            current_version: format!("v{}", APP_VERSION),
            has_update: false,
            latest_tag: String::new(),
            download_url: String::new(),
            notes: String::new(),
            size_mb: String::new(),
            has_updater_exe,
            error: e,
        },
    }
}

pub fn spawn_updater_detached(
    base_dir: &Path,
    url: &str,
    version: &str,
) -> Result<(), String> {
    let updater_exe = base_dir.join("update.exe");
    if !updater_exe.is_file() {
        return Err("Không tìm thấy file update.exe cùng thư mục QLTK!".into());
    }
    let mut cmd = Command::new(&updater_exe);
    cmd.args([
        "--pid",
        &std::process::id().to_string(),
        "--dir",
        &base_dir.to_string_lossy(),
        "--relaunch",
        "ModX_HTeam_AutoUpSM.exe",
    ]);
    if url.trim().starts_with("https://") {
        cmd.args(["--url", url.trim()]);
    }
    if !version.trim().is_empty() {
        cmd.args(["--version", version.trim()]);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0000_0200); // CREATE_NEW_PROCESS_GROUP
    }
    cmd.spawn()
        .map_err(|e| format!("Không khởi chạy được update.exe: {}", e))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::FarmProfile;

    #[test]
    fn semver_and_v3_track_never_downgrade() {
        assert!(is_newer_version("3.2.2-beta", "v3.2.3"));
        assert!(is_newer_version("3.2.3", "v3.2.4"));
        assert!(!is_newer_version("3.2.3", "v3.2.3"));
        assert!(!is_newer_version("3.2.3", "v2.6.2"));

        let portal = br#"{"tools":[{"id":"auto-up-sm","latestVersion":"v2.6.2","betaRelease":{"tag":"v3.2.4","note":"Moi nhat","sizeMB":36.1,"downloadPath":"/dl/auto-up-sm/v3.2.4","locked":false},"releases":[{"tag":"v3.2.4","asset":{"downloadUrl":"https://github.com/Vhju0404/modx-autoupsm/releases/download/v3.2.4/ModX_HTeam_AutoUpSM_v324_FullRust_Public.zip","sizeMB":36.2}}]}]}"#;
        let info = parse_portal_bootstrap_update(portal).expect("portal v3");
        assert_eq!(info.latest_tag, "v3.2.4");
        assert!(info.download_url.contains("v3.2.4"));
        assert_eq!(info.size_mb, "36.2 MB");
    }

    #[test]
    fn partial_profile_json_defaults_mob_graphics_true() {
        let p: FarmProfile = serde_json::from_str(r#"{"id":"p1","name":"Test"}"#).unwrap();
        assert!(p.show_mob_graphics, "missing show_mob_graphics must default true");
        assert!(p.show_char_graphics, "missing show_char_graphics must default true");
        assert!(p.fast_attack_no_anim, "missing fast_attack_no_anim must default true");

        let p_off: FarmProfile =
            serde_json::from_str(r#"{"id":"p2","name":"Off","show_mob_graphics":false}"#).unwrap();
        assert!(!p_off.show_mob_graphics, "explicit false must be respected");
    }
}
