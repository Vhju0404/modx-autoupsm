// Tab 3 (dưới cùng): 🏆 Setup Tới Win DT — Dữ liệu & Cài đặt tách biệt 100% với Tab 1
// Chỉ áp dụng cho acc đã xong NV #16 (Thách Đấu thắng 10 người) -> cày & hoàn thành NV #19 (Tambourine · Drum · Akkuman -> NV #20)
window.MX = window.MX || {};

window.MX.WinDtTab = (function () {
  const ui = {
    initialized: false,
    subTab: 'accounts', // 'accounts' | 'config'
    filter: 'all', // all | running | pending | done | error
    search: '',
    selected: new Set(),
    cfgRenderedOnce: false,
  };

  function getSnap() {
    return (window.MX.state && window.MX.state.windt) || { config: {}, rows: [], summary: {} };
  }

  function stageMeta(cfg) {
    const st = (cfg && cfg.target_stage) || 'nv19_done';
    if (st === 'nv20_15m') return { short: 'NV #20.0 · 15M', title: 'Qua NV #20.0 — Đạt 15.000.000 SM (tới bước Đại Hội Võ Thuật)', badge: '✓ XONG 15M' };
    if (st === 'nv20_dhvt') return { short: 'NV #20 · ĐHVT', title: 'Xong NV #20 — Thắng vòng 2 Đại Hội Võ Thuật (lên NV #21 · Auto ĐHVT)', badge: '✓ XONG ĐHVT', dhvt: true };
    if (st === 'nv21_trung_uy' || st === 'nv20_trung_uy') return { short: 'NV #21 · Trung Úy', title: 'Xong NV #21 — Tiêu diệt Trung Úy Trắng trong Doanh Trại (lên NV #22)', badge: '✓ XONG TR.ÚY', dhvt: true };
    return { short: 'NV #17–19', title: 'Xong NV #17–19 — Akkuman · Tambourine · Drum (lên NV #20)', badge: '✓ XONG NV#19', dhvt: false };
  }

  function fmtCd(sec) {
    const s = Math.max(0, Math.floor(sec || 0));
    const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), r = s % 60;
    const p = (n) => String(n).padStart(2, '0');
    return h > 0 ? `${p(h)}:${p(m)}:${p(r)}` : `${p(m)}:${p(r)}`;
  }

  function serverOpts(sel) {
    return (window.MX.state.servers || []).map((s) =>
      `<option value="${window.MX.esc(s.id)}" ${s.id === sel ? 'selected' : ''}>${window.MX.esc(s.name)}</option>`
    ).join('');
  }

  function proxyOpts(sel) {
    const privOn = window.MX.privacy.isOn();
    const out = [
      `<option value="auto" ${sel === 'auto' ? 'selected' : ''}>Tự động phân bổ (Proxy Manager)</option>`,
      `<option value="home" ${sel === 'home' ? 'selected' : ''}>Home (IP gốc máy)</option>`,
      `<option value="custom" ${sel === 'custom' ? 'selected' : ''}>🌐 Proxy riêng (nhập bên dưới)</option>`,
    ];
    (window.MX.state.proxies || []).forEach((p, idx) => {
      const lbl = privOn ? `Proxy #${idx + 1} (••• · ${p.status})` : `${p.host}:${p.port} (${p.status})`;
      out.push(`<option value="${window.MX.esc(p.id)}" ${p.id === sel ? 'selected' : ''}>${window.MX.esc(lbl)}</option>`);
    });
    return out.join('');
  }

  function render(force) {
    const root = document.getElementById('tab-windt');
    if (!root) return;
    if (!ui.initialized) {
      root.innerHTML = `
        <div class="windt-banner">
          <div>
            <b id="wdt-banner-title">🏆 SETUP TỚI WIN DT — Xong NV #19 (Tambourine M6 · Drum M10 · Akkuman M19 → NV #20)</b><br/>
            <span>⚠️ <b>Chỉ áp dụng cho acc đã xong NV #16 (Thách Đấu 10 người)</b>. Dữ liệu, luồng chạy &amp; xoay vòng tách biệt 100% Tab 1. Không setup gì mặc định up <b>HP 10.000 · KI 1.000 · SĐ 300</b> rồi chạy theo mục tiêu đã chọn.</span>
          </div>
          <label class="check-row" style="margin:0;white-space:nowrap;">
            <input type="checkbox" id="wdt-autostart-fed" />
            ⚡ Tự chạy khi Tab 1 nạp sang
          </label>
        </div>

        <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap;flex-shrink:0;">
          <div class="subtab-bar" id="wdt-subtabs">
            <button type="button" class="subtab-btn active" data-sub="accounts">📋 Dàn Acc Win DT (<span id="wdt-cnt-tab">0</span>)</button>
            <button type="button" class="subtab-btn" data-sub="config">⚙️ Cài Đặt Theo Chặng (1 → 2 → 3 → 4 · Chung)</button>
          </div>
          <span class="small-sub" id="wdt-kpi-line">Tổng: 0 · Đang chạy: 0/10 · Xong: 0 · Lỗi: 0</span>
        </div>

        <div id="wdt-dhvt-bar" style="display:none;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap;padding:7px 11px;border-radius:8px;border:1px solid rgba(56,189,248,0.32);background:rgba(14,165,233,0.08);font-size:12px;flex-shrink:0;"></div>

        <div id="wdt-view-accounts" style="display:flex;flex-direction:column;gap:8px;flex:1;min-height:0;">
          <div class="toolbar">
            <div class="toolbar-group">
              <input type="text" id="wdt-search" placeholder="🔍 Tìm tài khoản, nhân vật, bang, map..." style="width:210px;" />
              <div class="chip-bar" id="wdt-chips">
                <button class="chip active" data-f="all">Tất cả</button>
                <button class="chip" data-f="running">Đang chạy</button>
                <button class="chip" data-f="pending">Chưa xong</button>
                <button class="chip" data-f="done" id="wdt-chip-done">✓ Xong NV #19</button>
                <button class="chip" data-f="error">⚠ Lỗi</button>
              </div>
            </div>
            <div class="toolbar-group">
              <label style="display:inline-flex;align-items:center;gap:5px;font-size:12px;color:var(--text-dim);margin:0;">
                🚀 Luồng:
                <input type="number" id="wdt-max-tabs" value="10" min="1" max="500" style="width:56px;padding:3px 6px;" title="Số luồng Win DT chạy song song tối đa (1–500)" />
              </label>
              <button class="btn btn-primary btn-sm" id="btn-wdt-auto-vis" title="Tự động xoay vòng Win DT có hình theo đúng số Luồng">🔄 Xoay Hiện</button>
              <button class="btn btn-sky btn-sm" id="btn-wdt-auto-hl" title="Tự động xoay vòng Win DT chạy ẩn theo đúng số Luồng">🔄 Xoay Ẩn</button>
              <button class="btn btn-danger-ghost btn-sm" id="btn-wdt-auto-stop" style="display:none;">⏸ Dừng Xoay</button>
              <button class="btn btn-secondary btn-sm" id="btn-wdt-add">＋ Nhập Acc</button>
              <button class="btn btn-sky btn-sm" id="btn-wdt-run-hl">👻 Chạy Ẩn</button>
              <button class="btn btn-secondary btn-sm" id="btn-wdt-run-vis">👁 Chạy Hiện</button>
              <button class="btn btn-danger-ghost btn-sm" id="btn-wdt-stop">⏹ Dừng</button>
              <button class="btn btn-secondary btn-sm" id="btn-wdt-reset">↺ Reset</button>
              <button class="btn btn-secondary btn-sm" id="btn-wdt-export">⤓ Xuất</button>
              <button class="btn btn-danger btn-sm" id="btn-wdt-del" disabled>🗑 Xóa</button>
            </div>
          </div>
          <div class="table-wrap" style="flex:1;min-height:200px;">
            <table class="data-table">
              <thead>
                <tr>
                  <th style="width:24px;"><input type="checkbox" id="wdt-chk-all" /></th>
                  <th style="width:28px;">#</th>
                  <th>Tài khoản / Nhân vật</th>
                  <th>Server · Bang</th>
                  <th>Map · Khu</th>
                  <th>SM · Chỉ số gốc</th>
                  <th>NV #</th>
                  <th>Trạng thái</th>
                  <th style="width:96px;">Thao tác</th>
                </tr>
              </thead>
              <tbody id="wdt-tbody"></tbody>
            </table>
          </div>
        </div>

        <div id="wdt-view-config" style="display:none;flex-direction:column;gap:10px;overflow:auto;"></div>
      `;
      bindStaticEvents();
      ui.initialized = true;
    }

    paintAccounts();
    if (ui.subTab === 'config' && (force || !ui.cfgRenderedOnce)) {
      renderConfigView();
      ui.cfgRenderedOnce = true;
    }
  }

  function bindStaticEvents() {
    document.getElementById('wdt-subtabs').addEventListener('click', (e) => {
      const btn = e.target.closest('.subtab-btn');
      if (!btn) return;
      ui.subTab = btn.dataset.sub;
      document.querySelectorAll('#wdt-subtabs .subtab-btn').forEach((b) => b.classList.toggle('active', b === btn));
      document.getElementById('wdt-view-accounts').style.display = ui.subTab === 'accounts' ? 'flex' : 'none';
      document.getElementById('wdt-view-config').style.display = ui.subTab === 'config' ? 'flex' : 'none';
      if (ui.subTab === 'config') {
        renderConfigView();
        ui.cfgRenderedOnce = true;
      }
    });

    document.getElementById('wdt-autostart-fed').onchange = async (e) => {
      const cfg = { ...(getSnap().config || {}), auto_start_fed: e.target.checked };
      try {
        await window.MX.api.SaveWinDtConfig(cfg);
        window.MX.toast(e.target.checked ? '⚡ Bật tự chạy khi Tab 1 nạp acc sang Win DT.' : 'Đã tắt tự chạy khi nạp sang.', 'ok');
      } catch (err) { window.MX.toast(String(err), 'err'); }
    };

    document.getElementById('wdt-search').oninput = (e) => { ui.search = e.target.value; paintAccounts(); };
    document.getElementById('wdt-chips').addEventListener('click', (e) => {
      const btn = e.target.closest('.chip');
      if (!btn) return;
      ui.filter = btn.dataset.f;
      document.querySelectorAll('#wdt-chips .chip').forEach((c) => c.classList.toggle('active', c === btn));
      paintAccounts();
    });

    document.getElementById('wdt-chk-all').onchange = (e) => {
      const rows = getFilteredRows();
      if (e.target.checked) rows.forEach((r) => ui.selected.add(r.account.id));
      else rows.forEach((r) => ui.selected.delete(r.account.id));
      paintAccounts();
    };

    document.getElementById('wdt-tbody').addEventListener('change', (e) => {
      const chk = e.target.closest('.wdt-chk');
      if (!chk) return;
      if (chk.checked) ui.selected.add(chk.dataset.id);
      else ui.selected.delete(chk.dataset.id);
      updateDelBtn();
    });

    document.getElementById('wdt-tbody').addEventListener('click', async (e) => {
      const btn = e.target.closest('button[data-act]');
      if (!btn) return;
      const id = btn.dataset.id;
      const act = btn.dataset.act;
      try {
        if (act === 'hl') await window.MX.api.StartWinDtHeadless([id]);
        else if (act === 'vis') await window.MX.api.StartWinDtVisible([id]);
        else if (act === 'stop') await window.MX.api.StopWinDtAccounts([id]);
        else if (act === 'peek') {
          await window.MX.api.PeekWinDtAccount(id);
          window.MX.toast('👁 Đang mở Soi Tab Win DT (đóng X tự lặn lại Rust ngầm)!', 'ok');
        } else if (act === 'role') {
          const next = btn.dataset.next || 'fighter';
          await window.MX.api.SetWinDtAccountDhvtRole(id, next);
          window.MX.toast(next === 'feeder' ? '🛡️ Đã đổi sang Acc Kẹp ĐHVT' : '⚔️ Đã đổi sang Acc Đánh ĐHVT', 'ok');
        }
      } catch (err) { window.MX.toast(String(err), 'err'); }
    });

    const targetIds = () => {
      const sel = Array.from(ui.selected);
      if (sel.length > 0) return sel;
      return getFilteredRows().map((r) => r.account.id);
    };

    document.getElementById('wdt-max-tabs').onchange = async (e) => {
      const n = Math.max(1, Math.min(500, parseInt(e.target.value, 10) || 10));
      e.target.value = String(n);
      try {
        await window.MX.api.SetWinDtMaxTabs(n);
        window.MX.toast(`🚀 Đã lưu Luồng Win DT = ${n} tab.`, 'ok');
      } catch (err) { window.MX.toast(String(err), 'err'); }
    };
    document.getElementById('btn-wdt-auto-vis').onclick = async () => {
      try {
        await window.MX.api.SetWinDtAutoRunning(true, 'visible');
        window.MX.toast('🔄 Bật Auto Xoay Vòng Win DT (Chạy Hiện)!', 'ok');
      } catch (e) { window.MX.toast(String(e), 'err'); }
    };
    document.getElementById('btn-wdt-auto-hl').onclick = async () => {
      try {
        await window.MX.api.SetWinDtAutoRunning(true, 'headless');
        window.MX.toast('🔄 Bật Auto Xoay Vòng Win DT (Chạy Ẩn)!', 'ok');
      } catch (e) { window.MX.toast(String(e), 'err'); }
    };
    document.getElementById('btn-wdt-auto-stop').onclick = async () => {
      try {
        await window.MX.api.SetWinDtAutoRunning(false, '');
        window.MX.toast('⏸ Đã tạm dừng Auto Xoay Vòng Win DT.', 'info');
      } catch (e) { window.MX.toast(String(e), 'err'); }
    };

    document.getElementById('btn-wdt-add').onclick = openAddModal;
    document.getElementById('btn-wdt-run-hl').onclick = async () => {
      const ids = targetIds();
      if (!ids.length) { window.MX.toast('Chưa có acc Win DT nào!', 'info'); return; }
      try {
        await window.MX.api.StartWinDtHeadless(ids);
        window.MX.toast(`👻 Đang chạy ẩn ${ids.length} acc Win DT!`, 'ok');
      } catch (e) { window.MX.toast(String(e), 'err'); }
    };
    document.getElementById('btn-wdt-run-vis').onclick = async () => {
      const ids = targetIds();
      if (!ids.length) { window.MX.toast('Chưa có acc Win DT nào!', 'info'); return; }
      try {
        await window.MX.api.StartWinDtVisible(ids);
        window.MX.toast(`👁 Đang chạy hiện ${ids.length} acc Win DT!`, 'ok');
      } catch (e) { window.MX.toast(String(e), 'err'); }
    };
    document.getElementById('btn-wdt-stop').onclick = async () => {
      const ids = Array.from(ui.selected);
      try {
        if (ids.length) await window.MX.api.StopWinDtAccounts(ids);
        else await window.MX.api.StopAllWinDt();
        window.MX.toast('⏹ Đã dừng tab Win DT.');
      } catch (e) { window.MX.toast(String(e), 'err'); }
    };
    document.getElementById('btn-wdt-reset').onclick = async () => {
      const ids = targetIds();
      if (!ids.length) return;
      try {
        await window.MX.api.ResetWinDtDone(ids);
        window.MX.toast(`↺ Đã reset trạng thái xong cho ${ids.length} acc Win DT.`, 'ok');
        await window.MX.refreshBootstrap();
      } catch (e) { window.MX.toast(String(e), 'err'); }
    };
    document.getElementById('btn-wdt-del').onclick = async () => {
      const ids = Array.from(ui.selected);
      if (!ids.length || !confirm(`Xóa ${ids.length} acc khỏi danh sách Win DT? (Không ảnh hưởng Tab 1)`)) return;
      try {
        await window.MX.api.DeleteWinDtAccounts(ids);
        ui.selected.clear();
        window.MX.toast(`Đã xóa ${ids.length} acc Win DT.`);
        await window.MX.refreshBootstrap();
      } catch (e) { window.MX.toast(String(e), 'err'); }
    };
    document.getElementById('btn-wdt-export').onclick = async () => {
      if (window.MX.privacy.isOn()) { window.MX.toast('🙈 Tắt Che TK trước khi xuất acc nhé!', 'info'); return; }
      try {
        const txt = await window.MX.api.ExportWinDtAccountsText(ui.filter === 'done');
        window.MX.modal.open('⤓ Xuất Danh Sách Acc Win DT', `<textarea id="wdt-exp-ta" rows="10" readonly>${window.MX.esc(txt || '')}</textarea>`, [
          { label: 'Đóng', cls: 'btn-secondary', onClick: () => window.MX.modal.close() },
          {
            label: '📋 Copy',
            cls: 'btn-primary',
            onClick: async () => {
              const ta = document.getElementById('wdt-exp-ta');
              if (!ta) return;
              try { await navigator.clipboard.writeText(ta.value); }
              catch (_) { ta.select(); document.execCommand('copy'); }
              window.MX.toast('📋 Đã copy!', 'ok');
            },
          },
        ]);
      } catch (e) { window.MX.toast(String(e), 'err'); }
    };
  }

  function getFilteredRows() {
    const rows = getSnap().rows || [];
    const q = ui.search.trim().toLowerCase();
    return rows.filter((r) => {
      const a = r.account;
      const rt = r.runtime;
      if (ui.filter === 'running' && !rt.running) return false;
      if (ui.filter === 'pending' && a.done) return false;
      if (ui.filter === 'done' && !a.done) return false;
      if (ui.filter === 'error' && !(rt.fsm_state === 'ERROR' || rt.last_error)) return false;
      if (q) {
        const hay = `${a.username} ${r.server_name} ${rt.char_name || ''} ${rt.clan_name || ''} ${rt.map_name || ''} ${rt.status_text || ''}`.toLowerCase();
        if (!hay.includes(q)) return false;
      }
      return true;
    });
  }

  function updateDelBtn() {
    const b = document.getElementById('btn-wdt-del');
    if (b) b.disabled = ui.selected.size === 0;
  }

  function paintAccounts() {
    const snap = getSnap();
    const sum = snap.summary || {};
    const cfg = snap.config || {};
    const allRows = snap.rows || [];
    const rows = getFilteredRows();
    const esc = window.MX.esc;
    const priv = window.MX.privacy;

    const meta = stageMeta(cfg);
    const maxTabs = sum.max_tabs || cfg.max_tabs || 10;
    const autoOn = Boolean(sum.auto_running);
    const autoModeLbl = sum.auto_run_mode === 'visible' ? 'Hiện' : 'Ẩn';

    const bTitle = document.getElementById('wdt-banner-title');
    if (bTitle) bTitle.textContent = `🏆 SETUP TỚI WIN DT — ${meta.title}`;
    const chipDone = document.getElementById('wdt-chip-done');
    if (chipDone) chipDone.textContent = `✓ Xong ${meta.short}`;
    const autoEl = document.getElementById('wdt-autostart-fed');
    if (autoEl) autoEl.checked = Boolean(cfg.auto_start_fed);
    const mtEl = document.getElementById('wdt-max-tabs');
    if (mtEl && document.activeElement !== mtEl) mtEl.value = String(maxTabs);
    const btnAutoVis = document.getElementById('btn-wdt-auto-vis');
    const btnAutoHl = document.getElementById('btn-wdt-auto-hl');
    const btnAutoStop = document.getElementById('btn-wdt-auto-stop');
    if (btnAutoVis) btnAutoVis.style.display = autoOn ? 'none' : '';
    if (btnAutoHl) btnAutoHl.style.display = autoOn ? 'none' : '';
    if (btnAutoStop) {
      btnAutoStop.style.display = autoOn ? '' : 'none';
      btnAutoStop.textContent = `⏸ Dừng Xoay (${autoModeLbl} · ${sum.running || 0}/${maxTabs})`;
    }
    const cntEl = document.getElementById('wdt-cnt-tab');
    if (cntEl) cntEl.textContent = String(allRows.length);
    const kpiEl = document.getElementById('wdt-kpi-line');
    if (kpiEl) {
      const powTag = (cfg.target_power_enabled && Number(cfg.target_power || 0) > 0)
        ? ` + ≥${window.MX.fmtPower ? window.MX.fmtPower(cfg.target_power) : cfg.target_power} SM` : '';
      const slpTag = sum.sleeping ? ` · Ngủ hẹn giờ: ${sum.sleeping}` : '';
      const ringTag = sum.in_ring ? ` · Trên đài: ${sum.in_ring}` : '';
      kpiEl.textContent = `Tổng: ${sum.total || allRows.length} (tự nạp: ${sum.auto_fed || 0}) · Đang chạy: ${sum.running || 0}/${maxTabs}${slpTag}${ringTag} · Xong ${meta.short}${powTag}: ${sum.done || 0} · Lỗi: ${sum.error || 0}`;
    }
    const dhvtBar = document.getElementById('wdt-dhvt-bar');
    if (dhvtBar) {
      const ds = snap.dhvt_schedule || {};
      if (meta.dhvt && ds.server_clock) {
        dhvtBar.style.display = 'flex';
        const modeTxt = ds.wait_mode === 'farm' ? '⚔️ Cày chờ giờ'
          : (ds.wait_mode === 'map52' ? '🏟️ Đứng Map 52' : `💤 Hẹn giờ ON/OFF (bật sớm ${ds.wake_before_min ?? 2}p)`);
        const pCls = ds.phase === 'register' ? 'b-done' : (ds.phase === 'fighting' ? 'b-farm' : 'b-sky');
        dhvtBar.innerHTML = `
          <div>🏟️ <b>Auto ĐHVT:</b> ${esc(ds.tournament_names || '')} <span class="small-sub">(${esc(ds.hours_text || '')})</span> · <b>${esc(ds.phase_label || '')}</b> · Giờ VN (UTC+7): <code>${esc(ds.server_clock)}</code></div>
          <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap;">
            <span class="badge b-idle">${modeTxt}</span>
            <span class="badge ${pCls}">${esc(ds.next_event_label || 'Chờ')} · ${fmtCd(ds.countdown_sec)}</span>
          </div>`;
      } else {
        dhvtBar.style.display = 'none';
      }
    }

    const valid = new Set(allRows.map((r) => r.account.id));
    for (const id of Array.from(ui.selected)) if (!valid.has(id)) ui.selected.delete(id);

    const tbody = document.getElementById('wdt-tbody');
    if (!tbody) return;
    if (rows.length === 0) {
      tbody.innerHTML = `<tr><td colspan="9" style="text-align:center;padding:30px;color:var(--text-dim);">Chưa có acc nào trong Win DT — acc xong NV #16 ở Tab 1 sẽ tự nạp vào đây, hoặc bấm <b>＋ Nhập Acc Win DT</b> để thêm tay.</td></tr>`;
      updateDelBtn();
      return;
    }

    const fmt = (n) => (window.MX.fmtPower ? window.MX.fmtPower(n) : Number(n || 0).toLocaleString('vi-VN'));
    tbody.innerHTML = rows.map((r, idx) => {
      const a = r.account;
      const rt = r.runtime;
      const chk = ui.selected.has(a.id);
      const inGame = rt.running && rt.connected && Boolean(rt.char_name);
      const userDisp = priv.isOn() ? `WinDT #${idx + 1}` : a.username;
      const charDisp = priv.isOn() ? (rt.char_name ? 'Nhân vật •••' : '—') : (rt.char_name || '—');
      const clanDisp = rt.clan_name ? (priv.isOn() ? 'Bang •••' : rt.clan_name) : '—';
      const userPill = a.is_guest_user ? ` <span class="badge b-sky" style="font-size:9.5px;padding:1px 4px;">User</span>` : '';
      const flagPill = (inGame && Number(rt.c_flag || 0) > 0)
        ? (Number(rt.c_flag) === 8
            ? ` <span class="badge b-err" style="font-size:9.5px;padding:1px 4px;">🏴CĐ</span>`
            : ` <span class="badge b-buff" style="font-size:9.5px;padding:1px 4px;">🚩C#${rt.c_flag}</span>`)
        : '';
      const pow = Math.max(Number(rt.power || 0), Number(a.reached_power || 0));
      const tid = Math.max(Number(rt.task_id || 0), Number(a.reached_task || 0));
      const tidx = (Number(rt.task_id || 0) > 0) ? Number(rt.task_index || 0) : Number(a.reached_task_index || 0);
      const taskLabel = tid > 0 ? (tid >= 20 ? `NV #${tid}.${tidx}` : `NV #${tid}`) : 'NV #0';
      const wins = Math.max(Number(rt.dhvt_wins || 0), Number(a.dhvt_wins || 0));
      const losses = Math.max(Number(rt.dhvt_losses || 0), Number(a.dhvt_losses || 0));
      const wlSub = (meta.dhvt && (wins > 0 || losses > 0)) ? `<div class="small-sub">${wins}W / ${losses}L</div>` : '';
      const isFeeder = (a.dhvt_role || '').toLowerCase() === 'feeder';
      const roleBtn = meta.dhvt
        ? ` <button type="button" class="badge ${isFeeder ? 'b-buff' : 'b-sky'}" data-act="role" data-id="${esc(a.id)}" data-next="${isFeeder ? 'fighter' : 'feeder'}" style="cursor:pointer;border:none;font-size:9.5px;padding:1px 5px;" title="Bấm để đổi vai trò ĐHVT giữa Đánh và Kẹp">${isFeeder ? '🛡️ Kẹp' : '⚔️ Đánh'}</button>`
        : '';
      const statLine = inGame ? `HP:${fmt(rt.hp_goc)} · KI:${fmt(rt.mp_goc)} · SĐ:${rt.sd_goc || 0}` : (rt.sleeping ? '💤 Đang ngủ hẹn giờ ĐHVT' : 'Chưa vào game');
      const stBadge = a.done
        ? `<span class="badge b-done">${esc(meta.badge)}</span>`
        : (rt.fsm_state === 'ERROR'
            ? `<span class="badge b-err">⚠ LỖI</span>`
            : (rt.sleeping
                ? `<span class="badge b-sky">💤 HẸN GIỜ</span>`
                : (rt.dhvt_in_ring
                    ? `<span class="badge b-done">🏟️ TRÊN ĐÀI</span>`
                    : (rt.running
                        ? `<span class="badge b-farm">${esc(rt.fsm_state || 'CHẠY')}</span>`
                        : `<span class="badge b-idle">● NGHỈ</span>`))));
      const stTxt = priv.maskText(rt.status_text || a.done_reason || '');
      return `
        <tr class="${chk ? 'selected' : ''}">
          <td><input type="checkbox" class="wdt-chk" data-id="${esc(a.id)}" ${chk ? 'checked' : ''} /></td>
          <td class="text-dim">${idx + 1}</td>
          <td><div><b>${esc(userDisp)}</b>${userPill}${roleBtn}${flagPill}</div><span class="small-sub">${esc(charDisp)}</span></td>
          <td><div>${esc(r.server_name || a.server_id)}</div><span class="small-sub text-gold">🏰 ${esc(clanDisp)}</span></td>
          <td>${inGame ? `<b>${esc(rt.map_name || ('Map ' + rt.map_id))}</b><div class="small-sub">K${rt.zone_id}</div>` : '<span class="text-dim">—</span>'}</td>
          <td><b class="text-sky">⚡ ${fmt(pow)}</b><div class="small-sub">${statLine}</div></td>
          <td><b>${taskLabel}</b>${wlSub}</td>
          <td>${stBadge}<div class="small-sub cell-trunc" style="max-width:170px;" title="${esc(stTxt)}">${esc(stTxt)}</div></td>
          <td>
            <div class="act-btns">
              ${rt.running
                ? `<button class="btn btn-xs btn-danger-ghost" data-act="stop" data-id="${esc(a.id)}" title="Dừng">⏹</button>
                   <button class="btn btn-xs btn-sky" data-act="peek" data-id="${esc(a.id)}" title="👁 Soi Tab Win DT">👁</button>`
                : `<button class="btn btn-xs btn-sky" data-act="hl" data-id="${esc(a.id)}" title="Chạy ẩn">👻</button>
                   <button class="btn btn-xs btn-success" data-act="vis" data-id="${esc(a.id)}" title="Chạy hiện">▶</button>`}
            </div>
          </td>
        </tr>
      `;
    }).join('');
    updateDelBtn();
  }

  function renderConfigView() {
    const box = document.getElementById('wdt-view-config');
    if (!box || !window.MX.WinDtCfgUI) return;
    window.MX.WinDtCfgUI.render(box, getSnap());
  }

  function openAddModal() {
    const defSv = (window.MX.state.servers || [])[0]?.id || 'sv1';
    const body = `
      <div class="small-sub" style="margin-bottom:8px;color:#fde68a;">
        ⚠️ Chỉ nhập acc <b>đã hoàn thành NV #16 (Thách Đấu thắng 10 người)</b>. Acc chưa xong NV #16 sẽ bị chặn an toàn khi chạy.
      </div>
      <div class="field">
        <label>Dán danh sách acc Win DT (hỗ trợ <code>tk|mk|sv</code> · <code>User||sv</code> · <code>User|sv</code> · <code>User</code>)</label>
        <textarea id="wdtm-raw" rows="6" placeholder="acc01|matkhau01|sv7&#10;User16325001||sv7&#10;User16325002|sv7"></textarea>
      </div>
      <div class="form-grid">
        <div class="field"><label>Server mặc định</label><select id="wdtm-sv">${serverOpts(defSv)}</select></div>
        <div class="field"><label>Nhóm / Tag</label><input type="text" id="wdtm-tag" placeholder="Vd: WinDT-Lo1" /></div>
        <div class="field" style="grid-column:span 2;">
          <label>Proxy</label>
          <select id="wdtm-prx">${proxyOpts('auto')}</select>
          <input type="text" id="wdtm-cprx" placeholder="Tùy chọn: dán proxy riêng host:port:user:pass" style="margin-top:6px;width:100%;" />
        </div>
      </div>
    `;
    window.MX.modal.open('🏆 Nhập Acc Vào Setup Tới Win DT', body, [
      { label: 'Hủy', cls: 'btn-secondary', onClick: () => window.MX.modal.close() },
      {
        label: 'Thêm Vào Win DT',
        cls: 'btn-primary',
        onClick: async () => {
          const raw = document.getElementById('wdtm-raw').value.trim();
          if (!raw) { window.MX.toast('Chưa nhập tài khoản nào!', 'info'); return; }
          const cprx = document.getElementById('wdtm-cprx').value.trim();
          try {
            const res = await window.MX.api.AddWinDtAccountsBulk({
              raw_text: raw,
              tag: document.getElementById('wdtm-tag').value.trim(),
              server_id: document.getElementById('wdtm-sv').value,
              proxy_id: cprx ? 'custom' : document.getElementById('wdtm-prx').value,
              custom_proxy: cprx,
            });
            window.MX.modal.close();
            window.MX.toast(`🏆 Đã thêm ${res.added} acc Win DT (bỏ qua ${res.skipped}).`, 'ok');
            await window.MX.refreshBootstrap();
          } catch (e) { window.MX.toast(String(e), 'err'); }
        },
      },
    ]);
  }

  return { render };
})();
