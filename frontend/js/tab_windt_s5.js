// Trạm 5 · Up Tự Do (0% NV / ĐHVT / Doanh Trại)
// 2 chế độ: `clan` ("🏰 Up Theo Bang") & `solo_split` ("👤 Tách 1 Acc / 1 Khu")
window.MX = window.MX || {};

window.MX.WinDtStage5UI = (function () {
  const ui = {
    init: false,
    view: 'squads',
    filter: 'all',
    search: '',
    clanKey: '',
    clanLbl: '',
    selected: new Set(),
    lastQuickSig: '',
    lastTableSig: '',
    pointerHoldUntil: 0,
  };

  async function withBusy(btn, fn) {
    if (btn && btn.disabled) return;
    const prevTxt = btn ? btn.textContent : '';
    if (btn) {
      btn.disabled = true;
      btn.classList.add('is-busy');
    }
    try {
      return await fn();
    } finally {
      if (btn) {
        btn.disabled = false;
        btn.classList.remove('is-busy');
        if (btn.textContent === '⏳') btn.textContent = prevTxt;
      }
    }
  }

  function toastStartReport(rep, visible, fallbackCount) {
    const icon = visible ? '👁' : '👻';
    const modeTxt = visible ? 'chạy hiện' : 'chạy ẩn';
    if (!rep || typeof rep !== 'object') {
      window.MX.toast(`${icon} Đang ${modeTxt} ${fallbackCount} acc Trạm 5 · Up Tự Do.`, 'ok');
      return;
    }
    const started = Number(rep.launched || 0) + Number(rep.switched_mode || 0);
    const maintQ = Number(rep.maint_queued || 0);
    const capped = Number(rep.capped_by_max_tabs || 0);
    const missing = Number(rep.missing_server || 0);
    const failed = Number(rep.failed || 0);
    const already = Number(rep.already_running || 0);
    const maxT = Number(rep.max_tabs || 1);
    const runT = Number(rep.total_running || 0);
    if (maintQ > 0) {
      window.MX.toast(`🌙 Đang bảo trì — đã xếp ${maintQ} acc chờ tự đăng nhập ngay khi server mở lại!`, 'info');
    } else if (started > 0 && capped > 0) {
      window.MX.toast(`${icon} Đã mở ${started} acc · còn ${capped} acc chờ vì đầy trần Luồng (${runT}/${maxT}) — tăng ô Luồng để mở thêm!`, 'info');
    } else if (started > 0) {
      window.MX.toast(`${icon} Đang ${modeTxt} ${started} acc Trạm 5 · Up Tự Do.`, 'ok');
    } else if (capped > 0) {
      window.MX.toast(`⚠ Đầy trần Luồng (${runT}/${maxT}) — không thể mở thêm! Tăng ô Luồng hoặc bấm ⏹ Dừng bớt tab ở Trạm 2–5.`, 'err');
    } else if (missing > 0) {
      window.MX.toast(`❌ Không tìm thấy cấu hình Server cho ${missing} acc!`, 'err');
    } else if (failed > 0) {
      window.MX.toast(`❌ Mở tab thất bại (${failed} acc) — mở mục Log góc trên để xem lỗi chi tiết!`, 'err');
    } else if (already > 0) {
      window.MX.toast(`Các acc này đang chạy rồi (${already} acc).`, 'info');
    } else {
      window.MX.toast('Không có acc nào đủ điều kiện để khởi chạy.', 'info');
    }
  }

  function getSnap() {
    return (window.MX.state && window.MX.state.windt) || { config: {}, rows: [], summary: {}, stage5_squads: [] };
  }

  function rowsForS5() {
    const snap = getSnap();
    const cfg = snap.config || {};
    const stOf = window.MX.WinDtStationUI && window.MX.WinDtStationUI.stationOf;
    return (snap.rows || []).filter((r) => {
      if (stOf) return stOf(cfg, r) === 5;
      const ov = String((r.account && r.account.windt_stage_override) || '').trim();
      return ov === 'free_farm' || ov === 'st5';
    });
  }

  function formatMapName(mapId) {
    const id = Number(mapId);
    if (Number.isNaN(id) || id < 0) return 'Mặc định';
    const list = (window.MX.state && window.MX.state.map_presets) || [];
    const hit = list.find((m) => Number(m.id) === id);
    return hit ? hit.name : `Map ${id}`;
  }

  function mapOpts(curId, query) {
    if (typeof window.MX.renderAllMapOptions === 'function') {
      return window.MX.renderAllMapOptions(curId, query || '');
    }
    return `<option value="${curId}">Map ${curId}</option>`;
  }

  function filterRows(baseRows) {
    const q = ui.search.trim().toLowerCase();
    return baseRows.filter((r) => {
      const a = r.account;
      const rt = r.runtime;
      if (ui.clanKey) {
        const cid = Number(rt.clan_id || a.last_clan_id || 0);
        const cname = String(rt.clan_name || a.last_clan_name || '').trim().toLowerCase();
        const key = cid > 0 ? `${a.server_id}|c${cid}` : (cname ? `${a.server_id}|n:${cname}` : `${a.server_id}|__unknown__`);
        if (key !== ui.clanKey) return false;
      }
      if (ui.filter === 'running' && !rt.running) return false;
      if (ui.filter === 'pending' && a.done) return false;
      if (ui.filter === 'done' && !a.done) return false;
      if (ui.filter === 'error' && rt.fsm_state !== 'ERROR' && !rt.last_error) return false;
      if (q) {
        const hay = `${a.username} ${a.tag || ''} ${r.server_name} ${rt.char_name || ''} ${rt.clan_name || a.last_clan_name || ''} ${rt.map_name || ''} ${rt.status_text || ''}`.toLowerCase();
        if (!hay.includes(q)) return false;
      }
      return true;
    });
  }

  function buildSkeleton() {
    return `
      <div class="st-strip">
        <div class="st-strip-info">
          <div class="hub-subtabs" id="st5-mode-switch" title="Chọn cách chia bãi cho Trạm 5">
            <button type="button" class="hub-subbtn active" data-mode="clan">🏰 Up Theo Bang</button>
            <button type="button" class="hub-subbtn" data-mode="solo_split">👤 Tách 1 Acc / 1 Khu</button>
          </div>
          <div class="hub-subtabs" id="st5-views">
            <button type="button" class="hub-subbtn active" data-v="squads">Khung Màu Bang</button>
            <button type="button" class="hub-subbtn" data-v="table">Bảng Chi Tiết</button>
          </div>
          <span class="text-dim" id="st5-desc">Treo cày SM tự do (tắt cứng NV / ĐHVT / DT) · nhận mọi acc tk|mk và User.</span>
        </div>
        <div class="st-strip-controls" style="display:flex;align-items:center;gap:8px;flex-wrap:wrap;">
          <label class="check-row" style="margin:0;font-size:11.5px;" title="Tự đẩy acc vừa xong Trạm 4 (NV #21.3 / #22) vào Trạm 5; bỏ tích nếu chỉ tự nhập acc riêng">
            <input type="checkbox" id="st5-q-accept-s4" /> Tự nhận Tr.4
          </label>
          <label class="check-row" style="margin:0;font-size:11.5px;" title="Tự động Off (offline) khi hết thể lực 0/max">
            <input type="checkbox" id="st5-q-zero-stam" /> Hết TL tự Off
          </label>
          <button type="button" class="btn btn-sky btn-xs" id="st5-pull-s4" style="display:none;" title="Kéo toàn bộ acc đã xong Trạm 4 (Trung Úy Trắng) sang Trạm 5">📥 Kéo xong Tr.4</button>
          <button type="button" class="btn btn-secondary btn-xs" id="st5-open-cfg">⚙ Bùa · Chỉ số · Vứt rác</button>
        </div>
      </div>

      <div class="s5-quick-bar" id="st5-quick-bar">
        <div class="s5-qgrp">
          <label>📍 Map mặc định</label>
          <input type="text" id="st5-q-msearch" placeholder="🔎 Tìm map..." style="width:110px;" />
          <select id="st5-q-msel" style="min-width:168px;max-width:220px;"></select>
          <input type="number" id="st5-q-mid" value="19" min="0" max="300" style="width:58px;text-align:center;" />
        </div>
        <div class="s5-qgrp" id="st5-q-clan-zone-grp">
          <label>🚪 Khu mặc định</label>
          <input type="number" id="st5-q-zid" value="-1" min="-1" max="99" style="width:60px;text-align:center;" title="-1 = tự gom 1 khu trống chung cho mỗi Bang" />
          <span class="small-sub text-dim">(-1 = tự gom trống)</span>
        </div>
        <div class="s5-qgrp" id="st5-q-solo-range-grp" style="display:none;">
          <label>🔀 Tách khu từ</label>
          <input type="number" id="st5-q-smin" value="0" min="0" max="99" style="width:52px;text-align:center;" />
          <span class="text-dim">→</span>
          <input type="number" id="st5-q-smax" value="25" min="0" max="99" style="width:52px;text-align:center;" />
        </div>
        <div class="s5-qgrp">
          <label>⚡ Mốc SM dừng</label>
          <input type="number" id="st5-q-tpow" value="0" min="0" step="1000000" style="width:112px;" title="0 = treo vô hạn 24/7" />
          <button type="button" class="btn btn-xs btn-secondary st5-pow-pre" data-v="0" title="Treo vô hạn 24/7">∞</button>
          <button type="button" class="btn btn-xs btn-secondary st5-pow-pre" data-v="50000000">50M</button>
          <button type="button" class="btn btn-xs btn-secondary st5-pow-pre" data-v="150000000">150M</button>
          <button type="button" class="btn btn-xs btn-secondary st5-pow-pre" data-v="1500000000">1.5B</button>
        </div>
        <button type="button" class="btn btn-primary btn-xs" id="st5-q-save" style="margin-left:auto;">💾 Lưu Bãi Chung</button>
      </div>

      <div class="toolbar" id="st5-toolbar">
        <div class="toolbar-group" id="st5-left-tools">
          <input type="text" id="st5-search" placeholder="Tìm tài khoản, nhân vật, bang..." style="width:188px;" />
          <div class="chip-bar" id="st5-chips">
            <button class="chip active" data-f="all">Tất cả</button>
            <button class="chip" data-f="running">Đang chạy</button>
            <button class="chip" data-f="pending">Chưa xong</button>
            <button class="chip" data-f="done">✓ Đạt SM</button>
            <button class="chip" data-f="error">Lỗi</button>
            <button class="chip active" id="st5-clan-pill" style="display:none;border-color:rgba(34,211,238,0.55);color:#67e8f9;">✕ Bỏ lọc</button>
          </div>
        </div>
        <div class="toolbar-group">
          <label class="threads-pill" title="Số luồng song song tối đa (1–500)">
            <span>Luồng</span>
            <input type="number" id="st5-max-tabs" value="10" min="1" max="500" />
          </label>
          <button type="button" class="btn btn-secondary btn-sm" id="st5-scan-clan" title="Mở ẩn các acc chưa có tên Bang để đọc tên Bang rồi tự đóng tab">🔍 Quét Bang</button>
          <button type="button" class="btn btn-primary btn-sm" id="st5-auto-hl">▶ Xoay Ẩn</button>
          <button type="button" class="btn btn-secondary btn-sm" id="st5-auto-vis">Xoay Hiện</button>
          <button type="button" class="btn btn-danger-ghost btn-sm" id="st5-auto-stop" style="display:none;">⏸ Dừng Xoay</button>
          <button type="button" class="btn btn-danger-ghost btn-sm" id="st5-stop">⏹ Dừng</button>
          <button type="button" class="btn btn-secondary btn-sm" id="st5-add">＋ Nhập Acc</button>
          <div class="more-wrap">
            <button type="button" class="btn btn-secondary btn-sm" id="st5-more-btn">⋯ Khác ▾</button>
            <div class="more-pop hidden" id="st5-more-pop">
              <button type="button" class="more-item" data-mact="hl">👻 Chạy Ẩn (đang lọc / chọn)</button>
              <button type="button" class="more-item" data-mact="vis">👁 Chạy Hiện (đang lọc / chọn)</button>
              <button type="button" class="more-item" data-mact="assign">🏷 Gán Map · Khu · SM · Proxy</button>
              <button type="button" class="more-item" data-mact="reset">↺ Reset trạng thái Xong</button>
              <button type="button" class="more-item" data-mact="export">⤓ Xuất danh sách acc Trạm 5</button>
              <div class="more-sep"></div>
              <button type="button" class="more-item danger" data-mact="delete">🗑 Xóa acc đã chọn</button>
            </div>
          </div>
        </div>
      </div>

      <div id="st5-squads-box" style="display:flex;flex-direction:column;gap:10px;overflow:auto;flex:1;min-height:0;padding-bottom:44px;"></div>

      <div id="st5-table-area" style="display:none;flex-direction:column;gap:8px;flex:1;min-height:0;">
        <div class="bulk-bar hidden" id="st5-bulk-bar">
          <strong id="st5-bulk-count" class="text-gold">Đã chọn 0</strong>
          <button class="btn btn-xs btn-primary" data-bulk="hl">👻 Chạy Ẩn</button>
          <button class="btn btn-xs btn-secondary" data-bulk="vis">👁 Chạy Hiện</button>
          <button class="btn btn-xs btn-secondary" data-bulk="assign">🏷 Gán Map/Khu/SM</button>
          <button class="btn btn-xs btn-danger-ghost" data-bulk="stop">⏹ Dừng</button>
          <select id="st5-bulk-hot" class="bulk-select">
            <option value="">Lệnh nhanh ▾</option>
            <option value="reset_xmap">Reset Xmap</option>
            <option value="switch_zone">Đổi khu trống</option>
            <option value="flag_8">Bật Cờ Đen (+10%)</option>
            <option value="flag_0">Tắt Cờ PK</option>
            <option value="pause">Tạm dừng Auto</option>
            <option value="resume">Tiếp tục Auto</option>
          </select>
          <button class="btn btn-xs btn-danger" data-bulk="delete">Xóa</button>
          <button class="btn btn-xs btn-secondary" id="st5-clear-sel">✕ Bỏ chọn</button>
        </div>

        <div class="table-wrap" style="flex:1;min-height:180px;">
          <table class="data-table">
            <thead>
              <tr>
                <th style="width:24px;"><input type="checkbox" id="st5-chk-all" /></th>
                <th style="width:28px;">#</th>
                <th>Tài khoản / Nhân vật</th>
                <th>Server · Bang</th>
                <th>Map · Khu</th>
                <th>SM · Chỉ số gốc</th>
                <th>Mốc dừng</th>
                <th>Trạng thái</th>
                <th style="width:136px;">Thao tác</th>
              </tr>
            </thead>
            <tbody id="st5-tbody"></tbody>
          </table>
        </div>
      </div>
    `;
  }

  async function runBulk(act, ids, triggerBtn) {
    if (!ids || !ids.length) {
      window.MX.toast('Chưa có acc nào ở Trạm 5!', 'info');
      return;
    }
    return withBusy(triggerBtn, async () => {
      try {
        if (act === 'edit') window.MX.WinDtModals.openEditModal(ids[0]);
        else if (act === 'assign') window.MX.WinDtModals.openBulkAssignModal(ids);
        else if (act === 'hl') {
          const rep = await window.MX.api.StartWinDtStation(5, ids, false);
          toastStartReport(rep, false, ids.length);
          await window.MX.refreshBootstrap();
        } else if (act === 'vis') {
          const rep = await window.MX.api.StartWinDtStation(5, ids, true);
          toastStartReport(rep, true, ids.length);
          await window.MX.refreshBootstrap();
        } else if (act === 'stop') {
          const rep = await window.MX.api.StopWinDtStation(5, ids);
          const n = (rep && typeof rep.stopped === 'number') ? rep.stopped : ids.length;
          const q = (rep && Number(rep.cleared_scan_queue || 0)) || 0;
          const extra = q > 0 ? ` · hủy ${q} hàng đợi quét` : '';
          window.MX.toast(`⏹ Đã dừng ${n} acc Trạm 5${extra}.`, 'info');
          await window.MX.refreshBootstrap();
        } else if (act === 'reset') {
          await window.MX.api.ResetWinDtDone(ids);
          window.MX.toast(`↺ Đã mở khóa lại ${ids.length} acc Trạm 5.`, 'ok');
          await window.MX.refreshBootstrap();
        } else if (act === 'delete') {
          if (!confirm(`Xóa ${ids.length} acc khỏi Trạm 5?`)) return;
          await window.MX.api.DeleteWinDtAccounts(ids);
          ids.forEach((id) => ui.selected.delete(id));
          window.MX.toast(`🗑 Đã xóa ${ids.length} acc.`);
          await window.MX.refreshBootstrap();
        } else if (act.startsWith('hot:')) {
          const sub = act.slice(4);
          const [cmd, arg] = sub === 'flag_8' ? ['set_flag', '8']
            : (sub === 'flag_0' ? ['set_flag', '0'] : [sub, '']);
          const n = await window.MX.api.SendWinDtHotCommand(ids, cmd, arg);
          window.MX.toast(`Đã gửi lệnh "${cmd}" tới ${n} acc.`, 'ok');
        }
      } catch (err) { window.MX.toast(String(err), 'err'); }
    });
  }

  function updateBulkBar() {
    const bar = document.getElementById('st5-bulk-bar');
    const cnt = document.getElementById('st5-bulk-count');
    if (!bar || !cnt) return;
    bar.classList.toggle('hidden', ui.selected.size === 0);
    if (ui.selected.size > 0) cnt.textContent = `Đã chọn ${ui.selected.size}`;
  }

  function bindEvents() {
    const targetIds = () => (ui.selected.size > 0 ? Array.from(ui.selected) : filterRows(rowsForS5()).map((r) => r.account.id));
    document.getElementById('st5-open-cfg').onclick = () => { if (window.MX.navigateToConfig) window.MX.navigateToConfig('s5'); };
    document.getElementById('st5-q-accept-s4').onchange = async (e) => {
      const on = e.target.checked;
      try {
        await window.MX.api.SetStage5QuickConfig({ stage5_auto_accept_from_s4: on });
        await window.MX.refreshBootstrap();
        window.MX.toast(on ? '📥 Đã BẬT tự nhận acc xong từ Trạm 4 → Trạm 5!' : 'Đã TẮT tự nhận từ Trạm 4 — Trạm 5 chạy độc lập theo acc tự nhập.', 'ok');
      } catch (err) { window.MX.toast(String(err), 'err'); }
    };
    document.getElementById('st5-q-zero-stam').onchange = async (e) => {
      const on = e.target.checked;
      try {
        await window.MX.api.SetStage5QuickConfig({ stage5_stop_on_zero_stamina: on });
        await window.MX.refreshBootstrap();
        window.MX.toast(on ? '🔋 Đã BẬT tự động Off khi hết thể lực (Trạm 5)!' : 'Đã TẮT tự Off khi hết thể lực (Trạm 5).', 'ok');
      } catch (err) { window.MX.toast(String(err), 'err'); }
    };
    document.getElementById('st5-pull-s4').onclick = async (e) => {
      await withBusy(e.currentTarget, async () => {
        try {
          const moved = await window.MX.api.MoveWinDtAccountsToStation5([], true);
          window.MX.toast(moved > 0 ? `📥 Đã kéo ${moved} acc xong Trạm 4 sang Trạm 5!` : 'Chưa có acc xong Trạm 4 nào cần kéo.', moved > 0 ? 'ok' : 'info');
          await window.MX.refreshBootstrap();
        } catch (err) { window.MX.toast(String(err), 'err'); }
      });
    };

    document.getElementById('st5-mode-switch').onclick = async (e) => {
      const btn = e.target.closest('.hub-subbtn[data-mode]');
      if (!btn) return;
      const nextMode = btn.dataset.mode;
      await withBusy(btn, async () => {
        try {
          await window.MX.api.SetStage5QuickConfig({ stage5_mode: nextMode });
          ui.lastQuickSig = '';
          ui.lastTableSig = '';
          await window.MX.refreshBootstrap();
          window.MX.toast(
            nextMode === 'solo_split'
              ? '👤 Đã chuyển sang Tách Lẻ 1 Acc / 1 Khu — mỗi acc 1 khu riêng không trùng!'
              : '🏰 Đã chuyển sang Up Theo Bang — chỉnh Map + Khu riêng cho từng Bang!',
            'ok'
          );
        } catch (err) { window.MX.toast(String(err), 'err'); }
      });
    };

    document.getElementById('st5-views').onclick = (e) => {
      const btn = e.target.closest('.hub-subbtn[data-v]');
      if (!btn) return;
      ui.view = btn.dataset.v;
      ui.lastTableSig = '';
      paint(true);
    };

    const mSearch = document.getElementById('st5-q-msearch');
    const mSel = document.getElementById('st5-q-msel');
    const mId = document.getElementById('st5-q-mid');
    mSel.onchange = () => { mId.value = mSel.value; };
    mId.oninput = () => {
      const v = parseInt(mId.value, 10);
      if (!Number.isNaN(v)) { mSel.innerHTML = mapOpts(v, mSearch.value); mSel.value = String(v); }
    };
    mSearch.oninput = () => {
      const v = parseInt(mId.value, 10);
      mSel.innerHTML = mapOpts(Number.isNaN(v) ? 19 : v, mSearch.value);
    };
    document.querySelectorAll('.st5-pow-pre').forEach((b) => {
      b.onclick = () => { const el = document.getElementById('st5-q-tpow'); if (el) el.value = b.dataset.v; };
    });

    document.getElementById('st5-q-save').onclick = async (e) => {
      const btn = e.currentTarget;
      if (document.activeElement && document.activeElement.blur) document.activeElement.blur();
      const iVal = (id, def) => { const n = parseInt(document.getElementById(id)?.value, 10); return Number.isNaN(n) ? def : n; };
      const mapId = Math.max(0, Math.min(300, iVal('st5-q-mid', 19)));
      const zoneId = Math.max(-1, Math.min(99, iVal('st5-q-zid', -1)));
      const sMin = Math.max(0, Math.min(99, iVal('st5-q-smin', 0)));
      const sMax = Math.max(sMin, Math.min(99, iVal('st5-q-smax', 25)));
      const tPow = Math.max(0, iVal('st5-q-tpow', 0));
      await withBusy(btn, async () => {
        try {
          await window.MX.api.SetStage5QuickConfig({
            stage5_map_id: mapId, stage5_zone_id: zoneId,
            stage5_solo_min_zone: sMin, stage5_solo_max_zone: sMax, stage5_target_power: tPow,
          });
          ui.lastQuickSig = '';
          ui.lastTableSig = '';
          await window.MX.refreshBootstrap();
          window.MX.toast(`✅ Đã lưu bãi Trạm 5: ${formatMapName(mapId)} (đồng bộ live ngay)!`, 'ok');
        } catch (err) { window.MX.toast(String(err), 'err'); }
      });
    };

    document.getElementById('st5-max-tabs').onchange = async (e) => {
      const n = Math.max(1, Math.min(500, parseInt(e.target.value, 10) || 10));
      e.target.value = String(n);
      try { await window.MX.api.SetWinDtMaxTabs(n); window.MX.toast(`Đã lưu Luồng = ${n}.`, 'ok'); }
      catch (err) { window.MX.toast(String(err), 'err'); }
    };
    document.getElementById('st5-scan-clan').onclick = async (e) => {
      await withBusy(e.currentTarget, async () => {
        try {
          const n = await window.MX.api.ScanWinDtStage5Clans(ui.selected.size > 0 ? Array.from(ui.selected) : []);
          window.MX.toast(
            n > 0 ? `🔍 Đang quét tên Bang ẩn cho ${n} acc (đọc xong tự đóng tab & tự tách khung Bang)!` : 'Tất cả acc Trạm 5 đều đã có tên Bang (hoặc đang chạy)!',
            n > 0 ? 'ok' : 'info'
          );
          await window.MX.refreshBootstrap();
        } catch (err) { window.MX.toast(String(err), 'err'); }
      });
    };
    const startAuto = async (btn, mode) => {
      await withBusy(btn, async () => {
        try {
          const res = await window.MX.api.SetWinDtAutoRunning(true, mode, 5);
          const lbl = mode === 'visible' ? 'Xoay Hiện' : 'Xoay Ẩn';
          if (res && typeof res === 'object') {
            if (Number(res.eligible || 0) === 0) {
              window.MX.toast(`⚠ Trạm 5 chưa có acc chờ chạy — bấm ＋ Nhập Acc trước nhé!`, 'info');
            } else if (res.capped) {
              window.MX.toast(`⚠ Đã bật ${lbl} nhưng đầy trần Luồng (${res.total_running}/${res.max_tabs}) — tăng ô Luồng hoặc dừng bớt tab!`, 'err');
            } else {
              window.MX.toast(`▶ Đã bật ${lbl} Trạm 5 (${res.eligible} acc sẵn sàng).`, 'ok');
            }
          } else {
            window.MX.toast(`▶ Đã bật ${lbl} Trạm 5 · Up Tự Do.`, 'ok');
          }
          await window.MX.refreshBootstrap();
        } catch (err) { window.MX.toast(String(err), 'err'); }
      });
    };
    document.getElementById('st5-auto-hl').onclick = (e) => startAuto(e.currentTarget, 'headless');
    document.getElementById('st5-auto-vis').onclick = (e) => startAuto(e.currentTarget, 'visible');
    document.getElementById('st5-auto-stop').onclick = async (e) => {
      await withBusy(e.currentTarget, async () => {
        try {
          await window.MX.api.SetWinDtAutoRunning(false, '', 0);
          window.MX.toast('⏸ Đã tạm dừng Xoay vòng Trạm 5.', 'info');
          await window.MX.refreshBootstrap();
        } catch (err) { window.MX.toast(String(err), 'err'); }
      });
    };
    document.getElementById('st5-stop').onclick = async (e) => {
      await withBusy(e.currentTarget, async () => {
        try {
          const ids = ui.selected.size > 0 ? Array.from(ui.selected) : [];
          const rep = await window.MX.api.StopWinDtStation(5, ids);
          const n = Number((rep && rep.stopped) || 0);
          const q = Number((rep && rep.cleared_scan_queue) || 0);
          const autoOff = Boolean(rep && rep.stopped_auto);
          if (n === 0 && q === 0 && !autoOff) {
            window.MX.toast('Không có acc hay hàng đợi nào đang chạy ở Trạm 5.', 'info');
          } else {
            const parts = [];
            if (n > 0) parts.push(`dừng ${n} acc`);
            if (q > 0) parts.push(`hủy ${q} hàng đợi quét Bang`);
            if (autoOff) parts.push('tắt Xoay vòng');
            window.MX.toast(`⏹ Trạm 5: đã ${parts.join(' · ')}.`, 'ok');
          }
          await window.MX.refreshBootstrap();
        } catch (err) { window.MX.toast(String(err), 'err'); }
      });
    };
    document.getElementById('st5-add').onclick = () => window.MX.WinDtModals.openAddModal({ stageOverride: 'free_farm' });

    const moreBtn = document.getElementById('st5-more-btn');
    const morePop = document.getElementById('st5-more-pop');
    moreBtn.onclick = (e) => {
      e.stopPropagation();
      document.querySelectorAll('.more-pop').forEach((el) => { if (el !== morePop) el.classList.add('hidden'); });
      morePop.classList.toggle('hidden');
    };
    morePop.onclick = async (e) => {
      const item = e.target.closest('.more-item');
      if (!item) return;
      morePop.classList.add('hidden');
      const act = item.dataset.mact;
      if (act === 'export') {
        if (window.MX.privacy.isOn()) { window.MX.toast('Tắt Che TK trước khi xuất acc.', 'info'); return; }
        const txt = await window.MX.api.ExportWinDtStationAccountsText(5, false);
        window.MX.modal.open('Xuất Danh Sách Acc Trạm 5 · Up Tự Do', `<textarea id="s5-exp-ta" rows="10" readonly>${window.MX.esc(txt || '')}</textarea>`, [
          { label: 'Đóng', cls: 'btn-secondary', onClick: () => window.MX.modal.close() },
          { label: 'Copy', cls: 'btn-primary', onClick: () => { const ta = document.getElementById('s5-exp-ta'); if (ta) { ta.select(); document.execCommand('copy'); window.MX.toast('Đã copy!', 'ok'); } } },
        ]);
        return;
      }
      if (act === 'delete') {
        const ids = Array.from(ui.selected);
        if (!ids.length) { window.MX.toast('Tick chọn các dòng cần xóa trước nhé.', 'info'); return; }
        await runBulk('delete', ids);
        return;
      }
      await runBulk(act, targetIds());
    };
    document.addEventListener('click', () => morePop.classList.add('hidden'));

    document.getElementById('st5-search').oninput = (e) => { ui.search = e.target.value; ui.clanKey = ''; ui.clanLbl = ''; paint(); };
    document.getElementById('st5-chips').onclick = (e) => {
      if (e.target.closest('#st5-clan-pill')) { ui.clanKey = ''; ui.clanLbl = ''; paint(); return; }
      const btn = e.target.closest('.chip[data-f]');
      if (!btn) return;
      ui.filter = btn.dataset.f;
      document.querySelectorAll('#st5-chips .chip[data-f]').forEach((b) => b.classList.toggle('active', b === btn));
      paint();
    };
    document.getElementById('st5-chk-all').onchange = (e) => {
      const rows = filterRows(rowsForS5());
      if (e.target.checked) rows.forEach((r) => ui.selected.add(r.account.id));
      else rows.forEach((r) => ui.selected.delete(r.account.id));
      paint();
    };
    document.getElementById('st5-clear-sel').onclick = () => { ui.selected.clear(); paint(); };
    document.querySelectorAll('#st5-bulk-bar [data-bulk]').forEach((btn) => { btn.onclick = () => runBulk(btn.dataset.bulk, Array.from(ui.selected)); });
    const hotSel = document.getElementById('st5-bulk-hot');
    hotSel.onchange = async () => {
      const v = hotSel.value; hotSel.value = '';
      if (v && ui.selected.size) await runBulk(`hot:${v}`, Array.from(ui.selected));
    };

    const tbody = document.getElementById('st5-tbody');
    tbody.addEventListener('pointerdown', () => { ui.pointerHoldUntil = Date.now() + 500; }, true);
    tbody.addEventListener('change', (e) => {
      if (!e.target.classList.contains('s5-row-chk')) return;
      if (e.target.checked) ui.selected.add(e.target.dataset.id);
      else ui.selected.delete(e.target.dataset.id);
      ui.lastTableSig = '';
      updateBulkBar();
    });
    tbody.addEventListener('click', async (e) => {
      const btn = e.target.closest('button[data-act]');
      if (!btn) return;
      e.stopPropagation();
      ui.pointerHoldUntil = 0;
      if (btn.dataset.act === 'peek') {
        await withBusy(btn, async () => {
          try { await window.MX.api.PeekWinDtAccount(btn.dataset.id); } catch (err) { window.MX.toast(String(err), 'err'); }
        });
      } else {
        await runBulk(btn.dataset.act, [btn.dataset.id], btn);
      }
    });
    tbody.addEventListener('contextmenu', (e) => {
      const tr = e.target.closest('tr[data-id]');
      if (!tr) return;
      e.preventDefault();
      const id = tr.dataset.id;
      const ids = ui.selected.has(id) ? Array.from(ui.selected) : [id];
      window.MX.WinDtModals.openContextMenu(e.clientX, e.clientY, ids, { onAction: (act, list) => runBulk(act, list) });
    });
  }

  function paint(force) {
    const snap = getSnap();
    const cfg = snap.config || {};
    const sum = snap.summary || {};
    const esc = window.MX.esc;
    const priv = window.MX.privacy;
    const cardsUI = window.MX.WinDtStage5Cards;
    const mode = cfg.stage5_mode === 'solo_split' ? 'solo_split' : 'clan';
    const baseRows = rowsForS5();
    const rows = filterRows(baseRows);

    document.querySelectorAll('#st5-mode-switch .hub-subbtn').forEach((b) => b.classList.toggle('active', b.dataset.mode === mode));
    const viewsBar = document.getElementById('st5-views');
    if (viewsBar) {
      viewsBar.style.display = mode === 'clan' ? 'inline-flex' : 'none';
      viewsBar.querySelectorAll('.hub-subbtn').forEach((b) => b.classList.toggle('active', b.dataset.v === ui.view));
    }

    const defMap = typeof cfg.stage5_map_id === 'number' ? cfg.stage5_map_id : 19;
    const defZone = typeof cfg.stage5_zone_id === 'number' ? cfg.stage5_zone_id : -1;
    const sMin = typeof cfg.stage5_solo_min_zone === 'number' ? cfg.stage5_solo_min_zone : 0;
    const sMax = typeof cfg.stage5_solo_max_zone === 'number' ? cfg.stage5_solo_max_zone : 25;
    const tPow = Number(cfg.stage5_target_power || 0);
    const powLbl = tPow > 0 ? (window.MX.fmtPower ? window.MX.fmtPower(tPow) : String(tPow)) : '∞ 24/7';
    const descEl = document.getElementById('st5-desc');
    if (descEl) {
      descEl.innerHTML = mode === 'solo_split'
        ? `👤 <b>1 acc / 1 khu</b> [K${sMin}–K${sMax}] · <b>${esc(formatMapName(defMap))}</b> · Dừng: <b class="text-sky">${esc(powLbl)}</b>`
        : `🏰 <b>Map+Khu theo Bang</b> · Mặc định: <b>${esc(formatMapName(defMap))}</b> · Dừng: <b class="text-sky">${esc(powLbl)}</b>`;
    }

    const qBar = document.getElementById('st5-quick-bar');
    const czGrp = document.getElementById('st5-q-clan-zone-grp');
    const srGrp = document.getElementById('st5-q-solo-range-grp');
    if (czGrp) czGrp.style.display = mode === 'clan' ? 'inline-flex' : 'none';
    if (srGrp) srGrp.style.display = mode === 'solo_split' ? 'inline-flex' : 'none';

    const qSig = `${mode}|${defMap}|${defZone}|${sMin}|${sMax}|${tPow}|${(window.MX.state.map_presets || []).length}`;
    if (qSig !== ui.lastQuickSig && !(cardsUI && cardsUI.isEditingInside(qBar))) {
      ui.lastQuickSig = qSig;
      const mSel = document.getElementById('st5-q-msel');
      const mId = document.getElementById('st5-q-mid');
      const mSearch = document.getElementById('st5-q-msearch');
      if (mSel) mSel.innerHTML = mapOpts(defMap, mSearch ? mSearch.value : '');
      if (mId) mId.value = String(defMap);
      const zEl = document.getElementById('st5-q-zid'); if (zEl) zEl.value = String(defZone);
      const loEl = document.getElementById('st5-q-smin'); if (loEl) loEl.value = String(sMin);
      const hiEl = document.getElementById('st5-q-smax'); if (hiEl) hiEl.value = String(sMax);
      const tpEl = document.getElementById('st5-q-tpow'); if (tpEl) tpEl.value = String(tPow);
    }

    const maxEl = document.getElementById('st5-max-tabs');
    if (maxEl && document.activeElement !== maxEl) maxEl.value = String(sum.max_tabs || cfg.max_tabs || 10);
    const accS4El = document.getElementById('st5-q-accept-s4');
    if (accS4El && document.activeElement !== accS4El) accS4El.checked = Boolean(cfg.stage5_auto_accept_from_s4);
    const zStamEl = document.getElementById('st5-q-zero-stam');
    if (zStamEl && document.activeElement !== zStamEl) zStamEl.checked = Boolean(cfg.stage5_stop_on_zero_stamina);
    const pullS4Btn = document.getElementById('st5-pull-s4');
    if (pullS4Btn) {
      const s4Done = Number(sum.station4_done_count || 0);
      pullS4Btn.style.display = s4Done > 0 ? '' : 'none';
      if (s4Done > 0) pullS4Btn.textContent = `📥 Kéo xong Tr.4 (${s4Done})`;
    }

    const unkCnt = baseRows.filter((r) => !(r.account.last_clan_id > 0 || (r.account.last_clan_name || '').trim() || (r.runtime && r.runtime.clan_name))).length;
    const scanBtn = document.getElementById('st5-scan-clan');
    if (scanBtn) {
      scanBtn.style.display = (unkCnt > 0 || ui.selected.size > 0) ? '' : 'none';
      scanBtn.textContent = ui.selected.size > 0 ? `🔍 Quét Bang (${ui.selected.size})` : `🔍 Quét Bang (${unkCnt})`;
    }

    const autoHere = Boolean(sum.auto_running) && sum.auto_run_station === 5;
    const bHl = document.getElementById('st5-auto-hl');
    const bVis = document.getElementById('st5-auto-vis');
    const bStopRot = document.getElementById('st5-auto-stop');
    if (bHl) bHl.style.display = autoHere ? 'none' : '';
    if (bVis) bVis.style.display = autoHere ? 'none' : '';
    if (bStopRot) {
      bStopRot.style.display = autoHere ? '' : 'none';
      bStopRot.textContent = `⏸ Dừng Xoay (${sum.auto_run_mode === 'visible' ? 'Hiện' : 'Ẩn'})`;
    }

    const showSquads = mode === 'clan' && ui.view === 'squads';
    const sqBox = document.getElementById('st5-squads-box');
    const tblArea = document.getElementById('st5-table-area');
    const leftTools = document.getElementById('st5-left-tools');
    if (sqBox) sqBox.style.display = showSquads ? 'flex' : 'none';
    if (tblArea) tblArea.style.display = showSquads ? 'none' : 'flex';
    if (leftTools) leftTools.style.display = showSquads ? 'none' : 'flex';

    if (showSquads && cardsUI) {
      cardsUI.render(sqBox, snap, {
        onFilterClan: (sq, disp) => { ui.clanKey = sq.squad_key; ui.clanLbl = disp; ui.view = 'table'; ui.lastTableSig = ''; paint(true); },
        onRunBulk: (act, ids, btn) => runBulk(act, ids, btn),
      }, Boolean(force));
      return;
    }

    const cfPill = document.getElementById('st5-clan-pill');
    if (cfPill) {
      cfPill.style.display = ui.clanKey ? '' : 'none';
      if (ui.clanKey) cfPill.textContent = `✕ Bỏ lọc: ${ui.clanLbl || 'Bang'}`;
    }

    const valid = new Set(baseRows.map((r) => r.account.id));
    for (const id of Array.from(ui.selected)) if (!valid.has(id)) ui.selected.delete(id);

    const tbody = document.getElementById('st5-tbody');
    if (!tbody || (!force && (tbody.matches(':active') || Date.now() < ui.pointerHoldUntil))) return;
    if (rows.length === 0) {
      const emptyHtml = `<tr><td colspan="9" style="text-align:center;padding:34px;color:var(--text-dim);">Trạm 5 đang trống — bấm <b>＋ Nhập Acc</b> (nhận cả tk|mk và User) hoặc đẩy acc xong từ Trạm 4 sang!</td></tr>`;
      if (ui.lastTableSig !== emptyHtml) {
        ui.lastTableSig = emptyHtml;
        tbody.innerHTML = emptyHtml;
      }
      updateBulkBar();
      return;
    }

    const fmt = (n) => (window.MX.fmtPower ? window.MX.fmtPower(n) : Number(n || 0).toLocaleString('vi-VN'));
    const s4UI = window.MX.WinDtStage4UI;
    const clanColorMap = new Map();
    for (const sq of snap.stage5_squads || []) {
      if (sq.unknown_clan) continue;
      const col = s4UI ? s4UI.getColor(sq.color_idx, false) : null;
      if (!col) continue;
      if (sq.clan_id > 0) clanColorMap.set(`${sq.server_id}|c${sq.clan_id}`, col);
      if (sq.clan_name) clanColorMap.set(`${sq.server_id}|n:${sq.clan_name.toLowerCase()}`, col);
    }

    const nextHtml = rows.map((r, idx) => {
      const a = r.account;
      const rt = r.runtime;
      const chk = ui.selected.has(a.id);
      const inGame = rt.running && rt.connected && Boolean(rt.char_name);
      const userDisp = priv.isOn() ? `Acc #${idx + 1}` : a.username;
      const charDisp = priv.isOn() ? (rt.char_name ? 'Nhân vật •••' : '—') : (rt.char_name || '—');
      const rawClan = rt.clan_name || a.last_clan_name || '';
      const col = s4UI ? s4UI.resolveRowColor(r, clanColorMap) : null;
      const clanHtml = s4UI ? s4UI.renderClanPillHtml(rawClan, col, priv.isOn(), a.last_clan_id || rt.clan_id || '') : `<span class="small-sub">${esc(rawClan || '—')}</span>`;
      const pow = Math.max(Number(rt.power || 0), Number(a.reached_power || 0));
      const statsTxt = inGame ? `HP:${fmt(rt.hp_goc)} · KI:${fmt(rt.mp_goc)} · SĐ:${rt.sd_goc || 0}${rt.max_stamina > 0 ? ` · TL:${rt.stamina}/${rt.max_stamina}` : ''}` : 'Chưa vào game';
      const nowMs = Date.now();
      const charmCnt = Object.values(rt.charm_expiries || a.charm_expiries || {}).filter((e) => Number(e) > nowMs + 30000).length;
      const charmLine = rt.charm_summary
        ? `<div class="small-sub" style="color:#67e8f9;max-width:210px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;" title="${esc(rt.charm_summary)}">🔮 ${esc(rt.charm_summary)}</div>`
        : (charmCnt > 0 ? `<div class="small-sub" style="color:#67e8f9;">🔮 Nhớ ${charmCnt} bùa còn hạn</div>` : '');
      const goalPow = a.target_power_override > 0 ? a.target_power_override : tPow;
      const goalTxt = goalPow > 0 ? fmt(goalPow) : '∞ 24/7';
      const mapLine = rt.map_name || (a.map_id > 0 ? formatMapName(a.map_id) : formatMapName(defMap));
      const zoneLine = rt.running && rt.map_id >= 0
        ? `K${rt.zone_id}`
        : (a.zone_mode === 'fixed' && a.zone_id >= 0 ? `Cố định K${a.zone_id}` : (mode === 'solo_split' ? 'Tự tách khu' : 'Theo Bang'));

      let stBadge = `<span class="badge b-idle">Chờ</span>`;
      if (a.done) stBadge = `<span class="badge b-done">✓ ĐẠT SM</span>`;
      else if (rt.fsm_state === 'OFFLINE') stBadge = `<span class="badge b-idle" style="color:#fde68a;border-color:rgba(245,158,11,0.45);">🔋 HẾT TL</span>`;
      else if (rt.fsm_state === 'MAINT') stBadge = `<span class="badge b-warn">🌙 CHỜ BT</span>`;
      else if (rt.fsm_state === 'ERROR') stBadge = `<span class="badge b-err">LỖI</span>`;
      else if (rt.running) stBadge = `<span class="badge b-farm">${esc(rt.fsm_state || 'FARM')}</span>`;

      const rowStyle = col ? `--s4-color:${col.hex};` : '';
      return `
        <tr data-id="${esc(a.id)}" class="${chk ? 'row-sel' : ''} ${col ? 'wdt-row-clan-tint' : ''}" style="${rowStyle}">
          <td><input type="checkbox" class="s5-row-chk" data-id="${esc(a.id)}" ${chk ? 'checked' : ''} /></td>
          <td class="text-dim">${idx + 1}</td>
          <td>
            <div style="font-weight:600;">${esc(userDisp)}${a.is_guest_user ? ` <span class="badge b-sky" style="font-size:9.5px;padding:1px 4px;">User</span>` : ''}</div>
            <div class="small-sub text-dim">${esc(charDisp)}${a.last_planet ? ` · ${esc(a.last_planet)}` : ''}</div>
          </td>
          <td>
            <div style="font-weight:500;">${esc(r.server_name)}</div>
            <div>${clanHtml}</div>
          </td>
          <td>
            <div>${esc(mapLine)}</div>
            <div class="small-sub text-dim">${esc(zoneLine)}</div>
          </td>
          <td>
            <div style="font-weight:600;color:var(--accent-hover);">${fmt(pow)}</div>
            <div class="small-sub text-dim">${statsTxt}</div>
            ${charmLine}
          </td>
          <td>
            <div style="font-weight:600;">${esc(goalTxt)}</div>
            <div class="small-sub text-dim">${mode === 'solo_split' ? '👤 Tách khu' : '🏰 Theo Bang'}</div>
          </td>
          <td>
            ${stBadge}
            <div class="small-sub text-dim" style="max-width:210px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;" title="${esc(priv.maskText(rt.status_text || ''))}">${esc(priv.maskText(rt.status_text || ''))}</div>
          </td>
          <td>
            <div class="act-row">
              ${rt.running
                ? `<button class="btn btn-xs btn-danger-ghost" data-act="stop" data-id="${esc(a.id)}" title="Dừng">⏹</button>
                   <button class="btn btn-xs btn-sky" data-act="peek" data-id="${esc(a.id)}" title="Soi / Ẩn 0ms">👁</button>`
                : `<button class="btn btn-xs btn-secondary" data-act="hl" data-id="${esc(a.id)}" title="Chạy Ẩn">👻</button>
                   <button class="btn btn-xs btn-primary" data-act="vis" data-id="${esc(a.id)}" title="Chạy Hiện">▶</button>`}
              <button class="btn btn-xs btn-secondary" data-act="edit" data-id="${esc(a.id)}" title="Sửa acc">✎</button>
            </div>
          </td>
        </tr>`;
    }).join('');
    if (force || nextHtml !== ui.lastTableSig) {
      ui.lastTableSig = nextHtml;
      tbody.innerHTML = nextHtml;
    }
    updateBulkBar();
  }

  function render(force) {
    const pane = document.getElementById('tab-st5');
    if (!pane) return;
    if (!ui.init) {
      pane.innerHTML = buildSkeleton();
      bindEvents();
      ui.init = true;
    }
    paint(Boolean(force));
  }

  return { render };
})();
