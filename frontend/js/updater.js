// Kiểm tra & khởi chạy update.exe từ Web QLTK (giữ nguyên 100% data & reg_backup)
(function () {
  window.MX = window.MX || {};

  function renderUpdateBar(info) {
    const bar = document.getElementById('update-notify-bar');
    if (!bar) return;
    if (!info || !info.has_update) {
      bar.classList.add('hidden');
      return;
    }
    const esc = window.MX.esc;
    const sz = info.size_mb ? ` · ${esc(info.size_mb)}` : '';
    bar.innerHTML = `
      <span>🚀 Đã có bản mới <b>${esc(info.latest_tag)}</b> (đang dùng ${esc(info.current_version)}${sz}) — Cập nhật giữ nguyên 100% <code>data/</code> tài khoản!</span>
      <div class="upd-bar-actions">
        <button type="button" class="btn btn-xs btn-primary" id="btn-bar-run-update">⬆ Cập nhật ngay</button>
        <button type="button" class="btn btn-xs btn-secondary" id="btn-bar-hide-update">Để sau</button>
      </div>
    `;
    bar.classList.remove('hidden');
    const runBtn = document.getElementById('btn-bar-run-update');
    if (runBtn) runBtn.onclick = () => openUpdateModal(info);
    const hideBtn = document.getElementById('btn-bar-hide-update');
    if (hideBtn) hideBtn.onclick = () => bar.classList.add('hidden');
  }

  function openUpdateModal(info) {
    const esc = window.MX.esc;
    const hasUpd = Boolean(info && info.has_update);
    const canAuto = Boolean(info && info.has_updater_exe);
    const noteHtml = info && info.notes
      ? `<div class="small-sub" style="margin-top:8px;line-height:1.5;color:#cbd5e1;">${esc(info.notes)}</div>`
      : '';
    const html = `
      <div style="display:flex;flex-direction:column;gap:8px;">
        <div style="display:flex;gap:8px;flex-wrap:wrap;align-items:center;">
          <span class="badge b-tag">Bản hiện tại: ${esc((info && info.current_version) || 'v3.2.3')}</span>
          <span class="badge ${hasUpd ? 'b-farm' : 'b-ok'}">Mới nhất: ${esc((info && info.latest_tag) || 'v3.2.3')}${info && info.size_mb ? ' · ' + esc(info.size_mb) : ''}</span>
        </div>
        ${noteHtml}
        <div class="small-sub" style="margin-top:4px;color:#86efac;">
          ✓ Trình <code>update.exe</code> sẽ tự đóng tab, tải bản mới, giải nén đè EXE và giữ nguyên 100% thư mục <code>data/</code> + <code>reg_backup/</code>.
        </div>
        ${!canAuto ? '<div class="small-sub" style="color:#fca5a5;">⚠ Không tìm thấy <code>update.exe</code> trong thư mục tool — hãy tải gói đầy đủ từ <b>antibug.online</b>.</div>' : ''}
      </div>
    `;
    const btns = [];
    if (canAuto) {
      btns.push({
        label: hasUpd ? `⬆ Cập nhật lên ${info.latest_tag}` : '↻ Cài lại bản mới nhất',
        cls: 'btn-primary',
        onClick: async () => {
          try {
            window.MX.toast('Đang đóng tab & khởi chạy update.exe...', 'info');
            await window.MX.api.LaunchUpdater(info.download_url || '', info.latest_tag || '');
            window.MX.modal.close();
            setTimeout(() => window.close(), 350);
          } catch (err) {
            window.MX.toast('Lỗi khởi chạy update.exe: ' + String(err), 'err');
          }
        },
      });
    }
    btns.push({ label: 'Đóng', cls: 'btn-secondary', onClick: () => window.MX.modal.close() });
    window.MX.modal.open('⬆ Cập Nhật Tự Động (update.exe)', html, btns);
  }

  async function runCheck(manual) {
    const btn = document.getElementById('btn-check-update');
    if (manual && btn) btn.disabled = true;
    try {
      const info = await window.MX.api.CheckForUpdate(Boolean(manual));
      if (info && info.error) {
        if (manual) window.MX.toast('Không kiểm tra được bản mới: ' + info.error, 'err');
        return;
      }
      renderUpdateBar(info);
      if (manual) {
        if (info && info.has_update) {
          openUpdateModal(info);
        } else {
          window.MX.toast(`✅ Đang dùng bản mới nhất (${(info && info.current_version) || 'v3.2.3'})!`, 'ok');
        }
      }
    } catch (err) {
      if (manual) window.MX.toast('Lỗi kiểm tra cập nhật: ' + String(err), 'err');
    } finally {
      if (manual && btn) btn.disabled = false;
    }
  }

  document.addEventListener('DOMContentLoaded', () => {
    const btn = document.getElementById('btn-check-update');
    if (btn) btn.onclick = () => runCheck(true);
    setTimeout(() => runCheck(false), 1800);
  });
})();
