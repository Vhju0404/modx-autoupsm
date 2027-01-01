pub mod api_clan;
pub mod api_core;
pub mod api_skill;
pub mod api_windt;
pub mod http_server;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rand::RngCore;
use serde::Serialize;
use tokio::sync::broadcast;

use crate::loot::{self, LootReport, SetMeta};
use crate::manager::Manager;
use crate::model::{
    now_unix_ms, AccessoryPanelSnapshot, AccountRow, AppSettings, ClanJoinSnapshot,
    ClanPipelineConfig, ClanPipelineSummary, ClanTargetRow, DashboardSummary, FarmProfile,
    GoldMuleRow, LogEntry, LootHistoryEntry, ProxyItem, ServerConfig, SkillToolSnapshot,
    WinDtSnapshot,
};
use crate::store::layout::{self, LayoutMeta};
use crate::store::presets::{self, MapPreset};
use crate::store::Store;
use crate::win32::dashboard::NativeRow;

#[derive(Serialize)]
pub struct BootstrapPayload {
    pub state_seq: u64,
    pub layout: LayoutMeta,
    pub summary: DashboardSummary,
    pub rows: Vec<AccountRow>,
    pub clan_rows: Vec<ClanTargetRow>,
    pub clan_summary: ClanPipelineSummary,
    pub clan_config: ClanPipelineConfig,
    pub clan_join: ClanJoinSnapshot,
    pub windt: WinDtSnapshot,
    pub accessories: AccessoryPanelSnapshot,
    pub skill_tool: SkillToolSnapshot,
    pub gold_mules: Vec<GoldMuleRow>,
    pub profiles: Vec<FarmProfile>,
    pub servers: Vec<ServerConfig>,
    pub proxies: Vec<ProxyItem>,
    pub settings: AppSettings,
    pub loot_report: LootReport,
    pub loot_history: Vec<LootHistoryEntry>,
    pub logs: Vec<LogEntry>,
    pub map_presets: Vec<MapPreset>,
    pub skh_sets: &'static [SetMeta],
}

#[derive(Serialize)]
pub struct LiveSnapshot {
    pub state_seq: u64,
    pub summary: DashboardSummary,
    pub rows: Vec<AccountRow>,
    pub clan_rows: Vec<ClanTargetRow>,
    pub clan_summary: ClanPipelineSummary,
    pub clan_config: ClanPipelineConfig,
    pub clan_join: ClanJoinSnapshot,
    pub windt: WinDtSnapshot,
    pub accessories: AccessoryPanelSnapshot,
    pub skill_tool: SkillToolSnapshot,
    pub gold_mules: Vec<GoldMuleRow>,
    pub loot_report: LootReport,
    pub loot_history: Vec<LootHistoryEntry>,
    pub logs: Vec<LogEntry>,
}

pub struct App {
    pub base_dir: PathBuf,
    pub store: Arc<Store>,
    pub mgr: Arc<Manager>,
    pub active_ui_port: Mutex<i32>,
    pub cached_update: Mutex<Option<crate::updater::UpdateCheckResponse>>,
    rt_handle: Mutex<Option<tokio::runtime::Handle>>,
    started: AtomicBool,
    emit_pending: AtomicBool,
    state_seq: AtomicU64,
    sse_tx: broadcast::Sender<String>,
}

