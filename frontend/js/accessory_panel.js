// Global Deduplicated Accessory Picker + Trash Preset Helper (SSOT across Tab 1 & Win DT Stations 1–5)
// Mirrors backend `AccessoryPanelSnapshot` & `POST /api/SaveAccessoryConfig`.
window.MX = window.MX || {};

window.MX.AccessoryPanel = (function () {
  // 33 core trash items + Hộp quà Cađíc (1755, 1756)
  const PRESET_TRASH_IDS = [
    1, 4, 7, 10, 12, 18, 19, 20, 22, 25, 28, 31, 41, 42, 43, 44, 45, 46, 47, 48, 57, 58,
    211, 212, 220, 221, 222, 223, 224, 225, 226, 931, 1460, 1755, 1756,
  ];

  let activeCategory = 'ALL';
  let lastRenderSig = '';
  let pointerHoldUntil = 0;

  function getSnap() {
    const s = (window.MX.state && window.MX.state.accessories) || {};
    return {
      enabled: Boolean(s.enabled),
      selected_ids: Array.isArray(s.selected_ids) ? s.selected_ids.slice() : [],
      online_accounts: Number(s.online_accounts || 0),
      items: Array.isArray(s.items) ? s.items : [],
    };
  }

  function mergeTrashPresetIntoInput(inputId) {
    const el = document.getElementById(inputId);
    if (!el || el.disabled) return;
    const existing = String(el.value || '')
      .split(/[\s,;]+/)
      .map((x) => parseInt(x.trim(), 10))
      .filter((n) => !Number.isNaN(n) && n > 0);
    const merged = Array.from(new Set([...existing, ...PRESET_TRASH_IDS])).sort((a, b) => a - b);
    el.value = merged.join(', ');
    el.dispatchEvent(new Event('input', { bubbles: true }));
    if (window.MX.toast) window.MX.toast(`Đã nạp ${PRESET_TRASH_IDS.length} ID rác chuẩn (+Hộp Cađíc 1755) · Bấm Lưu để áp dụng`, 'ok');
  }

  function computeSig(snap) {
    const listSig = snap.items
      .map((x) => `${x.template_id}:${x.selected ? 1 : 0}:${x.owner_count}:${x.equipped_count}:${x.has_expiry ? 1 : 0}:${x.name}`)
      .join('|');
    return `${snap.enabled ? 1 : 0}#${snap.online_accounts}#${activeCategory}#${snap.selected_ids.join(',')}#${listSig}`;
  }

  async function saveConfig(enabled, selectedIds) {
    const clean = Array.from(new Set(selectedIds.map((x) => parseInt(x, 10)).filter((n) => !Number.isNaN(n) && n > 0)));
    try {
      const next = await window.MX.api.SaveAccessoryConfig({ enabled: Boolean(enabled), selected_ids: clean });
      if (next && window.MX.state) {
        window.MX.state.accessories = next;
      }
      lastRenderSig = '';
      renderAllHosts(true);
      if (window.MX.toast) {
        window.MX.toast(
          enabled
            ? `✨ Đã lưu Tự mặc ${clean.length} phụ kiện — áp dụng live cho mọi acc trong QLTK`
            : 'Đã tắt Tự mặc phụ kiện',
          'ok'
        );
      }
    } catch (e) {
      if (window.MX.toast) window.MX.toast('Lỗi lưu phụ kiện: ' + e.message, 'err');
    }
  }

  function buildInnerHtml(snap) {
    const esc = window.MX.esc;
    const cats = ['ALL', ...Array.from(new Set(snap.items.map((x) => x.category || 'Phụ kiện')))];
    if (!cats.includes(activeCategory)) activeCategory = 'ALL';
    const filtered = activeCategory === 'ALL'
      ? snap.items
      : snap.items.filter((x) => (x.category || 'Phụ kiện') === activeCategory);

    const catPills = cats.length > 2
      ? `<div style="display:flex;gap:6px;flex-wrap:wrap;margin:8px 0;">
          ${cats.map((c) => {
            const cnt = c === 'ALL' ? snap.items.length : snap.items.filter((x) => (x.category || 'Phụ kiện') === c).length;
            const act = activeCategory === c;
            return `<button type="button" class="btn btn-xs ${act ? 'btn-primary' : 'btn-secondary'} acc-cat-btn" data-cat="${esc(c)}">${c === 'ALL' ? 'Tất cả' : esc(c)} (${cnt})</button>`;
          }).join('')}
        </div>`
      : '';

    const gridHtml = filtered.length > 0
      ? `<div style="display:grid;grid-template-columns:repeat(auto-fill,minmax(230px,1fr));gap:8px;margin-top:6px;">
          ${filtered.map((it) => {
            const sel = Boolean(it.selected);
            const expBadge = it.has_expiry
              ? '<span class="badge" style="font-size:10px;padding:1px 5px;background:rgba(245,158,11,0.16);color:#fcd34d;border:1px solid rgba(245,158,11,0.35);">HSD</span>'
              : '<span class="badge" style="font-size:10px;padding:1px 5px;background:rgba(16,185,129,0.16);color:#6ee7b7;border:1px solid rgba(16,185,129,0.35);">Vĩnh viễn</span>';
            const ownerTxt = it.owner_count > 0
              ? `${it.owner_count} acc có${it.equipped_count > 0 ? ` · ${it.equipped_count} đang mặc` : ''}`
              : 'Đã ghim (chờ acc online)';
            return `
              <label class="acc-tile" style="display:flex;align-items:flex-start;gap:8px;padding:8px 10px;border-radius:8px;cursor:pointer;border:1px solid ${sel ? 'rgba(56,189,248,0.65)' : 'var(--border)'};background:${sel ? 'rgba(56,189,248,0.10)' : 'rgba(15,23,42,0.45)'};">
                <input type="checkbox" class="acc-item-chk" data-tid="${it.template_id}" ${sel ? 'checked' : ''} style="margin-top:3px;flex-shrink:0;" />
                <div style="min-width:0;flex:1;">
                  <div style="font-weight:600;font-size:12.5px;color:var(--text);white-space:nowrap;overflow:hidden;text-overflow:ellipsis;" title="${esc(it.name)} (#${it.template_id})">${esc(it.name || ('Phụ kiện #' + it.template_id))}</div>
                  <div style="display:flex;align-items:center;gap:5px;flex-wrap:wrap;margin-top:3px;font-size:11px;color:var(--text-dim);">
                    <code>#${it.template_id}</code>
                    <span class="badge" style="font-size:10px;padding:1px 5px;">${esc(it.category || 'Phụ kiện')}</span>
                    ${expBadge}
                  </div>
                  <div style="font-size:10.5px;color:var(--text-dim);margin-top:2px;">${esc(ownerTxt)}</div>
                </div>
              </label>`;
          }).join('')}
        </div>`
      : `<div class="small-sub" style="padding:10px;border:1px dashed var(--border);border-radius:8px;margin-top:6px;">
          💡 Bật 1 hoặc nhiều tài khoản lên → toàn bộ phụ kiện đang mặc &amp; trong túi (Cải trang, Đeo lưng, Ván bay, Pet, Danh hiệu, Bóng mờ) sẽ <b>tự hiện ra tại đây (trùng nhau tự gộp thành 1 ô)</b>. Tích ô nào là mọi acc trong QLTK có phụ kiện đó sẽ tự mặc!
        </div>`;

    return `
      <div class="card" style="border-color:rgba(56,189,248,0.35);">
        <div class="card-title" style="flex-wrap:wrap;gap:8px;">
          <span>✨ Tự Mặc Phụ Kiện (Áp Dụng Chung Mọi Tài Khoản Trong QLTK)</span>
          <span class="badge ${snap.enabled && snap.selected_ids.length > 0 ? 'b-done' : ''}" style="font-size:11px;">
            ${snap.enabled ? 'ĐANG BẬT' : 'ĐANG TẮT'} · Đã chọn ${snap.selected_ids.length} · Thấy ${snap.items.length} loại (${snap.online_accounts} acc online)
          </span>
        </div>
        <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap;">
          <label class="check-row" style="margin:0;">
            <input type="checkbox" class="acc-enable-chk" ${snap.enabled ? 'checked' : ''} />
            <b>Bật Tự Mặc Phụ Kiện đã tích</b> <span class="small-sub">(trùng tên/ID tự gom đúng 1 ô · acc nào trong QLTK có là tự mặc, không tự mở hộp quà!)</span>
          </label>
          <div style="display:flex;gap:6px;flex-wrap:wrap;">
            <button type="button" class="btn btn-xs btn-secondary acc-btn-all" ${snap.items.length === 0 ? 'disabled' : ''}>☑ Tích tất cả đang thấy</button>
            <button type="button" class="btn btn-xs btn-secondary acc-btn-clear" ${snap.selected_ids.length === 0 ? 'disabled' : ''}>✖ Bỏ chọn hết</button>
          </div>
        </div>
        ${catPills}
        ${gridHtml}
        <div style="display:flex;gap:6px;align-items:center;flex-wrap:wrap;margin-top:10px;padding-top:8px;border-top:1px dashed var(--border);">
          <input type="text" class="acc-manual-ids" placeholder="Thêm nhanh ID phụ kiện (vd: 2099, 1988, 2060, 1945)..." style="flex:1;min-width:220px;" />
          <button type="button" class="btn btn-xs btn-primary acc-btn-add">➕ Thêm &amp; Tích</button>
        </div>
      </div>`;
  }

  function bindHostDelegation(host) {
    if (host.dataset.accBound === '1') return;
    host.dataset.accBound = '1';
    host.addEventListener('pointerdown', () => { pointerHoldUntil = Date.now() + 900; });

    host.addEventListener('change', (e) => {
      const snap = getSnap();
      if (e.target.classList.contains('acc-enable-chk')) {
        saveConfig(e.target.checked, snap.selected_ids);
        return;
      }
      if (e.target.classList.contains('acc-item-chk')) {
        const tid = parseInt(e.target.dataset.tid, 10);
        if (Number.isNaN(tid) || tid <= 0) return;
        const set = new Set(snap.selected_ids);
        if (e.target.checked) set.add(tid); else set.delete(tid);
        // Auto-enable when user checks first accessory tile so it works in 1 click!
        const nextEnabled = e.target.checked ? true : snap.enabled;
        saveConfig(nextEnabled, Array.from(set));
      }
    });

    host.addEventListener('click', (e) => {
      const catBtn = e.target.closest('.acc-cat-btn');
      if (catBtn) {
        activeCategory = catBtn.dataset.cat || 'ALL';
        lastRenderSig = '';
        renderAllHosts(true);
        return;
      }
      const snap = getSnap();
      if (e.target.closest('.acc-btn-all')) {
        const allIds = Array.from(new Set([...snap.selected_ids, ...snap.items.map((x) => x.template_id)]));
        saveConfig(true, allIds);
        return;
      }
      if (e.target.closest('.acc-btn-clear')) {
        saveConfig(snap.enabled, []);
        return;
      }
      if (e.target.closest('.acc-btn-add')) {
        const inp = host.querySelector('.acc-manual-ids');
        const raw = String(inp ? inp.value : '');
        const ids = raw.split(/[\s,;]+/).map((x) => parseInt(x.trim(), 10)).filter((n) => !Number.isNaN(n) && n > 0);
        if (ids.length === 0) {
          if (window.MX.toast) window.MX.toast('Nhập ít nhất 1 ID phụ kiện hợp lệ', 'err');
          return;
        }
        if (inp) inp.value = '';
        saveConfig(true, Array.from(new Set([...snap.selected_ids, ...ids])));
      }
    });
  }

  function renderAllHosts(force = false) {
    const hosts = document.querySelectorAll('.acc-picker-host');
    if (hosts.length === 0) return;
    const snap = getSnap();
    const sig = computeSig(snap);
    if (!force && sig === lastRenderSig) return;
    if (!force && Date.now() < pointerHoldUntil) return;
    // Never wipe a manual input while the user is typing inside it
    const ae = document.activeElement;
    if (!force && ae && ae.classList && ae.classList.contains('acc-manual-ids')) return;

    lastRenderSig = sig;
    const html = buildInnerHtml(snap);
    hosts.forEach((h) => {
      bindHostDelegation(h);
      h.innerHTML = html;
    });
  }

  function renderHostHtml(hostKey) {
    return `<div class="acc-picker-host" data-acc-host="${window.MX.esc(hostKey)}"></div>`;
  }

  function renderPresetDropBtn(targetInputId, disabled = false) {
    return `<button type="button" class="btn btn-xs btn-secondary btn-preset-trash" data-trash-target="${window.MX.esc(targetInputId)}" ${disabled ? 'disabled' : ''} style="margin-left:6px;">⚡ Nạp bộ ID rác chuẩn (+Hộp Cađíc 1755)</button>`;
  }

  // Global delegation for preset trash buttons across all config panes
  document.addEventListener('click', (e) => {
    const btn = e.target.closest('.btn-preset-trash');
    if (!btn || btn.disabled) return;
    const tid = btn.dataset.trashTarget;
    if (tid) mergeTrashPresetIntoInput(tid);
  });

  return {
    PRESET_TRASH_IDS,
    renderHostHtml,
    renderPresetDropBtn,
    syncLive: () => renderAllHosts(false),
    mount: () => renderAllHosts(true),
  };
})();
