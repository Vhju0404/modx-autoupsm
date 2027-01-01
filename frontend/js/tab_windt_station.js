// Clean 4-Station Conveyor Renderer for Win DT Stations 2, 3, and 4:
// - Station 2 (`st2`): Tiền ĐHVT · 15M SM (NV #17–19 -> 15M SM, auto-pushes to Station 3)
// - Station 3 (`st3`): Auto ĐHVT (NV #20.1–20.2, VN clock sleep/wake, auto-pushes to Station 4)
// - Station 4 (`st4`): Trung Úy · DT (Colored Clan Squad Grid default + Detail Table + 0-gem DT)
window.MX = window.MX || {};

window.MX.WinDtStationUI = (function () {
  const META = {
    2: {
      paneId: 'tab-st2',
      title: 'Trạm 2 · Tiền ĐHVT (NV #17–19 → 15M SM)',
      stripDesc: 'Nâng chỉ số gốc, diệt Akkuman/Tambourine/Drum và cày đủ 15M SM → xong tự đẩy sang Trạm 3 (ĐHVT).',
      cfgStep: 's1',
      cfgLabel: 'Cài đặt Trạm 2',
      emptyMsg: 'Trạm 2 đang trống — acc xong NV #16 ở Trạm 1 sẽ tự đẩy sang đây, hoặc bấm + Nhập Acc.',
    },
    3: {
      paneId: 'tab-st3',
      title: 'Trạm 3 · Auto Đại Hội Võ Thuật',
      stripDesc: 'Canh giờ VN (UTC+7) ngủ/thức tự đăng ký & thắng Vòng 2 ĐHVT, báo cáo NV #20.2 → tự đẩy sang Trạm 4.',
      cfgStep: 's3',
      cfgLabel: 'Cài đặt ĐHVT',
      emptyMsg: 'Chưa có acc nào ở Trạm 3 — acc đạt 15M SM ở Trạm 2 sẽ tự đẩy sang đây.',
    },
    4: {
      paneId: 'tab-st4',
      title: 'Trạm 4 · Trung Úy Trắng · Doanh Trại',
      stripDesc: 'Pha 1: Up đủ 25M SM → Pha 2: Tự hội quân theo Bang ở Rừng Bamboo M27 đi DT (M53→M58→M59) → Báo cáo NV #22.',
      cfgStep: 's4',
      cfgLabel: 'Cài đặt Map 25M & DT',
      emptyMsg: 'Chưa có acc nào qua ĐHVT — acc thắng Vòng 2 ở Trạm 3 sẽ tự rơi vào đúng khung màu Bang tại đây.',
    },
  };

  const uiBySt = {
    2: { init: false, filter: 'all', search: '', selected: new Set(), clanKey: '', clanLbl: '' },
    3: { init: false, filter: 'all', search: '', selected: new Set(), clanKey: '', clanLbl: '' },
    4: { init: false, filter: 'all', search: '', selected: new Set(), clanKey: '', clanLbl: '', view: 'squads' },
  };

  function getSnap() {
    return (window.MX.state && window.MX.state.windt) || { config: {}, rows: [], summary: {}, stage4_squads: [] };
  }

  function effectiveStage(cfg, a) {
    const ov = String((a && a.windt_stage_override) || '').trim();
    if (ov === 'free_farm' || ov === 'st5') return 'free_farm';
    if (ov === 'nv19_done' || ov === 'nv20_15m' || ov === 'nv20_dhvt') return ov;
    if (ov === 'nv21_trung_uy' || ov === 'nv20_trung_uy') return 'nv21_trung_uy';
    const g = String((cfg && cfg.target_stage) || 'nv20_15m').trim();
    if (g === 'free_farm' || g === 'st5') return 'free_farm';
    return g === 'nv20_trung_uy' ? 'nv21_trung_uy' : g;
  }

  /// Exact 1-to-1 mirror of backend `windt_station_of(cfg, acc, rt) -> 2 | 3 | 4 | 5`.
  function stationOf(cfg, row) {
    const a = row.account || {};
    const rt = row.runtime || {};
    const eff = effectiveStage(cfg, a);
    if (eff === 'free_farm') return 5;
    const tid = Math.max(Number(rt.task_id || 0), Number(a.reached_task || 0));
    const tidx = Number(rt.task_id || 0) > 0 ? Number(rt.task_index || 0) : Number(a.reached_task_index || 0);
    const pow = Math.max(Number(rt.power || 0), Number(a.reached_power || 0));
    if (tid >= 21 || (tid === 20 && tidx >= 2) || eff === 'nv21_trung_uy') return 4;
    if ((tid === 20 && (tidx >= 1 || pow >= 15000000)) || eff === 'nv20_dhvt') return 3;
    return 2;
  }

  function fmtCd(sec) {
    const s = Math.max(0, Number(sec || 0));
    const h = Math.floor(s / 3600);
    const m = Math.floor((s % 3600) / 60);
    const r = s % 60;
    const pad = (v) => String(v).padStart(2, '0');
    return h > 0 ? `${pad(h)}:${pad(m)}:${pad(r)}` : `${pad(m)}:${pad(r)}`;
  }

  function rowsForStation(stNum) {
    const snap = getSnap();
    const cfg = snap.config || {};
    return (snap.rows || []).filter((r) => stationOf(cfg, r) === stNum);
  }

  function isS4Done(tid, tidx) {
    return tid >= 22 || (tid === 21 && tidx >= 3);
  }

  function s4PhaseOf(row) {
    const a = row.account || {};
    const rt = row.runtime || {};
    const tid = Math.max(Number(rt.task_id || 0), Number(a.reached_task || 0));
    const tidx = Number(rt.task_id || 0) > 0 ? Number(rt.task_index || 0) : Number(a.reached_task_index || 0);
    const pow = Math.max(Number(rt.power || 0), Number(a.reached_power || 0));
    if (isS4Done(tid, tidx)) return 'done';
    if ((tid === 21 && tidx === 0 && pow < 25000000) || (tid === 20 && tidx >= 2)) return 'up25';
    return 'dt';
  }

  function formatMapLabel(mapId) {
    const id = Number(mapId);
    if (Number.isNaN(id) || id < 0) return 'Dùng bãi Trạm 2';
    const list = (window.MX.state && window.MX.state.map_presets) || [];
    const hit = list.find((m) => Number(m.id) === id);
    return hit ? hit.name : `Map ${id}`;
  }

  function filterRows(stNum, baseRows) {
    const u = uiBySt[stNum];
    const q = u.search.trim().toLowerCase();
    return baseRows.filter((r) => {
      const a = r.account;
      const rt = r.runtime;
      const tid = Math.max(Number(rt.task_id || 0), Number(a.reached_task || 0));
      if (u.clanKey) {
        const cid = Number(rt.clan_id || a.last_clan_id || 0);
        const cname = String(rt.clan_name || a.last_clan_name || '').trim().toLowerCase();
        const key = cid > 0 ? `${a.server_id}|c${cid}` : (cname ? `${a.server_id}|n:${cname}` : `${a.server_id}|__unknown__`);
        if (key !== u.clanKey) return false;
      }
      const s4Done = s4PhaseOf(r) === 'done';
      if (u.filter === 'up25' && s4PhaseOf(r) !== 'up25') return false;
      if (u.filter === 'dt' && s4PhaseOf(r) !== 'dt') return false;
      if (u.filter === 'running' && !rt.running) return false;
      if (u.filter === 'pending' && (stNum === 4 ? s4Done : a.done)) return false;
      if (u.filter === 'done' && (stNum === 4 ? !s4Done : !a.done)) return false;
      if (u.filter === 'error' && rt.fsm_state !== 'ERROR' && !rt.last_error) return false;
      if (q) {
        const hay = `${a.username} ${a.tag || ''} ${r.server_name} ${rt.char_name || ''} ${rt.clan_name || a.last_clan_name || ''} ${rt.map_name || ''} ${rt.status_text || ''}`.toLowerCase();
        if (!hay.includes(q)) return false;
      }
      return true;
    });
  }

  function buildSkeleton(stNum) {
    const m = META[stNum];
    const p = `st${stNum}`;
    const isS4 = stNum === 4;
    const st4Tabs = isS4
      ? `<div class="hub-subtabs" id="${p}-views">
           <button type="button" class="hub-subbtn active" data-v="squads">Khung Màu Bang</button>
           <button type="button" class="hub-subbtn" data-v="table">Bảng Chi Tiết</button>
         </div>`
      : '';

    return `
      <div class="st-strip">
        <div class="st-strip-info">
          ${st4Tabs}
          <span class="text-dim" id="${p}-desc">${m.stripDesc}</span>
        </div>
        <div class="st-strip-controls">
          <label class="st-auto-toggle" title="Tự động chuyển acc sang trạm kế tiếp ngay khi hoàn thành trạm này">
            <input type="checkbox" id="${p}-auto-adv" />
            <span>Tự đẩy trạm tiếp</span>
          </label>
          <button type="button" class="btn btn-secondary btn-xs" id="${p}-open-cfg">⚙ ${m.cfgLabel}</button>
        </div>
      </div>

      ${stNum === 3 ? `<div class="dhvt-slim" id="st3-dhvt-bar" style="display:none;"></div>` : ''}

      <div class="toolbar" id="${p}-toolbar">
        <div class="toolbar-group" id="${p}-left-tools">
          <input type="text" id="${p}-search" placeholder="Tìm tài khoản, nhân vật, bang..." style="width:195px;" />
          <div class="chip-bar" id="${p}-chips">
            <button class="chip active" data-f="all">Tất cả</button>
            ${isS4 ? `<button class="chip" data-f="up25">⚡ Cần Up 25M</button><button class="chip" data-f="dt">🏰 Đủ 25M (DT)</button>` : ''}
            <button class="chip" data-f="running">Đang chạy</button>
            ${isS4 ? `<button class="chip" data-f="done">✓ Xong Tr.Úy</button>` : `<button class="chip" data-f="pending">Chưa xong</button>`}
            <button class="chip" data-f="error">Lỗi</button>
            <button class="chip active" id="${p}-clan-pill" style="display:none;border-color:rgba(56,189,248,0.55);color:#7dd3fc;">✕ Bỏ lọc</button>
          </div>
        </div>
        <div class="toolbar-group">
          <label class="threads-pill" title="Số luồng song song tối đa cho các trạm Win DT (1–500)">
            <span>Luồng</span>
            <input type="number" id="${p}-max-tabs" value="10" min="1" max="500" />
          </label>
          ${isS4 ? `<button type="button" class="btn btn-secondary btn-sm" id="st4-scan-clan" style="display:none;" title="Mở ẩn nhóm chưa có tên Bang để đọc tên Bang & tách màu">Đọc Bang</button>` : ''}
          ${isS4
            ? `<button type="button" class="btn btn-secondary btn-sm" id="st4-auto-hl" title="Chạy ẩn riêng nhóm acc dưới 25M SM ra bãi Up 25M (đủ 25M tự vào DT)">⚡ Up 25M</button>
               <button type="button" class="btn btn-primary btn-sm" id="st4-auto-vis" title="Chạy ẩn riêng nhóm acc đã đủ 25M SM hội quân M27 đi Doanh Trại">🏰 Đi DT ≥25M</button>`
            : `<button type="button" class="btn btn-primary btn-sm" id="${p}-auto-hl">▶ Xoay Ẩn</button>
               <button type="button" class="btn btn-secondary btn-sm" id="${p}-auto-vis">Xoay Hiện</button>`}
          <button type="button" class="btn btn-danger-ghost btn-sm" id="${p}-auto-stop" style="display:none;">⏸ Dừng Xoay</button>
          <button type="button" class="btn btn-danger-ghost btn-sm" id="${p}-stop">⏹ Dừng</button>
          <button type="button" class="btn btn-secondary btn-sm" id="${p}-add">＋ Nhập</button>
          <div class="more-wrap">
            <button type="button" class="btn btn-secondary btn-sm" id="${p}-more-btn">⋯ Khác ▾</button>
            <div class="more-pop hidden" id="${p}-more-pop">
              ${isS4
                ? `<button type="button" class="more-item" data-mact="s4_up25_vis">👁 Up 25M · Chạy Hiện</button>
                   <button type="button" class="more-item" data-mact="s4_dt_vis">👁 Đi DT ≥25M · Chạy Hiện</button>
                   <button type="button" class="more-item" data-mact="s4_all_hl">▶ Chạy Cả Trạm · Ẩn (Up + DT)</button>
                   <button type="button" class="more-item" data-mact="s4_all_vis">👁 Chạy Cả Trạm · Hiện (Up + DT)</button>
                   <button type="button" class="more-item" data-mact="s4_push_s5">➡ Đẩy Acc Xong Tr.Úy Sang Trạm 5</button>
                   <div class="more-sep"></div>`
                : `<button type="button" class="more-item" data-mact="hl">👻 Chạy Ẩn (đang lọc / chọn)</button>
                   <button type="button" class="more-item" data-mact="vis">👁 Chạy Hiện (đang lọc / chọn)</button>`}
              <button type="button" class="more-item" data-mact="assign">🏷 Gán Mốc · Map · Proxy</button>
              <button type="button" class="more-item" data-mact="reset">↺ Reset trạng thái Xong</button>
              <button type="button" class="more-item" data-mact="export">⤓ Xuất danh sách acc</button>
              <div class="more-sep"></div>
              <button type="button" class="more-item danger" data-mact="delete">🗑 Xóa acc đã chọn</button>
            </div>
          </div>
        </div>
      </div>

      ${isS4 ? `<div id="st4-squads-box" style="display:flex;flex-direction:column;gap:10px;overflow:auto;flex:1;min-height:0;padding-bottom:44px;"></div>` : ''}

      <div id="${p}-table-area" style="display:${isS4 ? 'none' : 'flex'};flex-direction:column;gap:8px;flex:1;min-height:0;">
        <div class="bulk-bar hidden" id="${p}-bulk-bar">
          <strong id="${p}-bulk-count" class="text-gold">Đã chọn 0</strong>
          <button class="btn btn-xs btn-primary" data-bulk="hl">👻 Chạy Ẩn</button>
          <button class="btn btn-xs btn-secondary" data-bulk="vis">👁 Chạy Hiện</button>
          <button class="btn btn-xs btn-secondary" data-bulk="assign">🏷 Gán Mốc</button>
          <button class="btn btn-xs btn-danger-ghost" data-bulk="stop">⏹ Dừng</button>
          <select id="${p}-bulk-hot" class="bulk-select">
            <option value="">Lệnh nhanh ▾</option>
            <option value="reset_xmap">Reset Xmap</option>
            <option value="switch_zone">Đổi khu trống</option>
            <option value="flag_8">Bật Cờ Đen (+10%)</option>
            <option value="flag_0">Tắt Cờ PK</option>
            <option value="pause">Tạm dừng Auto</option>
            <option value="resume">Tiếp tục Auto</option>
          </select>
          <button class="btn btn-xs btn-danger" data-bulk="delete">Xóa</button>
          <button class="btn btn-xs btn-secondary" id="${p}-clear-sel">✕ Bỏ chọn</button>
        </div>

        <div class="table-wrap" style="flex:1;min-height:180px;">
          <table class="data-table">
            <thead>
              <tr>
                <th style="width:24px;"><input type="checkbox" id="${p}-chk-all" /></th>
                <th style="width:28px;">#</th>
                <th>Tài khoản / Nhân vật</th>
                <th>Server · Bang</th>
                <th>Map · Khu</th>
                <th>SM · Chỉ số gốc</th>
                <th>Tiến độ</th>
                <th>Trạng thái</th>
                <th style="width:136px;">Thao tác</th>
              </tr>
            </thead>
            <tbody id="${p}-tbody"></tbody>
          </table>
        </div>
      </div>
    `;
  }

  async function runBulk(stNum, act, ids) {
    if (!ids || !ids.length) {
      window.MX.toast('Chưa có acc nào ở trạm này!', 'info');
      return;
    }
    try {
      if (act === 'edit') window.MX.WinDtModals.openEditModal(ids[0]);
      else if (act === 'assign') window.MX.WinDtModals.openBulkAssignModal(ids);
      else if (act === 'hl' || act === 'vis') {
        const vis = act === 'vis';
        const rep = await window.MX.api.StartWinDtStation(stNum, ids, vis);
        const started = rep && typeof rep === 'object'
          ? (Number(rep.launched || 0) + Number(rep.switched_mode || 0) + Number(rep.slept || 0))
          : ids.length;
        const capped = rep && typeof rep === 'object' ? Number(rep.capped_by_max_tabs || 0) : 0;
        if (started === 0 && capped > 0) {
          window.MX.toast(`⚠ Đầy trần Luồng (${rep.total_running}/${rep.max_tabs}) — tăng ô Luồng hoặc dừng bớt tab!`, 'err');
        } else if (capped > 0) {
          window.MX.toast(`Đã mở ${started} acc Trạm ${stNum} · còn ${capped} acc chờ vì đầy Luồng (${rep.total_running}/${rep.max_tabs}).`, 'info');
        } else {
          window.MX.toast(
            stNum === 3
              ? `Đã bật / hẹn giờ ngủ ĐHVT (${vis ? 'Hiện' : 'Ẩn'}) cho ${started || ids.length} acc.`
              : `Đang chạy ${vis ? 'hiện' : 'ẩn'} ${started || ids.length} acc Trạm ${stNum}.`,
            'ok'
          );
        }
      } else if (act === 'stop') {
        await window.MX.api.StopWinDtAccounts(ids);
        window.MX.toast(`Đã dừng ${ids.length} acc Trạm ${stNum}.`);
      } else if (act === 'reset') {
        await window.MX.api.ResetWinDtDone(ids);
        window.MX.toast(`Đã reset trạng thái cho ${ids.length} acc.`, 'ok');
        await window.MX.refreshBootstrap();
      } else if (act === 'delete') {
        if (!confirm(`Xóa ${ids.length} acc khỏi danh sách Win DT?`)) return;
        await window.MX.api.DeleteWinDtAccounts(ids);
        ids.forEach((id) => uiBySt[stNum].selected.delete(id));
        window.MX.toast(`Đã xóa ${ids.length} acc.`);
        await window.MX.refreshBootstrap();
      } else if (act.startsWith('hot:')) {
        const sub = act.slice(4);
        const [cmd, arg] = sub === 'flag_8' ? ['set_flag', '8']
          : (sub === 'flag_0' ? ['set_flag', '0'] : [sub, '']);
        const n = await window.MX.api.SendWinDtHotCommand(ids, cmd, arg);
        window.MX.toast(`Đã gửi lệnh "${cmd}" tới ${n} acc.`, 'ok');
      }
    } catch (err) { window.MX.toast(String(err), 'err'); }
  }

  function bindStationEvents(stNum) {
    const p = `st${stNum}`;
    const u = uiBySt[stNum];
    const targetIds = () => {
      if (u.selected.size > 0) return Array.from(u.selected);
      return filterRows(stNum, rowsForStation(stNum)).map((r) => r.account.id);
    };

    document.getElementById(`${p}-open-cfg`).onclick = () => {
      if (window.MX.navigateToConfig) window.MX.navigateToConfig(META[stNum].cfgStep);
    };

    document.getElementById(`${p}-auto-adv`).onchange = async (e) => {
      const on = e.target.checked;
      const prevCfg = getSnap().config || {};
      const cfg = {
        ...prevCfg,
        auto_advance_stage: on,
        auto_advance_max_stage: prevCfg.auto_advance_max_stage || 'nv21_trung_uy',
      };
      try {
        await window.MX.api.SaveWinDtConfig(cfg);
        await window.MX.refreshBootstrap();
        window.MX.toast(on ? 'Đã bật tự đẩy acc sang trạm tiếp theo (Trạm 2 → 3 → 4).' : 'Đã tắt tự đẩy trạm tiếp.', on ? 'ok' : 'info');
      } catch (err) { window.MX.toast(String(err), 'err'); }
    };

    document.getElementById(`${p}-max-tabs`).onchange = async (e) => {
      const n = Math.max(1, Math.min(500, parseInt(e.target.value, 10) || 10));
      e.target.value = String(n);
      try {
        await window.MX.api.SetWinDtMaxTabs(n);
        window.MX.toast(`Đã lưu Luồng Win DT = ${n}.`, 'ok');
      } catch (err) { window.MX.toast(String(err), 'err'); }
    };

    document.getElementById(`${p}-auto-hl`).onclick = async () => {
      if (stNum === 4) {
        const ids = rowsForStation(4).filter((r) => s4PhaseOf(r) === 'up25').map((r) => r.account.id);
        if (!ids.length) { window.MX.toast('Tất cả acc Trạm 4 đều đã đủ 25M SM!', 'info'); return; }
        await runBulk(4, 'hl', ids);
      } else {
        try {
          await window.MX.api.SetWinDtAutoRunning(true, 'headless', stNum);
          window.MX.toast(`Bật Xoay Ẩn Trạm ${stNum}.`, 'ok');
        } catch (err) { window.MX.toast(String(err), 'err'); }
      }
    };

    document.getElementById(`${p}-auto-vis`).onclick = async () => {
      if (stNum === 4) {
        const ids = rowsForStation(4).filter((r) => s4PhaseOf(r) === 'dt').map((r) => r.account.id);
        if (!ids.length) { window.MX.toast('Chưa có acc nào đủ 25M SM để đi DT — bấm ⚡ Up 25M trước nhé!', 'info'); return; }
        await runBulk(4, 'hl', ids);
      } else {
        try {
          await window.MX.api.SetWinDtAutoRunning(true, 'visible', stNum);
          window.MX.toast(`Bật Xoay Hiện Trạm ${stNum}.`, 'ok');
        } catch (err) { window.MX.toast(String(err), 'err'); }
      }
    };

    document.getElementById(`${p}-auto-stop`).onclick = async () => {
      try {
        await window.MX.api.SetWinDtAutoRunning(false, '', 0);
        window.MX.toast('Đã tạm dừng Xoay vòng.', 'info');
      } catch (err) { window.MX.toast(String(err), 'err'); }
    };

    document.getElementById(`${p}-stop`).onclick = async () => {
      const ids = u.selected.size > 0
        ? Array.from(u.selected)
        : rowsForStation(stNum).filter((r) => r.runtime && (r.runtime.running || r.runtime.sleeping)).map((r) => r.account.id);
      if (!ids.length) {
        window.MX.toast(`Không có acc nào đang chạy hoặc hẹn giờ ở Trạm ${stNum}.`, 'info');
        return;
      }
      await runBulk(stNum, 'stop', ids);
    };

    document.getElementById(`${p}-add`).onclick = () => window.MX.WinDtModals.openAddModal();

    const moreBtn = document.getElementById(`${p}-more-btn`);
    const morePop = document.getElementById(`${p}-more-pop`);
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
        const txt = await window.MX.api.ExportWinDtAccountsText(false);
        window.MX.modal.open('Xuất Danh Sách Acc Win DT', `<textarea id="wdt-exp-ta" rows="10" readonly>${window.MX.esc(txt || '')}</textarea>`, [
          { label: 'Đóng', cls: 'btn-secondary', onClick: () => window.MX.modal.close() },
          { label: 'Copy', cls: 'btn-primary', onClick: () => { const ta = document.getElementById('wdt-exp-ta'); if (ta) { ta.select(); document.execCommand('copy'); window.MX.toast('Đã copy!', 'ok'); } } },
        ]);
        return;
      }
      if (act === 's4_up25_vis') {
        const ids = rowsForStation(4).filter((r) => s4PhaseOf(r) === 'up25').map((r) => r.account.id);
        await runBulk(4, 'vis', ids);
        return;
      }
      if (act === 's4_dt_vis') {
        const ids = rowsForStation(4).filter((r) => s4PhaseOf(r) === 'dt').map((r) => r.account.id);
        await runBulk(4, 'vis', ids);
        return;
      }
      if (act === 's4_all_hl' || act === 's4_all_vis') {
        const ids = rowsForStation(4).filter((r) => s4PhaseOf(r) !== 'done').map((r) => r.account.id);
        await runBulk(4, act === 's4_all_vis' ? 'vis' : 'hl', ids);
        return;
      }
      if (act === 's4_push_s5') {
        const n = await window.MX.api.MoveWinDtAccountsToStation5([], true);
        window.MX.toast(n > 0 ? `➡ Đã đẩy ${n} acc Xong Trung Úy sang Trạm 5 · Up Tự Do!` : 'Chưa có acc nào xong Trung Úy ở Trạm 4.', n > 0 ? 'ok' : 'info');
        await window.MX.refreshBootstrap();
        return;
      }
      if (act === 'delete') {
        const ids = Array.from(u.selected);
        if (!ids.length) { window.MX.toast('Tick chọn các dòng cần xóa trước nhé.', 'info'); return; }
        await runBulk(stNum, 'delete', ids);
        return;
      }
      await runBulk(stNum, act, targetIds());
    };
    document.addEventListener('click', () => morePop.classList.add('hidden'));

    if (stNum === 4) {
      const scanBtn = document.getElementById('st4-scan-clan');
      if (scanBtn) {
        scanBtn.onclick = async () => {
          const unk = (getSnap().stage4_squads || []).find((s) => s.unknown_clan);
          if (unk && unk.account_ids && unk.account_ids.length) {
            await runBulk(4, 'hl', unk.account_ids);
          }
        };
      }
      const viewsBar = document.getElementById('st4-views');
      viewsBar.onclick = (e) => {
        const btn = e.target.closest('.hub-subbtn');
        if (!btn) return;
        u.view = btn.dataset.v;
        paintStation(4);
      };
    }

    document.getElementById(`${p}-search`).oninput = (e) => {
      u.search = e.target.value;
      u.clanKey = '';
      u.clanLbl = '';
      paintStation(stNum);
    };

    document.getElementById(`${p}-chips`).onclick = (e) => {
      if (e.target.closest(`#${p}-clan-pill`)) {
        u.clanKey = '';
        u.clanLbl = '';
        paintStation(stNum);
        return;
      }
      const btn = e.target.closest('.chip[data-f]');
      if (!btn) return;
      u.filter = btn.dataset.f;
      u.clanKey = '';
      u.clanLbl = '';
      document.querySelectorAll(`#${p}-chips .chip[data-f]`).forEach((c) => c.classList.toggle('active', c === btn));
      paintStation(stNum);
    };

    document.getElementById(`${p}-chk-all`).onchange = (e) => {
      const rows = filterRows(stNum, rowsForStation(stNum));
      if (e.target.checked) rows.forEach((r) => u.selected.add(r.account.id));
      else rows.forEach((r) => u.selected.delete(r.account.id));
      paintStation(stNum);
    };

    document.getElementById(`${p}-bulk-bar`).onclick = (e) => {
      const btn = e.target.closest('button[data-bulk]');
      if (!btn) return;
      runBulk(stNum, btn.dataset.bulk, Array.from(u.selected));
    };
    document.getElementById(`${p}-bulk-hot`).onchange = (e) => {
      const v = e.target.value;
      e.target.value = '';
      if (v) runBulk(stNum, `hot:${v}`, Array.from(u.selected));
    };
    document.getElementById(`${p}-clear-sel`).onclick = () => {
      u.selected.clear();
      const chk = document.getElementById(`${p}-chk-all`);
      if (chk) chk.checked = false;
      paintStation(stNum);
    };

    const tbody = document.getElementById(`${p}-tbody`);
    tbody.addEventListener('change', (e) => {
      const cb = e.target.closest('.st-row-chk');
      if (!cb) return;
      if (cb.checked) u.selected.add(cb.dataset.id);
      else u.selected.delete(cb.dataset.id);
      updateBulkBar(stNum);
    });
    tbody.addEventListener('click', async (e) => {
      const roleBtn = e.target.closest('button[data-dhvt-role]');
      if (roleBtn) {
        const next = roleBtn.dataset.dhvtRole === 'filler' ? 'fighter' : 'filler';
        try {
          await window.MX.api.SetWinDtAccountDhvtRole(roleBtn.dataset.id, next);
          await window.MX.refreshBootstrap();
        } catch (err) { window.MX.toast(String(err), 'err'); }
        return;
      }
      const btn = e.target.closest('button[data-act]');
      if (!btn) return;
      const id = btn.dataset.id;
      const act = btn.dataset.act;
      if (act === 'peek') {
        try { await window.MX.api.PeekWinDtAccount(id); } catch (err) { window.MX.toast(String(err), 'err'); }
      } else {
        await runBulk(stNum, act, [id]);
      }
    });
  }

  function updateBulkBar(stNum) {
    const p = `st${stNum}`;
    const u = uiBySt[stNum];
    const bar = document.getElementById(`${p}-bulk-bar`);
    const cnt = document.getElementById(`${p}-bulk-count`);
    if (bar) bar.classList.toggle('hidden', u.selected.size === 0);
    if (cnt) cnt.textContent = `Đã chọn ${u.selected.size}`;
  }

  function paintStation(stNum) {
    const p = `st${stNum}`;
    const u = uiBySt[stNum];
    const snap = getSnap();
    const cfg = snap.config || {};
    const sum = snap.summary || {};
    const esc = window.MX.esc;
    const priv = window.MX.privacy;
    const baseRows = rowsForStation(stNum);
    const rows = filterRows(stNum, baseRows);

    const advChk = document.getElementById(`${p}-auto-adv`);
    if (advChk && document.activeElement !== advChk) advChk.checked = Boolean(cfg.auto_advance_stage);
    const maxEl = document.getElementById(`${p}-max-tabs`);
    const maxTabs = sum.max_tabs || cfg.max_tabs || 10;
    if (maxEl && document.activeElement !== maxEl) maxEl.value = String(maxTabs);

    const autoHere = Boolean(sum.auto_running) && (sum.auto_run_station === 0 || sum.auto_run_station === stNum);
    const bHl = document.getElementById(`${p}-auto-hl`);
    const bVis = document.getElementById(`${p}-auto-vis`);
    const bStopRot = document.getElementById(`${p}-auto-stop`);
    if (stNum !== 4) {
      if (bHl) bHl.style.display = autoHere ? 'none' : '';
      if (bVis) bVis.style.display = autoHere ? 'none' : '';
      if (bStopRot) {
        bStopRot.style.display = autoHere ? '' : 'none';
        bStopRot.textContent = `⏸ Dừng Xoay (${sum.auto_run_mode === 'visible' ? 'Hiện' : 'Ẩn'})`;
      }
    }

    if (stNum === 3) {
      const bar = document.getElementById('st3-dhvt-bar');
      const ds = snap.dhvt_schedule || {};
      if (bar && ds.server_clock) {
        bar.style.display = 'flex';
        const modeTxt = ds.wait_mode === 'farm' ? 'Cày chờ giờ'
          : (ds.wait_mode === 'map52' ? 'Đứng Map 52' : `Ngủ hẹn giờ (bật sớm ${ds.wake_before_min ?? 2}p)`);
        const pCls = ds.phase === 'register' ? 'b-done' : (ds.phase === 'fighting' ? 'b-farm' : 'b-sky');
        bar.innerHTML = `
          <div><b>ĐHVT:</b> ${esc(ds.tournament_names || '')} <span class="text-dim">(${esc(ds.hours_text || '')})</span> · <b>${esc(ds.phase_label || '')}</b> · Giờ VN: <code>${esc(ds.server_clock)}</code></div>
          <div style="display:flex;align-items:center;gap:6px;">
            <span class="badge b-idle">${modeTxt}</span>
            <span class="badge ${pCls}">${esc(ds.next_event_label || 'Chờ')} · ${fmtCd(ds.countdown_sec)}</span>
          </div>`;
      } else if (bar) {
        bar.style.display = 'none';
      }
    }

    if (stNum === 4) {
      const up25Cnt = baseRows.filter((r) => s4PhaseOf(r) === 'up25').length;
      const dtCnt = baseRows.filter((r) => s4PhaseOf(r) === 'dt').length;
      const doneCnt = baseRows.filter((r) => s4PhaseOf(r) === 'done').length;
      const upMapTxt = formatMapLabel(typeof cfg.stage4_up25_map_id === 'number' ? cfg.stage4_up25_map_id : -1);
      const descEl = document.getElementById('st4-desc');
      if (descEl) {
        descEl.innerHTML = `⚡ Up 25M: <b class="text-gold">${up25Cnt}</b> <span class="badge b-idle" style="font-size:10.5px;cursor:pointer;" id="st4-map-pill" title="Bấm để đổi bãi Up 25M SM">📍 ${esc(upMapTxt)}</span> → 🏰 Sẵn DT ≥25M: <b class="text-sky">${dtCnt}</b> → ✓ Xong: <b class="text-green">${doneCnt}</b>`;
        const mp = descEl.querySelector('#st4-map-pill');
        if (mp) mp.onclick = () => { if (window.MX.navigateToConfig) window.MX.navigateToConfig('s4'); };
      }
      if (bHl) { bHl.textContent = `⚡ Up 25M (${up25Cnt})`; bHl.disabled = up25Cnt === 0; }
      if (bVis) { bVis.textContent = `🏰 Đi DT ≥25M (${dtCnt})`; bVis.disabled = dtCnt === 0; }
      const unk = (snap.stage4_squads || []).find((s) => s.unknown_clan);
      const scanBtn = document.getElementById('st4-scan-clan');
      if (scanBtn) {
        const n = unk ? (unk.account_ids || []).length : 0;
        scanBtn.style.display = n > 0 ? '' : 'none';
        scanBtn.textContent = `Đọc Bang (${n})`;
      }
      document.querySelectorAll('#st4-views .hub-subbtn').forEach((b) => b.classList.toggle('active', b.dataset.v === u.view));
      const sqBox = document.getElementById('st4-squads-box');
      const tblArea = document.getElementById('st4-table-area');
      const leftTools = document.getElementById('st4-left-tools');
      if (sqBox) sqBox.style.display = u.view === 'squads' ? 'flex' : 'none';
      if (tblArea) tblArea.style.display = u.view === 'table' ? 'flex' : 'none';
      if (leftTools) leftTools.style.display = u.view === 'table' ? 'flex' : 'none';
      if (u.view === 'squads' && sqBox && window.MX.WinDtStage4UI) {
        window.MX.WinDtStage4UI.render(sqBox, snap, {
          compactHeader: true,
          onFilterClan: (sq, dispLabel) => {
            u.clanKey = sq.squad_key;
            u.clanLbl = dispLabel;
            u.view = 'table';
            paintStation(4);
          },
        });
        return;
      }
    }

    const cfPill = document.getElementById(`${p}-clan-pill`);
    if (cfPill) {
      cfPill.style.display = u.clanKey ? '' : 'none';
      if (u.clanKey) cfPill.textContent = `✕ Bỏ lọc: ${u.clanLbl || 'Bang'}`;
    }

    const valid = new Set(baseRows.map((r) => r.account.id));
    for (const id of Array.from(u.selected)) if (!valid.has(id)) u.selected.delete(id);

    const tbody = document.getElementById(`${p}-tbody`);
    if (!tbody || tbody.matches(':active')) return;
    if (rows.length === 0) {
      tbody.innerHTML = `<tr><td colspan="9" style="text-align:center;padding:34px;color:var(--text-dim);">${esc(META[stNum].emptyMsg)}</td></tr>`;
      updateBulkBar(stNum);
      return;
    }

    const fmt = (n) => (window.MX.fmtPower ? window.MX.fmtPower(n) : Number(n || 0).toLocaleString('vi-VN'));
    const s4UI = window.MX.WinDtStage4UI;
    const clanColorMap = s4UI ? s4UI.buildClanColorMap(snap) : null;

    tbody.innerHTML = rows.map((r, idx) => {
      const a = r.account;
      const rt = r.runtime;
      const chk = u.selected.has(a.id);
      const inGame = rt.running && rt.connected && Boolean(rt.char_name);
      const userDisp = priv.isOn() ? `Acc #${idx + 1}` : a.username;
      const charDisp = priv.isOn() ? (rt.char_name ? 'Nhân vật •••' : '—') : (rt.char_name || '—');
      const rawClan = rt.clan_name || a.last_clan_name || '';
      const col = s4UI ? s4UI.resolveRowColor(r, clanColorMap) : null;
      const clanHtml = s4UI
        ? s4UI.renderClanPillHtml(rawClan, col, priv.isOn(), a.last_clan_id || rt.clan_id || '')
        : `<span class="small-sub">${esc(rawClan || '—')}</span>`;
      const tid = Math.max(Number(rt.task_id || 0), Number(a.reached_task || 0));
      const tidx = Number(rt.task_id || 0) > 0 ? Number(rt.task_index || 0) : Number(a.reached_task_index || 0);
      const pow = Math.max(Number(rt.power || 0), Number(a.reached_power || 0));
      const statsTxt = inGame ? `HP:${fmt(rt.hp_goc)} · KI:${fmt(rt.mp_goc)} · SĐ:${rt.sd_goc || 0}` : 'Chưa vào game';
      const roleHtml = stNum === 3
        ? `<button type="button" class="btn btn-xs ${a.dhvt_role === 'filler' ? 'btn-secondary' : 'btn-sky'}" data-dhvt-role="${a.dhvt_role === 'filler' ? 'filler' : 'fighter'}" data-id="${esc(a.id)}" style="padding:1px 6px;font-size:10.5px;margin-top:3px;">${a.dhvt_role === 'filler' ? '🛡️ Kẹp' : '⚔ Đánh'}</button>`
        : '';

      let stBadge = `<span class="badge b-idle">Chờ</span>`;
      if (rt.running && rt.s5_borrowed) stBadge = `<span class="badge b-sky">⚡ UP KÉ TR.5</span>`;
      else if (isS4Done(tid, tidx) && stNum === 4) stBadge = `<span class="badge b-done">✓ XONG TR.ÚY</span>`;
      else if (rt.fsm_state === 'OFFLINE') stBadge = `<span class="badge b-idle" style="color:#fde68a;border-color:rgba(245,158,11,0.45);">🔋 HẾT TL</span>`;
      else if (rt.fsm_state === 'MAINT') stBadge = `<span class="badge b-warn">🌙 CHỜ BT</span>`;
      else if (rt.fsm_state === 'ERROR') stBadge = `<span class="badge b-err">LỖI</span>`;
      else if (rt.sleeping || rt.fsm_state === 'SLEEP') stBadge = `<span class="badge b-sky">NGỦ HẸN GIỜ</span>`;
      else if (rt.dhvt_in_ring || rt.map_id === 51) stBadge = `<span class="badge b-farm">TRÊN ĐÀI</span>`;
      else if (rt.running) stBadge = `<span class="badge b-farm">${esc(rt.fsm_state || 'CHẠY')}</span>`;

      const rowStyle = col ? `--s4-color:${col.hex};` : '';
      return `
        <tr class="${chk ? 'row-sel' : ''} ${col ? 'wdt-row-clan-tint' : ''}" style="${rowStyle}">
          <td><input type="checkbox" class="st-row-chk" data-id="${esc(a.id)}" ${chk ? 'checked' : ''} /></td>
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
            <div>${esc(rt.map_name || '—')}</div>
            <div class="small-sub text-dim">${rt.map_id > 0 ? `K${rt.zone_id}` : ''}</div>
          </td>
          <td>
            <div style="font-weight:600;color:var(--accent-hover);">${fmt(pow)}</div>
            <div class="small-sub text-dim">${statsTxt}</div>
          </td>
          <td>
            <div style="font-weight:600;">NV #${tid}.${tidx}</div>
            ${roleHtml}
          </td>
          <td>
            ${stBadge}
            <div class="small-sub text-dim" style="max-width:210px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;" title="${esc(priv.maskText(rt.status_text || ''))}">${esc(priv.maskText(rt.status_text || ''))}</div>
          </td>
          <td>
            <div class="act-row">
              ${rt.running && !rt.s5_borrowed
                ? `<button class="btn btn-xs btn-danger-ghost" data-act="stop" data-id="${esc(a.id)}" title="Dừng">⏹</button>
                   <button class="btn btn-xs btn-sky" data-act="peek" data-id="${esc(a.id)}" title="Soi / Ẩn 0ms">👁</button>`
                : rt.running && rt.s5_borrowed
                  ? `<button class="btn btn-xs btn-primary" data-act="hl" data-id="${esc(a.id)}" title="Thu hồi từ Trạm 5 về chạy Trạm ${stNum} ngay (0ms)">⚡ Về Tr.${stNum}</button>
                     <button class="btn btn-xs btn-sky" data-act="peek" data-id="${esc(a.id)}" title="Soi / Ẩn 0ms">👁</button>`
                : rt.sleeping
                  ? `<button class="btn btn-xs btn-danger-ghost" data-act="stop" data-id="${esc(a.id)}" title="Hủy hẹn giờ ngủ ĐHVT">⏹</button>
                     <button class="btn btn-xs btn-secondary" data-act="hl" data-id="${esc(a.id)}" title="Cập nhật hẹn giờ Ẩn">👻</button>`
                  : `<button class="btn btn-xs btn-secondary" data-act="hl" data-id="${esc(a.id)}" title="Chạy Ẩn">👻</button>
                     <button class="btn btn-xs btn-primary" data-act="vis" data-id="${esc(a.id)}" title="Chạy Hiện">▶</button>`}
              <button class="btn btn-xs btn-secondary" data-act="edit" data-id="${esc(a.id)}" title="Sửa acc">✎</button>
            </div>
          </td>
        </tr>
      `;
    }).join('');
    updateBulkBar(stNum);
  }

  function render(stNum) {
    const pane = document.getElementById(META[stNum].paneId);
    if (!pane) return;
    if (!uiBySt[stNum].init) {
      pane.innerHTML = buildSkeleton(stNum);
      bindStationEvents(stNum);
      uiBySt[stNum].init = true;
    }
    paintStation(stNum);
  }

  return { render, stationOf, rowsForStation };
})();

// Compatibility shim for modals referencing `WinDtTab.render`
window.MX.WinDtTab = {
  render() {
    const t = window.MX.state && window.MX.state.activeTab;
    if (t === 'st2') window.MX.WinDtStationUI.render(2);
    else if (t === 'st3') window.MX.WinDtStationUI.render(3);
    else if (t === 'st4') window.MX.WinDtStationUI.render(4);
    else if (t === 'st5' && window.MX.WinDtStage5UI) window.MX.WinDtStage5UI.render();
  },
};
