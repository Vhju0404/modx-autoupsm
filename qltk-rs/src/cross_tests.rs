use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

use crate::app::http_server::start_http_server;
use crate::app::App;
use crate::hub::{CaptchaPayload, EventPayload, Hub, HubHandler, TelemetryPayload};
use crate::store::layout::{compute_session_sig, runtime_integrity_ok};
use crate::store::Store;

fn make_temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "modx_qltk_test_{}_{}_{}",
        tag,
        std::process::id(),
        crate::model::now_unix_ms()
    ));
    let _ = std::fs::create_dir_all(&dir);
    dir
}

#[test]
fn test_go_vault_and_store_compatibility_readonly_copy() {
    assert!(runtime_integrity_ok(), "embedded emblem SHA-256 layout integrity must pass");

    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf();
    let real_data = repo_root.join("data");
    if !real_data.join("accounts.json").is_file() || !real_data.join(".vault.key").is_file() {
        return;
    }

    // Copy user data read-only into an isolated temp dir (NEVER touch real data/)
    let tmp = make_temp_dir("vault_compat");
    for fname in [
        ".vault.key",
        "accounts.json",
        "profiles.json",
        "servers.json",
        "settings.json",
        "proxies.json",
    ] {
        let src = real_data.join(fname);
        if src.is_file() {
            std::fs::copy(&src, tmp.join(fname)).expect("copy data fixture");
        }
    }

    let store = Store::new(tmp.clone()).expect("Rust Store must open Go AES-256-GCM vault");
    let accounts = store.get_accounts();
    assert!(!accounts.is_empty(), "must load existing accounts from Go vault");
    for a in &accounts {
        assert!(
            !a.password.starts_with("v1:"),
            "password for {} must be decrypted, not raw v1: ciphertext",
            a.id
        );
    }
    let servers = store.get_servers();
    assert!(servers.len() >= 14, "must retain official servers");
    let profiles = store.get_profiles();
    assert!(!profiles.is_empty(), "must retain profiles");

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn test_http_rpc_and_sse_contract() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .worker_threads(2)
        .build()
        .unwrap();
    let tmp = make_temp_dir("http_rpc");
    let _ = std::fs::create_dir_all(tmp.join("data"));
    let _ = std::fs::write(
        tmp.join("data").join("settings.json"),
        r#"{"socket_port":38411,"ui_port":38410}"#,
    );

    rt.block_on(async {
        let app = App::new(tmp.clone()).expect("App::new");
        app.startup().await.expect("App::startup");
        let port = start_http_server(app.clone(), 38410)
            .await
            .expect("HTTP server bind");

        // 1. GET / -> embedded frontend/index.html
        let resp_idx = http_req(port, "GET", "/", None).await;
        assert!(resp_idx.starts_with("HTTP/1.1 200 OK"), "GET / failed: {}", &resp_idx[..resp_idx.len().min(120)]);
        assert!(resp_idx.contains("<!DOCTYPE html>") || resp_idx.contains("<html"));

        // 2. GET /favicon.ico -> embedded icon
        let resp_ico = http_req(port, "GET", "/favicon.ico", None).await;
        assert!(resp_ico.starts_with("HTTP/1.1 200 OK"), "GET /favicon.ico failed");

        // 3. POST /api/GetBootstrap
        let resp_boot = http_req(port, "POST", "/api/GetBootstrap", Some("{}")).await;
        let body_boot = resp_boot.split("\r\n\r\n").nth(1).unwrap_or("");
        let v: serde_json::Value = serde_json::from_str(body_boot).expect("valid JSON bootstrap");
        assert!(v["error"].is_null(), "GetBootstrap error: {:?}", v["error"]);
        let res = &v["result"];
        assert_eq!(res["layout"]["ok"].as_bool(), Some(true));
        assert!(res["servers"].as_array().map(|a| a.len()).unwrap_or(0) >= 21);
        assert!(res["map_presets"].as_array().map(|a| a.len()).unwrap_or(0) >= 50);
        assert_eq!(res["skh_sets"].as_array().map(|a| a.len()), Some(14));

        // 4. POST /api/AddAccountsBulk -> persists encrypted & returns added=1
        let add_body = serde_json::json!({
            "args": [{
                "raw_text": "testuser01|secretpass01",
                "server_id": "sv_1",
                "profile_id": res["profiles"][0]["id"].as_str().unwrap_or("prof_default"),
                "preferred_gender": 0
            }]
        })
        .to_string();
        let resp_add = http_req(port, "POST", "/api/AddAccountsBulk", Some(&add_body)).await;
        let body_add = resp_add.split("\r\n\r\n").nth(1).unwrap_or("");
        let va: serde_json::Value = serde_json::from_str(body_add).expect("BulkAdd JSON");
        assert_eq!(va["result"]["added"].as_u64(), Some(1));
        assert_eq!(app.store.get_accounts().len(), 1);
        assert_eq!(app.store.get_accounts()[0].password, "secretpass01");
        // Verify on-disk accounts.json stores password_enc (AES-256-GCM base64) and NEVER plaintext
        let raw_on_disk = std::fs::read_to_string(tmp.join("data").join("accounts.json")).unwrap();
        assert!(!raw_on_disk.contains("secretpass01"), "password must be AES-GCM encrypted on disk");
        assert!(raw_on_disk.contains("password_enc"), "encrypted password_enc field must exist on disk");
        let reloaded = Store::new(tmp.join("data")).expect("reload encrypted vault");
        assert_eq!(reloaded.get_accounts()[0].password, "secretpass01");

        // 5. GET /api/events -> SSE initial snapshot
        let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        s.write_all(b"GET /api/events HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
            .await
            .unwrap();
        let mut reader = BufReader::new(s);
        let mut status_line = String::new();
        tokio::time::timeout(Duration::from_secs(3), reader.read_line(&mut status_line))
            .await
            .unwrap()
            .unwrap();
        assert!(status_line.contains("200 OK"));
        let mut saw_event = false;
        for _ in 0..16 {
            let mut line = String::new();
            let n = tokio::time::timeout(Duration::from_secs(2), reader.read_line(&mut line))
                .await
                .unwrap()
                .unwrap();
            if n == 0 {
                break;
            }
            if line.starts_with("event: state_update") {
                saw_event = true;
                break;
            }
        }
        assert!(saw_event, "SSE /api/events must stream state_update");

        app.shutdown().await;
    });

    let _ = std::fs::remove_dir_all(&tmp);
}

struct DummyHubHandler;
impl HubHandler for DummyHubHandler {
    fn validate_hello(&self, _account_id: &str, _username: &str, _pid: u32, _sig: &str) -> bool {
        true
    }
    fn on_hello(&self, _account_id: &str, _username: &str, _pid: u32, _sig: &str) {}
    fn on_telemetry(&self, _account_id: &str, _t: TelemetryPayload) {}
    fn on_event(&self, _account_id: &str, _e: EventPayload) {}
    fn on_captcha(&self, _account_id: &str, _c: CaptchaPayload) {}
    fn on_disconnect(&self, _account_id: &str) {}
}

#[test]
fn test_hub_live_viewer_attach_frame_cmd_detach_zero_disconnect() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .worker_threads(2)
        .build()
        .unwrap();

    rt.block_on(async {
        let port = 38510u16;
        let hub = Hub::new(port);
        hub.start(Arc::new(DummyHubHandler)).await.expect("Hub::start");
        let acc_id = "acc_viewer_test_01";
        let sig = compute_session_sig(acc_id);

        // 1. Connect fake bot client
        let bot = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let (bot_rd, mut bot_wr) = bot.into_split();
        let mut bot_lines = BufReader::new(bot_rd).lines();
        let hello = serde_json::json!({
            "type": "hello",
            "account_id": acc_id,
            "username": "u_test",
            "pid": 1234,
            "sig": sig
        });
        bot_wr.write_all(format!("{}\n", hello).as_bytes()).await.unwrap();
        // Wait briefly for hub to register bot client
        for _ in 0..30 {
            if hub.is_connected(acc_id) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(hub.is_connected(acc_id), "bot must be registered in Hub");

        // 2. Connect fake viewer -> bot receives viewer_attach!
        let viewer = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let (vw_rd, mut vw_wr) = viewer.into_split();
        let mut vw_lines = BufReader::new(vw_rd).lines();
        let vhello = serde_json::json!({
            "type": "viewer_hello",
            "account_id": acc_id,
            "sig": sig
        });
        vw_wr.write_all(format!("{}\n", vhello).as_bytes()).await.unwrap();
        let attach_line = tokio::time::timeout(Duration::from_secs(2), bot_lines.next_line())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert!(attach_line.contains("viewer_attach"), "expected viewer_attach, got {}", attach_line);

        // 3. Bot sends viewer_frame -> viewer receives it intact!
        let frame = r#"{"type":"viewer_frame","account_id":"acc_viewer_test_01","username":"u_test","payload":{"map_id":1,"cx":220,"cy":240,"total_hits":7}}"#;
        bot_wr.write_all(format!("{}\n", frame).as_bytes()).await.unwrap();
        let rx_frame = tokio::time::timeout(Duration::from_secs(2), vw_lines.next_line())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert!(rx_frame.contains(r#""total_hits":7"#), "viewer frame relay mismatch: {}", rx_frame);

        // 4. Viewer sends interactive move command -> bot receives it!
        vw_wr
            .write_all(b"{\"cmd\":\"viewer_click_move\",\"data\":{\"x\":300,\"y\":240}}\n")
            .await
            .unwrap();
        let rx_cmd = tokio::time::timeout(Duration::from_secs(2), bot_lines.next_line())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert!(rx_cmd.contains("viewer_click_move"), "viewer cmd relay mismatch: {}", rx_cmd);

        // 5. Viewer disconnects -> bot receives viewer_detach AND remains connected!
        drop(vw_wr);
        drop(vw_lines);
        let detach_line = tokio::time::timeout(Duration::from_secs(2), bot_lines.next_line())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert!(detach_line.contains("viewer_detach"), "expected viewer_detach, got {}", detach_line);
        assert!(hub.is_connected(acc_id), "bot MUST remain connected after viewer detaches!");

        hub.close();
    });
}

async fn http_req(port: u16, method: &str, path: &str, body: Option<&str>) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let req = if let Some(b) = body {
        format!(
            "{} {} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            method,
            path,
            b.len(),
            b
        )
    } else {
        format!(
            "{} {} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
            method, path
        )
    };
    s.write_all(req.as_bytes()).await.unwrap();
    let mut buf = Vec::new();
    tokio::time::timeout(Duration::from_secs(3), s.read_to_end(&mut buf))
        .await
        .unwrap()
        .unwrap();
    String::from_utf8_lossy(&buf).into_owned()
}
