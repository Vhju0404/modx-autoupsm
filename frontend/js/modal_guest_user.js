// Modal Tự Tạo Acc User (-101) & Xuất Danh Sách User Chuẩn cho tool khác
window.MX = window.MX || {};

window.MX.GuestUserModals = (function () {
  function serverOpts(selectedId) {
    return (window.MX.state.servers || []).map((s) =>
      `<option value="${window.MX.esc(s.id)}" ${s.id === selectedId ? 'selected' : ''}>${window.MX.esc(s.name)} (${window.MX.esc(s.host)})</option>`
    ).join('');
  }

  function profileOpts(selectedId) {
    return (window.MX.state.profiles || []).map((p) =>
      `<option value="${window.MX.esc(p.id)}" ${p.id === selectedId ? 'selected' : ''}>${window.MX.esc(p.name)}</option>`
    ).join('');
  }

  function proxyOpts(selectedId) {
    const privOn = window.MX.privacy.isOn();
    const list = [
      `<option value="auto" ${selectedId === 'auto' ? 'selected' : ''}>Tự động phân bổ (Proxy Manager)</option>`,
      `<option value="home" ${selectedId === 'home' ? 'selected' : ''}>Home (IP gốc máy)</option>`,
      `<option value="custom" ${selectedId === 'custom' ? 'selected' : ''}>🌐 Proxy riêng / Sticky FlashProxy (dán bên dưới)</option>`,
    ];
    (window.MX.state.proxies || []).forEach((p, idx) => {
      const lbl = privOn ? `Proxy #${idx + 1} (••• · ${p.status})` : `${p.host}:${p.port} (${p.status})`;
      list.push(`<option value="${window.MX.esc(p.id)}" ${p.id === selectedId ? 'selected' : ''}>${window.MX.esc(lbl)}</option>`);
    });
    return list.join('');
  }

  function openCreateAutoUserModal() {
    const st = window.MX.state;
    const defSv = st.servers[0]?.id || 'sv7';
    const defProf = (st.profiles || []).find((p) => p.id === 'prof_moc2_clan')?.id || st.profiles[0]?.id || 'prof_moc1_karin';
    const body = `
      <div class="small-sub" style="margin-bottom:10px;line-height:1.45;">
        Tự gửi gói <code>-101</code> để server NRO cấp tài khoản <b>User...</b> mới (không cần mật khẩu), tự lưu bền vững vào <code>accounts.json</code> + backup <code>data/registered_users.txt</code> và cày theo Mốc.
      </div>
      <div class="form-grid">
        <div class="field">
          <label>Số lượng acc User cần tạo (1–500)</label>
          <input type="number" id="reg-count" value="10" min="1" max="500" />
        </div>
        <div class="field">
          <label>Server NRO</label>
          <select id="reg-sv">${serverOpts(defSv)}</select>
        </div>
        <div class="field">
          <label>🎯 Profile Mốc Mục Tiêu</label>
          <select id="reg-prof">${profileOpts(defProf)}</select>
        </div>
        <div class="field">
          <label>Hành tinh khi tạo NV mới</label>
          <select id="reg-gender">
            <option value="-1" selected>🎲 Theo Profile / Ngẫu nhiên</option>
            <option value="0">🌍 Trái Đất</option>
            <option value="1">🟢 Namek</option>
            <option value="2">🔥 Xayda</option>
          </select>
        </div>
        <div class="field">
          <label>🎯 Ghi đè Nhiệm Vụ dừng (mặc định = Theo Profile)</label>
          <select id="reg-task-preset">
            <option value="0" selected>Theo Profile Mốc đã chọn (Mặc định)</option>
            <option value="10">Dừng ở NV #10 (Thần Mèo Karin)</option>
            <option value="12">Dừng ở NV #12 (Xin vào 1 Bang hội)</option>
            <option value="custom">Tự nhập số NV...</option>
          </select>
        </div>
        <div class="field">
          <label>Số NV chỉ định (0 = theo Profile)</label>
          <input type="number" id="reg-task-id" value="0" min="0" max="50" />
        </div>
        <div class="field">
          <label>⚡ Mục tiêu SM riêng (0 = theo Profile)</label>
          <input type="number" id="reg-power-id" value="0" min="0" step="10000" />
        </div>
        <div class="field">
          <label>Nhóm / Tag (tùy chọn)</label>
          <input type="text" id="reg-tag" placeholder="Vd: User-Lo1" />
        </div>
        <div class="field" style="grid-column:span 2;">
          <label>Chế độ chạy sau khi tạo slot</label>
          <select id="reg-start-mode">
            <option value="headless" selected>👻 Chạy ngay — Treo ngầm Rust IOCP (~50KB/acc, 0 cửa sổ)</option>
            <option value="visible">👁 Chạy ngay — Mở cửa sổ game (.NET 10)</option>
            <option value="profile">🎯 Chạy ngay — Theo cài đặt của Profile</option>
            <option value="none">⏸ Chỉ tạo slot, chưa chạy ngay</option>
          </select>
        </div>
        <div class="field" style="grid-column:span 2;">
          <label>Proxy (dán 1 dòng Sticky FlashProxy tự xoay session từng acc, hoặc nhiều dòng chia vòng tròn)</label>
          <select id="reg-prx" style="margin-bottom:6px;">${proxyOpts('auto')}</select>
          <textarea id="reg-custom-prx" rows="2" placeholder="Tùy chọn: host:port:user-session-xxxx:pass (1 dòng Sticky hoặc nhiều dòng proxy)"></textarea>
        </div>
      </div>
    `;

    window.MX.modal.open('⚡ Tự Tạo Hàng Loạt Acc User (-101)', body, [
      { label: 'Hủy', cls: 'btn-secondary', onClick: () => window.MX.modal.close() },
      {
        label: '⚡ Tạo & Bắt Đầu',
        cls: 'btn-primary',
        onClick: async () => {
          try {
            const count = Math.max(1, Math.min(500, parseInt(document.getElementById('reg-count').value, 10) || 1));
            const taskOv = Math.max(0, parseInt(document.getElementById('reg-task-id').value, 10) || 0);
            const powOv = Math.max(0, parseInt(document.getElementById('reg-power-id').value, 10) || 0);
            const customPrx = document.getElementById('reg-custom-prx').value.trim();
            const startMode = document.getElementById('reg-start-mode').value;
            const res = await window.MX.api.CreateAutoUserSlots({
              count,
              server_id: document.getElementById('reg-sv').value,
              profile_id: document.getElementById('reg-prof').value,
              target_task_override: taskOv,
              target_power_override: powOv,
              tag: document.getElementById('reg-tag').value.trim(),
              preferred_gender: parseInt(document.getElementById('reg-gender').value, 10),
              proxy_id: customPrx ? 'custom' : document.getElementById('reg-prx').value,
              custom_proxy: customPrx,
              start_mode: startMode,
            });
            window.MX.modal.close();
            window.MX.toast(`⚡ ${res.message || ('Đã tạo ' + res.created + ' slot User')}`, 'ok');
            await window.MX.refreshBootstrap();
          } catch (err) {
            window.MX.toast(String(err), 'err');
          }
        },
      },
    ]);

    const presetEl = document.getElementById('reg-task-preset');
    const taskInp = document.getElementById('reg-task-id');
    const prxSel = document.getElementById('reg-prx');
    const prxTxt = document.getElementById('reg-custom-prx');
    if (presetEl && taskInp) {
      presetEl.onchange = () => {
        if (presetEl.value !== 'custom') {
          taskInp.value = presetEl.value;
        } else {
          taskInp.focus();
        }
      };
      taskInp.oninput = () => {
        const v = String(taskInp.value || '0');
        presetEl.value = (v === '0' || v === '10' || v === '12') ? v : 'custom';
      };
    }
    if (prxTxt && prxSel) {
      prxTxt.oninput = () => {
        if (prxTxt.value.trim() !== '') prxSel.value = 'custom';
      };
    }
  }

  function openExportGuestUsersModal(selectedIds) {
    if (window.MX.privacy.isOn()) {
      window.MX.modal.open('⤓ Xuất User Chuẩn (Đang Che TK)',
        `<div class="card text-gold">🙈 Đang bật chế độ <b>Che TK</b> — tắt Che TK trước khi xuất danh sách User nhé.</div>`,
        [{ label: 'Đóng', cls: 'btn-primary', onClick: () => window.MX.modal.close() }]);
      return;
    }

    const ids = Array.isArray(selectedIds) ? selectedIds : [];
    const svAllOpts = `<option value="">Tất cả Server</option>` + serverOpts('');
    const body = `
      <div class="form-grid" style="margin-bottom:8px;">
        <div class="field">
          <label>Định dạng xuất chuẩn</label>
          <select id="exg-fmt">
            <option value="std_pipe" selected>Chuẩn tool khác: User||SV (vd: User16325...||sv7)</option>
            <option value="full_pipe">Đầy đủ: User||SV|TenNV|HanhTinh|NV|SM|TrangThai</option>
            <option value="user_only">Chỉ tên User (mỗi dòng 1 User...)</option>
            <option value="json">JSON chuẩn API (kèm login_type: 1, host, port)</option>
          </select>
        </div>
        <div class="field">
          <label>Lọc theo Server</label>
          <select id="exg-sv">${svAllOpts}</select>
        </div>
      </div>
      <div class="check-grid" style="margin-bottom:8px;">
        <label class="check-row"><input type="checkbox" id="exg-only-guest" checked /> 👤 Chỉ xuất acc User (-101)</label>
        <label class="check-row"><input type="checkbox" id="exg-only-done" /> ✓ Chỉ acc ĐÃ ĐẠT MỐC</label>
        ${ids.length > 0 ? `<label class="check-row"><input type="checkbox" id="exg-use-sel" checked /> Chỉ xuất ${ids.length} acc đang tick chọn</label>` : ''}
      </div>
      <div id="exg-meta" class="small-sub text-sky" style="margin-bottom:6px;">Bấm <b>Tạo Danh Sách</b> để xem trước, lưu ra <code>data/exports/</code> hoặc tải file.</div>
      <textarea id="exg-out" rows="9" readonly placeholder="Danh sách User chuẩn sẽ hiện ở đây..."></textarea>
    `;

    let lastResult = null;
    async function runExport(saveFile) {
      const useSelEl = document.getElementById('exg-use-sel');
      const req = {
        format: document.getElementById('exg-fmt').value,
        ids: (useSelEl && useSelEl.checked) ? ids : [],
        only_guest: document.getElementById('exg-only-guest').checked,
        only_done: document.getElementById('exg-only-done').checked,
        server_id: document.getElementById('exg-sv').value,
        save_file: Boolean(saveFile),
      };
      const res = await window.MX.api.ExportGuestUsers(req);
      lastResult = res;
      document.getElementById('exg-out').value = res.content || '';
      const metaEl = document.getElementById('exg-meta');
      if (metaEl) {
        metaEl.textContent = res.saved_path
          ? `✅ Đã xuất ${res.count} acc User và lưu tại: ${res.saved_path}`
          : `✅ Đã lọc ra ${res.count} acc User chuẩn (tự loại bỏ slot chờ reg & acc Chủ Bang).`;
      }
      return res;
    }

    window.MX.modal.open('⤓ Xuất Danh Sách Acc User Chuẩn', body, [
      {
        label: 'Tạo Danh Sách',
        cls: 'btn-secondary',
        onClick: async () => {
          try { await runExport(false); } catch (e) { window.MX.toast(String(e), 'err'); }
        },
      },
      {
        label: '💾 Lưu ra data/exports',
        cls: 'btn-sky',
        onClick: async () => {
          try {
            const r = await runExport(true);
            window.MX.toast(`💾 Đã lưu ${r.count} acc vào ${r.file_name}`, 'ok');
          } catch (e) { window.MX.toast(String(e), 'err'); }
        },
      },
      {
        label: '⬇ Tải File',
        cls: 'btn-success',
        onClick: async () => {
          try {
            const r = lastResult || await runExport(false);
            if (!r.content) { window.MX.toast('Không có acc nào để tải!', 'info'); return; }
            const blob = new Blob([r.content], { type: 'text/plain;charset=utf-8' });
            const url = URL.createObjectURL(blob);
            const a = document.createElement('a');
            a.href = url;
            a.download = r.file_name || 'nro_users.txt';
            document.body.appendChild(a);
            a.click();
            a.remove();
            setTimeout(() => URL.revokeObjectURL(url), 1000);
          } catch (e) { window.MX.toast(String(e), 'err'); }
        },
      },
      {
        label: '📋 Copy',
        cls: 'btn-primary',
        onClick: async () => {
          const out = document.getElementById('exg-out');
          const txt = (out && out.value) ? out.value.trim() : '';
          if (!txt) { window.MX.toast('Hãy bấm Tạo Danh Sách trước!', 'info'); return; }
          try {
            await navigator.clipboard.writeText(txt);
            window.MX.toast('📋 Đã copy danh sách User ra Clipboard!', 'ok');
          } catch (_) {
            out.focus(); out.select();
            document.execCommand('copy');
            window.MX.toast('📋 Đã copy danh sách User!', 'ok');
          }
        },
      },
    ]);
  }

  return { openCreateAutoUserModal, openExportGuestUsersModal };
})();
