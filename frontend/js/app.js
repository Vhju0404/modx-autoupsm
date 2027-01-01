// Khởi chạy giao diện chính Auto Up SM Theo Mốc
window.MX = window.MX || {};
window.MX.state = {
  activeTab: 'accounts',
  layout: null,
  summary: {},
  rows: [],
  clan_rows: [],
  clan_summary: {},
  clan_config: {},
  clan_join: {},
  windt: {},
  skill_tool: {},
  gold_mules: [],
  profiles: [],
  servers: [],
  proxies: [],
  settings: {},
  loot_report: {},
  loot_history: [],
  logs: [],
  map_presets: [],
  skh_sets: [],
};

let lastStateSeq = 0;
let lastSseRecvAt = 0;
let hdrObserverStarted = false;

function syncHeaderState() {
  const meta = window.MX.state.layout;
  if (!meta || !meta.t1) return;

  if (meta.pt && document.title !== meta.pt) {
    document.title = meta.pt;
  }

  const sidebar = document.querySelector('.sidebar');
  if (sidebar) {
    let slot = document.getElementById('app-hdr-slot');
    const hiddenSlot = !slot || !sidebar.contains(slot) || (() => {
      const cs = getComputedStyle(slot);
      const rc = slot.getBoundingClientRect();
      return cs.display === 'none' || cs.visibility === 'hidden' || parseFloat(cs.opacity || '1') < 0.45 || rc.width < 40 || rc.height < 20;
    })();
    if (hiddenSlot) {
      if (slot) slot.remove();
      slot = document.createElement('div');
      slot.className = 'brand';
      slot.id = 'app-hdr-slot';
      slot.innerHTML = `<div class="brand-logo-wrap" id="hdr-glyph"></div><div class="brand-text"><div class="brand-title" id="hdr-t1"></div><div class="brand-sub" id="hdr-t2"></div></div>`;
      sidebar.insertBefore(slot, sidebar.firstChild);
    }
    slot.style.setProperty('display', 'flex', 'important');
    slot.style.setProperty('visibility', 'visible', 'important');
    slot.style.setProperty('opacity', '1', 'important');

    const gBox = document.getElementById('hdr-glyph');
    if (gBox) {
      let img = gBox.querySelector('img');
      if (!img || img.src !== meta.glyph) {
        gBox.innerHTML = '';
        img = document.createElement('img');
        img.className = 'brand-logo';
        img.alt = meta.full || meta.t1;
        img.src = meta.glyph;
        gBox.appendChild(img);
      }
      gBox.style.setProperty('display', 'flex', 'important');
      gBox.style.setProperty('visibility', 'visible', 'important');
      img.style.setProperty('display', 'block', 'important');
      img.style.setProperty('opacity', '1', 'important');
    }

    const t1 = document.getElementById('hdr-t1');
    const t2 = document.getElementById('hdr-t2');
    if (t1 && t1.textContent !== meta.t1) t1.textContent = meta.t1;
    if (t2 && t2.textContent !== (meta.sub || meta.t2)) t2.textContent = meta.sub || meta.t2;

    const foot = document.getElementById('hdr-foot');
    const wantFoot = `${meta.full || meta.t1} · Tray 24/7`;
    if (foot && foot.textContent !== wantFoot) foot.textContent = wantFoot;
  }

  // Nhãn góc dưới nhẹ nhàng, tự phục hồi nếu bị ẩn/xóa trên DOM
  let corner = document.getElementById('ui-corner-tag');
  const cornerMissing = !corner || !document.body.contains(corner) || (() => {
    const cs = getComputedStyle(corner);
    return cs.display === 'none' || cs.visibility === 'hidden' || parseFloat(cs.opacity || '1') < 0.35;
  })();
  if (cornerMissing) {
    if (corner) corner.remove();
    corner = document.createElement('div');
    corner.id = 'ui-corner-tag';
    corner.className = 'wm-corner';
    document.body.appendChild(corner);
  }
  const wantLabel = meta.full || meta.t1;
  if (corner.dataset.fp !== meta.fp || !corner.querySelector('img') || !corner.textContent.includes(wantLabel)) {
    corner.dataset.fp = meta.fp || '';
    corner.innerHTML = '';
    const ci = document.createElement('img');
    ci.src = meta.glyph;
    ci.alt = wantLabel;
    const cs = document.createElement('span');
    cs.textContent = wantLabel;
    corner.appendChild(ci);
    corner.appendChild(cs);
  }
  corner.style.setProperty('display', 'inline-flex', 'important');
  corner.style.setProperty('visibility', 'visible', 'important');
  corner.style.setProperty('opacity', '1', 'important');

  // Khóa giao diện an toàn nếu binary bị chỉnh sửa sai chữ ký
  const locked = Boolean((window.MX.state.summary && window.MX.state.summary.sync_locked) || meta.ok === false);
  const lockBar = document.getElementById('sync-lock-bar');
  if (lockBar) {
    if (locked) {
      lockBar.classList.remove('hidden');
      lockBar.textContent = '⚠ Phát hiện bản cài đặt đã bị chỉnh sửa trái phép — chức năng tự động đã được tạm khóa. Vui lòng dùng bản gốc!';
    } else {
      lockBar.classList.add('hidden');
    }
  }
}

