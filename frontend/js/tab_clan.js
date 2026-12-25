// Tab 2: 🏰 Tự Tham Gia Bang (Tool mini tách riêng 100% data — Chủ Bang + Acc Xin Vào + Tùy chọn Rời bang cũ + Chỉ tiêu/Bang)
window.MX = window.MX || {};

window.MX.ClanTab = (function () {
  const ui = {
    initialized: false,
    selLeaders: new Set(),
    selMembers: new Set(),
    memFilter: 'all', // all | pending | running | joined | skipped | error
  };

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

  function leaderBadge(st) {
    switch (st) {
      case 'probing': return `<span class="badge b-buff">🔍 ĐANG DÒ BANG</span>`;
      case 'accepting': return `<span class="badge b-quest">👑 ĐANG DUYỆT</span>`;
      case 'done': return `<span class="badge b-done">✓ ĐỦ CHỈ TIÊU</span>`;
      case 'error': return `<span class="badge b-err">⚠ LỖI</span>`;
      default: return `<span class="badge b-idle">● CHỜ</span>`;
    }
  }

  function memberBadge(st) {
    switch (st) {
      case 'running': return `<span class="badge b-buff">🔑 ĐANG LOG</span>`;
      case 'leaving': return `<span class="badge b-sell">🚪 RỜI BANG CŨ</span>`;
      case 'applying': return `<span class="badge b-quest">📨 ĐANG XIN VÀO</span>`;
      case 'joined': return `<span class="badge b-done">✓ ĐÃ VÀO BANG</span>`;
      case 'skipped': return `<span class="badge b-pause">⏭ BỎ QUA</span>`;
      case 'error': return `<span class="badge b-err">⚠ LỖI</span>`;
      default: return `<span class="badge b-idle">● CHỜ</span>`;
    }
  }

  function getSnapshot() {
    return (window.MX.state && window.MX.state.clan_join) || {
      running: false,
      config: { leave_old_clan: false, leader_accept_all: false, max_concurrent_members: 5, default_quota: 9 },
      leaders: [],
      members: [],
      summary: {},
    };
  }

  function render() {
    const root = document.getElementById('tab-clan');
    if (!root) return;
    if (!ui.initialized) {
      root.innerHTML = `
        <div class="toolbar" style="gap:8px;">
          <div class="toolbar-group">
            <button class="btn btn-primary" id="btn-cj-toggle">▶ Bắt Đầu Vào Bang</button>
            <span class="badge b-idle" id="cj-state-pill">ĐANG NGHỈ</span>
            <span class="small-sub" id="cj-kpi-line">Chủ bang: 0 · Đã vào: 0 / 0 · Chờ: 0</span>
          </div>
          <div class="toolbar-group">
            <label class="check-row" style="margin:0;" title="Nếu acc cần vào đã có bang khác, tự gửi lệnh rời bang cũ (-55) rồi xin vào bang của Chủ Bang đang chạy (tự chặn nếu là Chủ bang 1 mình)">
              <input type="checkbox" id="cj-cfg-leave" />
              🚪 <b>Rời bang cũ nếu đã có bang khác</b>
            </label>
            <label class="check-row" style="margin:0;" title="Mặc định chỉ duyệt đúng acc trong danh sách bên phải; bật mục này để Chủ Bang duyệt mọi đơn gửi tới">
              <input type="checkbox" id="cj-cfg-accall" />
              Duyệt tất cả đơn
            </label>
            <span class="small-sub" style="display:inline-flex;align-items:center;gap:4px;">Luồng TV:
              <input type="number" id="cj-cfg-conc" min="1" max="30" value="5" style="width:54px;padding:3px 6px;" />
            </span>
            <span class="small-sub" style="display:inline-flex;align-items:center;gap:4px;">Chỉ tiêu mặc định:
              <input type="number" id="cj-cfg-quota" min="1" max="50" value="9" style="width:54px;padding:3px 6px;" />
            </span>
          </div>
        </div>

        <div class="cj-grid">
          <div class="card cj-card">
            <div class="card-title">
              <span>👑 Danh Sách Acc Chủ Bang (<span id="cj-ldr-cnt">0</span>)</span>
              <div style="display:flex;gap:6px;">
                <button class="btn btn-primary btn-xs" id="btn-cj-add-ldr">＋ Thêm Chủ Bang</button>
                <button class="btn btn-danger btn-xs" id="btn-cj-del-ldr" disabled>🗑 Xóa</button>
              </div>
            </div>
            <div class="table-wrap">
              <table class="data-table">
                <thead>
                  <tr>
                    <th style="width:24px;"><input type="checkbox" id="cj-ldr-all" /></th>
                    <th>Tài khoản Chủ Bang</th>
                    <th>SV</th>
                    <th>Bang &amp; Sĩ số</th>
                    <th style="width:76px;">Chỉ tiêu</th>
                    <th>Tiến độ</th>
                    <th>Trạng thái</th>
                  </tr>
                </thead>
                <tbody id="cj-ldr-tbody"></tbody>
              </table>
            </div>
          </div>

          <div class="card cj-card">
            <div class="card-title" style="gap:6px;flex-wrap:wrap;">
              <span>👥 Acc Cần Vào Bang (<span id="cj-mem-cnt">0</span>)</span>
              <div style="display:flex;gap:5px;flex-wrap:nowrap;">
                <button class="btn btn-primary btn-xs" id="btn-cj-add-mem">＋ Thêm</button>
                <button class="btn btn-secondary btn-xs" id="btn-cj-reset-mem">↺ Reset</button>
                <button class="btn btn-secondary btn-xs" id="btn-cj-export-mem">⤓ Xuất</button>
                <button class="btn btn-danger btn-xs" id="btn-cj-del-mem" disabled title="Xóa acc đã chọn">🗑</button>
              </div>
            </div>
            <div class="chip-bar" id="cj-mem-chips" style="margin-bottom:6px;">
              <button class="chip active" data-f="all">Tất cả</button>
              <button class="chip" data-f="pending">Chờ</button>
              <button class="chip" data-f="running">Đang chạy</button>
              <button class="chip" data-f="joined">✓ Đã vào</button>
              <button class="chip" data-f="skipped">Bỏ qua</button>
              <button class="chip" data-f="error">⚠ Lỗi</button>
            </div>
            <div class="table-wrap">
              <table class="data-table">
                <thead>
                  <tr>
                    <th style="width:24px;"><input type="checkbox" id="cj-mem-all" /></th>
                    <th>Tài khoản</th>
                    <th>SV</th>
                    <th>Bang đích</th>
                    <th>Trạng thái &amp; Chi tiết</th>
                  </tr>
                </thead>
                <tbody id="cj-mem-tbody"></tbody>
              </table>
            </div>
          </div>
        </div>
      `;
      bindEvents();
      ui.initialized = true;
    }
    paint();
  }

  async function saveInlineConfig() {
    const cfg = {
      leave_old_clan: Boolean(document.getElementById('cj-cfg-leave')?.checked),
      leader_accept_all: Boolean(document.getElementById('cj-cfg-accall')?.checked),
      max_concurrent_members: Math.max(1, Math.min(30, parseInt(document.getElementById('cj-cfg-conc')?.value, 10) || 5)),
      default_quota: Math.max(1, Math.min(50, parseInt(document.getElementById('cj-cfg-quota')?.value, 10) || 9)),
    };
    try {
      await window.MX.api.SaveClanJoinConfig(cfg);
    } catch (e) {
      window.MX.toast(String(e), 'err');
    }
  }

  function bindEvents() {
    document.getElementById('btn-cj-toggle').onclick = async () => {
      const snap = getSnapshot();
      try {
        if (snap.running) {
          await window.MX.api.StopClanJoin();
          window.MX.toast('⏹ Đã dừng Tự Tham Gia Bang & đóng toàn bộ tab bang.', 'info');
        } else {
          await saveInlineConfig();
          await window.MX.api.StartClanJoin();
          window.MX.toast('🏰 Đã bắt đầu Tự Tham Gia Bang (chạy ngầm Rust IOCP)!', 'ok');
        }
        await window.MX.refreshBootstrap();
      } catch (e) { window.MX.toast(String(e), 'err'); }
    };

    ['cj-cfg-leave', 'cj-cfg-accall', 'cj-cfg-conc', 'cj-cfg-quota'].forEach((id) => {
      const el = document.getElementById(id);
      if (el) el.onchange = saveInlineConfig;
    });

    document.getElementById('btn-cj-add-ldr').onclick = () => openBulkModal('leader');
    document.getElementById('btn-cj-add-mem').onclick = () => openBulkModal('member');

    document.getElementById('cj-ldr-all').onchange = (e) => {
      const leaders = getSnapshot().leaders || [];
      if (e.target.checked) leaders.forEach((r) => ui.selLeaders.add(r.leader.id));
      else ui.selLeaders.clear();
      paint();
    };
    document.getElementById('cj-mem-all').onchange = (e) => {
      const list = filteredMembers();
      if (e.target.checked) list.forEach((r) => ui.selMembers.add(r.member.id));
      else list.forEach((r) => ui.selMembers.delete(r.member.id));
      paint();
    };

    document.getElementById('cj-ldr-tbody').addEventListener('change', async (e) => {
      const chk = e.target.closest('.cj-ldr-chk');
      if (chk) {
        if (chk.checked) ui.selLeaders.add(chk.dataset.id);
        else ui.selLeaders.delete(chk.dataset.id);
        updateDelBtns();
        return;
      }
      const qInp = e.target.closest('.cj-ldr-quota');
      if (qInp) {
        const lid = qInp.dataset.id;
        const val = Math.max(1, Math.min(50, parseInt(qInp.value, 10) || 1));
        qInp.value = String(val);
        try {
          await window.MX.api.UpdateClanJoinLeaderQuota(lid, val);
          window.MX.toast(`Đã đặt chỉ tiêu ${val} acc cho Chủ Bang.`, 'ok');
        } catch (err) { window.MX.toast(String(err), 'err'); }
      }
    });

    document.getElementById('cj-mem-tbody').addEventListener('change', (e) => {
      const chk = e.target.closest('.cj-mem-chk');
      if (!chk) return;
      if (chk.checked) ui.selMembers.add(chk.dataset.id);
      else ui.selMembers.delete(chk.dataset.id);
      updateDelBtns();
    });

    document.getElementById('cj-mem-chips').addEventListener('click', (e) => {
      const btn = e.target.closest('.chip');
      if (!btn) return;
      ui.memFilter = btn.dataset.f;
      document.querySelectorAll('#cj-mem-chips .chip').forEach((c) => c.classList.toggle('active', c === btn));
      paint();
    });

    document.getElementById('btn-cj-del-ldr').onclick = async () => {
      const ids = Array.from(ui.selLeaders);
      if (!ids.length || !confirm(`Xóa ${ids.length} acc Chủ Bang đã chọn?`)) return;
      try {
        await window.MX.api.DeleteClanJoinLeaders(ids);
        ui.selLeaders.clear();
        window.MX.toast(`Đã xóa ${ids.length} Chủ Bang.`);
        await window.MX.refreshBootstrap();
      } catch (e) { window.MX.toast(String(e), 'err'); }
    };

    document.getElementById('btn-cj-del-mem').onclick = async () => {
      const ids = Array.from(ui.selMembers);
      if (!ids.length || !confirm(`Xóa ${ids.length} acc Cần Vào Bang đã chọn?`)) return;
      try {
        await window.MX.api.DeleteClanJoinMembers(ids);
        ui.selMembers.clear();
        window.MX.toast(`Đã xóa ${ids.length} acc Cần Vào Bang.`);
        await window.MX.refreshBootstrap();
      } catch (e) { window.MX.toast(String(e), 'err'); }
    };

    document.getElementById('btn-cj-reset-mem').onclick = async () => {
      const ids = Array.from(ui.selMembers);
      try {
        await window.MX.api.ResetClanJoinMembers(ids);
        window.MX.toast(ids.length ? `Đã reset ${ids.length} acc về Chờ.` : 'Đã reset toàn bộ acc Cần Vào Bang về Chờ.', 'ok');
        await window.MX.refreshBootstrap();
      } catch (e) { window.MX.toast(String(e), 'err'); }
    };

    document.getElementById('btn-cj-export-mem').onclick = async () => {
      if (window.MX.privacy.isOn()) {
        window.MX.toast('🙈 Tắt Che TK trước khi xuất danh sách acc nhé!', 'info');
        return;
      }
      try {
        const filter = ui.memFilter === 'all' ? '' : ui.memFilter;
        const txt = await window.MX.api.ExportClanJoinMembersText(filter);
        const body = `<textarea id="cj-exp-ta" rows="10" readonly>${window.MX.esc(txt || '')}</textarea>`;
        window.MX.modal.open('⤓ Xuất Danh Sách Acc Vào Bang', body, [
          { label: 'Đóng', cls: 'btn-secondary', onClick: () => window.MX.modal.close() },
          {
            label: '📋 Copy',
            cls: 'btn-primary',
            onClick: async () => {
              const ta = document.getElementById('cj-exp-ta');
              if (!ta) return;
              try { await navigator.clipboard.writeText(ta.value); }
              catch (_) { ta.select(); document.execCommand('copy'); }
              window.MX.toast('📋 Đã copy danh sách!', 'ok');
            },
          },
        ]);
      } catch (e) { window.MX.toast(String(e), 'err'); }
    };
  }

  function filteredMembers() {
    const members = getSnapshot().members || [];
    if (ui.memFilter === 'all') return members;
    if (ui.memFilter === 'running') {
      return members.filter((r) => ['running', 'leaving', 'applying'].includes(r.member.status));
    }
    return members.filter((r) => r.member.status === ui.memFilter);
  }

  function updateDelBtns() {
    const dl = document.getElementById('btn-cj-del-ldr');
    const dm = document.getElementById('btn-cj-del-mem');
    if (dl) dl.disabled = ui.selLeaders.size === 0;
    if (dm) dm.disabled = ui.selMembers.size === 0;
  }

  function paint() {
    const snap = getSnapshot();
    const cfg = snap.config || {};
    const sum = snap.summary || {};
    const leaders = snap.leaders || [];
    const members = filteredMembers();
    const esc = window.MX.esc;
    const priv = window.MX.privacy;

    const leaveEl = document.getElementById('cj-cfg-leave');
    const accAllEl = document.getElementById('cj-cfg-accall');
    const concEl = document.getElementById('cj-cfg-conc');
    const quotaEl = document.getElementById('cj-cfg-quota');
    if (leaveEl) leaveEl.checked = Boolean(cfg.leave_old_clan);
    if (accAllEl) accAllEl.checked = Boolean(cfg.leader_accept_all);
    if (concEl && document.activeElement !== concEl) concEl.value = String(cfg.max_concurrent_members || 5);
    if (quotaEl && document.activeElement !== quotaEl) quotaEl.value = String(cfg.default_quota || 9);

    const tBtn = document.getElementById('btn-cj-toggle');
    const pill = document.getElementById('cj-state-pill');
    if (tBtn) {
      tBtn.className = snap.running ? 'btn btn-danger-ghost' : 'btn btn-primary';
      tBtn.textContent = snap.running ? '⏹ Dừng Tự Vào Bang' : '▶ Bắt Đầu Vào Bang';
    }
    if (pill) {
      pill.className = snap.running ? 'badge b-farm' : 'badge b-idle';
      pill.textContent = snap.running ? '● ĐANG CHẠY' : 'ĐANG NGHỈ';
    }
    const kpi = document.getElementById('cj-kpi-line');
    if (kpi) {
      kpi.textContent = `Chủ bang: ${sum.active_leaders || 0}/${sum.total_leaders || leaders.length} (xong ${sum.done_leaders || 0}) · Đã vào: ${sum.joined_members || 0}/${sum.total_members || 0} · Đang chạy: ${sum.inflight_members || 0} · Chờ: ${sum.pending_members || 0} · Lỗi: ${sum.error_members || 0}`;
    }

    const validL = new Set(leaders.map((r) => r.leader.id));
    for (const id of Array.from(ui.selLeaders)) if (!validL.has(id)) ui.selLeaders.delete(id);
    const validM = new Set((snap.members || []).map((r) => r.member.id));
    for (const id of Array.from(ui.selMembers)) if (!validM.has(id)) ui.selMembers.delete(id);

    const lc = document.getElementById('cj-ldr-cnt');
    if (lc) lc.textContent = String(leaders.length);
    const mc = document.getElementById('cj-mem-cnt');
    if (mc) mc.textContent = String((snap.members || []).length);

    const lTb = document.getElementById('cj-ldr-tbody');
    if (lTb && !(document.activeElement && lTb.contains(document.activeElement))) {
      if (leaders.length === 0) {
        lTb.innerHTML = `<tr><td colspan="7" style="text-align:center;padding:24px;color:var(--text-dim);">Chưa có Chủ Bang — bấm <b>＋ Thêm Chủ Bang</b> để dán acc giữ Bang (hỗ trợ cả <code>tk|mk|sv</code> và <code>User||sv</code>).</td></tr>`;
      } else {
        lTb.innerHTML = leaders.map((r) => {
          const l = r.leader;
          const chk = ui.selLeaders.has(l.id);
          const uDisp = priv.isOn() ? 'Chủ Bang •••' : l.username;
          const cDisp = l.clan_name ? (priv.isOn() ? 'Bang •••' : l.clan_name) : '— Chưa dò —';
          const memCap = l.max_member > 0 ? `${l.curr_member}/${l.max_member}` : '—';
          const userPill = l.is_guest_user ? ` <span class="badge b-sky" style="font-size:9.5px;padding:1px 4px;">User</span>` : '';
          const errSub = l.error_msg || r.live_status || '';
          return `
            <tr class="${chk ? 'selected' : ''}">
              <td><input type="checkbox" class="cj-ldr-chk" data-id="${esc(l.id)}" ${chk ? 'checked' : ''} /></td>
              <td><b>${esc(uDisp)}</b>${userPill}<div class="small-sub">${esc(priv.isOn() ? '•••' : (l.char_name || ''))}</div></td>
              <td>${esc(r.server_name || l.server_id)}</td>
              <td><b>${esc(cDisp)}</b><div class="small-sub">Sĩ số: ${esc(memCap)}</div></td>
              <td><input type="number" class="cj-ldr-quota" data-id="${esc(l.id)}" value="${l.quota || 9}" min="1" max="50" style="width:62px;padding:3px 6px;" /></td>
              <td><b class="${l.joined_count >= l.quota ? 'text-green' : 'text-gold'}">${l.joined_count || 0} / ${l.quota || 9}</b>${r.inflight_count > 0 ? `<div class="small-sub text-sky">+${r.inflight_count} đang xin</div>` : ''}</td>
              <td>${leaderBadge(l.status)}<div class="small-sub cell-trunc" style="max-width:140px;" title="${esc(errSub)}">${esc(errSub)}</div></td>
            </tr>
          `;
        }).join('');
      }
    }

    const mTb = document.getElementById('cj-mem-tbody');
    if (mTb) {
      if (members.length === 0) {
        mTb.innerHTML = `<tr><td colspan="5" style="text-align:center;padding:24px;color:var(--text-dim);">Chưa có acc Cần Vào Bang — bấm <b>＋ Thêm Acc Vào Bang</b> để dán danh sách acc cần kẹp vào Bang.</td></tr>`;
      } else {
        mTb.innerHTML = members.map((r) => {
          const m = r.member;
          const chk = ui.selMembers.has(m.id);
          const uDisp = priv.isOn() ? 'Acc •••' : m.username;
          const userPill = m.is_guest_user ? ` <span class="badge b-sky" style="font-size:9.5px;padding:1px 4px;">User</span>` : '';
          const tgt = m.target_clan_name ? (priv.isOn() ? 'Bang •••' : m.target_clan_name) : 'Tự ghép cùng SV';
          const oldNote = m.old_clan_name ? `Bang cũ: ${priv.isOn() ? '•••' : m.old_clan_name}` : '';
          const detail = m.status_msg || r.live_status || oldNote;
          return `
            <tr class="${chk ? 'selected' : ''}">
              <td><input type="checkbox" class="cj-mem-chk" data-id="${esc(m.id)}" ${chk ? 'checked' : ''} /></td>
              <td><b>${esc(uDisp)}</b>${userPill}<div class="small-sub">${esc(priv.isOn() ? '•••' : (m.char_name || ''))}</div></td>
              <td>${esc(r.server_name || m.server_id)}</td>
              <td>${esc(tgt)}</td>
              <td>${memberBadge(m.status)}<div class="small-sub cell-trunc" style="max-width:190px;" title="${esc(detail)}">${esc(detail)}</div></td>
            </tr>
          `;
        }).join('');
      }
    }
    updateDelBtns();
  }

  function openBulkModal(kind) {
    const isLdr = kind === 'leader';
    const defSv = (window.MX.state.servers || [])[0]?.id || 'sv1';
    const cfg = getSnapshot().config || {};
    const leaders = getSnapshot().leaders || [];
    const esc = window.MX.esc;

    const extraField = isLdr
      ? `<div class="field"><label>Chỉ tiêu số acc nhận vào Bang này (1–50)</label><input type="number" id="cjm-quota" value="${cfg.default_quota || 9}" min="1" max="50" /></div>`
      : `<div class="field"><label>Gắn đích Chủ Bang (tùy chọn)</label><select id="cjm-pref"><option value="">Tự ghép Chủ Bang còn slot cùng SV</option>${leaders.map((r) => `<option value="${esc(r.leader.id)}">${esc(r.leader.clan_name || r.leader.username)} (${esc(r.server_name)})</option>`).join('')}</select></div>`;

    const body = `
      <div class="field">
        <label>Dán danh sách ${isLdr ? 'acc Chủ Bang' : 'acc Cần Vào Bang'} (hỗ trợ cả <code>tk|mk</code> · <code>tk|mk|sv7</code> · <code>User||sv7</code> · <code>User|sv7</code> · <code>User</code>)</label>
        <textarea id="cjm-raw" rows="6" placeholder="acc01|matkhau01|sv7&#10;User16325001||sv7&#10;User16325002|sv7"></textarea>
      </div>
      <div class="form-grid">
        <div class="field"><label>Server mặc định (nếu dòng không ghi SV)</label><select id="cjm-sv">${serverOpts(defSv)}</select></div>
        ${extraField}
        <div class="field" style="grid-column:span 2;">
          <label>Proxy</label>
          <select id="cjm-prx">${proxyOpts('auto')}</select>
          <input type="text" id="cjm-cprx" placeholder="Tùy chọn: dán proxy riêng host:port:user:pass" style="margin-top:6px;width:100%;" />
        </div>
      </div>
    `;

    window.MX.modal.open(isLdr ? '👑 Thêm Acc Chủ Bang' : '👥 Thêm Acc Cần Vào Bang', body, [
      { label: 'Hủy', cls: 'btn-secondary', onClick: () => window.MX.modal.close() },
      {
        label: isLdr ? 'Thêm Chủ Bang' : 'Thêm Acc Vào Bang',
        cls: 'btn-primary',
        onClick: async () => {
          const raw = document.getElementById('cjm-raw').value.trim();
          if (!raw) { window.MX.toast('Chưa nhập tài khoản nào!', 'info'); return; }
          const cprx = document.getElementById('cjm-cprx').value.trim();
          const req = {
            raw_text: raw,
            server_id: document.getElementById('cjm-sv').value,
            proxy_id: cprx ? 'custom' : document.getElementById('cjm-prx').value,
            custom_proxy: cprx,
            quota: isLdr ? Math.max(1, Math.min(50, parseInt(document.getElementById('cjm-quota').value, 10) || 9)) : 0,
            preferred_leader_id: isLdr ? '' : (document.getElementById('cjm-pref')?.value || ''),
          };
          try {
            const res = isLdr
              ? await window.MX.api.AddClanJoinLeadersBulk(req)
              : await window.MX.api.AddClanJoinMembersBulk(req);
            window.MX.modal.close();
            window.MX.toast(`Đã thêm ${res.added} acc (bỏ qua ${res.skipped} trùng/lỗi).`, 'ok');
            await window.MX.refreshBootstrap();
          } catch (e) { window.MX.toast(String(e), 'err'); }
        },
      },
    ]);
  }

  return { render };
})();