impl App {
    pub fn new(base_dir: PathBuf) -> Result<Arc<Self>, String> {
        let data_dir = base_dir.join("data");
        let store = Arc::new(Store::new(data_dir)?);
        let (sse_tx, _) = broadcast::channel::<String>(16);

        let weak_slot: Arc<Mutex<Option<std::sync::Weak<App>>>> = Arc::new(Mutex::new(None));
        let weak_cb = weak_slot.clone();
        let on_ui = Arc::new(move || {
            let app_opt = {
                let guard = weak_cb.lock().unwrap_or_else(|e| e.into_inner());
                guard.as_ref().and_then(|w| w.upgrade())
            };
            if let Some(app) = app_opt {
                app.schedule_ui_emit();
            }
        });

        let mgr = Manager::new(base_dir.clone(), store.clone(), on_ui);
        let app = Arc::new(Self {
            base_dir,
            store,
            mgr,
            active_ui_port: Mutex::new(20279),
            cached_update: Mutex::new(None),
            rt_handle: Mutex::new(None),
            started: AtomicBool::new(false),
            emit_pending: AtomicBool::new(false),
            state_seq: AtomicU64::new(now_unix_ms().max(1) as u64),
            sse_tx,
        });
        *weak_slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::downgrade(&app));
        Ok(app)
    }

    pub async fn startup(self: &Arc<Self>) -> Result<(), String> {
        if let Ok(h) = tokio::runtime::Handle::try_current() {
            *self.rt_handle.lock().unwrap_or_else(|e| e.into_inner()) = Some(h);
        }
        self.started.store(true, Ordering::SeqCst);
        self.mgr.start().await
    }

    pub async fn shutdown(self: &Arc<Self>) {
        self.started.store(false, Ordering::SeqCst);
        self.mgr.stop().await;
    }

    pub fn subscribe_sse(&self) -> broadcast::Receiver<String> {
        self.sse_tx.subscribe()
    }

    pub fn schedule_ui_emit(self: &Arc<Self>) {
        if !self.started.load(Ordering::Relaxed) {
            return;
        }
        self.state_seq.fetch_add(1, Ordering::Relaxed);
        if self.emit_pending.swap(true, Ordering::SeqCst) {
            return;
        }
        let handle = tokio::runtime::Handle::try_current()
            .ok()
            .or_else(|| self.rt_handle.lock().unwrap_or_else(|e| e.into_inner()).clone());
        let Some(handle) = handle else {
            self.emit_pending.store(false, Ordering::SeqCst);
            return;
        };
        let app = self.clone();
        handle.spawn(async move {
            let n_acc = app.store.get_accounts().len();
            let delay_ms = if n_acc > 300 { 1500 } else if n_acc > 100 { 900 } else { 350 };
            tokio::time::sleep(Duration::from_millis(delay_ms)).await;
            app.emit_pending.store(false, Ordering::SeqCst);
            if app.started.load(Ordering::Relaxed) {
                app.broadcast_snapshot();
            }
        });
    }

    pub fn bump_and_emit_now(&self) {
        self.state_seq.fetch_add(1, Ordering::Relaxed);
        if self.started.load(Ordering::Relaxed) {
            self.broadcast_snapshot();
        }
    }

    fn broadcast_snapshot(&self) {
        if self.sse_tx.receiver_count() == 0 {
            return;
        }
        if let Ok(json) = serde_json::to_string(&self.get_live_snapshot()) {
            let _ = self.sse_tx.send(json);
        }
    }

    pub fn get_bootstrap(&self) -> BootstrapPayload {
        let seq = self.state_seq.load(Ordering::Relaxed);
        let (rows, mut sum, report) = self.mgr.get_snapshot_parts();
        let (clan_rows, clan_summary, clan_config) = self.mgr.get_clan_snapshot();
        let port = *self.active_ui_port.lock().unwrap();
        if port > 0 {
            sum.ui_port = port;
        }
        BootstrapPayload {
            state_seq: seq,
            layout: layout::get_layout_meta(),
            summary: sum,
            rows,
            clan_rows,
            clan_summary,
            clan_config,
            clan_join: self.mgr.get_clan_join_snapshot(),
            windt: self.mgr.get_windt_snapshot(),
            accessories: self.mgr.get_accessory_panel_snapshot(),
            skill_tool: self.mgr.get_skill_tool_snapshot(),
            gold_mules: self.mgr.get_gold_mule_rows(),
            profiles: self.store.get_profiles(),
            servers: self.store.get_servers(),
            proxies: self.store.get_proxies(),
            settings: self.store.get_settings(),
            loot_report: report,
            loot_history: self.store.get_loot_history(),
            logs: self.mgr.get_logs(),
            map_presets: presets::preset_skh_maps(),
            skh_sets: loot::ALL_SKH_SETS,
        }
    }

    pub fn get_live_snapshot(&self) -> LiveSnapshot {
        let seq = self.state_seq.load(Ordering::Relaxed);
        let (rows, mut sum, report) = self.mgr.get_snapshot_parts();
        let (clan_rows, clan_summary, clan_config) = self.mgr.get_clan_snapshot();
        let port = *self.active_ui_port.lock().unwrap();
        if port > 0 {
            sum.ui_port = port;
        }
        LiveSnapshot {
            state_seq: seq,
            summary: sum,
            rows,
            clan_rows,
            clan_summary,
            clan_config,
            clan_join: self.mgr.get_clan_join_snapshot(),
            windt: self.mgr.get_windt_snapshot(),
            accessories: self.mgr.get_accessory_panel_snapshot(),
            skill_tool: self.mgr.get_skill_tool_snapshot(),
            gold_mules: self.mgr.get_gold_mule_rows(),
            loot_report: report,
            loot_history: self.store.get_loot_history(),
            logs: self.mgr.get_logs(),
        }
    }

    pub fn build_native_dashboard_snapshot(&self) -> (String, Vec<NativeRow>) {
        let (rows, sum, _) = self.mgr.get_snapshot_parts();
        let privacy = sum.privacy_mode;
        let port = *self.active_ui_port.lock().unwrap();
        let mut out = Vec::with_capacity(rows.len());
        for (i, r) in rows.into_iter().enumerate() {
            let rt = r.runtime;
            let mut acc_label = if privacy {
                format!("ACC-{:03}", i + 1)
            } else {
                r.account.username
            };
            if !rt.char_name.is_empty() {
                acc_label = format!("{} ({})", rt.char_name, acc_label);
            }
            let state = if !rt.running {
                if r.account.done { "XONG".into() } else { "DỪNG".into() }
            } else if rt.headless {
                format!("NGẦM·{}", rt.fsm_state)
            } else {
                rt.fsm_state.clone()
            };
            let map_zone = if rt.running && rt.map_id >= 0 {
                format!("M{} K{}", rt.map_id, rt.zone_id)
            } else {
                "-".into()
            };
            let task = if rt.task_id > 0 || rt.task_index > 0 {
                format!("#{}.{}", rt.task_id, rt.task_index)
            } else {
                "-".into()
            };
            let pow = if rt.power > 0 {
                if rt.power_per_min > 0 {
                    format!("{} (+{}/p)", fmt_compact_num(rt.power), fmt_compact_num(rt.power_per_min))
                } else {
                    fmt_compact_num(rt.power)
                }
            } else {
                "-".into()
            };
            let hits = if rt.running { format!("{}", rt.hits_per_min) } else { "-".into() };
            let tdlt = if rt.has_tdlt_active {
                format!("ON {}p", rt.tdlt_minutes)
            } else if rt.tdlt_minutes > 0 {
                format!("{}p", rt.tdlt_minutes)
            } else {
                "-".into()
            };
            let flag = if rt.c_flag == 8 {
                "Đen".into()
            } else if rt.c_flag > 0 {
                format!("C#{}", rt.c_flag)
            } else {
                "-".into()
            };
            out.push(NativeRow {
                id: r.account.id,
                account: acc_label,
                server: r.server_name,
                state,
                map_zone,
                task,
                power: pow,
                hits,
                tdlt,
                flag,
                status: rt.status_text,
            });
        }
        let summary = format!(
            "Chạy: {}/{} | Xong: {} | Tổng tốc độ: +{} SM/p | Proxy live: {}/{} | FULL RUST Win32 (~8MB · Web: http://127.0.0.1:{})",
            sum.running_tabs,
            sum.total_accounts,
            sum.done_accounts,
            fmt_compact_num(sum.total_power_rate),
            sum.live_proxies,
            sum.total_proxies,
            port
        );
        (summary, out)
    }

    pub async fn peek_or_focus_account(self: &Arc<Self>, id: &str) {
        let id = id.trim();
        if id.is_empty() {
            return;
        }
        if self.mgr.viewers.focus_or_show(id) {
            return;
        }
        self.mgr.peek_account(id).await;
    }
}

pub fn fmt_compact_num(v: i64) -> String {
    if v >= 1_000_000 {
        format!("{:.2}M", (v as f64) / 1_000_000.0)
    } else if v >= 1_000 {
        format!("{:.1}K", (v as f64) / 1_000.0)
    } else {
        format!("{}", v)
    }
}

pub fn new_id(prefix: &str) -> String {
    let mut b = [0u8; 5];
    rand::thread_rng().fill_bytes(&mut b);
    let hex: String = b.iter().map(|x| format!("{:02x}", x)).collect();
    format!("{}_{}", prefix, hex)
}
