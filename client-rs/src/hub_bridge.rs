//! Pure-std background TCP NDJSON bridge connecting `nro-client.exe` to QLTK Hub
//! (`127.0.0.1:<hub_port>`), speaking the exact 1-to-1 protocol of `nro-swarm.exe`.

use std::io::{BufRead, BufReader, Write};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::time::{Duration, Instant};

use nro_swarm::bot::fsm::{BotEvent, BotFsm};
use nro_swarm::ipc::{
    build_captcha_json, build_event_json, build_hello_json, build_telemetry_json, ServerCmd,
};
use nro_swarm::state::SessionState;
use nro_swarm::world::shared::SharedWorld;

pub struct ClientHubBridge {
    account_id: String,
    username: Arc<RwLock<String>>,
    out_tx: mpsc::SyncSender<String>,
    pub in_rx: mpsc::Receiver<ServerCmd>,
    stop_flag: Arc<AtomicBool>,
    flushed: Arc<(Mutex<bool>, Condvar)>,
    cap_seq: u32,
}

impl ClientHubBridge {
    pub fn connect(port: u16, account_id: String, username: String) -> Self {
        let (out_tx, out_rx) = mpsc::sync_channel::<String>(64);
        let (in_tx, in_rx) = mpsc::sync_channel::<ServerCmd>(64);
        let usr_lock = Arc::new(RwLock::new(username));
        let stop_flag = Arc::new(AtomicBool::new(false));
        let flushed = Arc::new((Mutex::new(false), Condvar::new()));

        let acc = account_id.clone();
        let usr_bg = Arc::clone(&usr_lock);
        let stop_bg = Arc::clone(&stop_flag);
        let flush_bg = Arc::clone(&flushed);

        let _ = std::thread::Builder::new()
            .name("client-hub-ipc".into())
            .spawn(move || {
                hub_io_loop(port, acc, usr_bg, out_rx, in_tx, stop_bg, flush_bg);
            });

        Self {
            account_id,
            username: usr_lock,
            out_tx,
            in_rx,
            stop_flag,
            flushed,
            cap_seq: 0,
        }
    }

    pub fn set_username(&self, new_user: &str) {
        if let Ok(mut u) = self.username.write() {
            *u = new_user.to_string();
        }
    }

    pub fn current_username(&self) -> String {
        self.username.read().map(|u| u.clone()).unwrap_or_default()
    }

    pub fn send_event(&self, kind: &str, message: &str) {
        let uname = self.current_username();
        if let Some(line) = build_event_json(&self.account_id, &uname, kind, message) {
            let _ = self.out_tx.try_send(line);
        }
    }

    pub fn send_captcha(&mut self, png_bytes: &[u8], hint: &str) -> String {
        self.cap_seq += 1;
        let req_id = format!("cap_cli_{}_{}", std::process::id(), self.cap_seq);
        let uname = self.current_username();
        if let Some(line) = build_captcha_json(&self.account_id, &uname, &req_id, png_bytes, hint) {
            let _ = self.out_tx.try_send(line);
        }
        req_id
    }

    #[allow(clippy::too_many_arguments)]
    pub fn send_telemetry(
        &self,
        st: &SessionState,
        fsm: &mut BotFsm,
        world: &Arc<SharedWorld>,
        proxy_label: &str,
        black_screen: bool,
        now_ms: i64,
    ) {
        let uname = self.current_username();
        if let Some(line) = build_telemetry_json(
            &self.account_id,
            &uname,
            st,
            fsm,
            world,
            proxy_label,
            black_screen,
            now_ms,
        ) {
            let _ = self.out_tx.try_send(line);
        }
    }

    /// Signal the Hub I/O thread to drain & flush all pending telemetry/event lines
    /// onto TCP before returning (bounded wait 400ms; typically completes in < 25ms).
    pub fn stop(&self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        let (lk, cv) = &*self.flushed;
        if let Ok(mut done) = lk.lock() {
            let deadline = Instant::now() + Duration::from_millis(400);
            while !*done {
                let rem = deadline.saturating_duration_since(Instant::now());
                if rem.is_zero() {
                    break;
                }
                match cv.wait_timeout(done, rem) {
                    Ok((g, _)) => done = g,
                    Err(_) => break,
                }
            }
        }
    }
}

/// Forward a `BotEvent` to QLTK Hub and return `(request_exit, close_main_session)`.
#[allow(clippy::too_many_arguments)]
pub fn dispatch_bot_event(
    hub: Option<&ClientHubBridge>,
    ev: BotEvent,
    st: &SessionState,
    fsm: &mut BotFsm,
    world: &Arc<SharedWorld>,
    proxy_label: &str,
    black_screen: bool,
    now_ms: i64,
) -> (bool, bool) {
    match ev {
        BotEvent::QuestInfo(m) => {
            if let Some(h) = hub { h.send_event("quest_info", &m); }
        }
        BotEvent::MaintNotice(m) => {
            if let Some(h) = hub { h.send_event("maint_notice", &m); }
        }
        BotEvent::ServerMaintenance(m) => {
            if let Some(h) = hub { h.send_event("server_maintenance", &m); }
        }
        BotEvent::MilestoneDone(m) => {
            if let Some(h) = hub {
                h.send_telemetry(st, fsm, world, proxy_label, black_screen, now_ms);
                h.send_event("milestone_done", &m);
            }
        }
        BotEvent::StuckRestart(m) => {
            if let Some(h) = hub { h.send_event("stuck", &m); }
            return (false, true);
        }
        BotEvent::FastRelog(m) => {
            if let Some(h) = hub { h.send_event("quest_info", &m); }
            return (false, true);
        }
        BotEvent::Custom(kind, m) => {
            if let Some(h) = hub { h.send_event(&kind, &m); }
        }
        BotEvent::RequestExit => {
            if let Some(h) = hub {
                h.send_telemetry(st, fsm, world, proxy_label, black_screen, now_ms);
            }
            return (true, false);
        }
    }
    (false, false)
}