function bindLayoutWatch() {
  if (hdrObserverStarted) return;
  hdrObserverStarted = true;
  if (typeof MutationObserver !== 'undefined') {
    const obs = new MutationObserver(() => syncHeaderState());
    const sb = document.querySelector('.sidebar');
    if (sb) obs.observe(sb, { childList: true, subtree: true, attributes: true, characterData: true });
    obs.observe(document.body, { childList: true });
  }
  setInterval(syncHeaderState, 2500);
}

function openOriginVerifyModal() {
  const meta = window.MX.state.layout || {};
  const locked = Boolean((window.MX.state.summary && window.MX.state.summary.sync_locked) || meta.ok === false);
  const esc = window.MX.esc;
  const html = `
    <div style="display:flex;align-items:center;gap:14px;padding:6px 0;">
      <img src="${esc(meta.glyph || '')}" alt="" style="width:64px;height:64px;border-radius:14px;border:1px solid rgba(245,158,11,0.5);" />
      <div>
        <div style="font-size:17px;font-weight:800;color:#fde68a;">${esc(meta.full || '')}</div>
        <div class="text-dim" style="margin-top:2px;">Bản phát hành chính chủ · Auto Up Sức Mạnh Theo Mốc (Win 2012R2 → Win 11)</div>
        <div style="margin-top:6px;display:flex;gap:8px;flex-wrap:wrap;">
          <span class="badge ${locked ? 'b-err' : 'b-farm'}">${locked ? '⚠ SAI CHỮ KÝ' : '✓ TOÀN VẸN HỢP LỆ'}</span>
          <span class="badge b-tag">Build ID: ${esc(meta.fp || 'N/A')}</span>
        </div>
      </div>
    </div>
    <div class="small-sub" style="margin-top:8px;">
      Tổ hợp xác thực bản quyền ẩn: <code>Ctrl + Alt + Shift + H</code> (QLTK) · <code>Ctrl + Shift + H</code> (trong game).
    </div>
  `;
  window.MX.modal.open('🛡️ Xác Thực Bản Gốc Chính Chủ', html, [
    { label: 'Đóng', cls: 'btn-primary', onClick: () => window.MX.modal.close() },
  ]);
}

window.MX.refreshBootstrap = async function () {
  const data = await window.MX.api.GetBootstrap();
  if (typeof data.state_seq === 'number' && data.state_seq > 0) {
    lastStateSeq = data.state_seq;
  }
  lastSseRecvAt = Date.now();
  Object.assign(window.MX.state, data);
  syncHeaderState();
  bindLayoutWatch();
  renderGlobalChrome();
  renderActiveTab(true);
};

function applyLiveSnapshot(snap, forceAccept) {
  if (!snap) return;
  if (!forceAccept && typeof snap.state_seq === 'number' && snap.state_seq > 0) {
    // Chấp nhận cả khi backend vừa restart lại (chênh lệch lớn) và luôn chặn gói trễ trong cùng phiên
    if (snap.state_seq < lastStateSeq && (lastStateSeq - snap.state_seq) < 1000) {
      return;
    }
    lastStateSeq = snap.state_seq;
  } else if (typeof snap.state_seq === 'number' && snap.state_seq > 0) {
    lastStateSeq = snap.state_seq;
  }
  lastSseRecvAt = Date.now();
  const prevPriv = window.MX.privacy.isOn();
  window.MX.state.summary = snap.summary || window.MX.state.summary;
  if (snap.summary && typeof snap.summary.privacy_mode === 'boolean') {
    window.MX.state.settings = window.MX.state.settings || {};
    window.MX.state.settings.privacy_mode = snap.summary.privacy_mode;
  }
  window.MX.state.rows = snap.rows || [];
  window.MX.state.clan_rows = snap.clan_rows || [];
  window.MX.state.clan_summary = snap.clan_summary || {};
  if (snap.clan_config) window.MX.state.clan_config = snap.clan_config;
  if (snap.clan_join) window.MX.state.clan_join = snap.clan_join;
  if (snap.windt) window.MX.state.windt = snap.windt;
  if (snap.accessories) window.MX.state.accessories = snap.accessories;
  if (snap.skill_tool) window.MX.state.skill_tool = snap.skill_tool;
  if (Array.isArray(snap.gold_mules)) window.MX.state.gold_mules = snap.gold_mules;
  window.MX.state.loot_report = snap.loot_report || {};
  window.MX.state.loot_history = snap.loot_history || [];
  window.MX.state.logs = snap.logs || [];
  renderGlobalChrome();
  if (window.MX.AccessoryPanel) window.MX.AccessoryPanel.syncLive();
  const privChanged = prevPriv !== window.MX.privacy.isOn();
  const liveTabs = ['accounts', 'st2', 'st3', 'st4', 'st5', 'loot', 'clan', 'skill'];
  if (privChanged || liveTabs.includes(window.MX.state.activeTab)) {
    renderActiveTab(privChanged);
  }
}

