// Tab Dây Chuyền Bang: 2 chế độ (Acc Chủ Bang tự dò & duyệt | List Tên Bang chia đều K clone) + Tự sinh đủ acc User
window.MX = window.MX || {};

window.MX.ClanTab = (function () {
  const ui = {
    initialized: false,
    selected: new Set(),
  };

  function serverOpts(sel) {
    return (window.MX.state.servers || []).map((s) =>
      `<option value="${window.MX.esc(s.id)}" ${s.id === sel ? 'selected' : ''}>${window.MX.esc(s.name)}</option>`
    ).join('');
  }

  function profileOpts(sel) {
    return (window.MX.state.profiles || []).map((p) =>
      `<option value="${window.MX.esc(p.id)}" ${p.id === sel ? 'selected' : ''}>${window.MX.esc(p.name)}</option>`
    ).join('');
  }

  function statusBadge(st) {
    switch (st) {
      case 'pending_probe': return `<span class="badge b-buff">🔍 CHỜ DÒ BANG</span>`;
      case 'ready': return `<span class="badge b-sky">● SẴN SÀNG</span>`;
      case 'accepting': return `<span class="badge b-quest">👑 ĐANG DUYỆT</span>`;
      case 'done': return `<span class="badge b-done">✓ ĐỦ QUOTA</span>`;
      case 'full': return `<span class="badge b-pause">📦 BANG ĐẦY</span>`;
      case 'error': return `<span class="badge b-err">⚠ LỖI</span>`;
      default: return `<span class="badge b-idle">${window.MX.esc(st || '—')}</span>`;
    }
  }

  function render() {
    const root = document.getElementById('tab-clan');
    if (!root) return;
    if (!ui.initialized) {
      root.innerHTML = `
        <div class="kpi-strip" style="margin-bottom:10px;">
          <div class="kpi-card">
            <div class="kpi-label">Trạng Thái Dây Chuyền</div>
            <div class="kpi-val" id="clan-kpi-state">TẮT</div>
          </div>
          <div class="kpi-card">
            <div class="kpi-label">Tổng Bang · Đang Duyệt · Xong</div>
            <div class="kpi-val" id="clan-kpi-clans">0 · 0 · 0</div>
          </div>
          <div class="kpi-card">
            <div class="kpi-label">Tiến Độ Bơm (Đã Vào / Quota)</div>
            <div class="kpi-val text-green" id="clan-kpi-prog">0 / 0</div>
          </div>
          <div class="kpi-card">
            <div class="kpi-label">Clone NV #12 Chờ Trong Pool</div>
            <div class="kpi-val text-sky" id="clan-kpi-pool">0</div>
          </div>
        </div>

        <div class="toolbar" style="flex-wrap:wrap;gap:6px;">
          <div class="toolbar-group">
            <button class="btn btn-primary" id="btn-clan-toggle">▶ Bật Dây Chuyền Bang</button>
            <button class="btn btn-success" id="btn-clan-replenish" title="Tự đếm slot Bang thiếu trên từng SV rồi tạo đúng bấy nhiêu acc User (-101) cày NV #12">⚡ Tự Sinh Đủ Acc User</button>
          </div>
          <div class="toolbar-group">
            <button class="btn btn-sky" id="btn-clan-add-leader">👑 Thêm Acc Chủ Bang (CĐ 1)</button>
            <button class="btn btn-secondary" id="btn-clan-add-manual">📝 Thêm List Tên Bang (CĐ 2)</button>
            <button class="btn btn-secondary" id="btn-clan-cfg">⚙ Cài Đặt</button>
          </div>
        </div>

        <div class="bulk-bar hidden" id="clan-bulk-bar">
          <strong id="clan-bulk-count" class="text-gold">Đã chọn 0 bang</strong>
          <button class="btn btn-xs btn-sky" data-cbulk="probe">🔍 Dò lại Bang</button>
          <button class="btn btn-xs btn-success" data-cbulk="start_ldr">▶ Mở Chủ Bang</button>
          <button class="btn btn-xs btn-danger-ghost" data-cbulk="stop_ldr">⏹ Tắt Chủ Bang</button>
          <button class="btn btn-xs btn-secondary" data-cbulk="reset">↺ Reset tiến độ</button>
          <button class="btn btn-xs btn-danger" data-cbulk="delete">🗑 Xóa Bang</button>
        </div>

        <div class="table-wrap">
          <table class="data-table">
            <thead>
              <tr>
                <th style="width:26px;"><input type="checkbox" id="clan-chk-all" /></th>
                <th style="width:26px;">#</th>
                <th>Chế độ</th>
                <th>Server</th>
                <th>Tên Bang · ID</th>
                <th>Chủ Bang (CĐ 1)</th>
                <th>Sĩ số</th>
                <th>Bơm (Vào / Gắn / Quota)</th>
                <th>Clone đang gắn</th>
                <th>Trạng thái</th>
              </tr>
            </thead>
            <tbody id="clan-tbody"></tbody>
          </table>
        </div>
      `;
      bindEvents();
      ui.initialized = true;
    }
    renderContent();
  }

  function bindEvents() {
    document.getElementById('btn-clan-toggle').onclick = async () => {
      const cur = Boolean(window.MX.state.clan_config && window.MX.state.clan_config.enabled);
      try {
        await window.MX.api.ToggleClanPipeline(!cur);
        window.MX.toast(!cur ? '🏰 Đã BẬT Dây Chuyền Bang!' : '⏸ Đã TẮT Dây Chuyền Bang.', !cur ? 'ok' : 'info');
        await window.MX.refreshBootstrap();
      } catch (e) { window.MX.toast(String(e), 'err'); }
    };
    document.getElementById('btn-clan-replenish').onclick = openReplenishModal;
    document.getElementById('btn-clan-add-leader').onclick = openImportLeaderModal;
    document.getElementById('btn-clan-add-manual').onclick = openImportManualModal;
    document.getElementById('btn-clan-cfg').onclick = openConfigModal;

    document.getElementById('clan-chk-all').onchange = (e) => {
      const rows = window.MX.state.clan_rows || [];
      if (e.target.checked) rows.forEach((r) => ui.selected.add(r.clan.id));
      else ui.selected.clear();
      renderContent();
    };
    document.getElementById('clan-tbody').addEventListener('change', (e) => {
      const chk = e.target.closest('.clan-row-chk');
      if (!chk) return;
      if (chk.checked) ui.selected.add(chk.dataset.id);
      else ui.selected.delete(chk.dataset.id);
      updateBulkBar();
    });
    document.getElementById('clan-bulk-bar').addEventListener('click', async (e) => {
      const btn = e.target.closest('button[data-cbulk]');
      if (!btn) return;
      const ids = Array.from(ui.selected);
      if (ids.length === 0) return;
      const act = btn.dataset.cbulk;
      try {
        if (act === 'probe') {
          const n = await window.MX.api.ProbeClanLeaders(ids);
          window.MX.toast(`🔍 Đang dò ${n} acc Chủ Bang...`, 'ok');
        } else if (act === 'start_ldr') {
          const n = await window.MX.api.StartClanLeaders(ids);
          window.MX.toast(`▶ Đang mở ${n} acc Chủ Bang...`, 'ok');
        } else if (act === 'stop_ldr') {
          const n = await window.MX.api.StopClanLeaders(ids);
          window.MX.toast(`⏹ Đã tắt ${n} acc Chủ Bang.`);
        } else if (act === 'reset') {
          await window.MX.api.ResetClans(ids);
          window.MX.toast(`↺ Đã reset tiến độ ${ids.length} Bang.`, 'ok');
        } else if (act === 'delete') {
          if (!confirm(`Xóa ${ids.length} Bang đã chọn (và dọn acc Chủ Bang liên kết)?`)) return;
          await window.MX.api.DeleteClans(ids);
          ids.forEach((id) => ui.selected.delete(id));
          window.MX.toast(`🗑 Đã xóa ${ids.length} Bang.`);
        }
        await window.MX.refreshBootstrap();
      } catch (err) { window.MX.toast(String(err), 'err'); }
    });
  }

  function updateBulkBar() {
    const bar = document.getElementById('clan-bulk-bar');
    if (!bar) return;
    if (ui.selected.size > 0) {
      bar.classList.remove('hidden');
      document.getElementById('clan-bulk-count').textContent = `Đã chọn ${ui.selected.size} bang`;
    } else {
      bar.classList.add('hidden');
    }
  }

  function renderContent() {
    const esc = window.MX.esc;
    const priv = window.MX.privacy;
    const rows = window.MX.state.clan_rows || [];
    const sum = window.MX.state.clan_summary || {};
    const cfg = window.MX.state.clan_config || {};

    const validIds = new Set(rows.map((r) => r.clan.id));
    for (const id of Array.from(ui.selected)) {
      if (!validIds.has(id)) ui.selected.delete(id);
    }

    const stEl = document.getElementById('clan-kpi-state');
    const togBtn = document.getElementById('btn-clan-toggle');
    if (stEl) {
      stEl.textContent = cfg.enabled ? '🟢 ĐANG CHẠY' : '● ĐANG TẮT';
      stEl.className = 'kpi-val ' + (cfg.enabled ? 'text-green' : 'text-dim');
    }
    if (togBtn) {
      togBtn.textContent = cfg.enabled ? '⏸ Tắt Dây Chuyền Bang' : '▶ Bật Dây Chuyền Bang';
      togBtn.className = cfg.enabled ? 'btn btn-danger-ghost' : 'btn btn-primary';
    }
    const cEl = document.getElementById('clan-kpi-clans');
    if (cEl) cEl.textContent = `${sum.total_clans || 0} · ${sum.accepting_clans || 0} · ${sum.done_clans || 0}`;
    const pEl = document.getElementById('clan-kpi-prog');
    if (pEl) pEl.textContent = `${sum.total_joined || 0} / ${sum.total_quota || 0}`;
    const poolEl = document.getElementById('clan-kpi-pool');
    if (poolEl) poolEl.textContent = String(sum.clones_ready_pool || 0);

    const chkAll = document.getElementById('clan-chk-all');
    if (chkAll) chkAll.checked = rows.length > 0 && rows.every((r) => ui.selected.has(r.clan.id));
    updateBulkBar();

    const tbody = document.getElementById('clan-tbody');
    if (!tbody) return;
    if (rows.length === 0) {
      tbody.innerHTML = `<tr><td colspan="10" style="text-align:center;padding:34px;color:var(--text-dim);">Chưa có Bang nào — chọn <b>👑 Thêm Acc Chủ Bang (Chế độ 1)</b> hoặc <b>📝 Thêm List Tên Bang (Chế độ 2)</b>, sau đó bấm <b>⚡ Tự Sinh Đủ Acc User</b>!</td></tr>`;
      return;
    }

    tbody.innerHTML = rows.map((r, idx) => {
      const c = r.clan;
      const checked = ui.selected.has(c.id);
      const modeBadge = c.mode === 'leader_acc'
        ? `<span class="badge b-quest">👑 Chủ Bang</span>`
        : `<span class="badge b-tag">📝 Tên Bang</span>`;
      const clanDisp = c.clan_name
        ? `<b>${esc(priv.isOn() ? 'Bang •••' : c.clan_name)}</b>${c.clan_id > 0 ? `<span class="small-sub text-dim">ID: ${c.clan_id}</span>` : ''}`
        : `<span class="text-dim">(Chờ dò tên bang...)</span>`;
      const ldrDisp = c.mode === 'leader_acc'
        ? `<div><b>${esc(priv.isOn() ? 'Leader •••' : (c.leader_username || '—'))}</b> ${r.leader_running ? '<span class="badge b-farm" style="font-size:9.5px;">ON</span>' : '<span class="badge b-idle" style="font-size:9.5px;">OFF</span>'}</div>
           <span class="small-sub text-dim">${esc(priv.maskText(r.leader_status || c.leader_char_name || 'Đang nghỉ tiết kiệm RAM'))}</span>`
        : `<span class="text-dim">—</span>`;
      const memDisp = c.max_member > 0 ? `${c.curr_member}/${c.max_member}` : '—';
      const clonesList = (r.assigned_clones || []).map((n) => priv.isOn() ? 'Clone•••' : n).join(', ') || '—';
      const errSub = c.error_msg ? `<span class="small-sub text-red">${esc(c.error_msg)}</span>` : '';
      return `
        <tr class="${checked ? 'selected' : ''}">
          <td><input type="checkbox" class="clan-row-chk" data-id="${esc(c.id)}" ${checked ? 'checked' : ''} /></td>
          <td class="text-dim">${idx + 1}</td>
          <td>${modeBadge}</td>
          <td>${esc(r.server_name || c.server_id)}</td>
          <td>${clanDisp}</td>
          <td>${ldrDisp}</td>
          <td>${memDisp}</td>
          <td><b class="text-green">${c.joined_count}</b> / <span class="text-sky">${c.assigned_count}</span> / <b>${c.quota}</b></td>
          <td><span class="cell-trunc" style="max-width:150px;" title="${esc(clonesList)}">${esc(clonesList)}</span></td>
          <td>${statusBadge(c.status)}${errSub}</td>
        </tr>
      `;
    }).join('');
  }

  function openImportLeaderModal() {
    const defSv = (window.MX.state.servers || [])[0]?.id || 'sv7';
    const defQuota = (window.MX.state.clan_config && window.MX.state.clan_config.clones_per_clan) || 3;
    const body = `
      <div class="small-sub" style="margin-bottom:8px;line-height:1.45;">
        <b>An toàn tuyệt đối:</b> Acc Chủ Bang chỉ đọc tên Bang + sĩ số (<code>-53</code>) rồi tự đóng; chỉ thức dậy duyệt đơn (<code>-49</code>) khi đủ lô clone NV #12 — không bao giờ đánh quái, di chuyển hay tiêu tiền.
      </div>
      <div class="field">
        <label>Danh sách acc Chủ Bang (mỗi dòng: <code>user|pass</code> hoặc <code>user|pass|sv7|3</code> hoặc <code>User...||sv7|3</code>)</label>
        <textarea id="cl-ldr-raw" rows="6" placeholder="chubang01|matkhau01|sv7|3&#10;chubang02|matkhau02|sv7|3"></textarea>
      </div>
      <div class="form-grid">
        <div class="field"><label>Server mặc định</label><select id="cl-ldr-sv">${serverOpts(defSv)}</select></div>
        <div class="field"><label>Quota clone / bang mặc định</label><input type="number" id="cl-ldr-quota" value="${defQuota}" min="1" max="20" /></div>
        <div class="field" style="grid-column:span 2;"><label>Proxy cho acc Chủ Bang (tùy chọn, để trống = Auto)</label><input type="text" id="cl-ldr-prx" placeholder="host:port:user:pass" /></div>
      </div>
      <label class="check-row" style="margin-top:6px;"><input type="checkbox" id="cl-ldr-probe" checked /> 🔍 Tự động mở dò tên Bang &amp; sĩ số ngay sau khi thêm (xong tự đóng)</label>
    `;
    window.MX.modal.open('👑 Thêm Acc Chủ Bang (Chế Độ 1)', body, [
      { label: 'Hủy', cls: 'btn-secondary', onClick: () => window.MX.modal.close() },
      {
        label: 'Thêm Chủ Bang',
        cls: 'btn-primary',
        onClick: async () => {
          try {
            const res = await window.MX.api.ImportClanLeaders({
              raw_text: document.getElementById('cl-ldr-raw').value,
              server_id: document.getElementById('cl-ldr-sv').value,
              quota: Math.max(1, parseInt(document.getElementById('cl-ldr-quota').value, 10) || 3),
              proxy_id: 'auto',
              custom_proxy: document.getElementById('cl-ldr-prx').value.trim(),
              auto_probe: document.getElementById('cl-ldr-probe').checked,
            });
            window.MX.modal.close();
            window.MX.toast(`👑 Đã thêm ${res.added} acc Chủ Bang (bỏ qua ${res.skipped}).`, 'ok');
            await window.MX.refreshBootstrap();
          } catch (e) { window.MX.toast(String(e), 'err'); }
        },
      },
    ]);
  }

  function openImportManualModal() {
    const defSv = (window.MX.state.servers || [])[0]?.id || 'sv7';
    const defQuota = (window.MX.state.clan_config && window.MX.state.clan_config.clones_per_clan) || 3;
    const body = `
      <div class="small-sub" style="margin-bottom:8px;">
        Dán danh sách Tên Bang chính xác. Clone đạt NV #12 sẽ tự chia đều <b>K clone / bang</b>, tìm khớp tên chính xác, gửi đơn rồi tự xoay acc kế tiếp!
      </div>
      <div class="field">
        <label>Danh sách Tên Bang (mỗi dòng: <code>TenBang</code> hoặc <code>TenBang|sv7|3</code>)</label>
        <textarea id="cl-man-raw" rows="6" placeholder="BangVip01&#10;BangVip02|sv7|3&#10;BangVip03|sv7|3"></textarea>
      </div>
      <div class="form-grid">
        <div class="field"><label>Server mặc định</label><select id="cl-man-sv">${serverOpts(defSv)}</select></div>
        <div class="field"><label>Số clone xin vào mỗi bang</label><input type="number" id="cl-man-quota" value="${defQuota}" min="1" max="20" /></div>
      </div>
    `;
    window.MX.modal.open('📝 Thêm Danh Sách Tên Bang (Chế Độ 2)', body, [
      { label: 'Hủy', cls: 'btn-secondary', onClick: () => window.MX.modal.close() },
      {
        label: 'Thêm Danh Sách',
        cls: 'btn-primary',
        onClick: async () => {
          try {
            const res = await window.MX.api.ImportManualClans({
              raw_text: document.getElementById('cl-man-raw').value,
              server_id: document.getElementById('cl-man-sv').value,
              quota: Math.max(1, parseInt(document.getElementById('cl-man-quota').value, 10) || 3),
            });
            window.MX.modal.close();
            window.MX.toast(`📝 Đã thêm ${res.added} Bang (bỏ qua ${res.skipped}).`, 'ok');
            await window.MX.refreshBootstrap();
          } catch (e) { window.MX.toast(String(e), 'err'); }
        },
      },
    ]);
  }

  function openReplenishModal() {
    const defProf = (window.MX.state.profiles || []).find((p) => p.id === 'prof_moc2_clan')?.id || (window.MX.state.profiles || [])[0]?.id || 'prof_moc2_clan';
    const body = `
      <div class="small-sub" style="margin-bottom:10px;line-height:1.45;">
        Tự tính đúng số acc User còn thiếu trên từng Server (tổng Quota các Bang chưa đầy trừ số Clone chưa xong đang có), tạo tự động với mục tiêu <b>NV #12 (Xin vào Bang)</b> và tự bật Dây Chuyền Bang!
      </div>
      <div class="form-grid">
        <div class="field"><label>Profile cày NV #12</label><select id="cl-rep-prof">${profileOpts(defProf)}</select></div>
        <div class="field">
          <label>Hành tinh</label>
          <select id="cl-rep-gender">
            <option value="-1" selected>🎲 Ngẫu nhiên</option>
            <option value="0">🌍 Trái Đất</option>
            <option value="1">🟢 Namek</option>
            <option value="2">🔥 Xayda</option>
          </select>
        </div>
        <div class="field" style="grid-column:span 2;">
          <label>Chế độ chạy các acc User vừa sinh</label>
          <select id="cl-rep-mode">
            <option value="headless" selected>👻 Chạy ẩn Rust IOCP (~50KB/acc, khuyến nghị)</option>
            <option value="visible">👁 Mở cửa sổ game (.NET 10)</option>
            <option value="none">⏸ Chỉ sinh slot, chưa chạy</option>
          </select>
        </div>
        <div class="field" style="grid-column:span 2;">
          <label>Proxy riêng / Sticky FlashProxy (để trống = dùng Proxy Manager)</label>
          <textarea id="cl-rep-prx" rows="2" placeholder="host:port:user-session-xxxx:pass"></textarea>
        </div>
      </div>
    `;
    window.MX.modal.open('⚡ Tự Sinh Đủ Acc User Cho Các Bang', body, [
      { label: 'Hủy', cls: 'btn-secondary', onClick: () => window.MX.modal.close() },
      {
        label: '⚡ Sinh & Chạy Ngay',
        cls: 'btn-success',
        onClick: async () => {
          try {
            const customPrx = document.getElementById('cl-rep-prx').value.trim();
            const res = await window.MX.api.AutoReplenishClanClones({
              profile_id: document.getElementById('cl-rep-prof').value,
              preferred_gender: parseInt(document.getElementById('cl-rep-gender').value, 10),
              proxy_id: customPrx ? 'custom' : 'auto',
              custom_proxy: customPrx,
              start_mode: document.getElementById('cl-rep-mode').value,
            });
            window.MX.modal.close();
            window.MX.toast(`⚡ ${res.message}`, 'ok');
            await window.MX.refreshBootstrap();
          } catch (e) { window.MX.toast(String(e), 'err'); }
        },
      },
    ]);
  }

  function openConfigModal() {
    const cfg = window.MX.state.clan_config || {};
    const body = `
      <div class="form-grid">
        <div class="field">
          <label>Tổng số acc xin vào / 1 Bang (Quota K)</label>
          <input type="number" id="ccfg-k" value="${cfg.clones_per_clan || 3}" min="1" max="20" />
        </div>
        <div class="field">
          <label>🛡 Đơn chờ cùng lúc tối đa / 1 Bang (chống nổ)</label>
          <input type="number" id="ccfg-inflight" value="${cfg.max_inflight_per_clan || 2}" min="1" max="20" />
        </div>
        <div class="field">
          <label>⏱ Giãn nhịp gửi đơn cùng Bang (giây)</label>
          <input type="number" id="ccfg-stagger" value="${typeof cfg.join_stagger_sec === 'number' ? cfg.join_stagger_sec : 2}" min="0" max="30" />
        </div>
        <div class="field">
          <label>Timeout chờ Chủ Bang duyệt (giây)</label>
          <input type="number" id="ccfg-timeout" value="${cfg.leader_accept_timeout_sec || 90}" min="20" max="600" />
        </div>
      </div>
      <div class="check-grid" style="margin-top:8px;">
        <label class="check-row"><input type="checkbox" id="ccfg-ldr-hl" ${cfg.leader_headless !== false ? 'checked' : ''} /> 👻 Mở acc Chủ Bang bằng Rust IOCP ẩn (~50KB RAM, không cửa sổ)</label>
        <label class="check-row"><input type="checkbox" id="ccfg-ldr-all" ${cfg.leader_accept_all ? 'checked' : ''} /> Duyệt TẤT CẢ đơn xin vào bang (mặc định: chỉ duyệt đúng tên clone của tool)</label>
        <label class="check-row"><input type="checkbox" id="ccfg-man-wait" ${cfg.manual_wait_accept ? 'checked' : ''} /> Chế độ 2 (List Tên Bang): Chờ vào bang xong mới đổi acc (mặc định: gửi đơn xong đổi acc luôn)</label>
      </div>
    `;
    window.MX.modal.open('⚙ Cài Đặt Dây Chuyền Bang', body, [
      { label: 'Hủy', cls: 'btn-secondary', onClick: () => window.MX.modal.close() },
      {
        label: 'Lưu Cài Đặt',
        cls: 'btn-primary',
        onClick: async () => {
          try {
            await window.MX.api.SaveClanPipelineConfig({
              enabled: Boolean(cfg.enabled),
              clones_per_clan: Math.max(1, Math.min(20, parseInt(document.getElementById('ccfg-k').value, 10) || 3)),
              max_inflight_per_clan: Math.max(1, Math.min(20, parseInt(document.getElementById('ccfg-inflight').value, 10) || 2)),
              join_stagger_sec: Math.max(0, Math.min(30, parseInt(document.getElementById('ccfg-stagger').value, 10) || 0)),
              leader_headless: document.getElementById('ccfg-ldr-hl').checked,
              leader_accept_all: document.getElementById('ccfg-ldr-all').checked,
              manual_wait_accept: document.getElementById('ccfg-man-wait').checked,
              leader_accept_timeout_sec: Math.max(20, parseInt(document.getElementById('ccfg-timeout').value, 10) || 90),
            });
            window.MX.modal.close();
            window.MX.toast('✅ Đã lưu & đồng bộ cài đặt Dây Chuyền Bang!', 'ok');
            await window.MX.refreshBootstrap();
          } catch (e) { window.MX.toast(String(e), 'err'); }
        },
      },
    ]);
  }

  return { render };
})();
