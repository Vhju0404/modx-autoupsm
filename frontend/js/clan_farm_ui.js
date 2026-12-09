// Bảng phân bãi Up chung riêng theo từng Bang (mỗi Bang chọn 1 Map + 1 Khu riêng).
window.MX = window.MX || {};

window.MX.ClanFarmUI = (() => {
  const esc = (s) => (window.MX.esc ? window.MX.esc(s) : String(s ?? ''));

  function renderMapSelect(selectedId) {
    const id = typeof selectedId === 'number' && !Number.isNaN(selectedId) ? selectedId : -1;
    if (typeof window.MX.renderAllMapOptions === 'function') {
      return window.MX.renderAllMapOptions(id, '');
    }
    return `<option value="-1" ${id < 0 ? 'selected' : ''}>— Theo Map chung Profile —</option>`;
  }

  function renderRow(spot) {
    const cname = spot && spot.clan_name ? String(spot.clan_name) : '';
    const mid = spot && typeof spot.map_id === 'number' ? spot.map_id : -1;
    const zid = spot && typeof spot.zone_id === 'number' ? spot.zone_id : -1;
    return `
      <tr class="cf-row">
        <td style="padding:4px 6px;">
          <input type="text" class="cf-name" value="${esc(cname)}" placeholder="Tên Bang hoặc #1, #2..." style="width:100%;min-width:110px;" />
        </td>
        <td style="padding:4px 6px;">
          <select class="cf-map" style="width:100%;min-width:190px;">${renderMapSelect(mid)}</select>
        </td>
        <td style="padding:4px 6px;width:96px;">
          <input type="number" class="cf-zone" value="${zid}" min="-1" max="99" style="width:100%;" title="-1 = tự tách khu riêng" />
        </td>
        <td style="padding:4px 4px;width:36px;text-align:center;">
          <button type="button" class="btn btn-danger-ghost btn-sm cf-del" title="Xóa dòng">✕</button>
        </td>
      </tr>
    `;
  }

  function renderSection(p) {
    const spots = Array.isArray(p.clan_farm_spots) ? p.clan_farm_spots : [];
    const byClan = p.group_by_clan !== false;
    return `
      <div id="p-clan-farm-box" style="margin-top:8px;padding:8px 10px;border:1px solid var(--border);border-radius:8px;background:rgba(255,255,255,0.02);">
        <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap;">
          <label class="check-row" style="margin:0;">
            <input type="checkbox" id="p-groupbyclan" ${byClan ? 'checked' : ''} />
            🏰 <b>Tách Up chung &amp; Vệ tinh riêng theo từng Bang</b> (Bang A khu A · Bang B khu B, tự né đụng khu khi nhiều bang)
          </label>
          <div style="display:flex;gap:6px;">
            <button type="button" class="btn btn-sm" id="btn-cf-detect" title="Quét tự động tên các Bang từ dàn acc đang chạy">📡 Lấy Bang đang chạy</button>
            <button type="button" class="btn btn-sm" id="btn-cf-add">+ Thêm Bang</button>
          </div>
        </div>
        <div style="font-size:11px;color:var(--muted);margin-top:4px;">
          Gán riêng Map + Khu cho từng Bang (nhập <b>tên Bang</b> thật hoặc <b>#1, #2, #3</b> theo thứ tự Bang; Khu = <code>-1</code> để tự chia khu không trùng bang khác).
        </div>
        <div style="overflow-x:auto;margin-top:6px;">
          <table style="width:100%;border-collapse:collapse;font-size:12px;">
            <thead>
              <tr style="text-align:left;color:var(--muted);border-bottom:1px solid var(--border);">
                <th style="padding:4px 6px;">Tên Bang / #Thứ tự</th>
                <th style="padding:4px 6px;">Map Up riêng (-1 = theo Profile)</th>
                <th style="padding:4px 6px;">Khu riêng</th>
                <th style="padding:4px 4px;text-align:center;">Xóa</th>
              </tr>
            </thead>
            <tbody id="p-cf-tbody">
              ${spots.map(renderRow).join('')}
            </tbody>
          </table>
        </div>
      </div>
    `;
  }

  function bindEvents(root) {
    if (!root) return;
    const tbody = root.querySelector('#p-cf-tbody');
    const addBtn = root.querySelector('#btn-cf-add');
    const detBtn = root.querySelector('#btn-cf-detect');

    const wireDeletes = () => {
      root.querySelectorAll('.cf-del').forEach((btn) => {
        btn.onclick = () => btn.closest('tr')?.remove();
      });
    };
    wireDeletes();

    if (addBtn && tbody) {
      addBtn.onclick = () => {
        const nextIdx = tbody.querySelectorAll('tr.cf-row').length + 1;
        tbody.insertAdjacentHTML('beforeend', renderRow({ clan_name: `#${nextIdx}`, map_id: -1, zone_id: -1 }));
        wireDeletes();
      };
    }
    if (detBtn && tbody) {
      detBtn.onclick = () => {
        const rows = (window.MX.state && Array.isArray(window.MX.state.rows)) ? window.MX.state.rows : [];
        const existing = new Set(readSpots(root).map((s) => s.clan_name.toLowerCase()));
        const found = [];
        for (const r of rows) {
          const cn = r && r.runtime && r.runtime.clan_name ? String(r.runtime.clan_name).trim() : '';
          if (cn && !existing.has(cn.toLowerCase())) {
            existing.add(cn.toLowerCase());
            found.push(cn);
          }
        }
        if (found.length === 0) {
          if (window.MX.toast) window.MX.toast('Không thấy Bang mới nào đang chạy (hoặc đã có trong bảng).', 'info');
          return;
        }
        const baseZone = parseInt(document.getElementById('p-farmzone')?.value || '-1', 10);
        const baseMap = parseInt(document.getElementById('p-farmmap-id')?.value || '-1', 10);
        found.forEach((cn, i) => {
          const z = !Number.isNaN(baseZone) && baseZone >= 0 ? (baseZone + i) % 15 : -1;
          tbody.insertAdjacentHTML('beforeend', renderRow({ clan_name: cn, map_id: Number.isNaN(baseMap) ? -1 : baseMap, zone_id: z }));
        });
        wireDeletes();
        if (window.MX.toast) window.MX.toast(`Đã thêm ${found.length} Bang đang chạy vào bảng bãi riêng!`, 'ok');
      };
    }
  }

  function readSpots(root) {
    if (!root) return [];
    const out = [];
    root.querySelectorAll('tr.cf-row').forEach((tr) => {
      const name = (tr.querySelector('.cf-name')?.value || '').trim();
      if (!name) return;
      const mid = parseInt(tr.querySelector('.cf-map')?.value ?? '-1', 10);
      const zid = parseInt(tr.querySelector('.cf-zone')?.value ?? '-1', 10);
      out.push({
        clan_name: name,
        map_id: Number.isNaN(mid) ? -1 : mid,
        zone_id: Number.isNaN(zid) ? -1 : zid,
      });
    });
    return out;
  }

  return { renderSection, bindEvents, readSpots };
})();