function fmtShortNum(n) {
  const v = Number(n || 0);
  if (v >= 1000000) return (v / 1000000).toFixed(2).replace(/\.00$/, '') + 'M';
  if (v >= 1000) return Math.round(v / 1000) + 'K';
  return String(v);
}
window.MX.fmtPower = fmtShortNum;

function syncTopbarSizeSelector() {
  const sel = document.getElementById('topbar-win-size');
  if (!sel) return;
  const cfg = window.MX.state.settings || {};
  const w = Number(cfg.window_width || 380);
  const h = Number(cfg.window_height || 240);
  const key = `${w}x${h}`;
  let customOpt = sel.querySelector('option[data-custom="1"]');
  const hasPreset = Array.from(sel.options).some((o) => !o.dataset.custom && o.value === key);
  if (!hasPreset) {
    if (!customOpt) {
      customOpt = document.createElement('option');
      customOpt.dataset.custom = '1';
      sel.appendChild(customOpt);
    }
    customOpt.value = key;
    customOpt.textContent = `📐 ${w}×${h} (Tùy chỉnh)`;
  } else if (customOpt) {
    customOpt.remove();
  }
  if (sel.value !== key) sel.value = key;
}

function setBadge(id, count) {
  const el = document.getElementById(id);
  if (!el) return;
  const n = Number(count || 0);
  el.textContent = String(n);
  el.classList.toggle('has-items', n > 0);
}

