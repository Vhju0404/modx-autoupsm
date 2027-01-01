// Modals & Context Menu cho Tab 3 "🏆 Setup Tới Win DT":
// Nhập Acc · Sửa Acc (Setting riêng) · Gán Mốc & Cấu Hình Hàng Loạt · Context Menu Chuột Phải
window.MX = window.MX || {};

window.MX.WinDtModals = (function () {
  const STAGES = [
    { id: 'nv20_15m', short: 'Trạm 2 · 15M', title: 'Xong NV #17–19 & đạt 15.000.000 SM (tới cửa ĐHVT)', badge: '✓ XONG 15M', dhvt: false, minPow: 15000000 },
    { id: 'nv20_dhvt', short: 'Trạm 3 · ĐHVT', title: 'Xong ĐHVT Vòng 2 & báo cáo NV #20.2 (lên NV #21)', badge: '✓ XONG ĐHVT', dhvt: true, minPow: 0 },
    { id: 'nv21_trung_uy', short: 'Trạm 4 · Tr.Úy', title: 'Up 25M SM & diệt Trung Úy Trắng Doanh Trại (lên NV #22)', badge: '✓ XONG TR.ÚY', dhvt: true, minPow: 0 },
    { id: 'free_farm', short: 'Trạm 5 · Up Tự Do', title: 'Cày SM tự do theo Bang / tách 1 acc/khu (tắt NV/ĐHVT/DT)', badge: '✓ XONG SM', dhvt: false, minPow: 0 },
  ];

  function pickDefaultServerId() {
    const servers = (window.MX.state && window.MX.state.servers) || [];
    const valid = new Set(servers.map((s) => s.id));
    try {
      const saved = localStorage.getItem('mx_windt_last_sv') || '';
      if (saved && valid.has(saved)) return saved;
    } catch (_) {}
    const counts = new Map();
    const bump = (rows) => {
      for (const r of rows || []) {
        const sv = r && r.account && r.account.server_id;
        if (sv && valid.has(sv)) counts.set(sv, (counts.get(sv) || 0) + 1);
      }
    };
    bump(window.MX.state && window.MX.state.windt && window.MX.state.windt.rows);
    if (counts.size === 0) bump(window.MX.state && window.MX.state.rows);
    let best = '';
    let bestCnt = 0;
    for (const [sv, cnt] of counts.entries()) {
      if (cnt > bestCnt) { best = sv; bestCnt = cnt; }
    }
    return best || servers[0]?.id || 'sv1';
  }

  function normStage(code) {
    if (code === 'nv19_done') return 'nv20_15m';
    if (code === 'nv20_trung_uy') return 'nv21_trung_uy';
    if (code === 'st5') return 'free_farm';
    return STAGES.some((s) => s.id === code) ? code : '';
  }

  function stageMeta(code) {
    const c = normStage(code) || 'nv20_15m';
    return STAGES.find((s) => s.id === c) || STAGES[0];
  }

  function effectiveAccountGoal(cfg, acc) {
    const ovStage = normStage(acc && acc.windt_stage_override);
    const effStage = ovStage || normStage(cfg && cfg.target_stage) || 'nv20_15m';
    const meta = stageMeta(effStage);
    const powOv = Number((acc && acc.target_power_override) || 0);
    const globalPow = (!ovStage && cfg && cfg.target_power_enabled) ? Number(cfg.target_power || 0) : 0;
    const effPow = Math.max(meta.minPow, powOv > 0 ? powOv : globalPow);
    const hasOverride = Boolean(ovStage) || powOv > 0 || Number((acc && acc.map_id) ?? -1) >= 0 || (acc && acc.zone_mode === 'fixed');
    return { effStage, meta, effPow, ovStage, powOv, hasOverride };
  }

  function stageOptionsHtml(curVal, includeInherit) {
    const c = normStage(curVal);
    const out = [];
    if (includeInherit) {
      out.push(`<option value="" ${!c ? 'selected' : ''}>🔗 Theo Cài Đặt Chung Win DT</option>`);
    }
    for (const s of STAGES) {
      out.push(`<option value="${s.id}" ${c === s.id ? 'selected' : ''}>${window.MX.esc(s.short)} — ${window.MX.esc(s.title)}</option>`);
    }
    return out.join('');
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

  function mapOpts(curId) {
    const v = typeof curId === 'number' ? curId : -1;
    if (typeof window.MX.renderAllMapOptions === 'function') {
      return window.MX.renderAllMapOptions(v, '');
    }
    return `<option value="-1" ${v < 0 ? 'selected' : ''}>— Theo Cài Đặt Chung Win DT (-1) —</option>`;
  }

  function renderProxyCheckBox(prefix, customVal) {
    const esc = window.MX.esc;
    const privOn = window.MX.privacy.isOn();
    return `
      <div class="prx-custom-box">
        <div class="prx-custom-row">
          <input type="${privOn ? 'password' : 'text'}" id="${prefix}-custom" value="${esc(customVal || '')}" placeholder="Proxy riêng: ip:port | ip:port:user:pass | socks5://..." />
          <button type="button" class="btn btn-sky btn-sm" id="${prefix}-chk">⚡ Check</button>
        </div>
        <div id="${prefix}-chk-res" class="prx-check-status text-dim">Hỗ trợ HTTP &amp; SOCKS5 — bấm ⚡ Check để dò trực tiếp tới SV NRO.</div>
      </div>
    `;
  }

  function bindProxyCheckBox(prefix, selId, getSvId, onTouched) {
    const sel = document.getElementById(selId);
    const inp = document.getElementById(`${prefix}-custom`);
    const btn = document.getElementById(`${prefix}-chk`);
    const resEl = document.getElementById(`${prefix}-chk-res`);
    if (!sel || !inp || !btn || !resEl) return;
    inp.oninput = () => {
      if (inp.value.trim()) sel.value = 'custom';
      if (onTouched) onTouched();
    };
    sel.onchange = () => {
      if (sel.value !== 'custom') inp.value = '';
      if (onTouched) onTouched();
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
        resEl.textContent = '⚠ Dán proxy hoặc chọn 1 proxy trong danh sách trước khi bấm Check!';
        return;
      }
      btn.disabled = true;
      btn.textContent = '⏳...';
      resEl.className = 'prx-check-status text-sky';
      resEl.textContent = 'Đang kiểm tra kết nối tới máy chủ NRO...';
      try {
        const r = await window.MX.api.CheckProxyString(raw, getSvId ? getSvId() : '');
        if (r && r.ok) {
          resEl.className = 'prx-check-status text-green';
          resEl.textContent = `✅ ${window.MX.privacy.maskText(r.message)}`;
          if (inp.value.trim() && r.normalized) { inp.value = r.normalized; sel.value = 'custom'; }
        } else {
          resEl.className = 'prx-check-status text-red';
          resEl.textContent = `❌ ${window.MX.privacy.maskText((r && r.message) || 'Proxy DIE')}`;
        }
      } catch (err) {
        resEl.className = 'prx-check-status text-red';
        resEl.textContent = `❌ ${String(err)}`;
      } finally {
        btn.disabled = false;
        btn.textContent = '⚡ Check';
      }
    };
  }

  function bindMapSearch(searchId, selId, numId, onTouched) {
    const sEl = document.getElementById(searchId);
    const sel = document.getElementById(selId);
    const num = document.getElementById(numId);
    if (!sel || !num) return;
    sel.onchange = () => { num.value = sel.value; if (onTouched) onTouched(); };
    num.oninput = () => {
      const v = parseInt(num.value, 10);
      if (!Number.isNaN(v) && window.MX.renderAllMapOptions) {
        sel.innerHTML = window.MX.renderAllMapOptions(v, sEl ? sEl.value : '');
        sel.value = String(v);
      }
      if (onTouched) onTouched();
    };
    if (sEl) {
      sEl.oninput = () => {
        const cur = parseInt(num.value, 10);
        if (window.MX.renderAllMapOptions) {
          sel.innerHTML = window.MX.renderAllMapOptions(Number.isNaN(cur) ? -1 : cur, sEl.value);
        }
      };
    }
  }

  function openAddModal(opts) {
    const isS5 = Boolean(opts && opts.stageOverride === 'free_farm');
    const stageOv = (opts && opts.stageOverride) ? String(opts.stageOverride) : '';
    const defSv = pickDefaultServerId();
    const noteHtml = isS5
      ? `<div class="small-sub" style="margin-bottom:8px;color:#a5f3fc;">
           ⚡ <b>Trạm 5 · Up Tự Do</b>: Nhận mọi acc (<code>tk|mk|sv</code>, <code>tk mk sv</code>, <code>User|sv</code>). Nếu acc đã có ở Trạm 2–4 sẽ <b>tự chuyển thẳng sang Trạm 5</b>!
         </div>`
      : `<div class="small-sub" style="margin-bottom:8px;color:#fde68a;">
           ⚠️ Chỉ nhập acc <b>đã hoàn thành NV #16 (Thách Đấu thắng 10 người)</b>. Acc chưa xong NV #16 sẽ bị chặn an toàn khi chạy.
         </div>`;
    const body = `
      ${noteHtml}
      <div class="field">
        <label>Dán danh sách acc (hỗ trợ <code>tk|mk|sv</code> · <code>tk mk sv</code> · <code>User||sv</code> · <code>User|sv</code> · <code>User</code>)</label>
        <textarea id="wdtm-raw" rows="6" placeholder="acc01|matkhau01|super3&#10;acc02 matkhau02 super3&#10;User16325001|super3"></textarea>
      </div>
      <div class="form-grid">
        <div class="field"><label>Server mặc định</label><select id="wdtm-sv">${serverOpts(defSv)}</select></div>
        <div class="field"><label>Nhóm / Tag</label><input type="text" id="wdtm-tag" placeholder="${isS5 ? 'Vd: UpTuDo-SV3' : 'Vd: WinDT-Lo1'}" /></div>
        <div class="field" style="grid-column:span 2;">
          <label>Proxy</label>
          <select id="wdtm-prx">${proxyOpts('auto')}</select>
          ${renderProxyCheckBox('wdtm-prx', '')}
        </div>
      </div>
    `;
    window.MX.modal.open(isS5 ? '⚡ Nhập Acc Vào Trạm 5 · Up Tự Do' : '🏆 Nhập Acc Vào Setup Tới Win DT', body, [
      { label: 'Hủy', cls: 'btn-secondary', onClick: () => window.MX.modal.close() },
      {
        label: isS5 ? 'Thêm Vào Trạm 5' : 'Thêm Vào Win DT',
        cls: 'btn-primary',
        onClick: async () => {
          const raw = document.getElementById('wdtm-raw').value.trim();
          if (!raw) { window.MX.toast('Chưa nhập tài khoản nào!', 'info'); return; }
          const svId = document.getElementById('wdtm-sv').value;
          try { localStorage.setItem('mx_windt_last_sv', svId); } catch (_) {}
          const cprx = document.getElementById('wdtm-prx-custom').value.trim();
          try {
            const res = await window.MX.api.AddWinDtAccountsBulk({
              raw_text: raw,
              tag: document.getElementById('wdtm-tag').value.trim(),
              server_id: svId,
              proxy_id: cprx ? 'custom' : document.getElementById('wdtm-prx').value,
              custom_proxy: cprx,
              stage_override: stageOv,
            });
            window.MX.modal.close();
            const added = Number(res.added || 0);
            const moved = Number(res.moved || 0);
            const skipped = Number(res.skipped || 0);
            const invalid = Number(res.invalid || 0);
            const dup = Math.max(0, skipped - invalid);
            const parts = [];
            if (added > 0) parts.push(`thêm mới ${added}`);
            if (moved > 0) parts.push(`chuyển từ trạm khác ${moved}`);
            if (dup > 0) parts.push(`trùng ${dup}`);
            if (invalid > 0) parts.push(`sai định dạng ${invalid}`);
            const kind = (added + moved > 0) ? 'ok' : (invalid > 0 ? 'err' : 'info');
            window.MX.toast(`${isS5 ? '⚡' : '🏆'} Trạm ${isS5 ? '5' : 'Win DT'}: ${parts.join(' · ') || 'không có dòng hợp lệ'}.`, kind);
            await window.MX.refreshBootstrap();
          } catch (e) { window.MX.toast(String(e), 'err'); }
        },
      },
    ]);
    const svEl = document.getElementById('wdtm-sv');
    if (svEl) svEl.addEventListener('change', () => { try { localStorage.setItem('mx_windt_last_sv', svEl.value); } catch (_) {} });
    bindProxyCheckBox('wdtm-prx', 'wdtm-prx', () => document.getElementById('wdtm-sv')?.value || '');
  }

  function openEditModal(id) {
    const rows = (window.MX.state && window.MX.state.windt && window.MX.state.windt.rows) || [];
    const rowIdx = rows.findIndex((r) => r.account && r.account.id === id);
    if (rowIdx < 0) return;
    const a = rows[rowIdx].account;
    const esc = window.MX.esc;
    const privOn = window.MX.privacy.isOn();
    const dispName = privOn ? `WinDT #${rowIdx + 1}` : a.username;
    const initPrxId = a.custom_proxy ? 'custom' : (a.proxy_id || 'auto');
    const curMap = typeof a.map_id === 'number' ? a.map_id : -1;
    const curZMode = a.zone_mode || 'profile';
    const curRole = (a.dhvt_role || '').toLowerCase() === 'feeder' ? 'feeder' : 'fighter';

    const body = `
      <div class="form-grid">
        <div class="field"><label>Tên đăng nhập</label><input type="${privOn ? 'password' : 'text'}" id="we-user" value="${esc(a.username)}" /></div>
        <div class="field"><label>Mật khẩu (để trống = giữ nguyên)</label><input type="password" id="we-pass" placeholder="${a.is_guest_user ? 'Acc User (0 MK)' : '••••••••'}" /></div>
        <div class="field" style="grid-column:span 2;"><label class="check-row"><input type="checkbox" id="we-guest" ${a.is_guest_user ? 'checked' : ''} /> 👤 Acc <b>User</b> không mật khẩu (type=1)</label></div>
        <div class="field"><label>Server</label><select id="we-sv">${serverOpts(a.server_id)}</select></div>
        <div class="field"><label>Nhóm / Tag</label><input type="${privOn ? 'password' : 'text'}" id="we-tag" value="${esc(a.tag || '')}" /></div>
        <div class="field" style="grid-column:span 2;">
          <label>🎯 Gán Mốc Chặng Win DT riêng (để mặc định = theo Cài Đặt Chung)</label>
          <select id="we-stage">${stageOptionsHtml(a.windt_stage_override || '', true)}</select>
        </div>
        <div class="field">
          <label>⚡ Mốc SM riêng (0 = theo Chặng)</label>
          <div style="display:flex;gap:5px;flex-wrap:wrap;align-items:center;">
            <input type="number" id="we-pow" value="${a.target_power_override || 0}" min="0" step="500000" style="flex:1;min-width:110px;" />
            <button type="button" class="btn btn-xs btn-secondary we-pow-pre" data-v="0">0</button>
            <button type="button" class="btn btn-xs btn-secondary we-pow-pre" data-v="15000000">15M</button>
            <button type="button" class="btn btn-xs btn-secondary we-pow-pre" data-v="20000000">20M</button>
            <button type="button" class="btn btn-xs btn-secondary we-pow-pre" data-v="50000000">50M</button>
          </div>
        </div>
        <div class="field">
          <label>🏟️ Vai trò ĐHVT (Chặng 3–4)</label>
          <select id="we-role">
            <option value="fighter" ${curRole !== 'feeder' ? 'selected' : ''}>⚔️ Acc Đánh (lấy Vòng 2)</option>
            <option value="feeder" ${curRole === 'feeder' ? 'selected' : ''}>🛡️ Acc Kẹp (nhường acc Đánh)</option>
          </select>
        </div>
        <div class="field" style="grid-column:span 2;">
          <label>📍 Map cày riêng (-1 = theo Cài Đặt Chung &amp; Bang)</label>
          <div style="display:flex;gap:6px;flex-wrap:wrap;">
            <input type="text" id="we-map-search" placeholder="🔎 Tìm map..." style="width:130px;" />
            <select id="we-map-sel" style="flex:1;min-width:190px;">${mapOpts(curMap)}</select>
            <input type="number" id="we-map-id" value="${curMap}" min="-1" max="300" style="width:68px;" />
          </div>
        </div>
        <div class="field">
          <label>🚪 Chiến thuật Khu</label>
          <select id="we-zmode">
            <option value="profile" ${curZMode === 'profile' ? 'selected' : ''}>Theo Cài Đặt Chung</option>
            <option value="empty" ${curZMode === 'empty' ? 'selected' : ''}>Tự tìm khu trống</option>
            <option value="fixed" ${curZMode === 'fixed' ? 'selected' : ''}>Khu cố định</option>
          </select>
        </div>
        <div class="field"><label>Số Khu cố định</label><input type="number" id="we-zid" value="${a.zone_id >= 0 ? a.zone_id : 0}" min="0" max="99" /></div>
        <div class="field" style="grid-column:span 2;"><label>Ghi chú</label><input type="${privOn ? 'password' : 'text'}" id="we-note" value="${esc(a.note || '')}" /></div>
        <div class="field" style="grid-column:span 2;">
          <label>🌐 Proxy</label>
          <select id="we-prx">${proxyOpts(initPrxId)}</select>
          ${renderProxyCheckBox('we-prx', a.custom_proxy || '')}
        </div>
      </div>
    `;

    window.MX.modal.open(`✎ Setting & Mốc Acc Win DT — ${dispName}`, body, [
      { label: 'Hủy', cls: 'btn-secondary', onClick: () => window.MX.modal.close() },
      {
        label: '💾 Lưu & Đồng Bộ Live',
        cls: 'btn-primary',
        onClick: async () => {
          try {
            const cprx = document.getElementById('we-prx-custom').value.trim();
            const zmode = document.getElementById('we-zmode').value;
            const mid = parseInt(document.getElementById('we-map-id').value, 10);
            await window.MX.api.UpdateWinDtAccount({
              ...a,
              username: document.getElementById('we-user').value.trim(),
              password: document.getElementById('we-pass').value,
              is_guest_user: document.getElementById('we-guest').checked,
              server_id: document.getElementById('we-sv').value,
              tag: document.getElementById('we-tag').value.trim(),
              windt_stage_override: document.getElementById('we-stage').value,
              target_task_override: 0,
              target_power_override: Math.max(0, parseInt(document.getElementById('we-pow').value, 10) || 0),
              dhvt_role: document.getElementById('we-role').value,
              map_id: Number.isNaN(mid) ? -1 : mid,
              zone_mode: zmode,
              zone_id: zmode === 'fixed' ? Math.max(0, parseInt(document.getElementById('we-zid').value, 10) || 0) : -1,
              proxy_id: cprx ? 'custom' : document.getElementById('we-prx').value,
              custom_proxy: cprx,
              note: document.getElementById('we-note').value.trim(),
            });
            window.MX.modal.close();
            window.MX.toast('✅ Đã lưu & đồng bộ cài đặt acc Win DT!', 'ok');
            await window.MX.refreshBootstrap();
          } catch (err) { window.MX.toast(String(err), 'err'); }
        },
      },
    ]);
    bindProxyCheckBox('we-prx', 'we-prx', () => document.getElementById('we-sv')?.value || '');
    bindMapSearch('we-map-search', 'we-map-sel', 'we-map-id');
    document.querySelectorAll('.we-pow-pre').forEach((b) => {
      b.onclick = () => { const el = document.getElementById('we-pow'); if (el) el.value = b.dataset.v; };
    });
  }

  function openBulkAssignModal(ids) {
    if (!ids || !ids.length) {
      window.MX.toast('Chưa chọn acc Win DT nào!', 'info');
      return;
    }
    const cfg = (window.MX.state && window.MX.state.windt && window.MX.state.windt.config) || {};
    const curStage = normStage(cfg.target_stage) || 'nv19_done';
    const defSv = (window.MX.state.servers || [])[0]?.id || 'sv1';

    const body = `
      <div class="text-dim" style="margin-bottom:8px;">
        Tick vào mục muốn áp dụng hàng loạt cho <b>${ids.length} acc Win DT</b> (đồng bộ live ngay cho acc đang chạy, tự mở khóa lại các acc chưa đạt mốc mới):
      </div>
      <div class="form-grid">
        <div class="field" style="grid-column:span 2;">
          <label class="check-row"><input type="checkbox" id="wba-chk-stage" checked /> 🎯 <b>Gán Mốc Chặng Win DT</b></label>
          <select id="wba-stage">${stageOptionsHtml(curStage, true)}</select>
        </div>
        <div class="field">
          <label class="check-row"><input type="checkbox" id="wba-chk-pow" /> ⚡ Gán Mốc SM riêng (0 = theo Chặng)</label>
          <div style="display:flex;gap:5px;flex-wrap:wrap;align-items:center;">
            <input type="number" id="wba-pow" value="0" min="0" step="500000" style="flex:1;min-width:110px;" />
            <button type="button" class="btn btn-xs btn-secondary wba-pow-pre" data-v="0">0</button>
            <button type="button" class="btn btn-xs btn-secondary wba-pow-pre" data-v="15000000">15M</button>
            <button type="button" class="btn btn-xs btn-secondary wba-pow-pre" data-v="20000000">20M</button>
            <button type="button" class="btn btn-xs btn-secondary wba-pow-pre" data-v="50000000">50M</button>
          </div>
        </div>
        <div class="field">
          <label class="check-row"><input type="checkbox" id="wba-chk-role" /> 🏟️ Gán Vai trò ĐHVT</label>
          <select id="wba-role">
            <option value="fighter">⚔️ Acc Đánh (lấy Vòng 2)</option>
            <option value="feeder">🛡️ Acc Kẹp (nhường acc Đánh)</option>
          </select>
        </div>
        <div class="field">
          <label class="check-row"><input type="checkbox" id="wba-chk-sv" /> Đổi Server</label>
          <select id="wba-sv">${serverOpts(defSv)}</select>
        </div>
        <div class="field">
          <label class="check-row"><input type="checkbox" id="wba-chk-tag" /> Đổi Nhóm / Tag</label>
          <input type="text" id="wba-tag" placeholder="Vd: Lo-15M-SV3" />
        </div>
        <div class="field" style="grid-column:span 2;">
          <label class="check-row"><input type="checkbox" id="wba-chk-map" /> 📍 Gán Map cày riêng (-1 = theo Cài Đặt Chung)</label>
          <div style="display:flex;gap:6px;flex-wrap:wrap;">
            <input type="text" id="wba-map-search" placeholder="🔎 Tìm map..." style="width:130px;" />
            <select id="wba-map-sel" style="flex:1;min-width:190px;">${mapOpts(-1)}</select>
            <input type="number" id="wba-map-id" value="-1" min="-1" max="300" style="width:68px;" />
          </div>
        </div>
        <div class="field" style="grid-column:span 2;">
          <label class="check-row"><input type="checkbox" id="wba-chk-zone" /> 🚪 Đổi Chiến thuật Khu</label>
          <div style="display:flex;gap:6px;">
            <select id="wba-zmode" style="flex:1;">
              <option value="profile">Theo Cài Đặt Chung</option>
              <option value="empty">Tự tìm khu trống</option>
              <option value="fixed">Khu cố định</option>
            </select>
            <input type="number" id="wba-zid" value="0" min="0" max="99" style="width:74px;" />
          </div>
        </div>
        <div class="field" style="grid-column:span 2;">
          <label class="check-row"><input type="checkbox" id="wba-chk-prx" /> 🌐 Đổi Proxy</label>
          <select id="wba-prx">${proxyOpts('auto')}</select>
          ${renderProxyCheckBox('wba-prx', '')}
        </div>
        <div class="field" style="grid-column:span 2;">
          <label class="check-row"><input type="checkbox" id="wba-reset-done" /> ↺ Bắt buộc mở khóa lại toàn bộ acc đã Xong (cày lại ngay)</label>
        </div>
      </div>
    `;

    window.MX.modal.open(`🏷️ Gán Mốc & Setting Win DT (${ids.length} acc)`, body, [
      { label: 'Hủy', cls: 'btn-secondary', onClick: () => window.MX.modal.close() },
      {
        label: '✅ Áp Dụng Ngay',
        cls: 'btn-primary',
        onClick: async () => {
          const chk = (k) => Boolean(document.getElementById(k)?.checked);
          const anySet = chk('wba-chk-stage') || chk('wba-chk-pow') || chk('wba-chk-role')
            || chk('wba-chk-sv') || chk('wba-chk-tag') || chk('wba-chk-map')
            || chk('wba-chk-zone') || chk('wba-chk-prx') || chk('wba-reset-done');
          if (!anySet) {
            window.MX.toast('Hãy tick ít nhất 1 mục cần gán!', 'info');
            return;
          }
          try {
            const cprx = document.getElementById('wba-prx-custom').value.trim();
            const mid = parseInt(document.getElementById('wba-map-id').value, 10);
            const res = await window.MX.api.BulkAssignWinDtAccounts({
              ids,
              set_stage: chk('wba-chk-stage'),
              windt_stage_override: document.getElementById('wba-stage').value,
              set_target_power: chk('wba-chk-pow'),
              target_power_override: Math.max(0, parseInt(document.getElementById('wba-pow').value, 10) || 0),
              set_dhvt_role: chk('wba-chk-role'),
              dhvt_role: document.getElementById('wba-role').value,
              set_tag: chk('wba-chk-tag'),
              tag: document.getElementById('wba-tag').value,
              set_server: chk('wba-chk-sv'),
              server_id: document.getElementById('wba-sv').value,
              set_map: chk('wba-chk-map'),
              map_id: Number.isNaN(mid) ? -1 : mid,
              set_zone: chk('wba-chk-zone'),
              zone_mode: document.getElementById('wba-zmode').value,
              zone_id: Math.max(0, parseInt(document.getElementById('wba-zid').value, 10) || 0),
              set_proxy: chk('wba-chk-prx'),
              proxy_id: cprx ? 'custom' : document.getElementById('wba-prx').value,
              custom_proxy: cprx,
              reset_done: chk('wba-reset-done'),
            });
            window.MX.modal.close();
            const reopenMsg = (res && res.reopened > 0) ? ` · mở khóa lại ${res.reopened} acc` : '';
            window.MX.toast(`✅ Đã gán cấu hình cho ${(res && res.updated) || ids.length} acc Win DT${reopenMsg}!`, 'ok');
            await window.MX.refreshBootstrap();
          } catch (err) { window.MX.toast(String(err), 'err'); }
        },
      },
    ]);

    const tick = (cid) => { const c = document.getElementById(cid); if (c) c.checked = true; };
    bindProxyCheckBox('wba-prx', 'wba-prx', () => document.getElementById('wba-sv')?.value || '', () => tick('wba-chk-prx'));
    bindMapSearch('wba-map-search', 'wba-map-sel', 'wba-map-id', () => tick('wba-chk-map'));
    document.querySelectorAll('.wba-pow-pre').forEach((b) => {
      b.onclick = () => {
        const el = document.getElementById('wba-pow');
        if (el) el.value = b.dataset.v;
        tick('wba-chk-pow');
      };
    });
    [['wba-stage', 'wba-chk-stage'], ['wba-pow', 'wba-chk-pow'], ['wba-role', 'wba-chk-role'],
      ['wba-sv', 'wba-chk-sv'], ['wba-tag', 'wba-chk-tag'], ['wba-zmode', 'wba-chk-zone'],
      ['wba-zid', 'wba-chk-zone']].forEach(([fid, cid]) => {
      const f = document.getElementById(fid);
      if (f) { const fn = () => tick(cid); f.addEventListener('change', fn); f.addEventListener('input', fn); }
    });
  }

  function openContextMenu(x, y, ids, hooks) {
    const cm = document.getElementById('ctx-menu');
    if (!cm || !ids.length) return;
    const single = ids.length === 1;
    const items = [
      { label: `👻 Chạy Ẩn (${ids.length} acc)`, act: 'hl' },
      { label: `👁 Chạy Hiện (${ids.length} acc)`, act: 'vis' },
      { label: `⏹ Dừng (${ids.length} acc)`, act: 'stop' },
      { sep: true },
      ...(single ? [{ label: '✎ Sửa / Setting acc này', act: 'edit' }] : []),
      { label: `🏷️ Gán Mốc & Setting (${ids.length} acc)`, act: 'assign' },
      { label: '↺ Reset Xong (cày tiếp mốc mới)', act: 'reset' },
      { sep: true },
      { label: '🔄 Lệnh: Reset Xmap (gỡ kẹt đường)', act: 'hot:reset_xmap' },
      { label: '🔀 Lệnh: Đổi khu trống', act: 'hot:switch_zone' },
      { label: '🏴 Lệnh: Bật Cờ Đen (+10% TNSM)', act: 'hot:flag_8' },
      { label: '🏳 Lệnh: Tắt Cờ PK', act: 'hot:flag_0' },
      { label: '⏸ Tạm dừng Auto', act: 'hot:pause' },
      { label: '▶ Tiếp tục Auto', act: 'hot:resume' },
      { sep: true },
      { label: `🗑 Xóa ${ids.length} acc khỏi Win DT`, act: 'delete', danger: true },
    ];
    cm.innerHTML = items.map((it) => it.sep
      ? `<div class="ctx-sep"></div>`
      : `<button class="ctx-item ${it.danger ? 'danger' : ''}" data-act="${it.act}">${it.label}</button>`
    ).join('');
    cm.style.left = `${Math.min(x, window.innerWidth - 245)}px`;
    cm.style.top = `${Math.min(y, window.innerHeight - 360)}px`;
    cm.classList.remove('hidden');
    cm.querySelectorAll('.ctx-item').forEach((btn) => {
      btn.onclick = async () => {
        cm.classList.add('hidden');
        if (hooks && typeof hooks.onAction === 'function') {
          await hooks.onAction(btn.dataset.act, ids);
        }
      };
    });
  }

  return {
    STAGES,
    normStage,
    stageMeta,
    effectiveAccountGoal,
    openAddModal,
    openEditModal,
    openBulkAssignModal,
    openContextMenu,
  };
})();
