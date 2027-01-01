use std::env;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::task::JoinSet;
use tokio::time::sleep;

use nro_swarm::accounts::load_accounts_file;
use nro_swarm::bot::profile::FarmProfile;
use nro_swarm::daemon::run_daemon;
use nro_swarm::proxy::ProxyConfig;
use nro_swarm::session::{run_farm_session, run_to_world, ServerEndpoint, SessionConfig, SessionOutcome};
use nro_swarm::world::graph::MapGraph;
use nro_swarm::world::shared::SharedWorld;

fn resolve_assets_dir() -> PathBuf {
    for cand in [
        PathBuf::from("game/assets/files/res"),
        PathBuf::from("../game/assets/files/res"),
        PathBuf::from("assets/files/res"),
    ] {
        if cand.join("info").is_file() {
            return cand;
        }
    }
    PathBuf::from("game/assets/files/res")
}

#[tokio::main(flavor = "multi_thread", worker_threads = 4)]
async fn main() {
    std::panic::set_hook(Box::new(|info| {
        let thread = std::thread::current();
        let tname = thread.name().unwrap_or("unnamed");
        let loc = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".into());
        let msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
            *s
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.as_str()
        } else {
            "non-string panic payload"
        };
        eprintln!("[PANIC] pid={} thread={} at {}: {}", std::process::id(), tname, loc, msg);
    }));
    let args: Vec<String> = env::args().collect();
    let mut mode = "help".to_string();
    let mut accounts_path = PathBuf::new();
    let mut server_id = "sv6".to_string();
    let mut count: usize = 1;
    let mut offset: usize = 0;
    let mut hold_secs: u64 = 15;
    let mut farm_secs: u64 = 120;
    let mut stagger_ms: u64 = 250;
    let mut skip_exists = false;
    let mut verbose = true;
    let mut proxy_raw = env::var("NRO_PROXY").unwrap_or_default();
    let mut assets_dir = resolve_assets_dir();

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--daemon" => mode = "daemon".to_string(),
            "--test-login" => mode = "test-login".to_string(),
            "--bench" => mode = "bench".to_string(),
            "--farm" => mode = "farm".to_string(),
            "--accounts" if i + 1 < args.len() => {
                i += 1;
                accounts_path = PathBuf::from(&args[i]);
            }
            "--server" if i + 1 < args.len() => {
                i += 1;
                server_id = args[i].clone();
            }
            "--count" if i + 1 < args.len() => {
                i += 1;
                count = args[i].parse().unwrap_or(1);
            }
            "--offset" if i + 1 < args.len() => {
                i += 1;
                offset = args[i].parse().unwrap_or(0);
            }
            "--hold" if i + 1 < args.len() => {
                i += 1;
                hold_secs = args[i].parse().unwrap_or(15);
            }
            "--farm-secs" if i + 1 < args.len() => {
                i += 1;
                farm_secs = args[i].parse().unwrap_or(120);
            }
            "--stagger-ms" if i + 1 < args.len() => {
                i += 1;
                stagger_ms = args[i].parse().unwrap_or(250);
            }
            "--proxy-file" if i + 1 < args.len() => {
                i += 1;
                if let Ok(txt) = std::fs::read_to_string(&args[i]) {
                    if let Some(first) = txt.lines().find(|l| !l.trim().is_empty() && !l.trim().starts_with('#')) {
                        proxy_raw = first.trim().to_string();
                    }
                }
            }
            "--assets" if i + 1 < args.len() => {
                i += 1;
                assets_dir = PathBuf::from(&args[i]);
            }
            "--skip-exists" => skip_exists = true,
            "--quiet" => verbose = false,
            _ => {}
        }
        i += 1;
    }

    if mode == "help" {
        println!("nro-swarm v0.2 (Rust Win32 IOCP Multi-Session Engine)");
        println!("  --daemon     --assets <res_dir> (Go QLTK STDIN/STDOUT NDJSON daemon)");
        println!("  --test-login --accounts <file> --server sv6 --count 1 --proxy-file <file>");
        println!("  --bench      --accounts <file> --server sv6 --count 50 --hold 25 --proxy-file <file>");
        println!("  --farm       --accounts <file> --server sv6 --count 1 --farm-secs 120 --proxy-file <file>");
        return;
    }

    if let Ok(cache_p) = env::var("NRO_SHOP_CACHE_PATH") {
        let trimmed = cache_p.trim();
        if !trimmed.is_empty() {
            nro_swarm::bot::shop_gear_cache::init_disk_cache(std::path::Path::new(trimmed));
        }
    }
    let world = SharedWorld::load(&assets_dir);
    let graph = Arc::new(MapGraph::nro_default());

    if mode == "daemon" {
        run_daemon(world, graph).await;
        return;
    }

    println!(
        "SharedWorld loaded: info={}B, local_maps={}",
        world.info_blob.len(),
        world.map_grids.read().map(|g| g.len()).unwrap_or(0)
    );

    let proxy = match ProxyConfig::parse(&proxy_raw) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("invalid proxy config: {}", e);
            std::process::exit(2);
        }
    };
    println!("Proxy template: {} (sticky={})", proxy.masked_label(), proxy.is_sticky_template());

    let all_accs = match load_accounts_file(&accounts_path) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("failed to load accounts {}: {}", accounts_path.display(), e);
            std::process::exit(2);
        }
    };
    let slice: Vec<_> = all_accs.into_iter().skip(offset).take(count).collect();
    println!("Launching {} IOCP sessions ({}) on {} (offset={})...", slice.len(), mode, server_id, offset);

    let t0 = Instant::now();
    let mut set = JoinSet::new();
    let server = ServerEndpoint::from_id(&server_id);
    let is_farm = mode == "farm";

    for (idx, cred) in slice.into_iter().enumerate() {
        let w = world.clone();
        let g = graph.clone();
        let is_guest = cred.password.is_empty() || cred.password == "__GUEST__";
        let mut cred = cred;
        if is_guest {
            cred.password.clear();
        }
        let cfg = SessionConfig {
            account_id: format!("acc_{}", idx),
            cred,
            server: server.clone(),
            base_proxy: proxy.clone(),
            preferred_gender: -1,
            char_name_prefix: String::new(),
            skip_if_exists: skip_exists,
            hold_in_world_secs: hold_secs,
            hub_port: 0,
            override_map_id: None,
            override_zone_mode: "empty".into(),
            override_zone_id: 0,
            farm_max_secs: if is_farm { farm_secs } else { 0 },
            auto_reg: false,
            is_guest_user: is_guest,
            target_task_override: 0,
            target_power_override: 0,
            account_role: String::new(),
            assigned_clan_id: 0,
            assigned_clan_name: String::new(),
            clan_join_mode: String::new(),
            initial_charm_expiries: Default::default(),
        };
        if idx == 1 {
            let warm_deadline = Instant::now() + Duration::from_secs(10);
            while Instant::now() < warm_deadline {
                let ready = world
                    .meta
                    .read()
                    .map(|m| m.has_data && m.has_map && m.has_skill && m.has_item)
                    .unwrap_or(false);
                if ready {
                    break;
                }
                sleep(Duration::from_millis(150)).await;
            }
        } else if idx > 1 && stagger_ms > 0 {
            sleep(Duration::from_millis(stagger_ms)).await;
        }
        set.spawn(async move {
            let uname = cfg.cred.username.clone();
            let outcome = if is_farm {
                run_farm_session(&cfg, w, g, FarmProfile::default(), None, verbose).await
            } else {
                run_to_world(&cfg, w, verbose).await
            };
            (uname, outcome)
        });
    }

    let mut ok_world = 0usize;
    let mut created = 0usize;
    let mut kyc = 0usize;
    let mut skipped = 0usize;
    let mut errs = 0usize;

    while let Some(res) = set.join_next().await {
        match res {
            Ok((uname, SessionOutcome::InWorld { char_name, gender, map_id, zone_id, power, task_id, task_index, created_new, kyc_filled })) => {
                ok_world += 1;
                if created_new { created += 1; }
                if kyc_filled { kyc += 1; }
                println!(
                    "OK   {} -> char={} (g={}) map={} K{} SM={} NV#{}.{} created={} kyc={}",
                    uname, char_name, gender, map_id, zone_id, power, task_id, task_index, created_new, kyc_filled
                );
            }
            Ok((uname, SessionOutcome::MilestoneReached { char_name, power, task_id })) => {
                ok_world += 1;
                println!("DONE {} -> char={} SM={} NV#{}", uname, char_name, power, task_id);
            }
            Ok((uname, SessionOutcome::AlreadyHasChar { char_name, map_id })) => {
                skipped += 1;
                println!("SKIP {} -> already has char={} @ map={}", uname, char_name, map_id);
            }
            Ok((uname, other)) => {
                errs += 1;
                println!("ERR  {} -> {:?}", uname, other);
            }
            Err(join_err) => {
                errs += 1;
                println!("PANIC isolated task: {}", join_err);
            }
        }
    }

    println!(
        "SUMMARY elapsed={:.1}s ok={} created={} kyc={} skipped={} err={}",
        t0.elapsed().as_secs_f64(),
        ok_world,
        created,
        kyc,
        skipped,
        errs
    );
}
