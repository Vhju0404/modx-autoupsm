// Tab 1: Bảng Quản Lý Dàn Clone Up Sức Mạnh & Nhiệm Vụ Theo Mốc (Live Telemetry + Bulk Actions + Soi X-Quang)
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
            <input type="text" id="acc-search" placeholder="🔍 Tìm tài khoản, nhân vật, nhiệm vụ, map..." style="width:250px;" />
            <select id="acc-filter-sv"><option value="">Tất cả Server</option></select>
            <select id="acc-filter-prof"><option value="">Tất cả Profile Mốc</option></select>
            <select id="acc-filter-tag"><option value="">Tất cả Nhóm</option></select>
          </div>
          <div class="toolbar-group">
            <button class="btn btn-sky" id="btn-create-auto-user" title="Tự đăng ký hàng loạt acc User (-101) rồi cày theo Profile Mốc hoặc NV chỉ định">⚡ Tạo Acc User</button>
            <button class="btn btn-primary" id="btn-add-acc-bulk">＋ Thêm Dàn Clone</button>
            <button class="btn btn-success" id="btn-export-guest" title="Xuất danh sách acc User chuẩn (User||SV hoặc JSON) dùng cho tool khác">⤓ Xuất User Chuẩn</button>
            <button class="btn btn-secondary" id="btn-export-acc">⤓ Xuất Acc</button>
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
          <button class="btn btn-xs btn-sky" data-bulk="start_headless" title="Mở ngầm không cửa sổ (⚡ Rust IOCP ~50KB RAM/acc, ~0% CPU)">👻 Treo ngầm</button>
          <button class="btn btn-xs btn-secondary" data-bulk="open_visible" title="Mở lại có cửa sổ game để cầm tay">👁 Mở có hình</button>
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
                <th class="col-actions" style="width:108px;">Thao tác</th>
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

    syncDropdownFilters();
    renderTableBody();
    updateBulkBar();
    refreshOpenXRayIfNeeded();
  }

  function bindStaticEvents() {
    document.getElementById('acc-search').oninput = (e) => {
      ui.search = e.target.value;
      ui.page = 1;
      renderTableBody();
    };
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
            window.MX.toast('👻 Đang mở acc Treo ngầm (⚡ Rust IOCP)...', 'ok');
          }
          if (act === 'stop') await window.MX.api.StopSelected([id]);
          if (act === 'focus') await window.MX.api.FocusWindow(id);
          if (act === 'open_visible') {
            await window.MX.api.StartVisible([id]);
            window.MX.toast('👁 Đang mở lại tab ở chế độ có hình (cầm tay)...', 'ok');
          }
          if (act === 'peek') {
            await window.MX.api.PeekAccount(id);
            window.MX.toast('👁 Đang mở soi nhanh 1 tab (30 FPS khi bấm vào — bấm X đóng cửa sổ sẽ tự lặn lại Rust ngầm)!', 'ok');
          }
          if (act === 'edit') openEditAccountModal(id);
        } catch (err) {
          window.MX.toast(String(err), 'err');
        }
        return;
      }
      const xr = e.target.closest('[data-xray]');
      if (xr) {
        e.stopPropagation();
        openAccountXRayModal(xr.dataset.xray);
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
      openContextMenu(e.clientX, e.clientY, Array.from(ui.selected));
    });
    document.getElementById('btn-create-auto-user').onclick = () => window.MX.GuestUserModals && window.MX.GuestUserModals.openCreateAutoUserModal();
    document.getElementById('btn-export-guest').onclick = () => window.MX.GuestUserModals && window.MX.GuestUserModals.openExportGuestUsersModal(Array.from(ui.selected));
    document.getElementById('btn-add-acc-bulk').onclick = openBulkAddModal;
    document.getElementById('btn-export-acc').onclick = openExportModal;

    document.getElementById('acc-bulk-bar').addEventListener('click', async (e) => {
      const btn = e.target.closest('button[data-bulk]');
      if (!btn) return;
      const ids = Array.from(ui.selected);
      if (ids.length === 0) return;
      await executeBulkAction(btn.dataset.bulk, ids);
    });
    const moreSel = document.getElementById('bulk-more-act');
    if (moreSel) {
      moreSel.onchange = async (e) => {
        const act = e.target.value;
        e.target.value = '';
        if (!act) return;
        const ids = Array.from(ui.selected);
        if (ids.length === 0) return;
        await executeBulkAction(act, ids);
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

  function genderOptionsHtml(curVal) {
    const v = typeof curVal === 'number' ? curVal : -1;
    return [
      [-1, '🎲 Theo Profile / Ngẫu nhiên'],
      [0, '🌍 Trái Đất (Gohan / Kame)'],
      [1, '🟢 Namek (Moori / Liên hoàn)'],
      [2, '🔥 Xayda (Broly / Sức đánh cao)'],
    ].map(([val, lbl]) => `<option value="${val}" ${val === v ? 'selected' : ''}>${lbl}</option>`).join('');
  }

  function renderTableBody() {
    const tbody = document.getElementById('acc-tbody');
    if (!tbody) return;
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
      const powCls = curPow >= 1500000 ? 'text-emerald' : (curPow >= 340000 ? 'text-gold' : 'text-sky');
      const powerHtml = (inGame || curPow > 0)
        ? `<b class="${powCls}" title="Sức mạnh chính xác: ${fmtNum(curPow)}">⚡ ${fmtNum(curPow)}</b><span class="small-sub">TN: ${fmtShort(rt.potential || 0)}${rateBadge}${stamHtml}</span>`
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
            const charmSum = fmtCharmSummary(rt, a);
      const charmBadge = charmSum
        ? ` <span class="badge b-tag" style="font-size:10px;padding:1px 5px;background:rgba(168,85,247,0.18);color:#d8b4fe;border-color:rgba(168,85,247,0.35);" title="Bùa đang bật: ${esc(charmSum)}">🔮 ${esc(charmSum)}</span>`
        : '';
      const skLearn = fmtSkillLearnInfo(rt, a);
      const skLearnBadge = skLearn
        ? ` <span class="badge b-tag" style="font-size:10px;padding:1px 5px;${skLearn.ready ? 'background:rgba(16,185,129,0.2);color:#6ee7b7;border-color:rgba(16,185,129,0.45);' : 'background:rgba(56,189,248,0.16);color:#7dd3fc;border-color:rgba(56,189,248,0.38);'}" title="${esc(skLearn.title)}">📚 ${esc(skLearn.text)}</span>`
        : '';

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
                     ? `<button class="btn btn-xs btn-sky" data-act="peek" data-id="${esc(a.id)}" title="👁 Soi nhanh 1 tab có hình (30 FPS khi bấm vào — đóng cửa sổ X sẽ tự lặn lại Rust ngầm)">👁</button>`
                     : `<button class="btn btn-xs btn-sky" data-act="focus" data-id="${esc(a.id)}" title="${rt.black_screen ? 'Tab đang ẨN — bấm để HIỆN lại cửa sổ game' : 'Hiện cửa sổ game'}">${rt.black_screen ? '🕶' : '👁'}</button>
                        <button class="btn btn-xs btn-secondary" data-act="start_headless" data-id="${esc(a.id)}" title="Chuyển sang Treo ngầm không cửa sổ (Headless siêu nhẹ VPS)">👻</button>`
                   }`
                : `<button class="btn btn-xs btn-success" data-act="start" data-id="${esc(a.id)}" title="Chạy acc theo Mốc Profile">▶</button>
                   <button class="btn btn-xs btn-sky" data-act="start_headless" data-id="${esc(a.id)}" title="Treo ngầm không cửa sổ (⚡ Rust IOCP ~50KB RAM/acc)">👻</button>`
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

  function openContextMenu(x, y, ids) {
    const cm = document.getElementById('ctx-menu');
    const items = [
      { label: `▶ Chạy theo Mốc Profile (${ids.length} acc)`, act: 'start' },
      { label: `👻 Treo ngầm 0 cửa sổ (${ids.length} acc)`, act: 'start_headless' },
      { label: `👁 Mở có hình cầm tay (${ids.length} acc)`, act: 'open_visible' },
      { label: '🩻 Soi X-Quang chi tiết acc', act: 'xray' },
      { label: `⏹ Dừng (${ids.length} acc)`, act: 'stop' },
      { label: '↻ Khởi động lại', act: 'restart' },
      { sep: true },
      { label: '🔄 Gửi lệnh: Reset Xmap (gỡ kẹt đường đi)', act: 'reset_xmap' },
      { label: '🔀 Gửi lệnh: Đổi khu vắng ngay', act: 'switch_zone' },
      { label: '🏠 Gửi lệnh: Ép về nhà cất đồ', act: 'force_store' },
      { label: '💰 Gửi lệnh: Ép đi bán rác', act: 'force_sell' },
      { label: '🎁 Gửi lệnh: Về nhà nhập mã tân thủ (tan thu nro)', act: 'force_giftcode' },
      { label: '⏸ Tạm dừng Auto (cầm tay)', act: 'pause' },
      { label: '▶ Tiếp tục Auto', act: 'resume' },
      { label: '🕶 Ẩn/Hiện tab game (Hide Window)', act: 'black' },
      { label: '⚡ Eco Siêu Nhẹ Xem Lưới (tắt nền + người lạ)', act: 'eco_grid' },
      { label: '🌿 Eco Nhẹ (Khuyên dùng)', act: 'eco_lite' },
      { label: '🎨 Đồ họa Đầy Đủ', act: 'eco_full' },
      { label: '🏴 Bật Cờ Đen (+10% TNSM)', act: 'flag_8' },
      { label: '🏳 Tắt Cờ PK', act: 'flag_0' },
      { sep: true },
      { label: '🏷️ Gán Mốc Profile / Hành Tinh / Proxy', act: 'assign' },
      { label: '↺ Cày lại mốc tiếp theo (Reset Done)', act: 'reset_done' },
      { label: '🗑 Xóa tài khoản đã chọn', act: 'delete', danger: true },
    ];
    cm.innerHTML = items.map((it) => it.sep
      ? `<div class="ctx-sep"></div>`
      : `<button class="ctx-item ${it.danger ? 'danger' : ''}" data-act="${it.act}">${it.label}</button>`
    ).join('');
    cm.style.left = `${Math.min(x, window.innerWidth - 240)}px`;
    cm.style.top = `${Math.min(y, window.innerHeight - 360)}px`;
    cm.classList.remove('hidden');

    cm.querySelectorAll('.ctx-item').forEach((btn) => {
      btn.onclick = async () => {
        cm.classList.add('hidden');
        await executeBulkAction(btn.dataset.act, ids);
      };
    });
  }

  function splitPendingAndDoneIds(ids) {
    const rows = window.MX.state.rows || [];
    const doneMap = new Map(rows.map((r) => [r.account.id, Boolean(r.account.done)]));
    const pending = [];
    let doneCount = 0;
    for (const id of ids) {
      if (doneMap.get(id)) doneCount++;
      else pending.push(id);
    }
    return { pending, doneCount };
  }

  async function executeBulkAction(act, ids) {
    try {
      const maxTabs = Number((window.MX.state.settings && window.MX.state.settings.max_tabs) || (window.MX.state.summary && window.MX.state.summary.max_tabs) || 5);
      if (act === 'start' || act === 'start_headless' || act === 'open_visible' || act === 'restart') {
        const { pending, doneCount } = splitPendingAndDoneIds(ids);
        if (pending.length === 0) {
          window.MX.toast(`ℹ Tất cả ${ids.length} acc đã ĐẠT MỐC — bỏ qua không log lại (bấm ↺ Cày lại nếu muốn chạy tiếp).`, 'info');
          return;
        }
        const skipNote = doneCount > 0 ? ` (bỏ qua ${doneCount} acc đã đạt mốc)` : '';
        if (act === 'start') {
          if (typeof window.MX.chooseRunModeModal === 'function') {
            window.MX.chooseRunModeModal({
              title: `▶ Chạy ${pending.length} acc — Chọn Chế Độ`,
              subtitle: `Giới hạn hiện tại: ${maxTabs} luồng song song${skipNote}.`,
              onChoose: async (mode) => {
                try {
                  if (mode === 'headless') {
                    await window.MX.api.StartHeadless(pending);
                    window.MX.toast(pending.length > maxTabs
                      ? `👻 Chạy ${pending.length} acc ẩn tab (tối đa ${maxTabs} luồng, phần dư xếp hàng)${skipNote}`
                      : `👻 Đang mở ${pending.length} acc ẩn tab Rust IOCP${skipNote}...`, 'ok');
                  } else {
                    await window.MX.api.StartVisible(pending);
                    window.MX.toast(pending.length > maxTabs
                      ? `👁 Chạy ${pending.length} acc hiện tab (tối đa ${maxTabs} luồng, phần dư xếp hàng)${skipNote}`
                      : `👁 Đang mở ${pending.length} acc hiện tab cửa sổ${skipNote}...`, 'ok');
                  }
                } catch (err) {
                  window.MX.toast(String(err), 'err');
                }
              },
            });
            return;
          }
          await window.MX.api.StartSelected(pending);
          window.MX.toast(pending.length > maxTabs
            ? `🚦 Chạy ${pending.length} acc (tối đa ${maxTabs} luồng, phần dư tự xếp hàng)${skipNote}`
            : `▶ Đang mở ${pending.length} acc chưa xong${skipNote}...`, 'ok');
        } else if (act === 'start_headless') {
          await window.MX.api.StartHeadless(pending);
          window.MX.toast(pending.length > maxTabs
            ? `👻 Chạy ${pending.length} acc Treo ngầm (tối đa ${maxTabs} luồng, phần dư xếp hàng)${skipNote}`
            : `👻 Đang mở ${pending.length} acc Treo ngầm Headless${skipNote}...`, 'ok');
        } else if (act === 'open_visible') {
          await window.MX.api.StartVisible(pending);
          window.MX.toast(pending.length > maxTabs
            ? `👁 Mở có hình ${pending.length} acc (tối đa ${maxTabs} luồng, phần dư xếp hàng)${skipNote}`
            : `👁 Đang mở ${pending.length} acc CÓ CỬA SỔ${skipNote}...`, 'ok');
        } else if (act === 'restart') {
          await window.MX.api.RestartSelected(pending);
          window.MX.toast(`↻ Đang khởi động lại ${pending.length} acc${skipNote}...`, 'ok');
        }
      } else if (act === 'stop') {
        await window.MX.api.StopSelected(ids);
        window.MX.toast(`⏹ Đã dừng ${ids.length} tab.`);
      } else if (act === 'xray') {
        if (ids.length > 0) openAccountXRayModal(ids[0]);
      } else if (act === 'assign') {
        openBulkAssignModal(ids);
      } else if (act === 'reset_xmap') {
        const n = await window.MX.api.SendHotCommand(ids, 'reset_xmap', '');
        window.MX.toast(`🔄 Đã gửi lệnh Reset Xmap tới ${n} tab.`, 'ok');
      } else if (act === 'switch_zone') {
        const n = await window.MX.api.SendHotCommand(ids, 'switch_zone', '');
        window.MX.toast(`Đã gửi lệnh đổi khu vắng tới ${n} tab.`, 'ok');
      } else if (act === 'force_store') {
        const n = await window.MX.api.SendHotCommand(ids, 'force_store', '');
        window.MX.toast(`Đã ép ${n} tab về nhà cất đồ.`, 'ok');
      } else if (act === 'force_sell') {
        const n = await window.MX.api.SendHotCommand(ids, 'force_sell', '');
        window.MX.toast(`Đã ép ${n} tab đi bán đồ rác.`, 'ok');
      } else if (act === 'force_giftcode') {
        const n = await window.MX.api.SendHotCommand(ids, 'force_giftcode', '');
        window.MX.toast(`Đã lệnh ${n} tab về nhà nhập mã tân thủ (tan thu nro) & mở cải trang.`, 'ok');
      } else if (act === 'pause') {
        const n = await window.MX.api.SendHotCommand(ids, 'pause', '');
        window.MX.toast(`Đã tạm dừng auto trên ${n} tab.`);
      } else if (act === 'resume') {
        const n = await window.MX.api.SendHotCommand(ids, 'resume', '');
        window.MX.toast(`Đã tiếp tục auto trên ${n} tab.`, 'ok');
      } else if (act === 'black') {
        const n = await window.MX.api.SendHotCommand(ids, 'toggle_black_screen', '');
        window.MX.toast(`🕶 Đã Ẩn/Hiện tab game cho ${n} tab.`, 'ok');
      } else if (act === 'toggle_mob') {
        const n = await window.MX.api.SendHotCommand(ids, 'toggle_mob_graphics', '');
        window.MX.toast(`Đã chuyển Ẩn/Hiện quái cho ${n} tab.`);
      } else if (act === 'toggle_char') {
        const n = await window.MX.api.SendHotCommand(ids, 'toggle_char_graphics', '');
        window.MX.toast(`Đã chuyển Ẩn/Hiện nhân vật cho ${n} tab.`);
      } else if (act === 'eco_lite' || act === 'eco_grid' || act === 'eco_full') {
        const mode = act.replace('eco_', '');
        const n = await window.MX.api.SendHotCommand(ids, 'set_eco_mode', mode);
        const lbl = mode === 'grid' ? 'Eco Siêu Nhẹ Xem Lưới' : (mode === 'lite' ? 'Eco Nhẹ' : 'Đồ họa Đầy Đủ');
        window.MX.toast(`Đã áp ${lbl} cho ${n} tab.`, 'ok');
      } else if (act === 'flag_8' || act === 'flag_0') {
        const fl = act === 'flag_8' ? '8' : '0';
        const n = await window.MX.api.SendHotCommand(ids, 'set_flag', fl);
        window.MX.toast(fl === '8' ? `Đã gửi bật Cờ Đen cho ${n} tab.` : `Đã gửi tắt Cờ cho ${n} tab.`, 'ok');
      } else if (act === 'reset_done') {
        await window.MX.api.ResetDoneAccounts(ids);
        window.MX.toast(`Đã mở khóa Done cho ${ids.length} acc để cày mốc tiếp theo!`, 'ok');
      } else if (act === 'delete') {
        if (!confirm(`Xóa vĩnh viễn ${ids.length} tài khoản đã chọn?`)) return;
        await window.MX.api.DeleteAccounts(ids);
        ids.forEach((id) => ui.selected.delete(id));
        const chkAll = document.getElementById('acc-check-all');
        if (chkAll) chkAll.checked = false;
        window.MX.toast(`Đã xóa sạch ${ids.length} tài khoản.`);
        await window.MX.refreshBootstrap();
      }
    } catch (err) {
      window.MX.toast(String(err), 'err');
    }
  }

  function serverOptionsHtml(selectedId) {
    return (window.MX.state.servers || []).map((s) =>
      `<option value="${window.MX.esc(s.id)}" ${s.id === selectedId ? 'selected' : ''}>${window.MX.esc(s.name)} (${window.MX.esc(s.host)})</option>`
    ).join('');
  }

  function profileOptionsHtml(selectedId) {
    return (window.MX.state.profiles || []).map((p) =>
      `<option value="${window.MX.esc(p.id)}" ${p.id === selectedId ? 'selected' : ''}>${window.MX.esc(p.name)}</option>`
    ).join('');
  }

  function mapOptionsHtml(selectedId) {
    return (window.MX.state.map_presets || []).map((m) =>
      `<option value="${m.id}" ${m.id === selectedId ? 'selected' : ''}>${window.MX.esc(m.name)}</option>`
    ).join('');
  }

  function proxyOptionsHtml(selectedId) {
    const privOn = window.MX.privacy.isOn();
    const base = [
      `<option value="auto" ${selectedId === 'auto' ? 'selected' : ''}>Tự động phân bổ (theo Proxy Manager)</option>`,
      `<option value="home" ${selectedId === 'home' ? 'selected' : ''}>Home (Dùng IP gốc máy)</option>`,
      `<option value="custom" ${selectedId === 'custom' ? 'selected' : ''}>🌐 Proxy riêng (nhập trực tiếp bên dưới)</option>`,
    ];
    (window.MX.state.proxies || []).forEach((p, idx) => {
      const lbl = privOn ? `Proxy #${idx + 1} (•••.•••.•••:••• · ${p.status})` : `${p.host}:${p.port} (${p.status})`;
      base.push(`<option value="${window.MX.esc(p.id)}" ${p.id === selectedId ? 'selected' : ''}>${window.MX.esc(lbl)}</option>`);
    });
    return base.join('');
  }

  function renderCustomProxyBlock(prefix, customVal) {
    const esc = window.MX.esc;
    const privOn = window.MX.privacy.isOn();
    return `
      <div class="prx-custom-box">
        <div class="prx-custom-row">
          <input type="${privOn ? 'password' : 'text'}" id="${prefix}-custom" value="${esc(customVal || '')}" placeholder="Dán proxy riêng mọi định dạng: ip:port | ip:port:user:pass | user:pass@ip:port | socks5://..." />
          <button type="button" class="btn btn-sky btn-sm" id="${prefix}-chk">⚡ Check Proxy</button>
        </div>
        <div id="${prefix}-chk-res" class="prx-check-status text-dim">
          Nhận đủ định dạng · Bấm <b>Check Proxy</b> sẽ tự dò HTTP/SOCKS5 tới máy chủ NRO!
        </div>
      </div>
    `;
  }

  function bindCustomProxyBlock(prefix, selectId, getServerId, onAutoCheckCb) {
    const sel = document.getElementById(selectId);
    const inp = document.getElementById(`${prefix}-custom`);
    const btn = document.getElementById(`${prefix}-chk`);
    const resEl = document.getElementById(`${prefix}-chk-res`);
    if (!sel || !inp || !btn || !resEl) return;

    inp.oninput = () => {
      if (inp.value.trim() !== '') {
        sel.value = 'custom';
        if (onAutoCheckCb) onAutoCheckCb();
      }
    };
    sel.onchange = () => {
      if (sel.value !== 'custom') inp.value = '';
      if (onAutoCheckCb) onAutoCheckCb();
    };
    btn.onclick = async () => {
      let raw = inp.value.trim();
      if (!raw) {
        const picked = (window.MX.state.proxies || []).find((p) => p.id === sel.value);
        if (picked) {
          raw = picked.raw || (picked.username ? `${picked.type}://${picked.username}:${picked.password}@${picked.host}:${picked.port}` : `${picked.type}://${picked.host}:${picked.port}`);
        }
      }
      if (!raw) {
        resEl.className = 'prx-check-status text-gold';
        resEl.textContent = '⚠ Hãy dán chuỗi proxy vào ô trên (hoặc chọn 1 proxy cụ thể) rồi bấm Check nhé!';
        return;
      }
      btn.disabled = true;
      btn.textContent = '⏳ Đang check...';
      resEl.className = 'prx-check-status text-sky';
      resEl.textContent = 'Đang kiểm tra kết nối thật tới máy chủ NRO...';
      try {
        const svId = typeof getServerId === 'function' ? getServerId() : '';
        const r = await window.MX.api.CheckProxyString(raw, svId);
        if (r && r.ok) {
          resEl.className = 'prx-check-status text-green';
          resEl.textContent = `✅ ${window.MX.privacy.maskText(r.message)}`;
          if (inp.value.trim() !== '' && r.normalized) {
            inp.value = r.normalized;
            sel.value = 'custom';
          }
        } else {
          resEl.className = 'prx-check-status text-red';
          resEl.textContent = `❌ ${window.MX.privacy.maskText((r && r.message) || 'Proxy DIE')}`;
        }
      } catch (err) {
        resEl.className = 'prx-check-status text-red';
        resEl.textContent = `❌ Lỗi check proxy: ${String(err)}`;
      } finally {
        btn.disabled = false;
        btn.textContent = '⚡ Check Proxy';
      }
    };
  }

  function openBulkAddModal() {
    const st = window.MX.state;
    const defSv = st.servers[0]?.id || 'sv1';
    const defProf = st.profiles[0]?.id || 'prof_moc2_clan';
    const privOn = window.MX.privacy.isOn();
    const body = `
      <div class="field">
        <label>Dán danh sách tài khoản (hỗ trợ cả acc thường &amp; acc User như Mod PC: <code>tk|mk</code> · <code>tk|mk|sv7</code> · <code>User123||sv7</code> · <code>User123|sv7</code> · <code>User123</code>)</label>
        <textarea id="m-add-raw" class="${privOn ? 'privacy-mask-text' : ''}" rows="6" placeholder="clone01|matkhau01&#10;User16325001||sv7&#10;User16325002|sv7&#10;clone02|matkhau02|103.1.2.3:8080:u:p"></textarea>
      </div>
      <div class="form-grid">
        <div class="field"><label>Nhóm / Lô Clone</label><input type="text" id="m-add-tag" placeholder="Vd: Lo-340K-SV1" /></div>
        <div class="field"><label>Server</label><select id="m-add-sv">${serverOptionsHtml(defSv)}</select></div>
        <div class="field"><label>🎯 Profile Mốc Mục Tiêu</label><select id="m-add-prof">${profileOptionsHtml(defProf)}</select></div>
        <div class="field"><label>Hành tinh khi Tạo NV mới</label><select id="m-add-gender">${genderOptionsHtml(-1)}</select></div>
        <div class="field"><label>Map cày SM</label><select id="m-add-map">${mapOptionsHtml(-1)}</select></div>
        <div class="field"><label>Chiến thuật Khu</label>
          <select id="m-add-zmode">
            <option value="profile">Theo Profile (Tự tìm khu vắng)</option>
            <option value="empty">Tự tìm khu vắng nhất</option>
            <option value="fixed">Khu cố định</option>
          </select>
        </div>
        <div class="field" style="grid-column:span 2;">
          <label>Proxy</label>
          <select id="m-add-prx">${proxyOptionsHtml('auto')}</select>
          ${renderCustomProxyBlock('m-add-prx', '')}
        </div>
      </div>
    `;
    window.MX.modal.open('＋ Thêm Dàn Tài Khoản Clone Theo Mốc', body, [
      { label: 'Hủy', cls: 'btn-secondary', onClick: () => window.MX.modal.close() },
      {
        label: 'Thêm Vào Bảng',
        cls: 'btn-primary',
        onClick: async () => {
          try {
            const customPrx = document.getElementById('m-add-prx-custom').value.trim();
            const res = await window.MX.api.AddAccountsBulk({
              raw_text: document.getElementById('m-add-raw').value,
              tag: document.getElementById('m-add-tag').value,
              server_id: document.getElementById('m-add-sv').value,
              profile_id: document.getElementById('m-add-prof').value,
              preferred_gender: parseInt(document.getElementById('m-add-gender').value, 10),
              map_id: parseInt(document.getElementById('m-add-map').value, 10),
              zone_mode: document.getElementById('m-add-zmode').value,
              zone_id: 0,
              proxy_id: customPrx ? 'custom' : document.getElementById('m-add-prx').value,
              custom_proxy: customPrx,
            });
            window.MX.modal.close();
            if (res.added > 0) {
              ui.filter = 'all';
              ui.search = '';
              ui.tagFilter = '';
              ui.serverFilter = '';
              ui.profileFilter = '';
              const sEl = document.getElementById('acc-search');
              if (sEl) sEl.value = '';
              document.querySelectorAll('#acc-chips .chip').forEach((c) => c.classList.toggle('active', c.dataset.f === 'all'));
            }
            window.MX.toast(`Đã thêm ${res.added} acc clone (bỏ qua ${res.skipped} dòng trùng/lỗi).`, 'ok');
            await window.MX.refreshBootstrap();
          } catch (err) {
            window.MX.toast(String(err), 'err');
          }
        }
      }
    ]);
    bindCustomProxyBlock('m-add-prx', 'm-add-prx', () => document.getElementById('m-add-sv')?.value || '');
  }

  function openEditAccountModal(id) {
    const row = (window.MX.state.rows || []).find((r) => r.account.id === id);
    if (!row) return;
    const a = row.account;
    const esc = window.MX.esc;
    const priv = window.MX.privacy;
    const privOn = priv.isOn();
    const initPrxId = a.custom_proxy ? 'custom' : (a.proxy_id || 'auto');
    const body = `
      <div class="form-grid">
        <div class="field"><label>Tên đăng nhập</label><input type="${privOn ? 'password' : 'text'}" id="e-user" value="${esc(a.username)}" /></div>
        <div class="field"><label>Mật khẩu (bỏ trống = giữ nguyên; acc User để trống)</label><input type="password" id="e-pass" placeholder="${a.is_guest_user ? 'Acc User (không cần MK)' : '••••••••'}" /></div>
        <div class="field" style="grid-column:span 2;"><label class="check-row"><input type="checkbox" id="e-guest" ${a.is_guest_user ? 'checked' : ''} /> 👤 Đây là acc <b>User</b> không mật khẩu (đăng nhập dạng User / type=1)</label></div>
        <div class="field"><label>Nhóm / Tag</label><input type="${privOn ? 'password' : 'text'}" id="e-tag" value="${esc(a.tag || '')}" /></div>
        <div class="field"><label>Server</label><select id="e-sv">${serverOptionsHtml(a.server_id)}</select></div>
        <div class="field"><label>🎯 Profile Mốc Mục Tiêu</label><select id="e-prof">${profileOptionsHtml(a.profile_id)}</select></div>
        <div class="field"><label>Hành tinh khi Tạo NV mới</label><select id="e-gender">${genderOptionsHtml(a.preferred_gender)}</select></div>
        <div class="field"><label>Map cày SM</label><select id="e-map">${mapOptionsHtml(a.map_id)}</select></div>
        <div class="field"><label>Chiến thuật Khu</label>
          <select id="e-zmode">
            <option value="profile" ${a.zone_mode === 'profile' ? 'selected' : ''}>Theo Profile</option>
            <option value="empty" ${a.zone_mode === 'empty' ? 'selected' : ''}>Tự tìm khu vắng nhất</option>
            <option value="fixed" ${a.zone_mode === 'fixed' ? 'selected' : ''}>Khu cố định</option>
          </select>
        </div>
        <div class="field"><label>Số Khu cố định</label><input type="number" id="e-zid" value="${a.zone_id || 0}" min="0" max="99" /></div>
        <div class="field"><label>🎯 Dừng ở Mốc NV (0 = Theo Profile)</label>
          <div style="display:flex;gap:6px;">
            <select id="e-task-preset" style="flex:1;">${window.MX.Milestones.renderSelectOptions(a.target_task_override || 0, '0 — Theo Profile')}</select>
            <input type="number" id="e-task-ov" value="${a.target_task_override || 0}" min="0" max="50" style="width:62px;" />
          </div>
        </div>
        <div class="field"><label>⚡ Mục tiêu SM riêng (0 = Theo Profile)</label><input type="number" id="e-pow-ov" value="${a.target_power_override || 0}" min="0" step="10000" /></div>
        <div class="field"><label>Ghi chú</label><input type="${privOn ? 'password' : 'text'}" id="e-note" value="${esc(a.note || '')}" /></div>
        <div class="field" style="grid-column:span 2;">
          <label>Proxy</label>
          <select id="e-prx">${proxyOptionsHtml(initPrxId)}</select>
          ${renderCustomProxyBlock('e-prx', a.custom_proxy || '')}
        </div>
      </div>
    `;
    window.MX.modal.open(`✎ Sửa Tài Khoản: ${priv.maskUser(a.username, a.id)}`, body, [
      { label: 'Hủy', cls: 'btn-secondary', onClick: () => window.MX.modal.close() },
      {
        label: 'Lưu Thay Đổi',
        cls: 'btn-primary',
        onClick: async () => {
          try {
            const customPrx = document.getElementById('e-prx-custom').value.trim();
            await window.MX.api.UpdateAccount({
              ...a,
              username: document.getElementById('e-user').value.trim(),
              password: document.getElementById('e-pass').value,
              is_guest_user: document.getElementById('e-guest').checked,
              tag: document.getElementById('e-tag').value.trim(),
              server_id: document.getElementById('e-sv').value,
              profile_id: document.getElementById('e-prof').value,
              preferred_gender: parseInt(document.getElementById('e-gender').value, 10),
              map_id: parseInt(document.getElementById('e-map').value, 10),
              zone_mode: document.getElementById('e-zmode').value,
              zone_id: Math.max(0, parseInt(document.getElementById('e-zid').value, 10) || 0),
              target_task_override: Math.max(0, parseInt(document.getElementById('e-task-ov').value, 10) || 0),
              target_power_override: Math.max(0, parseInt(document.getElementById('e-pow-ov').value, 10) || 0),
              proxy_id: customPrx ? 'custom' : document.getElementById('e-prx').value,
              custom_proxy: customPrx,
              note: document.getElementById('e-note').value.trim(),
            });
            window.MX.modal.close();
            window.MX.toast('Đã lưu tài khoản.', 'ok');
            await window.MX.refreshBootstrap();
          } catch (err) {
            window.MX.toast(String(err), 'err');
          }
        }
      }
    ]);
    bindCustomProxyBlock('e-prx', 'e-prx', () => document.getElementById('e-sv')?.value || '');
    window.MX.Milestones.bindPresetInput('e-task-preset', 'e-task-ov');
  }

  function openBulkAssignModal(ids) {
    const body = `
      <div class="text-dim">Tick vào mục muốn đổi hàng loạt cho <b>${ids.length} tài khoản</b> (ví dụ đổi từ Mốc 1 sang Mốc 2 hoặc Mốc 3 1tr5 SM!):</div>
      <div class="form-grid">
        <div class="field">
          <label class="check-row"><input type="checkbox" id="ba-chk-prof" checked /> 🎯 Đổi Profile Mốc (áp dụng live!)</label>
          <select id="ba-prof">${profileOptionsHtml('')}</select>
        </div>
        <div class="field">
          <label class="check-row"><input type="checkbox" id="ba-chk-gender" /> Đổi Hành tinh tạo NV</label>
          <select id="ba-gender">${genderOptionsHtml(-1)}</select>
        </div>
        <div class="field">
          <label class="check-row"><input type="checkbox" id="ba-chk-tag" /> Đổi Nhóm / Tag</label>
          <input type="text" id="ba-tag" placeholder="Vd: Lo-1Tr5-SM" />
        </div>
        <div class="field">
          <label class="check-row"><input type="checkbox" id="ba-chk-sv" /> Đổi Server</label>
          <select id="ba-sv">${serverOptionsHtml('')}</select>
        </div>
        <div class="field">
          <label class="check-row"><input type="checkbox" id="ba-chk-map" /> Đổi Map</label>
          <select id="ba-map">${mapOptionsHtml(-1)}</select>
        </div>
        <div class="field">
          <label class="check-row"><input type="checkbox" id="ba-chk-zone" /> Đổi Khu</label>
          <div style="display:flex;gap:6px;">
            <select id="ba-zmode" style="flex:1;"><option value="profile">Theo Profile</option><option value="empty">Khu vắng</option><option value="fixed">Cố định</option></select>
            <input type="number" id="ba-zid" value="0" style="width:70px;" />
          </div>
        </div>
        <div class="field">
          <label class="check-row"><input type="checkbox" id="ba-chk-task-ov" /> 🎯 Ghi đè Mốc NV (0 = Theo Profile)</label>
          <div style="display:flex;gap:6px;">
            <select id="ba-task-preset" style="flex:1;">${window.MX.Milestones.renderSelectOptions(0, '0 — Theo Profile')}</select>
            <input type="number" id="ba-task-ov" value="0" min="0" max="50" style="width:62px;" />
          </div>
        </div>
        <div class="field">
          <label class="check-row"><input type="checkbox" id="ba-chk-pow-ov" /> ⚡ Ghi đè SM (0 = Theo Profile)</label>
          <input type="number" id="ba-pow-ov" value="0" min="0" step="10000" />
        </div>
        <div class="field" style="grid-column:span 2;">
          <label class="check-row"><input type="checkbox" id="ba-chk-prx" /> Đổi Proxy</label>
          <select id="ba-prx">${proxyOptionsHtml('auto')}</select>
          ${renderCustomProxyBlock('ba-prx', '')}
        </div>
      </div>
    `;
    window.MX.modal.open(`🏷️ Gán Mốc & Cấu Hình Hàng Loạt (${ids.length} acc)`, body, [
      { label: 'Hủy', cls: 'btn-secondary', onClick: () => window.MX.modal.close() },
      {
        label: 'Áp Dụng Ngay',
        cls: 'btn-primary',
        onClick: async () => {
          try {
            const customPrx = document.getElementById('ba-prx-custom').value.trim();
            await window.MX.api.BulkAssignAccounts({
              ids,
              set_tag: document.getElementById('ba-chk-tag').checked,
              tag: document.getElementById('ba-tag').value,
              set_server: document.getElementById('ba-chk-sv').checked,
              server_id: document.getElementById('ba-sv').value,
              set_profile: document.getElementById('ba-chk-prof').checked,
              profile_id: document.getElementById('ba-prof').value,
              set_gender: document.getElementById('ba-chk-gender').checked,
              preferred_gender: parseInt(document.getElementById('ba-gender').value, 10),
              set_map: document.getElementById('ba-chk-map').checked,
              map_id: parseInt(document.getElementById('ba-map').value, 10),
              set_zone: document.getElementById('ba-chk-zone').checked,
              zone_mode: document.getElementById('ba-zmode').value,
              zone_id: Math.max(0, parseInt(document.getElementById('ba-zid').value, 10) || 0),
              set_proxy: document.getElementById('ba-chk-prx').checked,
              proxy_id: customPrx ? 'custom' : document.getElementById('ba-prx').value,
              custom_proxy: customPrx,
              set_target_task: document.getElementById('ba-chk-task-ov').checked,
              target_task_override: Math.max(0, parseInt(document.getElementById('ba-task-ov').value, 10) || 0),
              set_target_power: document.getElementById('ba-chk-pow-ov').checked,
              target_power_override: Math.max(0, parseInt(document.getElementById('ba-pow-ov').value, 10) || 0),
            });
            window.MX.modal.close();
            window.MX.toast(`Đã cập nhật ${ids.length} tài khoản!`, 'ok');
            await window.MX.refreshBootstrap();
          } catch (err) {
            window.MX.toast(String(err), 'err');
          }
        }
      }
    ]);
    bindCustomProxyBlock('ba-prx', 'ba-prx', () => document.getElementById('ba-sv')?.value || '', () => {
      const chk = document.getElementById('ba-chk-prx');
      if (chk) chk.checked = true;
    });
    window.MX.Milestones.bindPresetInput('ba-task-preset', 'ba-task-ov', () => {
      const chk = document.getElementById('ba-chk-task-ov');
      if (chk) chk.checked = true;
    });
    [['ba-prof', 'ba-chk-prof'], ['ba-gender', 'ba-chk-gender'], ['ba-tag', 'ba-chk-tag'], ['ba-sv', 'ba-chk-sv'], ['ba-map', 'ba-chk-map'], ['ba-zmode', 'ba-chk-zone'], ['ba-zid', 'ba-chk-zone'], ['ba-task-ov', 'ba-chk-task-ov'], ['ba-pow-ov', 'ba-chk-pow-ov']].forEach(([fId, cId]) => {
      const fEl = document.getElementById(fId), cEl = document.getElementById(cId);
      if (fEl && cEl) { const fn = () => { cEl.checked = true; }; fEl.addEventListener('change', fn); fEl.addEventListener('input', fn); }
    });
  }

  function buildXRayInnerHtml(row) {
    const a = row.account;
    const rt = row.runtime;
    const esc = window.MX.esc;
    const priv = window.MX.privacy;
    const dispChar = priv.maskChar(rt.char_name, 'Chưa vào game');
    const modeLabel = rt.running ? (rt.headless ? '👻 Treo ngầm Headless (0 cửa sổ)' : '👁 Có cửa sổ') : '● Đang nghỉ';
    const curPow = effectivePower(row);
    const pct = a.done ? 100 : Math.max(0, Math.min(100, Number(rt.progress_pct || 0)));
    const events = Array.isArray(rt.recent_events) ? rt.recent_events : [];
    const logsHtml = events.length === 0
      ? `<div class="text-dim" style="padding:10px;">Chưa có lịch sử hoạt động trong phiên này.</div>`
      : events.map((line) => `<div style="padding:3px 0;border-bottom:1px solid rgba(255,255,255,0.06);font-family:Consolas,monospace;font-size:11.5px;">${esc(priv.maskText(line))}</div>`).join('');

    return `
      <div class="form-grid" style="margin-bottom:10px;">
        <div class="card" style="padding:10px;margin:0;">
          <div style="font-weight:700;color:#fde68a;margin-bottom:6px;">🎯 Tiến Độ Mốc &amp; Nhiệm Vụ</div>
          <div class="small-sub"><b>Sức Mạnh:</b> <b class="text-gold">${fmtNum(curPow)}</b> ${rt.target_power > 0 ? `/ ${fmtNum(rt.target_power)}` : ''} (${pct}%)</div>
          <div class="small-sub"><b>Tiềm Năng dư:</b> ${fmtNum(rt.potential || 0)} · <b>Tốc độ:</b> <span class="text-green">+${fmtShort(rt.power_per_min || 0)} SM/phút</span></div>
          <div class="small-sub"><b>Chỉ số gốc:</b> HP <b>${rt.hp_goc || 0}</b> · KI <b>${rt.mp_goc || 0}</b> · SĐ <b class="text-gold">${rt.sd_goc || 0}</b></div>
          <div class="small-sub"><b>Thể lực:</b> <b class="${(rt.stamina || 0) <= 100 ? 'text-red' : ((rt.stamina || 0) <= 300 ? 'text-gold' : 'text-green')}">${rt.stamina || 0} / ${rt.max_stamina || 0}</b>${rt.magic_tree_level > 0 ? ` · <b>Cây đậu:</b> <span class="text-green">Lv${rt.magic_tree_level}</span>` : ''}</div>
          <div class="small-sub"><b>Nhiệm vụ:</b> <span class="text-sky">${esc(priv.maskText(rt.task_title || ('NV #' + effectiveTask(row))))}</span></div>
          <div class="small-sub"><b>Bang hội:</b> ${rt.has_clan ? `<span class="text-green">${esc(priv.isOn() ? 'Bang •••' : (rt.clan_name || ''))}</span>` : 'Chưa vào bang'}</div>
          <div class="small-sub"><b>Trạng thái FSM:</b> ${fsmBadge(rt, a)} — ${esc(priv.maskText(rt.status_text || '—'))}</div>
        </div>
        <div class="card" style="padding:10px;margin:0;">
          <div style="font-weight:700;color:#93c5fd;margin-bottom:6px;">📡 Vị Trí &amp; Chiến Đấu Live</div>
          <div class="small-sub"><b>Chế độ:</b> ${modeLabel} ${rt.pid ? `· PID ${rt.pid}` : ''} ${fmtRamLive(rt).text ? `· ${fmtRamLive(rt).text}${rt.swarm_total_kb > 0 ? ` (tổng ${(rt.swarm_total_kb / 1024).toFixed(2)} MB)` : ''}` : ''}</div>
          <div class="small-sub"><b>Nhân vật:</b> ${esc(dispChar)} (${esc(rt.planet || '—')}) · <b>SV:</b> ${esc(row.server_name || a.server_id)}</div>
          <div class="small-sub"><b>Bản đồ:</b> ${esc(rt.map_name || '—')} (K${rt.zone_id} · ${rt.zone_players}/${rt.zone_max || 15}) · (${rt.cx || 0}, ${rt.cy || 0})</div>
          <div class="small-sub"><b>Mục tiêu:</b> ${esc(priv.maskText(rt.target_mob || 'Đang di chuyển / đối thoại...'))}</div>
          <div class="small-sub"><b>Nhịp đánh:</b> <b class="text-green">${rt.hits_per_min || 0} nhịp/phút</b> · Chiêu: ${esc(rt.active_skill || '—')}</div>
          <div class="small-sub"><b>Tài sản:</b> 🪙${fmtShort(rt.gold || 0)} · 💎${rt.gem || 0}/${rt.gem_lock || 0} · Túi ${rt.bag_used || 0}/${rt.bag_max || 0}</div>
          <div class="small-sub"><b>Bùa đang bật:</b> ${fmtCharmSummary(rt, a) ? `<span style="color:#d8b4fe;font-weight:700;">🔮 ${esc(fmtCharmSummary(rt, a))}</span>` : '<span class="text-dim">Chưa có / chưa đọc shop</span>'}</div>
          <div class="small-sub"><b>Học kỹ năng:</b> ${(() => { const s = fmtSkillLearnInfo(rt, a); return s ? `<span style="color:${s.ready ? '#6ee7b7' : '#7dd3fc'};font-weight:700;">📚 ${esc(s.text)}</span>` : '<span class="text-dim">Không có skill đang hẹn giờ</span>'; })()}</div>
        </div>
      </div>
      <div style="font-weight:700;color:#cbd5e1;margin-bottom:6px;">📜 25 Bước Nhiệm Vụ &amp; Hoạt Động Gần Nhất (Live)</div>
      <div id="xray-log-scroll" style="max-height:240px;overflow:auto;background:#0b101b;border:1px solid var(--border);border-radius:8px;padding:8px 10px;">
        ${logsHtml}
      </div>
    `;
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
    rootEl.innerHTML = buildXRayInnerHtml(row);
    const nextScrollEl = document.getElementById('xray-log-scroll');
    if (nextScrollEl) nextScrollEl.scrollTop = prevScroll;
  }

  function openAccountXRayModal(id) {
    const row = (window.MX.state.rows || []).find((r) => r.account.id === id);
    if (!row) return;
    ui.xrayId = id;
    const a = row.account;
    const rt = row.runtime;
    const dispUser = window.MX.privacy.maskUser(a.username, a.id);
    const body = `<div id="xray-live-root">${buildXRayInnerHtml(row)}</div>`;

    const footBtns = [];
    if (rt.running && rt.headless) {
      footBtns.push({
        label: '👁 Mở có hình cầm tay',
        cls: 'btn-sky',
        onClick: async () => {
          ui.xrayId = '';
          window.MX.modal.close();
          await window.MX.api.StartVisible([id]);
          window.MX.toast('👁 Đang mở lại tab ở chế độ có hình...', 'ok');
        }
      });
    } else if (rt.running && !rt.headless) {
      footBtns.push({
        label: '👻 Chuyển Treo ngầm',
        cls: 'btn-secondary',
        onClick: async () => {
          ui.xrayId = '';
          window.MX.modal.close();
          await window.MX.api.StartHeadless([id]);
          window.MX.toast('👻 Đang chuyển sang Treo ngầm Headless...', 'ok');
        }
      });
    }
    footBtns.push({
      label: 'Đóng',
      cls: 'btn-primary',
      onClick: () => {
        ui.xrayId = '';
        window.MX.modal.close();
      }
    });
    window.MX.modal.open(`🩻 Soi X-Quang Clone Live — ${dispUser}`, body, footBtns);
  }

  function openExportModal() {
    const ids = Array.from(ui.selected);
    const privOn = window.MX.privacy.isOn();
    const body = privOn
      ? `<div class="card text-gold">🙈 Đang bật chế độ <b>Che TK</b> — tạm khóa xuất danh sách để tránh lộ tài khoản / mật khẩu khi quay demo hoặc chụp màn hình.</div>`
      : `
      <div class="check-grid">
        <label class="check-row"><input type="checkbox" id="ex-only-done" checked /> ✓ Chỉ xuất các acc ĐÃ ĐẠT MỐC (Xong)</label>
        <label class="check-row"><input type="checkbox" id="ex-pass" checked /> Kèm mật khẩu</label>
      </div>
      <textarea id="ex-out" rows="9" readonly placeholder="Bấm Tạo Danh Sách để xuất (user|pass|SV|HànhTinh|SM|NV|TrạngThái)..."></textarea>
    `;
    if (privOn) {
      window.MX.modal.open('⤓ Xuất Danh Sách Clone (Đang Che TK)', body, [
        { label: 'Đóng', cls: 'btn-primary', onClick: () => window.MX.modal.close() }
      ]);
      return;
    }
    window.MX.modal.open(`⤓ Xuất Danh Sách Clone (${ids.length > 0 ? ids.length + ' đã chọn' : 'Tất cả'})`, body, [
      {
        label: 'Tạo Danh Sách',
        cls: 'btn-secondary',
        onClick: async () => {
          const txt = await window.MX.api.ExportAccountsText(
            ids,
            document.getElementById('ex-only-done').checked,
            document.getElementById('ex-pass').checked
          );
          document.getElementById('ex-out').value = txt || '(Chưa có tài khoản nào đạt điều kiện lọc)';
        }
      },
      {
        label: 'Copy Clipboard',
        cls: 'btn-primary',
        onClick: async () => {
          const exOut = document.getElementById('ex-out');
          const val = (exOut && exOut.value) ? exOut.value.trim() : '';
          if (!val) { window.MX.toast('Hãy bấm Tạo Danh Sách trước khi copy!', 'info'); return; }
          let copied = false;
          try {
            if (navigator.clipboard && typeof navigator.clipboard.writeText === 'function') {
              await navigator.clipboard.writeText(val); copied = true;
            }
          } catch (_) {}
          if (!copied && exOut) {
            try { exOut.focus(); exOut.select(); copied = document.execCommand('copy'); } catch (_) {}
          }
          window.MX.toast(copied ? 'Đã copy danh sách ra Clipboard!' : 'Không thể tự copy — hãy bôi đen Ctrl+C trong ô trên.', copied ? 'ok' : 'info');
        }
      }
    ]);
  }

  return { render };
})();