function renderAdaptiveTopbar() {
  const tab = window.MX.state.activeTab || 'accounts';
  const s = window.MX.state.summary || {};
  const wdt = window.MX.state.windt || {};
  const ws = wdt.summary || {};
  const ds = wdt.dhvt_schedule || {};
  const squads = wdt.stage4_squads || [];
  const titleEl = document.getElementById('top-title');
  const chipsEl = document.getElementById('top-chips');
  if (!titleEl || !chipsEl) return;

  const chip = (txt, cls = '') => `<span class="top-chip ${cls}">${txt}</span>`;
  let title = 'Trạm 1 · Reg & Up NV#16';
  let chips = [];

  if (tab === 'accounts') {
    title = 'Trạm 1 · Reg & NV#16';
    const ramTag = (s.swarm_active > 0 && s.swarm_ram_kb > 0) ? ` · ${(s.swarm_ram_kb / 1024).toFixed(1)}MB` : '';
    chips = [
      chip(`Chạy <b>${s.running_tabs || 0}/${s.max_tabs || 5}</b>${ramTag}`, (s.running_tabs || 0) > 0 ? 'c-ok' : ''),
      chip(`Xong <b>${s.done_accounts || 0}/${s.total_accounts || 0}</b>`, 'c-sky'),
      chip(`<b>+${fmtShortNum(s.total_power_rate || 0)}/p</b>`),
      chip(`Proxy <b>${s.live_proxies || 0}/${s.total_proxies || 0}</b>`, (s.warning_accounts || 0) > 0 ? 'c-err' : ''),
    ];
  } else if (tab === 'st2') {
    title = 'Trạm 2 · Tiền ĐHVT 15M';
    chips = [
      chip(`Trong trạm <b>${ws.station2_count || 0}</b>`),
      chip(`Đang chạy <b>${ws.station2_running || 0}/${ws.max_tabs || 10}</b>`, (ws.station2_running || 0) > 0 ? 'c-ok' : ''),
      chip(`Proxy <b>${s.live_proxies || 0}/${s.total_proxies || 0}</b>`),
    ];
  } else if (tab === 'st3') {
    title = 'Trạm 3 · Auto ĐHVT';
    chips = [
      chip(`Trạm 3 <b>${ws.station3_count || 0}</b>`, 'c-sky'),
      chip(`Chạy <b>${ws.station3_running || 0}/${ws.max_tabs || 10}</b>`, (ws.station3_running || 0) > 0 ? 'c-ok' : ''),
      ...(ws.sleeping ? [chip(`Ngủ <b>${ws.sleeping}</b>`)] : []),
      ...(ws.in_ring ? [chip(`Đài <b>${ws.in_ring}</b>`, 'c-warn')] : []),
      ...(ds.server_clock ? [chip(`VN <b>${window.MX.esc(ds.server_clock)}</b>`)] : []),
    ];
  } else if (tab === 'st4') {
    title = 'Trạm 4 · Trung Úy DT';
    const ready = squads.reduce((a, q) => a + (q.ready_count || 0), 0);
    const up25 = squads.reduce((a, q) => a + (q.need_25m_count || 0), 0);
    const camp = squads.reduce((a, q) => a + (q.in_camp_count || 0), 0);
    const clans = squads.filter((q) => !q.unknown_clan).length;
    chips = [
      chip(`Bang <b>${clans}</b>`, 'c-ok'),
      chip(`DT <b>${ready}</b>`, 'c-sky'),
      ...(up25 > 0 ? [chip(`Up 25M: <b>${up25}</b>`, 'c-warn')] : []),
      ...(camp > 0 ? [chip(`Trong DT <b>${camp}</b>`, 'c-ok')] : []),
      chip(`Xong <b>${ws.station4_done_count || 0}</b>`),
    ];
  } else if (tab === 'st5') {
    const cfg5 = wdt.config || {};
    const s5Mode = cfg5.stage5_mode === 'solo_split' ? '👤 Tách 1 Acc/Khu' : '🏰 Up Theo Bang';
    const s5Sq = (wdt.stage5_squads || []).filter((q) => !q.unknown_clan).length;
    const s5Run = ws.station5_running || 0;
    const s5BorCnt = ws.station5_borrowed_count || 0;
    const s5BorRun = ws.station5_borrowed_running || 0;
    const s5Yield = ws.station5_yielded_count || 0;
    const totalWdtRun = ws.running || 0;
    const maxWdt = ws.max_tabs || 10;
    const runChipTxt = totalWdtRun > s5Run
      ? `Đang chạy <b>${s5Run}/${maxWdt}</b> (Tổng WinDT <b>${totalWdtRun}/${maxWdt}</b>)`
      : `Đang chạy <b>${s5Run}/${maxWdt}</b>`;
    const runChipCls = totalWdtRun >= maxWdt && s5Run === 0 ? 'c-warn' : (s5Run > 0 ? 'c-ok' : '');
    title = 'Trạm 5 · Up Tự Do';
    chips = [
      chip(s5Mode, 'c-sky'),
      chip(s5BorCnt > 0 ? `Trạm 5 <b>${ws.station5_count || 0}</b> (+${s5BorCnt} mượn · ${s5BorRun} ké)` : `Trạm 5 <b>${ws.station5_count || 0}</b>`),
      ...(s5Yield > 0 ? [chip(`Nhường <b>${s5Yield}</b>`, 'c-warn')] : []),
      ...(s5Sq > 0 ? [chip(`Bang <b>${s5Sq}</b>`, 'c-ok')] : []),
      chip(runChipTxt, runChipCls),
      chip(`Proxy <b>${s.live_proxies || 0}/${s.total_proxies || 0}</b>`),
    ];
  } else {
    const mapTitles = {
      clan: 'Tự Tham Gia Bang',
      skill: 'Auto Học Skill (Độc Lập)',
      loot: 'Thống Kê & Đồ Đã Săn',
      'cfg-hub': 'Cài Đặt Dây Chuyền & Profile',
      infra: 'Proxy · VPS · Server · Telegram',
    };
    title = mapTitles[tab] || 'MOD X · H TEAM';
    const totRun = (s.running_tabs || 0) + (ws.running || 0);
    chips = [
      chip(`Tổng đang chạy <b>${totRun}</b>`, totRun > 0 ? 'c-ok' : ''),
      chip(`Proxy <b>${s.live_proxies || 0}/${s.total_proxies || 0}</b>`),
      ...((s.warning_accounts || 0) + (ws.error || 0) > 0 ? [chip(`Lỗi <b>${(s.warning_accounts || 0) + (ws.error || 0)}</b>`, 'c-err')] : []),
    ];
  }
  titleEl.textContent = title;
  chipsEl.innerHTML = chips.join('');
}

function fmtCountdownMMSS(totalSec) {
  const s = Math.max(0, Math.floor(Number(totalSec || 0)));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const r = s % 60;
  return h > 0 ? `${h}h${String(m).padStart(2, '0')}p${String(r).padStart(2, '0')}s` : `${String(m).padStart(2, '0')}:${String(r).padStart(2, '0')}`;
}

