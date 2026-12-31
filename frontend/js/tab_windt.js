// Tab 3 (dưới cùng): 🏆 Setup Tới Win DT — Dữ liệu & Cài đặt tách biệt 100% với Tab 1
// Chỉ áp dụng cho acc đã xong NV #16 (Thách Đấu thắng 10 người) -> cày theo từng chặng (1 -> 2 -> 3 -> 4)
window.MX = window.MX || {};

window.MX.WinDtTab = (function () {
  const ui = {
    initialized: false,
    subTab: 'accounts', // 'accounts' | 'stage4' | 'config'
    filter: 'all', // all | running | pending | done | error
    search: '',
    clanFilterKey: '',
    clanFilterLabel: '',
    selected: new Set(),
    cfgRenderedOnce: false,
  };

  function getSnap() {
    return (window.MX.state && window.MX.state.windt) || { config: {}, rows: [], summary: {} };
  }

  function stageMeta(cfg) {
    const M = window.MX.WinDtModals;
    if (M && typeof M.stageMeta === 'function') {
      return M.stageMeta(cfg && cfg.target_stage);
    }
    return { short: 'Chặng 1 · NV#19', title: 'Xong NV #17–19 — Akkuman · Tambourine · Drum (lên NV #20)', badge: '✓ XONG NV#19', dhvt: false };
  }

  function fmtCd(sec) {
    const s = Math.max(0, Math.floor(sec || 0));
    const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), r = s % 60;
    const p = (n) => String(n).padStart(2, '0');
    return h > 0 ? `${p(h)}:${p(m)}:${p(r)}` : `${p(m)}:${p(r)}`;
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
          <div style="display:flex;align-items:center;gap:10px;flex-wrap:wrap;justify-content:flex-end;">
            <div style="display:inline-flex;align-items:center;gap:6px;padding:4px 8px;border-radius:7px;border:1px solid rgba(56,189,248,0.34);background:rgba(14,165,233,0.08);">
              <label class="check-row" style="margin:0;white-space:nowrap;" title="Acc xong chặng hiện tại tự nhảy sang chặng kế tiếp (1 → 2 → 3) và chuyển ngay cả các acc đã Xong chặng cũ">
                <input type="checkbox" id="wdt-auto-advance" />
                ⏩ <b>Tự chuyển chặng tiếp</b>
              </label>
              <select id="wdt-auto-advance-max" style="padding:2px 6px;font-size:11.5px;min-width:130px;" title="Giới hạn chặng cao nhất tự chuyển tới">
                <option value="nv20_15m">tới Chặng 2 · 15M</option>
                <option value="nv20_dhvt" selected>tới Chặng 3 · ĐHVT</option>
                <option value="nv21_trung_uy">tới Chặng 4 · Tr.Úy</option>
              </select>
            </div>
            <label class="check-row" style="margin:0;white-space:nowrap;">
              <input type="checkbox" id="wdt-autostart-fed" />
              ⚡ Tự chạy khi Tab 1 nạp sang
            </label>
          </div>
        </div>

        <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap;flex-shrink:0;">
          <div class="subtab-bar" id="wdt-subtabs">
            <button type="button" class="subtab-btn active" data-sub="accounts">📋 Dàn Acc Win DT (<span id="wdt-cnt-tab">0</span>)</button>
            <button type="button" class="subtab-btn" data-sub="stage4">🏰 Đội Hình Bang · Chặng 4 (<span id="wdt-cnt-s4">0</span>)</button>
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
                <button class="chip active" id="wdt-clan-filter-pill" style="display:none;border-color:rgba(56,189,248,0.55);color:#7dd3fc;" title="Bấm để bỏ lọc theo Bang">✕ Bỏ lọc Bang</button>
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
              <button class="btn btn-secondary btn-sm" id="btn-wdt-assign" title="Gán Mốc Chặng, SM riêng, Vai trò ĐHVT, Map, Khu, Proxy cho các acc đã chọn (hoặc toàn bộ danh sách đang lọc)">🏷️ Gán Mốc</button>
              <button class="btn btn-sky btn-sm" id="btn-wdt-run-hl">👻 Chạy Ẩn</button>
              <button class="btn btn-secondary btn-sm" id="btn-wdt-run-vis">👁 Chạy Hiện</button>
              <button class="btn btn-danger-ghost btn-sm" id="btn-wdt-stop">⏹ Dừng</button>
              <button class="btn btn-secondary btn-sm" id="btn-wdt-reset">↺ Reset</button>
              <button class="btn btn-secondary btn-sm" id="btn-wdt-export">⤓ Xuất</button>
              <button class="btn btn-danger btn-sm" id="btn-wdt-del" disabled>🗑 Xóa</button>
            </div>
          </div>

          <div class="bulk-bar hidden" id="wdt-bulk-bar">
            <strong id="wdt-bulk-count" class="text-gold">Đã chọn 0</strong>
            <button class="btn btn-xs btn-primary" data-wbulk="assign">🏷️ Gán Mốc &amp; Setting</button>
            <button class="btn btn-xs btn-sky" data-wbulk="hl">👻 Chạy Ẩn</button>
            <button class="btn btn-xs btn-secondary" data-wbulk="vis">👁 Chạy Hiện</button>
            <button class="btn btn-xs btn-danger-ghost" data-wbulk="stop">⏹ Dừng</button>
            <button class="btn btn-xs btn-secondary" data-wbulk="reset">↺ Reset Xong</button>
            <select id="wdt-bulk-hot" class="bulk-select" title="Gửi lệnh nhanh xuống các acc Win DT đang chọn">
              <option value="">⚡ Lệnh nhanh ▾</option>
              <option value="reset_xmap">🔄 Reset Xmap (gỡ kẹt map)</option>
              <option value="switch_zone">🔀 Đổi khu trống</option>
              <option value="force_store">🏠 Ép cất đồ</option>
              <option value="force_sell">💰 Ép bán rác</option>
              <option value="flag_8">🏴 Bật Cờ Đen (+10% TNSM)</option>
              <option value="flag_0">🏳 Tắt Cờ PK</option>
              <option value="pause">⏸ Tạm dừng Auto</option>
              <option value="resume">▶ Tiếp tục Auto</option>
            </select>
            <button class="btn btn-xs btn-danger" data-wbulk="delete">🗑 Xóa</button>
            <button class="btn btn-xs btn-secondary" id="btn-wdt-clear-sel">✕ Bỏ chọn</button>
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
                  <th>NV # · Mốc Gán</th>
                  <th>Trạng thái</th>
                  <th style="width:146px;">Thao tác</th>
                </tr>
              </thead>
              <tbody id="wdt-tbody"></tbody>
            </table>
          </div>
        </div>

        <div id="wdt-view-stage4" style="display:none;flex-direction:column;gap:10px;overflow:auto;flex:1;min-height:0;padding-bottom:44px;"></div>

        <div id="wdt-view-config" style="display:none;flex-direction:column;gap:10px;overflow:auto;padding-bottom:44px;"></div>
      `;
      bindStaticEvents();
      ui.initialized = true;
    }

    paintAccounts();
    if (ui.subTab === 'stage4') {
      renderStage4View();
    } else if (ui.subTab === 'config' && (force || !ui.cfgRenderedOnce)) {
      renderConfigView();
      ui.cfgRenderedOnce = true;
    }
  }

  async function executeBulkAction(act, ids) {
    if (!ids || !ids.length) {
      window.MX.toast('Chưa có acc Win DT nào!', 'info');
      return;
    }
    try {
      if (act === 'edit') {
        window.MX.WinDtModals.openEditModal(ids[0]);
      } else if (act === 'assign') {
        window.MX.WinDtModals.openBulkAssignModal(ids);
      } else if (act === 'hl') {
        await window.MX.api.StartWinDtHeadless(ids);
        window.MX.toast(`👻 Đang chạy ẩn ${ids.length} acc Win DT!`, 'ok');
      } else if (act === 'vis') {
        await window.MX.api.StartWinDtVisible(ids);
        window.MX.toast(`👁 Đang chạy hiện ${ids.length} acc Win DT!`, 'ok');
      } else if (act === 'stop') {
        await window.MX.api.StopWinDtAccounts(ids);
        window.MX.toast(`⏹ Đã dừng ${ids.length} acc Win DT.`);
      } else if (act === 'reset') {
        await window.MX.api.ResetWinDtDone(ids);
        window.MX.toast(`↺ Đã reset trạng thái xong cho ${ids.length} acc Win DT.`, 'ok');
        await window.MX.refreshBootstrap();
      } else if (act === 'delete') {
        if (!confirm(`Xóa ${ids.length} acc khỏi danh sách Win DT? (Không ảnh hưởng Tab 1)`)) return;
        await window.MX.api.DeleteWinDtAccounts(ids);
        ids.forEach((id) => ui.selected.delete(id));
        window.MX.toast(`Đã xóa ${ids.length} acc Win DT.`);
        await window.MX.refreshBootstrap();
      } else if (act.startsWith('hot:')) {
        const sub = act.slice(4);
        const [cmd, arg] = sub === 'flag_8' ? ['set_flag', '8']
          : (sub === 'flag_0' ? ['set_flag', '0'] : [sub, '']);
        const n = await window.MX.api.SendWinDtHotCommand(ids, cmd, arg);
        window.MX.toast(`⚡ Đã gửi lệnh "${cmd}" tới ${n} acc Win DT.`, 'ok');
      }
    } catch (err) { window.MX.toast(String(err), 'err'); }
  }

  function bindStaticEvents() {
    document.getElementById('wdt-subtabs').addEventListener('click', (e) => {
      const btn = e.target.closest('.subtab-btn');
      if (!btn) return;
      ui.subTab = btn.dataset.sub;
      document.querySelectorAll('#wdt-subtabs .subtab-btn').forEach((b) => b.classList.toggle('active', b === btn));
      document.getElementById('wdt-view-accounts').style.display = ui.subTab === 'accounts' ? 'flex' : 'none';
      document.getElementById('wdt-view-stage4').style.display = ui.subTab === 'stage4' ? 'flex' : 'none';
      document.getElementById('wdt-view-config').style.display = ui.subTab === 'config' ? 'flex' : 'none';
      if (ui.subTab === 'stage4') {
        renderStage4View();
      } else if (ui.subTab === 'config') {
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

    const saveAutoAdvance = async () => {
      const advChk = document.getElementById('wdt-auto-advance');
      const advMax = document.getElementById('wdt-auto-advance-max');
      const on = Boolean(advChk && advChk.checked);
      const maxSt = (advMax && advMax.value) || 'nv20_dhvt';
      const beforeDone = Number((getSnap().summary && getSnap().summary.done) || 0);
      const cfg = { ...(getSnap().config || {}), auto_advance_stage: on, auto_advance_max_stage: maxSt };
      try {
        await window.MX.api.SaveWinDtConfig(cfg);
        await window.MX.refreshBootstrap();
        const afterDone = Number((getSnap().summary && getSnap().summary.done) || 0);
        const moved = Math.max(0, beforeDone - afterDone);
        const maxLbl = stageMeta({ target_stage: maxSt }).short;
        if (on) {
          window.MX.toast(
            moved > 0
              ? `⏩ Bật tự chuyển chặng tới ${maxLbl} — đã chuyển ngay ${moved} acc xong chặng cũ sang chặng tiếp!`
              : `⏩ Đã bật tự chuyển chặng tiếp (tối đa ${maxLbl}).`,
            'ok'
          );
        } else {
          window.MX.toast('Đã tắt tự chuyển chặng tiếp.', 'info');
        }
      } catch (err) { window.MX.toast(String(err), 'err'); }
    };
    document.getElementById('wdt-auto-advance').onchange = saveAutoAdvance;
    document.getElementById('wdt-auto-advance-max').onchange = saveAutoAdvance;

    document.getElementById('wdt-search').oninput = (e) => {
      ui.search = e.target.value;
      if (ui.clanFilterKey) { ui.clanFilterKey = ''; ui.clanFilterLabel = ''; }
      paintAccounts();
    };
    document.getElementById('wdt-chips').addEventListener('click', (e) => {
      if (e.target.closest('#wdt-clan-filter-pill')) {
        ui.clanFilterKey = '';
        ui.clanFilterLabel = '';
        paintAccounts();
        return;
      }
      const btn = e.target.closest('.chip');
      if (!btn || !btn.dataset.f) return;
      ui.filter = btn.dataset.f;
      if (ui.clanFilterKey) { ui.clanFilterKey = ''; ui.clanFilterLabel = ''; }
      document.querySelectorAll('#wdt-chips .chip[data-f]').forEach((c) => c.classList.toggle('active', c === btn));
      paintAccounts();
    });

    document.getElementById('wdt-chk-all').onchange = (e) => {
      const rows = getFilteredRows();
      if (e.target.checked) rows.forEach((r) => ui.selected.add(r.account.id));
      else rows.forEach((r) => ui.selected.delete(r.account.id));
      paintAccounts();
    };

    const tbody = document.getElementById('wdt-tbody');
    tbody.addEventListener('change', (e) => {
      const chk = e.target.closest('.wdt-chk');
      if (!chk) return;
      if (chk.checked) ui.selected.add(chk.dataset.id);
      else ui.selected.delete(chk.dataset.id);
      const tr = chk.closest('tr');
      if (tr) tr.classList.toggle('selected', chk.checked);
      updateSelectionChrome();
    });

    tbody.addEventListener('click', async (e) => {
      const btn = e.target.closest('button[data-act]');
      if (!btn) return;
      const id = btn.dataset.id;
      const act = btn.dataset.act;
      try {
        if (act === 'edit') window.MX.WinDtModals.openEditModal(id);
        else if (act === 'hl') await window.MX.api.StartWinDtHeadless([id]);
        else if (act === 'vis') await window.MX.api.StartWinDtVisible([id]);
        else if (act === 'stop') await window.MX.api.StopWinDtAccounts([id]);
        else if (act === 'focus') await window.MX.api.FocusWindow(id);
        else if (act === 'show_0ms' || act === 'peek') {
          await window.MX.api.SwitchAccountMode([id], true);
          window.MX.toast('👁 Mở cửa sổ 30 FPS Win DT (0ms ngắt mạng — đóng X tự ẩn lại)!', 'ok');
        } else if (act === 'hide_0ms') {
          await window.MX.api.SwitchAccountMode([id], false);
          window.MX.toast('👻 Chuyển chạy ẩn Win DT (0ms ngắt mạng, giữ nguyên phiên)!', 'ok');
        } else if (act === 'stats') {
          if (window.MX.LootTab) window.MX.LootTab.openForAccount(id);
        } else if (act === 'role') {
          const next = btn.dataset.next || 'fighter';
          await window.MX.api.SetWinDtAccountDhvtRole(id, next);
          window.MX.toast(next === 'feeder' ? '🛡️ Đã đổi sang Acc Kẹp ĐHVT' : '⚔️ Đã đổi sang Acc Đánh ĐHVT', 'ok');
        }
      } catch (err) { window.MX.toast(String(err), 'err'); }
    });

    tbody.addEventListener('contextmenu', (e) => {
      const tr = e.target.closest('tr[data-id]');
      if (!tr) return;
      e.preventDefault();
      const id = tr.dataset.id;
      if (!ui.selected.has(id)) {
        ui.selected.clear();
        ui.selected.add(id);
        paintAccounts();
      }
      window.MX.WinDtModals.openContextMenu(e.clientX, e.clientY, Array.from(ui.selected), {
        onAction: (act, ids) => executeBulkAction(act, ids),
      });
    });

    document.getElementById('wdt-bulk-bar').addEventListener('click', (e) => {
      const btn = e.target.closest('button[data-wbulk]');
      if (!btn) return;
      executeBulkAction(btn.dataset.wbulk, Array.from(ui.selected));
    });
    document.getElementById('wdt-bulk-hot').onchange = (e) => {
      const v = e.target.value;
      e.target.value = '';
      if (!v) return;
      executeBulkAction(`hot:${v}`, Array.from(ui.selected));
    };
    document.getElementById('btn-wdt-clear-sel').onclick = () => {
      ui.selected.clear();
      const chkAll = document.getElementById('wdt-chk-all');
      if (chkAll) chkAll.checked = false;
      paintAccounts();
    };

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

    document.getElementById('btn-wdt-add').onclick = () => window.MX.WinDtModals.openAddModal();
    document.getElementById('btn-wdt-assign').onclick = () => window.MX.WinDtModals.openBulkAssignModal(targetIds());
    document.getElementById('btn-wdt-run-hl').onclick = () => executeBulkAction('hl', targetIds());
    document.getElementById('btn-wdt-run-vis').onclick = () => executeBulkAction('vis', targetIds());
    document.getElementById('btn-wdt-stop').onclick = async () => {
      const ids = Array.from(ui.selected);
      try {
        if (ids.length) await window.MX.api.StopWinDtAccounts(ids);
        else await window.MX.api.StopAllWinDt();
        window.MX.toast('⏹ Đã dừng tab Win DT.');
      } catch (e) { window.MX.toast(String(e), 'err'); }
    };
    document.getElementById('btn-wdt-reset').onclick = () => executeBulkAction('reset', targetIds());
    document.getElementById('btn-wdt-del').onclick = () => executeBulkAction('delete', Array.from(ui.selected));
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
      if (ui.clanFilterKey) {
        const cid = Number(rt.clan_id || a.last_clan_id || 0);
        const cname = String(rt.clan_name || a.last_clan_name || '').trim().toLowerCase();
        const k1 = cid > 0 ? `${a.server_id}|c${cid}` : '';
        const k2 = cname ? `${a.server_id}|n:${cname}` : '';
        if (ui.clanFilterKey !== k1 && ui.clanFilterKey !== k2) return false;
      }
      if (q) {
        const hay = `${a.username} ${a.tag || ''} ${r.server_name} ${r.profile_name || ''} ${rt.char_name || ''} ${rt.clan_name || ''} ${a.last_clan_name || ''} ${rt.map_name || ''} ${rt.status_text || ''}`.toLowerCase();
        if (!hay.includes(q)) return false;
      }
      return true;
    });
  }

  function updateSelectionChrome() {
    const cnt = ui.selected.size;
    const b = document.getElementById('btn-wdt-del');
    if (b) b.disabled = cnt === 0;
    const bar = document.getElementById('wdt-bulk-bar');
    if (bar) bar.classList.toggle('hidden', cnt === 0);
    const lbl = document.getElementById('wdt-bulk-count');
    if (lbl) lbl.textContent = `Đã chọn ${cnt}`;
    const chkAll = document.getElementById('wdt-chk-all');
    if (chkAll) {
      const rows = getFilteredRows();
      chkAll.checked = rows.length > 0 && rows.every((r) => ui.selected.has(r.account.id));
    }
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
    const advEl = document.getElementById('wdt-auto-advance');
    if (advEl) advEl.checked = Boolean(cfg.auto_advance_stage);
    const advMaxEl = document.getElementById('wdt-auto-advance-max');
    if (advMaxEl && document.activeElement !== advMaxEl) {
      advMaxEl.value = cfg.auto_advance_max_stage || 'nv20_dhvt';
      advMaxEl.style.opacity = cfg.auto_advance_stage ? '1' : '0.62';
    }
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
    const cfPill = document.getElementById('wdt-clan-filter-pill');
    if (cfPill) {
      if (ui.clanFilterKey) {
        cfPill.style.display = '';
        cfPill.textContent = `✕ Bỏ lọc: ${ui.clanFilterLabel || 'Bang'}`;
      } else {
        cfPill.style.display = 'none';
      }
    }
    const cntS4El = document.getElementById('wdt-cnt-s4');
    if (cntS4El) {
      const squads = snap.stage4_squads || [];
      const s4Total = squads.reduce((acc, s) => acc + (s.total || 0), 0);
      cntS4El.textContent = String(s4Total);
    }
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
      const anyDhvt = meta.dhvt || allRows.some((r) => window.MX.WinDtModals.effectiveAccountGoal(cfg, r.account).meta.dhvt);
      if (anyDhvt && ds.server_clock) {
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
    if (tbody.matches(':active')) return;
    if (rows.length === 0) {
      tbody.innerHTML = `<tr><td colspan="9" style="text-align:center;padding:30px;color:var(--text-dim);">Chưa có acc nào trong Win DT — acc xong NV #16 ở Tab 1 sẽ tự nạp vào đây, hoặc bấm <b>＋ Nhập Acc</b> để thêm tay.</td></tr>`;
      updateSelectionChrome();
      return;
    }

    const fmt = (n) => (window.MX.fmtPower ? window.MX.fmtPower(n) : Number(n || 0).toLocaleString('vi-VN'));
    const s4UI = window.MX.WinDtStage4UI;
    const clanColorMap = s4UI ? s4UI.buildClanColorMap(snap) : null;
    tbody.innerHTML = rows.map((r, idx) => {
      const a = r.account;
      const rt = r.runtime;
      const chk = ui.selected.has(a.id);
      const inGame = rt.running && rt.connected && Boolean(rt.char_name);
      const userDisp = priv.isOn() ? `WinDT #${idx + 1}` : a.username;
      const charDisp = priv.isOn() ? (rt.char_name ? 'Nhân vật •••' : '—') : (rt.char_name || '—');
      const rawClanName = rt.clan_name || a.last_clan_name || '';
      const rowClanColor = s4UI ? s4UI.resolveRowColor(r, clanColorMap) : null;
      const clanHtml = s4UI
        ? s4UI.renderClanPillHtml(rawClanName, rowClanColor, priv.isOn(), a.last_clan_id || rt.clan_id || '')
        : `<span class="small-sub text-gold">🏰 ${esc(rawClanName ? (priv.isOn() ? 'Bang •••' : rawClanName) : '—')}</span>`;
      const userPill = a.is_guest_user ? ` <span class="badge b-sky" style="font-size:9.5px;padding:1px 4px;">User</span>` : '';
      const goal = window.MX.WinDtModals.effectiveAccountGoal(cfg, a);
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
      const wlSub = (goal.meta.dhvt && (wins > 0 || losses > 0)) ? `<div class="small-sub">${wins}W / ${losses}L</div>` : '';
      const goalTag = `${goal.ovStage ? '★ ' : ''}${goal.meta.short}${goal.powOv > 0 ? ` · ${fmt(goal.powOv)}` : ''}`;
      const goalSub = `<div class="small-sub" style="${goal.hasOverride ? 'color:#fde68a;font-weight:600;' : ''}" title="${esc(goal.meta.title)}">${esc(goalTag)}</div>`;
      const isFeeder = (a.dhvt_role || '').toLowerCase() === 'feeder';
      const roleBtn = goal.meta.dhvt
        ? ` <button type="button" class="badge ${isFeeder ? 'b-buff' : 'b-sky'}" data-act="role" data-id="${esc(a.id)}" data-next="${isFeeder ? 'fighter' : 'feeder'}" style="cursor:pointer;border:none;font-size:9.5px;padding:1px 5px;" title="Bấm để đổi vai trò ĐHVT giữa Đánh và Kẹp">${isFeeder ? '🛡️ Kẹp' : '⚔️ Đánh'}</button>`
        : '';
      const ts = rt.train_stats || {};
      const rateBit = (inGame && Number(ts.mobs_per_min || 0) > 0)
        ? ` · <span class="text-green">${Math.round(ts.mobs_per_min)}q/p</span>`
        : '';
      const statLine = inGame ? `HP:${fmt(rt.hp_goc)} · KI:${fmt(rt.mp_goc)} · SĐ:${rt.sd_goc || 0}${rateBit}` : (rt.sleeping ? '💤 Đang ngủ hẹn giờ ĐHVT' : 'Chưa vào game');
      const mapCell = inGame
        ? `<b>${esc(rt.map_name || ('Map ' + rt.map_id))}</b><div class="small-sub">K${rt.zone_id}</div>`
        : (a.map_id >= 0
            ? `<span class="text-gold">Map ${a.map_id}</span><div class="small-sub">${a.zone_mode === 'fixed' ? 'K' + Math.max(0, a.zone_id) : 'Riêng'}</div>`
            : '<span class="text-dim">—</span>');
      const stBadge = a.done
        ? `<span class="badge b-done">${esc(goal.meta.badge)}</span>`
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
      const rowStyle = rowClanColor ? ` style="--s4-color:${rowClanColor.hex};"` : '';
      return `
        <tr data-id="${esc(a.id)}" class="${chk ? 'selected' : ''}${rowClanColor ? ' wdt-row-clan-tint' : ''}"${rowStyle}>
          <td><input type="checkbox" class="wdt-chk" data-id="${esc(a.id)}" ${chk ? 'checked' : ''} /></td>
          <td class="text-dim">${idx + 1}</td>
          <td><div><b>${esc(userDisp)}</b>${userPill}${roleBtn}${flagPill}</div><span class="small-sub">${esc(charDisp)}</span></td>
          <td><div>${esc(r.server_name || a.server_id)}</div>${clanHtml}</td>
          <td>${mapCell}</td>
          <td><b class="text-sky">⚡ ${fmt(pow)}</b><div class="small-sub">${statLine}</div></td>
          <td><b>${taskLabel}</b>${goalSub}${wlSub}</td>
          <td>${stBadge}<div class="small-sub cell-trunc" style="max-width:170px;" title="${esc(stTxt)}">${esc(stTxt)}</div></td>
          <td>
            <div class="act-btns">
              ${rt.running
                ? `<button class="btn btn-xs btn-danger-ghost" data-act="stop" data-id="${esc(a.id)}" title="Dừng">⏹</button>
                   ${rt.headless
                     ? `<button class="btn btn-xs btn-sky" data-act="show_0ms" data-id="${esc(a.id)}" title="👁 Mở cửa sổ 30 FPS Win DT (0ms ngắt mạng)">👁</button>`
                     : `<button class="btn btn-xs btn-sky" data-act="focus" data-id="${esc(a.id)}" title="Đưa cửa sổ lên trên">👁</button>
                        <button class="btn btn-xs btn-secondary" data-act="hide_0ms" data-id="${esc(a.id)}" title="👻 Ẩn về Rust Master (0ms ngắt mạng)">👻</button>`}
                   <button class="btn btn-xs btn-secondary" data-act="stats" data-id="${esc(a.id)}" title="📊 Thông Tin Úp Live">📊</button>`
                : `<button class="btn btn-xs btn-sky" data-act="hl" data-id="${esc(a.id)}" title="Chạy ẩn">👻</button>
                   <button class="btn btn-xs btn-success" data-act="vis" data-id="${esc(a.id)}" title="Chạy hiện">▶</button>`}
              <button class="btn btn-xs btn-secondary" data-act="edit" data-id="${esc(a.id)}" title="✎ Setting &amp; gán mốc riêng">✎</button>
            </div>
          </td>
        </tr>
      `;
    }).join('');
    updateSelectionChrome();
  }

  function renderStage4View() {
    const box = document.getElementById('wdt-view-stage4');
    if (!box || !window.MX.WinDtStage4UI) return;
    window.MX.WinDtStage4UI.render(box, getSnap(), {
      onFilterClan: (sq, dispLabel) => {
        ui.subTab = 'accounts';
        ui.clanFilterKey = (sq && sq.squad_key) || '';
        ui.clanFilterLabel = dispLabel || '';
        ui.search = '';
        const sEl = document.getElementById('wdt-search');
        if (sEl) sEl.value = '';
        document.querySelectorAll('#wdt-subtabs .subtab-btn').forEach((b) => b.classList.toggle('active', b.dataset.sub === 'accounts'));
        document.getElementById('wdt-view-accounts').style.display = 'flex';
        document.getElementById('wdt-view-stage4').style.display = 'none';
        document.getElementById('wdt-view-config').style.display = 'none';
        paintAccounts();
        window.MX.toast(`🔎 Đang lọc bảng theo ${dispLabel} (gõ ô tìm kiếm hoặc chọn chip để bỏ lọc).`, 'info');
      },
    });
  }

  function renderConfigView() {
    const box = document.getElementById('wdt-view-config');
    if (!box || !window.MX.WinDtCfgUI) return;
    window.MX.WinDtCfgUI.render(box, getSnap());
  }

  return { render };
})();