impl Drop for ClientHubBridge {
    fn drop(&mut self) {
        self.stop();
    }
}

fn drain_outbound(out_rx: &mpsc::Receiver<String>, writer: &mut TcpStream) -> bool {
    loop {
        match out_rx.try_recv() {
            Ok(msg) => {
                if writeln!(writer, "{}", msg).is_err() || writer.flush().is_err() {
                    return false;
                }
            }
            Err(mpsc::TryRecvError::Empty) => return true,
            Err(mpsc::TryRecvError::Disconnected) => return false,
        }
    }
}

fn hub_io_loop(
    port: u16,
    account_id: String,
    usr_lock: Arc<RwLock<String>>,
    out_rx: mpsc::Receiver<String>,
    in_tx: mpsc::SyncSender<ServerCmd>,
    stop_flag: Arc<AtomicBool>,
    flushed: Arc<(Mutex<bool>, Condvar)>,
) {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    while !stop_flag.load(Ordering::Relaxed) {
        let stream = match TcpStream::connect_timeout(&addr, Duration::from_millis(500)) {
            Ok(s) => s,
            Err(_) => {
                if stop_flag.load(Ordering::Relaxed) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(250));
                continue;
            }
        };
        let _ = stream.set_nodelay(true);
        let _ = stream.set_read_timeout(Some(Duration::from_millis(25)));
        let mut writer = match stream.try_clone() {
            Ok(w) => w,
            Err(_) => {
                std::thread::sleep(Duration::from_millis(250));
                continue;
            }
        };

        let cur_usr = usr_lock.read().map(|u| u.clone()).unwrap_or_default();
        if let Some(hello) = build_hello_json(&account_id, &cur_usr, std::process::id()) {
            if writeln!(writer, "{}", hello).is_err() || writer.flush().is_err() {
                std::thread::sleep(Duration::from_millis(250));
                continue;
            }
        }

        let mut reader = BufReader::with_capacity(8 * 1024, stream);
        let mut line = String::new();
        let mut last_tx = Instant::now();
        let mut disconnected = false;

        while !stop_flag.load(Ordering::Relaxed) {
            loop {
                match out_rx.try_recv() {
                    Ok(msg) => {
                        if writeln!(writer, "{}", msg).is_err() || writer.flush().is_err() {
                            disconnected = true;
                            break;
                        }
                        last_tx = Instant::now();
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
            if disconnected {
                break;
            }

            if last_tx.elapsed() >= Duration::from_secs(24) {
                let hb_usr = usr_lock.read().map(|u| u.clone()).unwrap_or_default();
                if let Some(hb) = build_event_json(&account_id, &hb_usr, "login_heartbeat", "") {
                    if writeln!(writer, "{}", hb).is_err() || writer.flush().is_err() {
                        break;
                    }
                    last_tx = Instant::now();
                }
            }

            match reader.read_line(&mut line) {
                Ok(0) => break,
                Ok(_) => {
                    let trimmed = line.trim();
                    if !trimmed.is_empty() {
                        if let Ok(cmd) = serde_json::from_str::<ServerCmd>(trimmed) {
                            let _ = in_tx.try_send(cmd);
                        }
                    }
                    line.clear();
                }
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        || e.kind() == std::io::ErrorKind::TimedOut =>
                {
                    continue;
                }
                Err(_) => break,
            }
        }

        // Flush any final queued `telemetry` / `milestone_done` / `windt_prereq_not_met` lines before closing!
        if !disconnected {
            let _ = drain_outbound(&out_rx, &mut writer);
            let _ = writer.flush();
            let _ = writer.shutdown(Shutdown::Write);
        }

        if !stop_flag.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(500));
        }
    }
    let (lk, cv) = &*flushed;
    if let Ok(mut done) = lk.lock() {
        *done = true;
        cv.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn stop_flushes_queued_milestone_done_before_closing_tcp() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().unwrap().port();
        let srv = std::thread::spawn(move || {
            let (sock, _) = listener.accept().expect("accept hub client");
            let _ = sock.set_read_timeout(Some(Duration::from_secs(2)));
            let mut lines = Vec::new();
            let mut rdr = BufReader::new(sock);
            let mut buf = String::new();
            while let Ok(n) = rdr.read_line(&mut buf) {
                if n == 0 {
                    break;
                }
                lines.push(buf.trim().to_string());
                buf.clear();
            }
            lines
        });

        let hub = ClientHubBridge::connect(port, "wdt_flush_test".into(), "0900000005".into());
        // Give connect a brief beat, then emit milestone_done and immediately call stop() (exact RequestExit race!)
        std::thread::sleep(Duration::from_millis(60));
        hub.send_event("milestone_done", "Hoàn thành NV #19");
        hub.stop();

        let received = srv.join().expect("server thread join");
        assert!(
            received.iter().any(|l| l.contains(r#""type":"hello""#)),
            "expected hello line, got: {:?}",
            received
        );
        assert!(
            received.iter().any(|l| l.contains(r#""kind":"milestone_done""#)),
            "expected milestone_done flushed before exit, got: {:?}",
            received
        );
    }
}