function renderMaintBanner() {
  const bar = document.getElementById('maint-notify-bar');
  if (!bar) return;
  const s = window.MX.state.summary || {};
  const now = Date.now();
  const inMaint = Boolean(s.in_maintenance);
  const noticeAt = Number(s.maint_notice_at_ms || 0);
  const reloginAt = Number(s.maint_relogin_at_ms || 0);
  const queued = Number(s.maint_queued_count || 0);

  if (inMaint) {
    const remSec = reloginAt > now ? Math.ceil((reloginAt - now) / 1000) : Number(s.maint_countdown_secs || 0);
    const qTxt = queued > 0 ? ` · <b>${queued} acc</b> đang chờ tự vào lại` : '';
    const cdTxt = remSec > 0 ? ` · Tự vào lại sau <b>${fmtCountdownMMSS(remSec)}</b> (dò server mỗi 20s)` : ' · Đang dò server mở lại mỗi 20s...';
    bar.className = 'maint-banner';
    bar.innerHTML = `
      <span>🌙 <b>ĐANG BẢO TRÌ:</b> ${window.MX.esc(s.maint_reason || 'Server đang bảo trì')}${qTxt}${cdTxt}</span>
      <div class="maint-banner-actions">
        <button type="button" class="btn btn-xs btn-primary" id="btn-maint-resume-now">▶ Vào lại ngay</button>
      </div>`;
    const btn = document.getElementById('btn-maint-resume-now');
    if (btn) {
      btn.onclick = async () => {
        btn.disabled = true;
        try {
          await window.MX.api.ResumeMaintenanceNow();
          window.MX.toast('▶ Đã thoát chờ bảo trì & mở lại dàn acc!', 'ok');
          await window.MX.refreshBootstrap();
        } catch (err) { window.MX.toast(String(err), 'err'); btn.disabled = false; }
      };
    }
  } else if (noticeAt > now) {
    const remSec = Math.ceil((noticeAt - now) / 1000);
    const cfg = window.MX.state.settings || {};
    const exitMin = Number(cfg.maint_exit_before_min || 5);
    bar.className = 'maint-banner is-countdown';
    bar.innerHTML = `<span>⏳ <b>THÔNG BÁO BẢO TRÌ:</b> Server sẽ tắt sau <b>${fmtCountdownMMSS(remSec)}</b> — tool tự thoát sớm trước <b>${exitMin} phút</b> và tự đăng nhập lại khi mở server!</span>`;
  } else {
    bar.className = 'maint-banner hidden';
    bar.innerHTML = '';
  }
}

function renderGlobalChrome() {
  syncHeaderState();
  syncTopbarSizeSelector();
  renderMaintBanner();
  const s = window.MX.state.summary || {};
  const wdt = window.MX.state.windt || {};
  const ws = wdt.summary || {};

  setBadge('badge-accounts', s.total_accounts || 0);
  setBadge('badge-st2', ws.station2_count || 0);
  setBadge('badge-st3', ws.station3_count || 0);
  setBadge('badge-st4', ws.station4_count || 0);
  setBadge('badge-st5', (ws.station5_count || 0) + (ws.station5_borrowed_count || 0));
  const cj = window.MX.state.clan_join || {};
  setBadge('badge-clan', Array.isArray(cj.leaders) ? cj.leaders.length : 0);
  const skl = window.MX.state.skill_tool || {};
  setBadge('badge-skill', Array.isArray(skl.rows) ? skl.rows.length : 0);
  setBadge('badge-profiles', (window.MX.state.profiles || []).length);
  setBadge('badge-skh', s.done_accounts || 0);
  setBadge('badge-proxy', s.total_proxies || 0);

  renderAdaptiveTopbar();

  const dot = document.getElementById('engine-dot');
  const lbl = document.getElementById('engine-label');
  const pill = document.getElementById('engine-pill');
  const totRun = (s.running_tabs || 0) + (ws.running || 0);

  if (s.sync_locked) {
    dot.className = 'dot dot-maint';
    lbl.textContent = 'Bản bị chỉnh sửa';
    if (pill) pill.title = 'Sai chữ ký toàn vẹn ứng dụng';
  } else if (s.outside_schedule) {
    dot.className = 'dot dot-maint';
    lbl.textContent = 'Nghỉ ngoài ca';
    if (pill) pill.title = s.maint_reason || 'Ngoài khung giờ ca chạy';
  } else if (s.in_maintenance) {
    dot.className = 'dot dot-maint';
    lbl.textContent = 'Đang bảo trì';
    if (pill) pill.title = s.maint_reason || 'Server đang bảo trì';
  } else if (totRun > 0 || s.auto_running || ws.auto_running) {
    dot.className = 'dot dot-run';
    lbl.textContent = `Đang chạy ${totRun} tab`;
    if (pill) pill.title = `Trạm 1: ${s.running_tabs || 0} · Trạm 2–4: ${ws.running || 0}`;
  } else {
    dot.className = 'dot dot-idle';
    lbl.textContent = 'Sẵn sàng';
    if (pill) pill.title = 'Tất cả 4 trạm đang nghỉ';
  }

  const privOn = window.MX.privacy.isOn();
  const privBtn = document.getElementById('btn-toggle-privacy');
  if (privBtn) {
    privBtn.className = privOn ? 'btn btn-privacy-on' : 'btn btn-secondary';
    privBtn.textContent = privOn ? '🙈 Che TK' : '👁 Che TK';
  }

  renderLogs();
}

