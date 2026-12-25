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
  if (snap.skill_tool) window.MX.state.skill_tool = snap.skill_tool;
  if (Array.isArray(snap.gold_mules)) window.MX.state.gold_mules = snap.gold_mules;
  window.MX.state.loot_report = snap.loot_report || {};
  window.MX.state.loot_history = snap.loot_history || [];
  window.MX.state.logs = snap.logs || [];
  renderGlobalChrome();
  const privChanged = prevPriv !== window.MX.privacy.isOn();
  if (privChanged || window.MX.state.activeTab === 'accounts' || window.MX.state.activeTab === 'loot' || window.MX.state.activeTab === 'clan' || window.MX.state.activeTab === 'windt' || window.MX.state.activeTab === 'skill') {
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

function syncTopbarMaxTabsInput() {
  const inp = document.getElementById('topbar-max-tabs');
  if (!inp || document.activeElement === inp) return;
  const s = window.MX.state.summary || {};
  const cfg = window.MX.state.settings || {};
  const n = Number(s.max_tabs || cfg.max_tabs || 5);
  if (Number(inp.value) !== n) inp.value = String(n);
}

function renderGlobalChrome() {
  syncHeaderState();
  syncTopbarSizeSelector();
  syncTopbarMaxTabsInput();
  const s = window.MX.state.summary || {};
  const runEl = document.getElementById('kpi-running');
  if (runEl) {
    if (s.swarm_active > 0 && s.swarm_ram_kb > 0) {
      const totMB = (s.swarm_ram_kb / 1024).toFixed(2);
      const perKB = Math.max(1, Math.round(s.swarm_ram_kb / s.swarm_active));
      runEl.innerHTML = `${s.running_tabs || 0} / ${s.max_tabs || 5} <span style="font-size:11px;font-weight:600;color:var(--sky);" title="Tiến trình Rust IOCP (${s.swarm_active} acc): tổng ${totMB} MB Private RAM (~${perKB} KB/acc)">⚡${totMB}MB</span>`;
    } else {
      runEl.textContent = `${s.running_tabs || 0} / ${s.max_tabs || 5}`;
    }
  }
  document.getElementById('kpi-done').textContent = s.done_accounts || 0;
  const m12El = document.getElementById('kpi-moc12');
  if (m12El) m12El.textContent = `${s.moc1_count || 0} · ${s.moc2_count || 0}`;
  const m3El = document.getElementById('kpi-moc3');
  if (m3El) m3El.textContent = s.moc3_count || 0;
  const rateEl = document.getElementById('kpi-rate');
  if (rateEl) rateEl.textContent = `+${fmtShortNum(s.total_power_rate || 0)}/p`;
  document.getElementById('kpi-proxy').textContent = `${s.live_proxies || 0}/${s.total_proxies || 0}`;
  document.getElementById('kpi-warn').textContent = s.warning_accounts || 0;

  document.getElementById('badge-accounts').textContent = s.total_accounts || 0;
  const clanBadge = document.getElementById('badge-clan');
  if (clanBadge) {
    const cj = window.MX.state.clan_join || {};
    clanBadge.textContent = Array.isArray(cj.leaders) ? cj.leaders.length : 0;
  }
  const windtBadge = document.getElementById('badge-windt');
  if (windtBadge) {
    const wdt = window.MX.state.windt || {};
    windtBadge.textContent = Array.isArray(wdt.rows) ? wdt.rows.length : 0;
  }
  const skillBadge = document.getElementById('badge-skill');
  if (skillBadge) {
    const skl = window.MX.state.skill_tool || {};
    skillBadge.textContent = Array.isArray(skl.rows) ? skl.rows.length : 0;
  }
  document.getElementById('badge-profiles').textContent = (window.MX.state.profiles || []).length;
  document.getElementById('badge-skh').textContent = s.done_accounts || 0;
  document.getElementById('badge-proxy').textContent = s.total_proxies || 0;

  const dot = document.getElementById('engine-dot');
  const lbl = document.getElementById('engine-label');
  const pill = document.getElementById('engine-pill');
  const btn = document.getElementById('btn-toggle-autorun');

  if (s.sync_locked) {
    dot.className = 'dot dot-maint';
    lbl.textContent = 'Bản bị chỉnh sửa';
    if (pill) pill.title = 'Sai chữ ký toàn vẹn ứng dụng';
  } else if (s.outside_schedule) {
    dot.className = 'dot dot-maint';
    lbl.textContent = 'Nghỉ ngoài ca chạy';
    if (pill) pill.title = s.maint_reason || 'Đang ngoài khung giờ ca chạy tự chọn — tự mở lại khi đến ca';
  } else if (s.in_maintenance) {
    dot.className = 'dot dot-maint';
    lbl.textContent = 'Đang nghỉ bảo trì';
    if (pill) pill.title = s.maint_reason || 'Server đang bảo trì — tự dò cổng mở lại mỗi 60s';
  } else if (s.auto_running) {
    dot.className = 'dot dot-run';
    const modeTag = s.auto_run_mode === 'headless'
      ? ' · 👻 Ẩn tab'
      : (s.auto_run_mode === 'visible' ? ' · 👁 Hiện tab' : '');
    lbl.textContent = `Đang tự động${modeTag} (${s.running_tabs || 0}/${s.max_tabs || 5})`;
    if (pill) pill.title = `Đang chạy tự động 24/7${modeTag}`;
  } else {
    dot.className = 'dot dot-idle';
    lbl.textContent = 'Chế độ thủ công';
    if (pill) pill.title = 'Chế độ thủ công — vẫn giữ Watchdog tự mở lại các tab bạn bấm Chạy';
  }

  btn.disabled = Boolean(s.sync_locked);
  if (s.auto_running) {
    btn.className = 'btn btn-danger-ghost btn-full';
    btn.textContent = '⏸ Tạm Dừng Xoay Vòng';
  } else {
    btn.className = 'btn btn-primary btn-full';
    btn.textContent = '▶ Bật Auto Xoay Vòng';
  }

  const privOn = window.MX.privacy.isOn();
  const privBtn = document.getElementById('btn-toggle-privacy');
  if (privBtn) {
    privBtn.className = privOn ? 'btn btn-privacy-on' : 'btn btn-secondary';
    privBtn.textContent = privOn ? '🙈 Đang Che TK' : '👁 Che TK';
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

function renderActiveTab(force) {
  const tab = window.MX.state.activeTab;
  document.body.classList.toggle('theme-windt', tab === 'windt');
  if (tab === 'accounts') window.MX.AccountsTab.render();
  else if (tab === 'clan' && window.MX.ClanTab) window.MX.ClanTab.render(force);
  else if (tab === 'profiles' && force) window.MX.ProfilesTab.render();
  else if (tab === 'windt' && window.MX.WinDtTab) window.MX.WinDtTab.render(force);
  else if (tab === 'skill' && window.MX.SkillTab) window.MX.SkillTab.render(force);
  else if (tab === 'loot') window.MX.LootTab.render();
  else if (tab === 'proxy' && force) window.MX.ProxyTab.render();
  else if (tab === 'settings' && force) window.MX.SettingsTab.render();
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
    btn.onclick = () => {
      const tab = btn.dataset.tab;
      window.MX.state.activeTab = tab;
      document.body.classList.toggle('theme-windt', tab === 'windt');
      document.querySelectorAll('.nav-item').forEach((b) => b.classList.toggle('active', b === btn));
      document.querySelectorAll('.tab-pane').forEach((p) => p.classList.toggle('active', p.id === `tab-${tab}`));
      renderActiveTab(true);
    };
  });

  window.MX.chooseRunModeModal = function ({ title, subtitle, onChoose }) {
    const esc = window.MX.esc;
    const html = `
      <div style="display:flex;flex-direction:column;gap:10px;">
        <p style="margin:0;font-size:12.5px;color:var(--text-dim);line-height:1.5;">${esc(subtitle || 'Chọn cách mở tab game:')}</p>
        <div style="display:grid;grid-template-columns:1fr 1fr;gap:10px;">
          <button type="button" id="run-mode-visible" class="btn btn-secondary" style="display:flex;flex-direction:column;align-items:flex-start;gap:6px;padding:14px 12px;text-align:left;height:auto;border:1px solid var(--border);border-radius:10px;">
            <span style="font-size:14px;font-weight:700;color:#fff;">👁 1. Chạy hiện tab</span>
            <span style="font-size:11.5px;color:var(--text-dim);font-weight:400;line-height:1.4;white-space:normal;">Mở cửa sổ <b>Client Rust Full v250</b> (<code>nro-client.exe</code>) đủ giao diện gốc để soi / cầm tay.</span>
          </button>
          <button type="button" id="run-mode-headless" class="btn btn-sky" style="display:flex;flex-direction:column;align-items:flex-start;gap:6px;padding:14px 12px;text-align:left;height:auto;border:1px solid rgba(56,189,248,0.45);border-radius:10px;">
            <span style="font-size:14px;font-weight:700;color:#7dd3fc;">👻 2. Chạy ẩn tab</span>
            <span style="font-size:11.5px;color:#cbd5e1;font-weight:400;line-height:1.4;white-space:normal;">Treo ngầm <b>Rust IOCP</b> 0 cửa sổ (~50KB RAM/acc), kéo mượt 500–1.000 luồng.</span>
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

  document.getElementById('btn-toggle-autorun').onclick = async () => {
    const s = window.MX.state.summary || {};
    if (s.auto_running) {
      try {
        await window.MX.api.ToggleAutoRun(false, '');
        window.MX.state.summary.auto_running = false;
        window.MX.state.summary.auto_run_mode = '';
        renderGlobalChrome();
        window.MX.toast('Đã tắt xoay vòng tự động.', 'info');
      } catch (err) {
        window.MX.toast(String(err), 'err');
      }
      return;
    }
    const maxTabs = Number((window.MX.state.settings && window.MX.state.settings.max_tabs) || s.max_tabs || 5);
    const pendingCnt = Math.max(0, Number(s.total_accounts || 0) - Number(s.done_accounts || 0));
    window.MX.chooseRunModeModal({
      title: '▶ Bật Auto Xoay Vòng — Chọn Chế Độ',
      subtitle: `Sẽ tự mở & xoay vòng ${pendingCnt} nick chưa đạt mốc (giới hạn ${maxTabs} luồng song song).`,
      onChoose: async (mode) => {
        try {
          await window.MX.api.ToggleAutoRun(true, mode);
          window.MX.state.summary.auto_running = true;
          window.MX.state.summary.auto_run_mode = mode;
          renderGlobalChrome();
          window.MX.toast(
            mode === 'headless'
              ? `👻 Đã bật Auto Xoay Vòng — Chạy ẩn tab Rust IOCP (tối đa ${maxTabs} luồng)!`
              : `👁 Đã bật Auto Xoay Vòng — Chạy hiện tab cửa sổ game (tối đa ${maxTabs} luồng)!`,
            'ok'
          );
        } catch (err) {
          window.MX.toast(String(err), 'err');
        }
      },
    });
  };

  document.getElementById('btn-stop-all').onclick = async () => {
    try {
      await window.MX.api.StopAllTabs();
      window.MX.toast('Đã đóng toàn bộ cửa sổ game.');
    } catch (err) {
      window.MX.toast(String(err), 'err');
    }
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

  const maxTabsEl = document.getElementById('topbar-max-tabs');
  if (maxTabsEl) {
    const commitMaxTabs = async () => {
      let n = parseInt(maxTabsEl.value, 10);
      if (Number.isNaN(n) || n < 1) n = 1;
      if (n > 2000) n = 2000;
      maxTabsEl.value = String(n);
      try {
        const applied = await window.MX.api.SetMaxTabs(n);
        const val = Number(applied || n);
        window.MX.state.settings = window.MX.state.settings || {};
        window.MX.state.settings.max_tabs = val;
        window.MX.state.summary = window.MX.state.summary || {};
        window.MX.state.summary.max_tabs = val;
        document.getElementById('kpi-running').textContent = `${window.MX.state.summary.running_tabs || 0} / ${val}`;
        if (window.MX.state.activeTab === 'settings') {
          window.MX.SettingsTab.render();
        }
        window.MX.toast(`🚀 Đã đặt giới hạn chạy tối đa ${val} luồng song song!`, 'ok');
      } catch (err) {
        window.MX.toast(String(err), 'err');
      }
    };
    maxTabsEl.onchange = commitMaxTabs;
    maxTabsEl.onkeydown = (ev) => {
      if (ev.key === 'Enter') {
        maxTabsEl.blur();
      }
    };
  }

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
        if (window.MX.state.activeTab === 'settings') {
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

  // Cầu chì đồng bộ dự phòng mỗi 3s: đảm bảo kể cả khi thêm acc mới hoặc tắt/bật tab trên trình duyệt nền vẫn nhận đủ 100% data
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
