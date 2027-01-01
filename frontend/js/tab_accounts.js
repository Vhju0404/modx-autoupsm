// Tab 1: Bảng Quản Lý Dàn Clone Up Sức Mạnh & Nhiệm Vụ Theo Mốc (Live Telemetry + 0ms Hiện/Ẩn + Stats Live)
window.MX = window.MX || {};

window.MX.AccountsTab = (function () {
  const ui = {
    filter: 'all', // all | running | pending | done | moc1 | moc2 | moc3 | warn
    search: '',
    serverFilter: '',
    tagFilter: '',
    profileFilter: '',
    page: 1,
    pageSize: 50,
    selected: new Set(),
    xrayId: '',
    initialized: false,
  };

  function fmtRamLive(rt) {
    if (!rt || !rt.running) return { text: '', title: '' };
    const kb = Number(rt.ram_kb || 0);
    const tot = Number(rt.swarm_total_kb || 0);
    if (tot > 0 && kb > 0) {
      const txt = kb < 1024 ? `${kb}KB` : `${(kb / 1024).toFixed(1)}MB`;
      return {
        text: txt,
        title: `RAM thật tiến trình Rust IOCP: ${(tot / 1024).toFixed(2)} MB tổng · chia bình quân ${txt}/acc`,
      };
    }
    if (rt.ram_mb > 0) return { text: `${rt.ram_mb}MB`, title: `WorkingSet: ${rt.ram_mb} MB` };
    if (kb > 0) {
      const txt = kb < 1024 ? `${kb}KB` : `${(kb / 1024).toFixed(1)}MB`;
      return { text: txt, title: `RAM: ${txt}` };
    }
    return { text: '', title: '' };
  }

  function effectivePower(r) {
    return Math.max(Number(r.runtime?.power || 0), Number(r.account?.reached_power || 0));
  }

  function effectiveTask(r) {
    return Math.max(Number(r.runtime?.task_id || 0), Number(r.account?.reached_task || 0));
  }

  function fmtNum(n) {
    return Number(n || 0).toLocaleString('vi-VN');
  }

  function fmtShort(n) {
    if (window.MX.fmtPower) return window.MX.fmtPower(n);
    return fmtNum(n);
  }

  function getFilteredRows() {
    const st = window.MX.state;
    const q = ui.search.trim().toLowerCase();
    return (st.rows || []).filter((r) => {
      const a = r.account;
      if (a.account_role === 'clan_leader' || a.account_role === 'gold_mule') return false;
      const rt = r.runtime;
      const pow = effectivePower(r);
      const tid = effectiveTask(r);
      if (ui.filter === 'guest' && !(a.is_guest_user || a.pending_reg)) return false;
      if (ui.filter === 'running' && !rt.running) return false;
      if (ui.filter === 'pending' && a.done) return false;
      if (ui.filter === 'done' && !a.done) return false;
      const titleLow = String(rt.task_title || '').toLowerCase();
      const isClanTask = tid >= 12 || rt.has_clan || titleLow.includes('bang hội') || titleLow.includes('bang hoi') || titleLow.includes('vào 1 bang');
      if (ui.filter === 'moc1' && !(tid >= 10)) return false;
      if (ui.filter === 'moc2' && !isClanTask) return false;
      if (ui.filter === 'moc3' && !(pow >= 1500000)) return false;
      if (ui.filter === 'warn' && !(rt.fsm_state === 'ERROR' || rt.last_error || r.proxy_status === 'die')) return false;
      if (ui.serverFilter && a.server_id !== ui.serverFilter) return false;
      if (ui.tagFilter && (a.tag || '') !== ui.tagFilter) return false;
      if (ui.profileFilter && a.profile_id !== ui.profileFilter) return false;
      if (q) {
        const hay = `${a.username} ${a.tag || ''} ${r.server_name} ${r.profile_name} ${rt.char_name || ''} ${rt.map_name || ''} ${rt.task_title || ''} ${rt.status_text || ''}`.toLowerCase();
        if (!hay.includes(q)) return false;
      }
      return true;
    });
  }

  function render() {
    const root = document.getElementById('tab-accounts');
    if (!ui.initialized) {
      root.innerHTML = `
        <div class="toolbar">
          <div class="toolbar-group">
            <input type="text" id="acc-search" placeholder="Tìm tài khoản, nhân vật, nhiệm vụ..." style="width:205px;" />
            <select id="acc-filter-sv"><option value="">Tất cả SV</option></select>
            <select id="acc-filter-prof"><option value="">Profile Mốc</option></select>
            <select id="acc-filter-tag"><option value="">Nhóm</option></select>
          </div>
          <div class="toolbar-group">
            <label class="threads-pill" title="Số luồng tối đa chạy song song cho Trạm 1 (1–2000)">
              <span>Luồng</span>
              <input type="number" id="t1-max-tabs" value="5" min="1" max="2000" />
            </label>
            <button class="btn btn-primary btn-sm" id="btn-t1-autorun">▶ Xoay Vòng</button>
            <button class="btn btn-danger-ghost btn-sm" id="btn-t1-stop-all">⏹ Dừng</button>
            <button class="btn btn-secondary btn-sm" id="btn-create-auto-user" title="Tự đăng ký hàng loạt acc User (-101)">⚡ Reg User</button>
            <button class="btn btn-secondary btn-sm" id="btn-add-acc-bulk">＋ Thêm</button>
            <div class="more-wrap">
              <button type="button" class="btn btn-secondary btn-sm" id="btn-t1-more">⋯ Khác ▾</button>
              <div class="more-pop hidden" id="t1-more-pop">
                <button type="button" class="more-item" id="btn-export-guest">⤓ Xuất User Chuẩn</button>
                <button type="button" class="more-item" id="btn-export-acc">⤓ Xuất Danh Sách Acc</button>
                <div class="more-sep"></div>
                <button type="button" class="more-item" id="btn-t1-open-prof">⚙ Cài Profile Trạm 1</button>
              </div>
            </div>
          </div>
        </div>

        <div class="chip-bar" id="acc-chips">
          <button class="chip active" data-f="all">Tất cả</button>
          <button class="chip" data-f="guest">👤 Acc User</button>
          <button class="chip" data-f="running">Đang chạy</button>
          <button class="chip" data-f="pending">Chưa đạt mốc</button>
          <button class="chip" data-f="done">✓ Đã đạt mốc</button>
          <button class="chip" data-f="warn">⚠ Cảnh báo / Lỗi</button>
        </div>

        <div class="bulk-bar hidden" id="acc-bulk-bar">
          <strong id="bulk-count" class="text-gold">Đã chọn 0</strong>
          <button class="btn btn-xs btn-success" data-bulk="start">▶ Chạy</button>
          <button class="btn btn-xs btn-sky" data-bulk="start_headless" title="Chuyển/Mở ẩn không cửa sổ (0ms ngắt mạng · Rust Master ~50KB RAM/acc)">👻 Treo ngầm</button>
          <button class="btn btn-xs btn-secondary" data-bulk="open_visible" title="Chuyển/Mở cửa sổ 30 FPS (0ms ngắt mạng, không out game)">👁 Mở có hình</button>
          <button class="btn btn-xs btn-danger-ghost" data-bulk="stop">⏹ Dừng</button>
          <button class="btn btn-xs btn-secondary" data-bulk="restart">↻ Mở lại</button>
          <button class="btn btn-xs btn-secondary" data-bulk="assign">🏷️ Gán Mốc</button>
          <button class="btn btn-xs btn-sky" data-bulk="force_giftcode">🎁 Nhập mã</button>
          <button class="btn btn-xs btn-secondary" data-bulk="reset_done">↺ Cày lại</button>
          <select id="bulk-more-act" class="bulk-select" title="Lệnh nhanh gửi xuống các tab đang chọn">
            <option value="">⚡ Lệnh nhanh ▾</option>
            <option value="reset_xmap">🔄 Reset Xmap (gỡ kẹt map)</option>
            <option value="switch_zone">🔀 Đổi khu vắng</option>
            <option value="force_store">🏠 Ép cất đồ</option>
            <option value="force_sell">💰 Ép bán rác</option>
            <option value="pause">⏸ Tạm dừng Auto</option>
            <option value="resume">▶ Tiếp tục Auto</option>
            <option value="toggle_mob">👾 Ẩn/Hiện quái</option>
            <option value="toggle_char">🧍 Ẩn/Hiện NV</option>
            <option value="eco_lite">🌿 Eco Nhẹ (Khuyên dùng)</option>
            <option value="eco_grid">⚡ Eco Siêu Nhẹ Xem Lưới</option>
            <option value="eco_full">🎨 Đồ họa Đầy Đủ</option>
            <option value="flag_8">🏴 Bật Cờ Đen (+10% TNSM)</option>
            <option value="flag_0">🏳 Tắt Cờ PK</option>
            <option value="black">🕶 Ẩn/Hiện tab game</option>
          </select>
          <button class="btn btn-xs btn-danger" data-bulk="delete">🗑 Xóa</button>
        </div>

        <div class="table-wrap">
          <table class="data-table">
            <thead>
              <tr>
                <th style="width:26px;"><input type="checkbox" id="acc-check-all" /></th>
                <th style="width:26px;">#</th>
                <th>Tài khoản / Nhân vật</th>
                <th>SV · Mốc Cày</th>
                <th>Map · Khu</th>
                <th>Sức Mạnh · TN</th>
                <th>Nhiệm Vụ &amp; Tiến Độ</th>
                <th>Proxy</th>
                <th>Trạng thái</th>
                <th class="col-actions" style="width:136px;">Thao tác</th>
              </tr>
            </thead>
            <tbody id="acc-tbody"></tbody>
          </table>
        </div>
        <div class="toolbar" id="acc-pager" style="margin-top:8px;padding:6px 10px;background:var(--bg-elev);border:1px solid var(--border);border-radius:8px;font-size:12px;">
          <div class="toolbar-group" style="gap:8px;align-items:center;">
            <span id="acc-page-info" class="text-dim">Hiển thị 0 / 0</span>
            <button class="btn btn-xs btn-secondary" id="acc-select-all-filtered" title="Chọn toàn bộ tài khoản đang khớp bộ lọc hiện tại">☑ Chọn hết lọc</button>
            <button class="btn btn-xs btn-secondary" id="acc-clear-select" title="Bỏ chọn tất cả">✕ Bỏ chọn</button>
          </div>
          <div class="toolbar-group" style="gap:6px;align-items:center;">
            <select id="acc-page-size" style="height:26px;font-size:11.5px;padding:0 6px;">
              <option value="50" selected>50 dòng/trang</option>
              <option value="100">100 dòng/trang</option>
              <option value="200">200 dòng/trang</option>
            </select>
            <button class="btn btn-xs btn-secondary" id="acc-page-prev">‹ Trước</button>
            <span id="acc-page-num" style="min-width:68px;text-align:center;font-weight:600;">1 / 1</span>
            <button class="btn btn-xs btn-secondary" id="acc-page-next">Sau ›</button>
          </div>
        </div>
      `;
      bindStaticEvents();
      ui.initialized = true;
    }

    if (window.MX.AccountActions && window.MX.AccountActions.syncT1Chrome) {
      window.MX.AccountActions.syncT1Chrome();
    }
    syncDropdownFilters();
    renderTableBody();
    updateBulkBar();
    refreshOpenXRayIfNeeded();
  }

  function actionCtx() {
    return {
      openXRay,
      onDeleted: (ids) => {
        ids.forEach((id) => ui.selected.delete(id));
        const chkAll = document.getElementById('acc-check-all');
        if (chkAll) chkAll.checked = false;
      },
    };
  }

  function bindStaticEvents() {
    document.getElementById('acc-search').oninput = (e) => {
      ui.search = e.target.value;
      ui.page = 1;
      renderTableBody();
    };
    if (window.MX.AccountActions && window.MX.AccountActions.bindT1ToolbarControls) {
      window.MX.AccountActions.bindT1ToolbarControls();
    }
    document.getElementById('acc-filter-sv').onchange = (e) => {
      ui.serverFilter = e.target.value;
      ui.page = 1;
      renderTableBody();
    };
    document.getElementById('acc-filter-prof').onchange = (e) => {
      ui.profileFilter = e.target.value;
      ui.page = 1;
      renderTableBody();
    };
    document.getElementById('acc-filter-tag').onchange = (e) => {
      ui.tagFilter = e.target.value;
      ui.page = 1;
      renderTableBody();
    };
    document.getElementById('acc-chips').addEventListener('click', (e) => {
      const btn = e.target.closest('.chip');
      if (!btn) return;
      ui.filter = btn.dataset.f;
      ui.page = 1;
      document.querySelectorAll('#acc-chips .chip').forEach((c) => c.classList.toggle('active', c === btn));
      renderTableBody();
    });
    document.getElementById('acc-check-all').onchange = (e) => {
      const rows = getFilteredRows();
      const start = (ui.page - 1) * ui.pageSize;
      const pageRows = rows.slice(start, start + ui.pageSize);
      if (e.target.checked) pageRows.forEach((r) => ui.selected.add(r.account.id));
      else pageRows.forEach((r) => ui.selected.delete(r.account.id));
      renderTableBody();
      updateBulkBar();
    };
    document.getElementById('acc-select-all-filtered').onclick = () => {
      getFilteredRows().forEach((r) => ui.selected.add(r.account.id));
      renderTableBody();
      updateBulkBar();
    };
    document.getElementById('acc-clear-select').onclick = () => {
      ui.selected.clear();
      renderTableBody();
      updateBulkBar();
    };
    document.getElementById('acc-page-size').onchange = (e) => {
      ui.pageSize = Math.max(20, parseInt(e.target.value, 10) || 50);
      ui.page = 1;
      renderTableBody();
    };
    document.getElementById('acc-page-prev').onclick = () => {
      if (ui.page > 1) { ui.page--; renderTableBody(); }
    };
    document.getElementById('acc-page-next').onclick = () => {
      const totalPages = Math.max(1, Math.ceil(getFilteredRows().length / ui.pageSize));
      if (ui.page < totalPages) { ui.page++; renderTableBody(); }
    };

    const tbody = document.getElementById('acc-tbody');
    tbody.addEventListener('change', (e) => {
      const chk = e.target.closest('.row-chk');
      if (!chk) return;
      if (chk.checked) ui.selected.add(chk.dataset.id);
      else ui.selected.delete(chk.dataset.id);
      const tr = chk.closest('tr');
      if (tr) tr.classList.toggle('selected', chk.checked);
      updateBulkBar();
    });
    tbody.addEventListener('click', async (e) => {
      const btn = e.target.closest('button[data-act]');
      if (btn) {
        e.stopPropagation();
        const id = btn.dataset.id;
        const act = btn.dataset.act;
        try {
          if (act === 'start' || act === 'start_headless') {
            const rowObj = (window.MX.state.rows || []).find((r) => r.account.id === id);
            if (rowObj && rowObj.account && rowObj.account.done) {
              window.MX.toast('ℹ Acc này đã ĐẠT MỐC — bấm ↺ Cày lại (hoặc chuột phải) nếu muốn chạy tiếp!', 'info');
              return;
            }
          }
          if (act === 'start') await window.MX.api.StartSelected([id]);
          if (act === 'start_headless') {
            await window.MX.api.StartHeadless([id]);
            window.MX.toast('👻 Đang mở acc Treo ngầm (⚡ Rust Master)...', 'ok');
          }
          if (act === 'stop') await window.MX.api.StopSelected([id]);
          if (act === 'focus') await window.MX.api.FocusWindow(id);
          if (act === 'show_0ms' || act === 'peek' || act === 'open_visible') {
            await window.MX.api.SwitchAccountMode([id], true);
            window.MX.toast('👁 Mở cửa sổ 30 FPS (0ms ngắt mạng, không out game — đóng X tự ẩn lại)!', 'ok');
          }
          if (act === 'hide_0ms') {
            await window.MX.api.SwitchAccountMode([id], false);
            window.MX.toast('👻 Chuyển chạy ẩn Rust Master (0ms ngắt mạng, giữ nguyên phiên)!', 'ok');
          }
          if (act === 'stats') {
            if (window.MX.LootTab) window.MX.LootTab.openForAccount(id);
          }
          if (act === 'edit') window.MX.AccountModals.openEditAccountModal(id);
        } catch (err) {
          window.MX.toast(String(err), 'err');
        }
        return;
      }
      const xr = e.target.closest('[data-xray]');
      if (xr) {
        e.stopPropagation();
        openXRay(xr.dataset.xray);
      }
    });
    tbody.addEventListener('contextmenu', (e) => {
      const tr = e.target.closest('tr[data-id]');
      if (!tr) return;
      e.preventDefault();
      const id = tr.dataset.id;
      if (!ui.selected.has(id)) {
        ui.selected.clear();
        ui.selected.add(id);
        renderTableBody();
        updateBulkBar();
      }
      window.MX.AccountActions.openContextMenu(e.clientX, e.clientY, Array.from(ui.selected), actionCtx());
    });
    document.getElementById('btn-create-auto-user').onclick = () => window.MX.GuestUserModals && window.MX.GuestUserModals.openCreateAutoUserModal();
    document.getElementById('btn-export-guest').onclick = () => window.MX.GuestUserModals && window.MX.GuestUserModals.openExportGuestUsersModal(Array.from(ui.selected));
    document.getElementById('btn-add-acc-bulk').onclick = () => window.MX.AccountModals.openBulkAddModal(() => {
      ui.filter = 'all';
      ui.search = '';
      ui.tagFilter = '';
      ui.serverFilter = '';
      ui.profileFilter = '';
      const sEl = document.getElementById('acc-search');
      if (sEl) sEl.value = '';
      document.querySelectorAll('#acc-chips .chip').forEach((c) => c.classList.toggle('active', c.dataset.f === 'all'));
    });
    document.getElementById('btn-export-acc').onclick = () => window.MX.AccountModals.openExportModal(Array.from(ui.selected));

    document.getElementById('acc-bulk-bar').addEventListener('click', async (e) => {
      const btn = e.target.closest('button[data-bulk]');
      if (!btn) return;
      const ids = Array.from(ui.selected);
      if (ids.length === 0) return;
      await window.MX.AccountActions.executeBulkAction(btn.dataset.bulk, ids, actionCtx());
    });
    const moreSel = document.getElementById('bulk-more-act');
    if (moreSel) {
      moreSel.onchange = async (e) => {
        const act = e.target.value;
        e.target.value = '';
        if (!act) return;
        const ids = Array.from(ui.selected);
        if (ids.length === 0) return;
        await window.MX.AccountActions.executeBulkAction(act, ids, actionCtx());
      };
    }
  }

  function syncDropdownFilters() {
    const st = window.MX.state;
    const svSel = document.getElementById('acc-filter-sv');
    const profSel = document.getElementById('acc-filter-prof');
    const tagSel = document.getElementById('acc-filter-tag');

    const svList = st.servers || [];
    const profList = st.profiles || [];
    const tags = Array.from(new Set((st.rows || []).map((r) => r.account.tag).filter(Boolean))).sort();

    if (ui.serverFilter && !svList.some((s) => s.id === ui.serverFilter)) ui.serverFilter = '';
    if (ui.profileFilter && !profList.some((p) => p.id === ui.profileFilter)) ui.profileFilter = '';
    if (ui.tagFilter && !tags.includes(ui.tagFilter)) ui.tagFilter = '';

    fillSelect(svSel, 'Tất cả Server', svList.map((s) => [s.id, s.name]), ui.serverFilter);
    fillSelect(profSel, 'Tất cả Profile Mốc', profList.map((p) => [p.id, p.name]), ui.profileFilter);
    const privOn = window.MX.privacy.isOn();
    fillSelect(tagSel, 'Tất cả Nhóm', tags.map((t, i) => [t, privOn ? `Nhóm #${i + 1}` : t]), ui.tagFilter);
  }

  function fillSelect(el, defaultLabel, items, curVal) {
    const sig = items.map((x) => x.join('=')).join('|');
    if (el.dataset.sig !== sig) {
      el.dataset.sig = sig;
      el.innerHTML = `<option value="">${window.MX.esc(defaultLabel)}</option>` +
        items.map(([v, l]) => `<option value="${window.MX.esc(v)}">${window.MX.esc(l)}</option>`).join('');
    }
    el.value = curVal;
  }

  function fsmBadge(rt, acc) {
    if (acc.done || rt.fsm_state === 'DONE') return `<span class="badge b-done">✓ ĐẠT MỐC</span>`;
    if (rt.paused) return `<span class="badge b-pause">⏸ TẠM DỪNG</span>`;
    switch (rt.fsm_state) {
      case 'QUEST': return `<span class="badge b-quest">🧭 NHIỆM VỤ</span>`;
      case 'DAILY': return `<span class="badge b-quest">🐮 BÒ MỘNG</span>`;
      case 'PVP': return `<span class="badge b-err">🏴 CỜ ĐEN</span>`;
      case 'CLAN': return `<span class="badge b-farm">🏰 BANG HỘI</span>`;
      case 'CLAN_LEADER': return `<span class="badge b-done">👑 CHỦ BANG</span>`;
      case 'GOLD_MULE': return `<span class="badge b-sell">🪙 NHẢ VÀNG</span>`;
      case 'FARM': return `<span class="badge b-farm">⚔ UP SM</span>`;
      case 'STORE': return `<span class="badge b-store">🏠 VỀ NHÀ</span>`;
      case 'SELL': return `<span class="badge b-sell">💰 BÁN RÁC</span>`;
      case 'BUFF': return `<span class="badge b-buff">🍗 HỒI LỰC/BUFF</span>`;
      case 'TRAVEL':
      case 'ZONE': return `<span class="badge b-store">🧭 DI CHUYỂN</span>`;
      case 'LOGIN': return `<span class="badge b-buff">🔑 ĐĂNG NHẬP</span>`;
      case 'DEAD': return `<span class="badge b-err">💀 HỒI SINH</span>`;
      case 'OFFLINE': return `<span class="badge b-idle" style="color:#fde68a;border-color:rgba(245,158,11,0.45);">🔋 HẾT TL</span>`;
      case 'MAINT': return `<span class="badge b-warn">🌙 CHỜ BT</span>`;
      case 'ERROR': return `<span class="badge b-err">⚠ LỖI</span>`;
      default: return `<span class="badge b-idle">● NGHỈ</span>`;
    }
  }

  const CHARM_NAMES = {
    213: 'Trí tuệ', 214: 'Mạnh mẽ', 215: 'Da trâu', 216: 'Oai hùng',
    217: 'Bất tử', 218: 'Dẻo dai', 219: 'Thu hút', 671: 'TT x3', 672: 'TT x4',
  };

  function fmtCharmSummary(rt, acc) {
    const map = (rt && rt.charm_expiries && Object.keys(rt.charm_expiries).length)
      ? rt.charm_expiries
      : ((acc && acc.charm_expiries) ? acc.charm_expiries : null);
    if (map) {
      const now = Date.now();
      const parts = Object.entries(map)
        .map(([k, exp]) => [Number(k), Number(exp) - now])
        .filter(([, rem]) => rem > 1000)
        .sort((a, b) => a[0] - b[0])
        .map(([id, rem]) => {
          const sec = Math.floor(rem / 1000);
          const min = Math.floor(sec / 60);
          const hr = Math.floor(min / 60);
          const day = Math.floor(hr / 24);
          const t = sec < 60 ? `${sec}s`
            : min < 60 ? `${min}p`
            : hr < 24 ? (min % 60 ? `${hr}h${String(min % 60).padStart(2, '0')}p` : `${hr}h`)
            : (hr % 24 ? `${day}n${hr % 24}h` : `${day}n`);
          return `${CHARM_NAMES[id] || ('#' + id)} ${t}`;
        });
      if (parts.length) return parts.join(' · ');
    }
    return (rt && rt.charm_summary) ? rt.charm_summary : '';
  }

  function fmtSkillLearnInfo(rt, acc) {
    const readyAt = Number((rt && rt.skill_learn_ready_at > 0) ? rt.skill_learn_ready_at : ((acc && acc.skill_learn_ready_at > 0) ? acc.skill_learn_ready_at : 0));
    if (!readyAt) return null;
    const label = (rt && rt.skill_learn_label) || (acc && acc.skill_learn_label) || 'Kỹ năng';
    const rem = readyAt - Date.now();
    if (rem <= 1000) return { ready: true, text: `Nhận ${label}!`, title: `Học xong ${label} — đang chờ về Sư Phụ nhận để học mốc tiếp` };
    const sec = Math.floor(rem / 1000);
    const min = Math.floor(sec / 60);
    const hr = Math.floor(min / 60);
    const day = Math.floor(hr / 24);
    const t = sec < 60 ? `${sec}s`
      : min < 60 ? `${min}p`
      : hr < 24 ? (min % 60 ? `${hr}h${String(min % 60).padStart(2, '0')}p` : `${hr}h`)
      : (hr % 24 ? `${day}n${hr % 24}h` : `${day}n`);
    return { ready: false, text: `Học ${label}: ${t}`, title: `Đang học ${label} — còn ${t} nữa quay lại Sư Phụ nhận` };
  }

  function planetBadge(planet, prefGender) {
    if (planet === 'TĐ') return `<span class="badge b-td">TĐ</span>`;
    if (planet === 'NM') return `<span class="badge b-nm">NM</span>`;
    if (planet === 'XD') return `<span class="badge b-xd">XD</span>`;
    if (prefGender === 0) return `<span class="badge b-td" title="Sẽ tạo Trái Đất">TĐ</span>`;
    if (prefGender === 1) return `<span class="badge b-nm" title="Sẽ tạo Namek">NM</span>`;
    if (prefGender === 2) return `<span class="badge b-xd" title="Sẽ tạo Xayda">XD</span>`;
    return '';
  }

  function renderTableBody() {
    const tbody = document.getElementById('acc-tbody');
    if (!tbody || tbody.matches(':active')) return;
    const validIds = new Set((window.MX.state.rows || []).map((r) => r.account.id));
    for (const id of Array.from(ui.selected)) {
      if (!validIds.has(id)) ui.selected.delete(id);
    }
    const rows = getFilteredRows();
    const totalPages = Math.max(1, Math.ceil(rows.length / ui.pageSize));
    if (ui.page > totalPages) ui.page = totalPages;
    if (ui.page < 1) ui.page = 1;
    const startIdx = (ui.page - 1) * ui.pageSize;
    const pageRows = rows.slice(startIdx, startIdx + ui.pageSize);

    const pageInfo = document.getElementById('acc-page-info');
    if (pageInfo) {
      pageInfo.textContent = rows.length === 0
        ? 'Hiển thị 0 / 0 acc'
        : `Hiển thị ${startIdx + 1}–${startIdx + pageRows.length} / ${rows.length} acc`;
    }
    const pageNum = document.getElementById('acc-page-num');
    if (pageNum) pageNum.textContent = `${ui.page} / ${totalPages}`;
    const btnPrev = document.getElementById('acc-page-prev');
    const btnNext = document.getElementById('acc-page-next');
    if (btnPrev) btnPrev.disabled = ui.page <= 1;
    if (btnNext) btnNext.disabled = ui.page >= totalPages;

    const chkAll = document.getElementById('acc-check-all');
    if (chkAll) {
      chkAll.checked = pageRows.length > 0 && pageRows.every((r) => ui.selected.has(r.account.id));
    }
    const esc = window.MX.esc;

    if (rows.length === 0) {
      tbody.innerHTML = `<tr><td colspan="10" style="text-align:center;padding:34px;color:var(--text-dim);">Chưa có tài khoản clone nào khớp bộ lọc — bấm <b>＋ Thêm Dàn Clone</b> để dán danh sách tài khoản nhé!</td></tr>`;
      return;
    }

    tbody.innerHTML = pageRows.map((r, idx) => {
      const rowNo = startIdx + idx + 1;
      const a = r.account;
      const rt = r.runtime;
      const checked = ui.selected.has(a.id);
      const inGame = rt.running && rt.connected && Boolean(rt.char_name) && rt.fsm_state !== 'LOGIN';

      const mapNameRaw = inGame
        ? (rt.map_name || ('Map ' + rt.map_id))
        : (a.map_id >= 0 ? ('Map ' + a.map_id) : 'Thang Map Tự Động');
      const mapText = inGame
        ? `<span class="cell-trunc cell-map" title="${esc(mapNameRaw)} · K${rt.zone_id} [${rt.zone_players}/${rt.zone_max || 15}] · (${rt.cx || 0}, ${rt.cy || 0})">${esc(mapNameRaw)}</span><span class="small-sub"><b>K${rt.zone_id}</b> <span class="text-dim">[${rt.zone_players}/${rt.zone_max || 15}]</span></span>`
        : `<span class="text-dim cell-trunc cell-map">${esc(mapNameRaw)}</span>`;

      const curPow = effectivePower(r);
      const rateBadge = (inGame && rt.power_per_min > 0)
        ? ` <span class="text-green" title="Tốc độ tăng Sức Mạnh trung bình">+${fmtShort(rt.power_per_min)}/p</span>`
        : '';
      const stamHtml = (inGame && Number(rt.max_stamina || 0) > 0)
        ? (() => {
            const s = Number(rt.stamina || 0);
            const ms = Number(rt.max_stamina || 0);
            const sCls = s <= 100 ? 'text-red' : (s <= 300 ? 'text-gold' : 'text-dim');
            const treeTip = rt.magic_tree_level > 0 ? ` · Đậu Lv${rt.magic_tree_level}` : '';
            return ` · <span class="${sCls}" title="Thể lực hiện tại: ${s}/${ms}${treeTip}">TL ${s}/${ms}</span>`;
          })()
        : '';
      const ts = rt.train_stats || {};
      const mobRateTag = (inGame && Number(ts.mobs_per_min || 0) > 0)
        ? ` · <span class="text-green" title="Quái hạ / phút · % máy chủ nhận 5p gần nhất">${Math.round(ts.mobs_per_min)}q/p (${Math.round(ts.recent_5m_ack_pct || 0)}%)</span>`
        : '';
      const powCls = curPow >= 1500000 ? 'text-emerald' : (curPow >= 340000 ? 'text-gold' : 'text-sky');
      const powerHtml = (inGame || curPow > 0)
        ? `<b class="${powCls}" title="Sức mạnh chính xác: ${fmtNum(curPow)}">⚡ ${fmtNum(curPow)}</b><span class="small-sub">TN: ${fmtShort(rt.potential || 0)}${rateBadge}${mobRateTag}${stamHtml}</span>`
        : `<span class="text-dim">Chưa vào game</span>`;

      const pct = a.done ? 100 : Math.max(0, Math.min(100, Number(rt.progress_pct || 0)));
      const curTaskId = effectiveTask(r);
      const priv = window.MX.privacy;
      const taskLabel = priv.maskText(inGame
        ? (rt.task_title || (`NV #${curTaskId}`))
        : (curTaskId > 0 ? `Đã tới NV #${curTaskId}` : (a.done ? (a.done_reason || 'Đã hoàn thành mốc') : 'Chưa nhận NV')));
      const clanPill = rt.has_clan
        ? ` <span class="badge b-farm" style="font-size:9.5px;padding:1px 4px;" title="Bang hội: ${esc(priv.isOn() ? 'Bang •••' : (rt.clan_name || ''))}">🏰Bang</span>`
        : '';
      const questProgHtml = `
        <div class="sm-prog-wrap" title="${esc(taskLabel)} · Tiến độ mốc: ${pct}%">
          <div style="display:flex;justify-content:space-between;align-items:center;gap:4px;">
            <span class="cell-trunc" style="max-width:138px;font-size:11px;">${esc(taskLabel)}</span>
            <b class="${pct >= 100 ? 'text-green' : 'text-gold'}" style="font-size:10.5px;">${pct}%</b>
          </div>
          <div class="sm-prog-bar"><div class="sm-prog-fill ${pct >= 100 ? 'done' : ''}" style="width:${pct}%;"></div></div>
        </div>
      `;

      const hlIcon = (rt.running && rt.headless) ? `<span title="Treo ngầm Headless 0 cửa sổ">👻</span>` : '';
      const ramInfo = fmtRamLive(rt);
      const ramBadge = (rt.running && (ramInfo.text || rt.headless))
        ? ` <span class="${rt.swarm_total_kb > 0 ? 'text-sky' : 'text-dim'}" style="font-size:10.5px;" title="${esc(ramInfo.title)}">${hlIcon}${ramInfo.text}</span>`
        : '';
      const xTitle = inGame
        ? `Bấm để Soi X-Quang · HP:${rt.hp_goc || 0} KI:${rt.mp_goc || 0} SĐ:${rt.sd_goc || 0} · TL:${rt.stamina || 0}/${rt.max_stamina || 0} · 💎${rt.gem || 0}/${rt.gem_lock || 0} · Túi ${rt.bag_used}/${rt.bag_max}`
        : 'Bấm để Soi X-Quang chi tiết acc';

      const prxCls = r.proxy_status === 'die' ? 'text-red' : (r.proxy_label.startsWith('Home') ? 'text-dim' : 'text-green');
      const dispTag = priv.maskTag(a.tag);
      const dispUser = priv.maskUser(a.username, a.id);
      const dispChar = priv.maskChar(rt.char_name, a.note || 'Tự tạo NV nếu trống');
      const dispProxyRaw = priv.maskProxyLabel(r.proxy_label);
      const dispProxyShort = dispProxyRaw.replace(' (riêng)', ' (R)');
      const dispStatus = priv.maskText(rt.status_text || '');
      const svLabel = r.server_name || a.server_id;
      const profLabel = r.profile_name || 'Mặc định';

      const expBadge = (inGame && (rt.fsm_state === 'FARM' || rt.fsm_state === 'QUEST') && typeof rt.last_exp_sec === 'number' && rt.last_exp_sec >= 0)
        ? (() => {
            const cls = rt.last_exp_sec <= 15 ? 'text-green' : (rt.last_exp_sec <= 45 ? 'text-gold' : 'text-red');
            const ic = rt.last_exp_sec <= 15 ? '⚡' : (rt.last_exp_sec <= 45 ? '⏳' : '⚠');
            return ` <span class="${cls}" style="font-size:10.5px;font-weight:700;">${ic}${rt.last_exp_sec}s</span>`;
          })()
        : '';

      const inlineTag = dispTag ? `<span class="inline-tag" title="Nhóm: ${esc(dispTag)}">${esc(dispTag)}</span>` : '';
      const userTypePill = a.pending_reg
        ? `<span class="badge b-buff" style="font-size:9.5px;padding:1px 4px;" title="Chờ server cấp User (-101)">⚡Reg</span>`
        : (a.is_guest_user ? `<span class="badge b-sky" style="font-size:9.5px;padding:1px 4px;" title="Acc User (-101 / login type=1)">User</span>` : '');
      const taskOvPill = a.target_task_override > 0
        ? ` <span class="badge b-tag" style="font-size:9.5px;padding:1px 4px;" title="Ghi đè dừng ở NV #${a.target_task_override}">🎯NV#${a.target_task_override}</span>`
        : '';
      const assignClanPill = a.assigned_clan_name
        ? ` <span class="badge b-quest" style="font-size:9.5px;padding:1px 4px;" title="Bang đích: ${esc(priv.isOn() ? 'Bang •••' : a.assigned_clan_name)}">🏰${esc(priv.isOn() ? '•••' : a.assigned_clan_name)}</span>`
        : '';
      const pkFlagPill = (inGame && Number(rt.c_flag || 0) > 0)
        ? (Number(rt.c_flag) === 8
            ? ` <span class="badge b-err" style="font-size:9.5px;padding:1px 4px;" title="Đang bật Cờ Đen (+10% TNSM)">🏴CĐ</span>`
            : ` <span class="badge b-buff" style="font-size:9.5px;padding:1px 4px;" title="Đang bật Cờ PK #${rt.c_flag}">🚩C#${rt.c_flag}</span>`)
        : '';

      const charmSum = fmtCharmSummary(rt, a);
      const charmBadge = charmSum
        ? ` <span class="badge b-tag" style="font-size:10px;padding:1px 5px;background:rgba(168,85,247,0.18);color:#d8b4fe;border-color:rgba(168,85,247,0.35);" title="Bùa đang bật: ${esc(charmSum)}">🔮 ${esc(charmSum)}</span>`
        : '';
      const skLearn = fmtSkillLearnInfo(rt, a);
      const skLearnBadge = skLearn
        ? ` <span class="badge b-tag" style="font-size:10px;padding:1px 5px;${skLearn.ready ? 'background:rgba(16,185,129,0.2);color:#6ee7b7;border-color:rgba(16,185,129,0.45);' : 'background:rgba(56,189,248,0.16);color:#7dd3fc;border-color:rgba(56,189,248,0.38);'}" title="${esc(skLearn.title)}">📚 ${esc(skLearn.text)}</span>`
        : '';

      return `
        <tr class="${checked ? 'selected' : ''}" data-id="${esc(a.id)}">
          <td><input type="checkbox" class="row-chk" data-id="${esc(a.id)}" ${checked ? 'checked' : ''} /></td>
          <td class="text-dim">${rowNo}</td>
          <td>
            <div style="display:flex;align-items:center;gap:4px;">
              <b class="cell-trunc cell-user" title="${esc(dispUser)}">${esc(dispUser)}</b>${userTypePill}${planetBadge(rt.planet, a.preferred_gender)}${pkFlagPill}${inlineTag}
            </div>
            <span class="small-sub cell-trunc cell-user" title="${esc(dispChar)}">${esc(dispChar)}</span>
          </td>
          <td>
            <span class="cell-trunc cell-prof" title="${esc(svLabel)}">${esc(svLabel)}${taskOvPill}${assignClanPill}</span>
            <span class="small-sub cell-trunc cell-prof text-gold" title="${esc(profLabel)}">${esc(profLabel)}</span>
          </td>
          <td>${mapText}</td>
          <td>${powerHtml}</td>
          <td>${questProgHtml}${clanPill}</td>
          <td class="${prxCls}"><span class="cell-trunc cell-proxy" title="${esc(dispProxyRaw)}">${esc(dispProxyShort)}</span></td>
          <td data-xray="${esc(a.id)}" style="cursor:pointer;" title="${esc(xTitle)}">
            <div>${fsmBadge(rt, a)}${expBadge}${ramBadge}${charmBadge}${skLearnBadge}</div>
            <span class="small-sub cell-trunc cell-status" title="${esc(dispStatus)}">${esc(dispStatus)}</span>
          </td>
          <td class="col-actions">
            <div class="act-btns">
              ${rt.running
                ? `<button class="btn btn-xs btn-danger-ghost" data-act="stop" data-id="${esc(a.id)}" title="Dừng tab">⏹</button>
                   ${rt.headless
                     ? `<button class="btn btn-xs btn-sky" data-act="show_0ms" data-id="${esc(a.id)}" title="👁 Mở cửa sổ 30 FPS (0ms ngắt mạng, không out game — đóng X tự ẩn lại)">👁</button>`
                     : `<button class="btn btn-xs btn-sky" data-act="focus" data-id="${esc(a.id)}" title="Đưa cửa sổ game lên trên">👁</button>
                        <button class="btn btn-xs btn-secondary" data-act="hide_0ms" data-id="${esc(a.id)}" title="👻 Ẩn về chạy ngầm Rust Master (0ms ngắt mạng, không out game)">👻</button>`
                   }
                   <button class="btn btn-xs btn-secondary" data-act="stats" data-id="${esc(a.id)}" title="📊 Thông Tin Úp Live (quái/p, lasthit, ACK%, 5p gần nhất)">📊</button>`
                : `<button class="btn btn-xs btn-success" data-act="start" data-id="${esc(a.id)}" title="Chạy acc theo Mốc Profile">▶</button>
                   <button class="btn btn-xs btn-sky" data-act="start_headless" data-id="${esc(a.id)}" title="Treo ngầm không cửa sổ (⚡ Rust Master ~50KB RAM/acc)">👻</button>`
              }
              <button class="btn btn-xs btn-secondary" data-act="edit" data-id="${esc(a.id)}" title="Sửa cấu hình acc">✎</button>
            </div>
          </td>
        </tr>
      `;
    }).join('');
  }

  function updateBulkBar() {
    const bar = document.getElementById('acc-bulk-bar');
    if (!bar) return;
    if (ui.selected.size > 0) {
      bar.classList.remove('hidden');
      document.getElementById('bulk-count').textContent = `Đã chọn ${ui.selected.size} acc`;
    } else {
      bar.classList.add('hidden');
    }
  }

  function xrayHelpers() {
    return { fmtCharmSummary, fmtSkillLearnInfo, fmtRamLive, fsmBadge };
  }

  function openXRay(id) {
    ui.xrayId = id;
    window.MX.AccountModals.openAccountXRayModal(id, xrayHelpers(), () => { ui.xrayId = ''; });
  }

  function refreshOpenXRayIfNeeded() {
    if (!ui.xrayId) return;
    const backdrop = document.getElementById('modal-backdrop');
    const rootEl = document.getElementById('xray-live-root');
    if (!backdrop || backdrop.classList.contains('hidden') || !rootEl) {
      ui.xrayId = '';
      return;
    }
    const row = (window.MX.state.rows || []).find((r) => r.account.id === ui.xrayId);
    if (!row) {
      ui.xrayId = '';
      return;
    }
    const prevScroll = document.getElementById('xray-log-scroll')?.scrollTop || 0;
    rootEl.innerHTML = window.MX.AccountModals.buildXRayInnerHtml(row, xrayHelpers());
    const nextScrollEl = document.getElementById('xray-log-scroll');
    if (nextScrollEl) nextScrollEl.scrollTop = prevScroll;
  }

  return { render };
})();
