// Modals của Tab 1 Dàn Clone (Thêm Bulk, Sửa Acc, Gán Hàng Loạt, Soi X-Quang Live, Xuất Acc)
window.MX = window.MX || {};

window.MX.AccountModals = (function () {
  function fmtNum(n) { return Number(n || 0).toLocaleString('vi-VN'); }
  function fmtShort(n) { return window.MX.fmtPower ? window.MX.fmtPower(n) : fmtNum(n); }
  function effectivePower(r) { return Math.max(Number(r.runtime?.power || 0), Number(r.account?.reached_power || 0)); }
  function effectiveTask(r) { return Math.max(Number(r.runtime?.task_id || 0), Number(r.account?.reached_task || 0)); }

  function genderOptionsHtml(curVal) {
    const v = typeof curVal === 'number' ? curVal : -1;
    return [
      [-1, '🎲 Theo Profile / Ngẫu nhiên'],
      [0, '🌍 Trái Đất (Gohan / Kame)'],
      [1, '🟢 Namek (Moori / Liên hoàn)'],
      [2, '🔥 Xayda (Broly / Sức đánh cao)'],
    ].map(([val, lbl]) => `<option value="${val}" ${val === v ? 'selected' : ''}>${lbl}</option>`).join('');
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

  function openBulkAddModal(onAddedReset) {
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
            if (res.added > 0 && typeof onAddedReset === 'function') onAddedReset();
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

  function buildXRayInnerHtml(row, helpers) {
    const a = row.account;
    const rt = row.runtime;
    const ts = rt.train_stats || {};
    const esc = window.MX.esc;
    const priv = window.MX.privacy;
    const dispChar = priv.maskChar(rt.char_name, 'Chưa vào game');
    const modeLabel = rt.running ? (rt.headless ? '👻 Chạy ẩn Rust Master (0ms bật hình)' : '👁 Cửa sổ 30 FPS (0ms ẩn tab)') : '● Đang nghỉ';
    const curPow = effectivePower(row);
    const pct = a.done ? 100 : Math.max(0, Math.min(100, Number(rt.progress_pct || 0)));
    const events = Array.isArray(rt.recent_events) ? rt.recent_events : [];
    const logsHtml = events.length === 0
      ? `<div class="text-dim" style="padding:10px;">Chưa có lịch sử hoạt động trong phiên này.</div>`
      : events.map((line) => `<div style="padding:3px 0;border-bottom:1px solid rgba(255,255,255,0.06);font-family:Consolas,monospace;font-size:11.5px;">${esc(priv.maskText(line))}</div>`).join('');

    const charmStr = helpers.fmtCharmSummary(rt, a);
    const skInfo = helpers.fmtSkillLearnInfo(rt, a);
    const ramInfo = helpers.fmtRamLive(rt);
    const combatLine = ts.shots_sent > 0
      ? `<b class="text-green">${Math.round(ts.mobs_per_min || 0)} quái/p</b> · ${Math.round(ts.shots_per_min || 0)} đòn/p · ACK <b>${Math.round(ts.recent_5m_ack_pct || 0)}%</b> · ${ts.effective_cd_ms || 0}ms`
      : `<b class="text-green">${rt.hits_per_min || 0} nhịp/phút</b>`;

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
          <div class="small-sub"><b>Trạng thái FSM:</b> ${helpers.fsmBadge(rt, a)} — ${esc(priv.maskText(rt.status_text || '—'))}</div>
        </div>
        <div class="card" style="padding:10px;margin:0;">
          <div style="font-weight:700;color:#93c5fd;margin-bottom:6px;">📡 Vị Trí &amp; Chiến Đấu Live</div>
          <div class="small-sub"><b>Chế độ:</b> ${modeLabel} ${rt.pid ? `· PID ${rt.pid}` : ''} ${ramInfo.text ? `· ${ramInfo.text}` : ''}</div>
          <div class="small-sub"><b>Nhân vật:</b> ${esc(dispChar)} (${esc(rt.planet || '—')}) · <b>SV:</b> ${esc(row.server_name || a.server_id)}</div>
          <div class="small-sub"><b>Bản đồ:</b> ${esc(rt.map_name || '—')} (K${rt.zone_id} · ${rt.zone_players}/${rt.zone_max || 15}) · (${rt.cx || 0}, ${rt.cy || 0})</div>
          <div class="small-sub"><b>Mục tiêu:</b> ${esc(priv.maskText(rt.target_mob || 'Đang di chuyển / đối thoại...'))}</div>
          <div class="small-sub"><b>Hiệu suất:</b> ${combatLine} · Chiêu: ${esc(rt.active_skill || '—')}</div>
          <div class="small-sub"><b>Tài sản:</b> 🪙${fmtShort(rt.gold || 0)} · 💎${rt.gem || 0}/${rt.gem_lock || 0} · Túi ${rt.bag_used || 0}/${rt.bag_max || 0}</div>
          <div class="small-sub"><b>Bùa đang bật:</b> ${charmStr ? `<span style="color:#d8b4fe;font-weight:700;">🔮 ${esc(charmStr)}</span>` : '<span class="text-dim">Chưa có / chưa đọc shop</span>'}</div>
          <div class="small-sub"><b>Học kỹ năng:</b> ${skInfo ? `<span style="color:${skInfo.ready ? '#6ee7b7' : '#7dd3fc'};font-weight:700;">📚 ${esc(skInfo.text)}</span>` : '<span class="text-dim">Không có skill đang hẹn giờ</span>'}</div>
        </div>
      </div>
      <div style="font-weight:700;color:#cbd5e1;margin-bottom:6px;">📜 25 Bước Nhiệm Vụ &amp; Hoạt Động Gần Nhất (Live)</div>
      <div id="xray-log-scroll" style="max-height:240px;overflow:auto;background:#0b101b;border:1px solid var(--border);border-radius:8px;padding:8px 10px;">
        ${logsHtml}
      </div>
    `;
  }

  function openAccountXRayModal(id, helpers, onClose) {
    const row = (window.MX.state.rows || []).find((r) => r.account.id === id);
    if (!row) return;
    const a = row.account;
    const rt = row.runtime;
    const dispUser = window.MX.privacy.maskUser(a.username, a.id);
    const body = `<div id="xray-live-root">${buildXRayInnerHtml(row, helpers)}</div>`;

    const footBtns = [
      {
        label: '📊 Thông Tin Úp Live',
        cls: 'btn-secondary',
        onClick: () => {
          if (onClose) onClose();
          window.MX.modal.close();
          if (window.MX.LootTab) window.MX.LootTab.openForAccount(id);
        },
      },
    ];
    if (rt.running && rt.headless) {
      footBtns.push({
        label: '👁 Hiện 30 FPS (0ms)',
        cls: 'btn-sky',
        onClick: async () => {
          if (onClose) onClose();
          window.MX.modal.close();
          await window.MX.api.SwitchAccountMode([id], true);
          window.MX.toast('👁 Mở cửa sổ 30 FPS (0ms ngắt mạng, không out game)!', 'ok');
        },
      });
    } else if (rt.running && !rt.headless) {
      footBtns.push({
        label: '👻 Ẩn về Rust (0ms)',
        cls: 'btn-secondary',
        onClick: async () => {
          if (onClose) onClose();
          window.MX.modal.close();
          await window.MX.api.SwitchAccountMode([id], false);
          window.MX.toast('👻 Chuyển chạy ẩn (0ms ngắt mạng, không out game)!', 'ok');
        },
      });
    }
    footBtns.push({
      label: 'Đóng',
      cls: 'btn-primary',
      onClick: () => {
        if (onClose) onClose();
        window.MX.modal.close();
      },
    });
    window.MX.modal.open(`🩻 Soi X-Quang Clone Live — ${dispUser}`, body, footBtns);
  }

  function openExportModal(ids) {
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

  return { openBulkAddModal, openEditAccountModal, openBulkAssignModal, buildXRayInnerHtml, openAccountXRayModal, openExportModal };
})();