function renderLogs() {
  const box = document.getElementById('log-list');
  if (!box) return;
  const esc = window.MX.esc;
  const priv = window.MX.privacy;
  const privOn = priv.isOn();
  const logs = window.MX.state.logs || [];
  box.innerHTML = logs.slice(0, 120).map((l) => {
    const accDisp = (!privOn || l.account === 'SYSTEM') ? l.account : priv.accAlias(l.account, l.account);
    const msgDisp = privOn ? priv.maskText(l.message) : l.message;
    return `
      <div class="log-line log-${esc(l.level)}">
        <span class="text-dim">[${esc(l.time)}]</span>
        <span>[${esc(accDisp)}]</span>
        <span>${esc(msgDisp)}</span>
      </div>
    `;
  }).join('');
}

let activeCfgSub = 'windt';
let activeInfraSub = 'proxy';

function applyThemeClass(tab) {
  document.body.classList.toggle('theme-st2', tab === 'st2');
  document.body.classList.toggle('theme-st3', tab === 'st3');
  document.body.classList.toggle('theme-st4', tab === 'st4');
  document.body.classList.toggle('theme-st5', tab === 'st5');
  document.body.classList.remove('theme-windt');
}

function activateTab(tab, force = true) {
  window.MX.state.activeTab = tab;
  applyThemeClass(tab);
  document.querySelectorAll('.nav-item').forEach((b) => b.classList.toggle('active', b.dataset.tab === tab));
  document.querySelectorAll('.tab-pane').forEach((p) => p.classList.toggle('active', p.id === `tab-${tab}`));
  renderAdaptiveTopbar();
  renderActiveTab(force);
}

window.MX.navigateToConfig = function (target) {
  if (target === 'profiles') {
    activeCfgSub = 'profiles';
  } else {
    activeCfgSub = 'windt';
    if (window.MX.WinDtCfgUI && window.MX.WinDtCfgUI.setStep) {
      window.MX.WinDtCfgUI.setStep(target || 's1');
    }
  }
  activateTab('cfg-hub', true);
};

function renderCfgHub(force) {
  document.querySelectorAll('#cfg-hub-tabs .hub-subbtn').forEach((b) => b.classList.toggle('active', b.dataset.sub === activeCfgSub));
  const wdtHost = document.getElementById('wdt-cfg-host');
  const profHost = document.getElementById('tab-profiles');
  if (wdtHost) wdtHost.classList.toggle('active', activeCfgSub === 'windt');
  if (profHost) profHost.classList.toggle('active', activeCfgSub === 'profiles');
  if (activeCfgSub === 'windt' && force && window.MX.WinDtCfgUI) {
    window.MX.WinDtCfgUI.render(wdtHost, window.MX.state.windt || {});
  } else if (activeCfgSub === 'profiles' && force && window.MX.ProfilesTab) {
    window.MX.ProfilesTab.render();
  }
}

function renderInfraHub(force) {
  document.querySelectorAll('#infra-hub-tabs .hub-subbtn').forEach((b) => b.classList.toggle('active', b.dataset.sub === activeInfraSub));
  const prxHost = document.getElementById('tab-proxy');
  const setHost = document.getElementById('tab-settings');
  if (prxHost) prxHost.classList.toggle('active', activeInfraSub === 'proxy');
  if (setHost) setHost.classList.toggle('active', activeInfraSub === 'settings');
  if (activeInfraSub === 'proxy' && force && window.MX.ProxyTab) window.MX.ProxyTab.render();
  else if (activeInfraSub === 'settings' && force && window.MX.SettingsTab) window.MX.SettingsTab.render();
}

function renderActiveTab(force) {
  const tab = window.MX.state.activeTab;
  applyThemeClass(tab);
  if (tab === 'accounts') window.MX.AccountsTab.render();
  else if (tab === 'st2' && window.MX.WinDtStationUI) window.MX.WinDtStationUI.render(2);
  else if (tab === 'st3' && window.MX.WinDtStationUI) window.MX.WinDtStationUI.render(3);
  else if (tab === 'st4' && window.MX.WinDtStationUI) window.MX.WinDtStationUI.render(4);
  else if (tab === 'st5' && window.MX.WinDtStage5UI) window.MX.WinDtStage5UI.render();
  else if (tab === 'clan' && window.MX.ClanTab) window.MX.ClanTab.render(force);
  else if (tab === 'skill' && window.MX.SkillTab) window.MX.SkillTab.render(force);
  else if (tab === 'loot') window.MX.LootTab.render();
  else if (tab === 'cfg-hub') renderCfgHub(force);
  else if (tab === 'infra') renderInfraHub(force);
}

document.addEventListener('DOMContentLoaded', async () => {
  // Tổ hợp phím bí mật xác thực bản gốc (Ctrl + Alt + Shift + H)
  document.addEventListener('keydown', (e) => {
    if (e.ctrlKey && e.altKey && e.shiftKey && String(e.key || '').toLowerCase() === 'h') {
      e.preventDefault();
      openOriginVerifyModal();
    }
  });

  // Chuyển Tab Sidebar
  document.querySelectorAll('.nav-item').forEach((btn) => {
    btn.onclick = () => activateTab(btn.dataset.tab, true);
  });

  const cfgTabs = document.getElementById('cfg-hub-tabs');
  if (cfgTabs) {
    cfgTabs.onclick = (e) => {
      const btn = e.target.closest('.hub-subbtn');
      if (!btn) return;
      activeCfgSub = btn.dataset.sub;
      renderCfgHub(true);
    };
  }
  const infraTabs = document.getElementById('infra-hub-tabs');
  if (infraTabs) {
    infraTabs.onclick = (e) => {
      const btn = e.target.closest('.hub-subbtn');
      if (!btn) return;
      activeInfraSub = btn.dataset.sub;
      renderInfraHub(true);
    };
  }

  window.MX.chooseRunModeModal = function ({ title, subtitle, onChoose }) {
    const esc = window.MX.esc;
    const html = `
      <div style="display:flex;flex-direction:column;gap:10px;">
        <p style="margin:0;font-size:12.5px;color:var(--text-dim);line-height:1.5;">${esc(subtitle || 'Chọn cách mở tab game:')}</p>
        <div style="display:grid;grid-template-columns:1fr 1fr;gap:10px;">
          <button type="button" id="run-mode-visible" class="btn btn-secondary" style="display:flex;flex-direction:column;align-items:flex-start;gap:6px;padding:14px 12px;text-align:left;height:auto;border:1px solid var(--border);border-radius:10px;">
            <span style="font-size:14px;font-weight:700;color:#fff;">👁 1. Chạy hiện tab</span>
            <span style="font-size:11.5px;color:var(--text-dim);font-weight:400;line-height:1.4;white-space:normal;">Mở cửa sổ <b>30 FPS</b> gắn <b>Rust Master</b> — chuyển <b>Hiện ⇄ Ẩn 0ms</b> không out game.</span>
          </button>
          <button type="button" id="run-mode-headless" class="btn btn-sky" style="display:flex;flex-direction:column;align-items:flex-start;gap:6px;padding:14px 12px;text-align:left;height:auto;border:1px solid rgba(56,189,248,0.45);border-radius:10px;">
            <span style="font-size:14px;font-weight:700;color:#7dd3fc;">👻 2. Chạy ẩn tab</span>
            <span style="font-size:11.5px;color:#cbd5e1;font-weight:400;line-height:1.4;white-space:normal;">Treo ngầm <b>Rust IOCP</b> 0 cửa sổ (~50KB RAM/acc), bật hình bất cứ lúc nào <b>0ms</b> không out game.</span>
          </button>
        </div>
      </div>
    `;
    window.MX.modal.open(title || '▶ Chọn chế độ chạy', html, [
      { label: 'Hủy', cls: 'btn-secondary', onClick: () => window.MX.modal.close() },
    ]);
    const bind = (elId, mode) => {
      const btn = document.getElementById(elId);
      if (!btn) return;
      btn.onclick = async () => {
        window.MX.modal.close();
        if (typeof onChoose === 'function') await onChoose(mode);
      };
    };
    bind('run-mode-visible', 'visible');
    bind('run-mode-headless', 'headless');
  };

  document.getElementById('btn-toggle-privacy').onclick = async () => {
    const next = !window.MX.privacy.isOn();
    try {
      await window.MX.api.TogglePrivacyMode(next);
      window.MX.state.summary.privacy_mode = next;
      window.MX.state.settings.privacy_mode = next;
      renderGlobalChrome();
      renderActiveTab(true);
      window.MX.toast(
        next
          ? '🙈 Đã BẬT Che TK — che sạch tài khoản, nhân vật, proxy, token & tiêu đề cửa sổ game!'
          : '👁 Đã TẮT Che TK — hiển thị lại thông tin đầy đủ.',
        next ? 'ok' : 'info'
      );
    } catch (err) {
      window.MX.toast(String(err), 'err');
    }
  };

  document.getElementById('btn-arrange-grid').onclick = async () => {
    try {
      await window.MX.api.ArrangeWindows();
      window.MX.toast('Đã sắp xếp lưới cửa sổ game!', 'ok');
    } catch (err) {
      window.MX.toast(String(err), 'err');
    }
  };

  const sizeSel = document.getElementById('topbar-win-size');
  if (sizeSel) {
    sizeSel.onchange = async () => {
      const parts = String(sizeSel.value || '').split('x');
      const w = parseInt(parts[0], 10);
      const h = parseInt(parts[1], 10);
      if (!w || !h) return;
      try {
        await window.MX.api.SetWindowSize(w, h);
        window.MX.state.settings = window.MX.state.settings || {};
        window.MX.state.settings.window_width = w;
        window.MX.state.settings.window_height = h;
        if (window.MX.state.activeTab === 'infra' && activeInfraSub === 'settings') {
          window.MX.SettingsTab.render();
        }
        window.MX.toast(`Đã đổi kích thước tab game → ${w}×${h} px & xếp lại lưới!`, 'ok');
      } catch (err) {
        window.MX.toast(String(err), 'err');
      }
    };
  }

  const logDrawer = document.getElementById('log-drawer');
  document.getElementById('btn-toggle-logs').onclick = () => logDrawer.classList.toggle('collapsed');
  document.getElementById('btn-close-logs').onclick = () => logDrawer.classList.add('collapsed');
  document.getElementById('btn-clear-logs').onclick = async () => {
    try {
      await window.MX.api.ClearLogs();
    } catch (err) {
      window.MX.toast(String(err), 'err');
    }
  };

  const hideTrayBtn = document.getElementById('btn-hide-ui-tray');
  if (hideTrayBtn) {
    hideTrayBtn.onclick = () => {
      window.MX.toast('🪫 Đang thu giao diện về khay hệ thống (xả RAM Edge) — bấm icon MOD X ở góc phải Taskbar để mở lại!', 'ok');
      setTimeout(() => window.close(), 280);
    };
  }

  const quitBtn = document.getElementById('btn-quit-app');
  if (quitBtn) {
    quitBtn.onclick = async () => {
      const appName = (window.MX.state.layout && window.MX.state.layout.full) || 'Auto Up SM Theo Mốc';
      if (!confirm(`Thoát hoàn toàn ${appName} & đóng toàn bộ tab game?\n\n(Mẹo: nếu chỉ muốn tắt giao diện cho nhẹ VPS, cứ bấm X đóng cửa sổ trình duyệt — tool vẫn chạy ngầm 24/7 dưới khay hệ thống!)`)) return;
      try {
        await window.MX.api.ShutdownApp();
        window.MX.toast(`Đang thoát hoàn toàn ${appName}...`, 'info');
        setTimeout(() => window.close(), 350);
      } catch (err) {
        window.MX.toast(String(err), 'err');
      }
    };
  }

  // Nhận push real-time từ Go backend (ưu tiên SSE chuẩn trình duyệt, kèm tự hồi phục khi backend bật lại & cầu chì đồng bộ 3s)
  if (window.runtime && typeof window.runtime.EventsOn === 'function') {
    window.runtime.EventsOn('state_update', (snap) => applyLiveSnapshot(snap, false));
  } else if (typeof EventSource !== 'undefined') {
    let sseOpenedOnce = false;
    const es = new EventSource('/api/events');
    es.onopen = () => {
      if (sseOpenedOnce) {
        window.MX.refreshBootstrap().catch(() => {});
      }
      sseOpenedOnce = true;
    };
    es.addEventListener('state_update', (ev) => {
      try {
        applyLiveSnapshot(JSON.parse(ev.data), false);
      } catch (_) {}
    });
  }

  // Cầu chì đồng bộ dự phòng mỗi 3s + cập nhật đếm ngược banner bảo trì mỗi 1s
  setInterval(() => {
    const s = window.MX.state.summary || {};
    if (s.in_maintenance || Number(s.maint_notice_at_ms || 0) > Date.now()) {
      renderMaintBanner();
    }
  }, 1000);
  setInterval(async () => {
    if (document.hidden) return;
    if (Date.now() - lastSseRecvAt < 2800) return;
    try {
      const snap = await window.MX.api.GetLiveSnapshot();
      applyLiveSnapshot(snap, true);
    } catch (_) {}
  }, 3000);

  try {
    await window.MX.refreshBootstrap();
  } catch (err) {
    window.MX.toast('Lỗi nạp dữ liệu khởi động: ' + String(err), 'err');
  }
});
