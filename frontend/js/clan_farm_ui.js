// Bảng phân bãi Up chung riêng theo từng Bang (mỗi Bang chọn 1 Map + 1 Khu riêng).
// Dùng chung cho cả Tab 1 (Profile Theo Mốc) & Tab Win DT (dữ liệu hoàn toàn tách biệt qua opts.rowsGetter).
window.MX = window.MX || {};

window.MX.ClanFarmUI = (() => {
  const esc = (s) => (window.MX.esc ? window.MX.esc(s) : String(s ?? ''));

  function renderMapSelect(selectedId) {
    const id = typeof selectedId === 'number' && !Number.isNaN(selectedId) ? selectedId : -1;
    if (typeof window.MX.renderAllMapOptions === 'function') {
      return window.MX.renderAllMapOptions(id, '');
    }
    return `<option value="-1" ${id < 0 ? 'selected' : ''}>— Theo Map chung —</option>`;
  }

  function computeOnlineClanCounts(rows) {
    const map = new Map();
    for (const r of Array.isArray(rows) ? rows : []) {
      const rt = r && r.runtime;
      if (!rt || !rt.running || !rt.connected) continue;
      const cn = rt.clan_name ? String(rt.clan_name).trim() : '';
      if (!cn) continue;
      const key = cn.toLowerCase();
      const prev = map.get(key);
      if (prev) prev.count += 1;
      else map.set(key, { name: cn, count: 1 });
    }
    return map;
  }

  function renderRow(spot, onlineMap) {
    const cname = spot && spot.clan_name ? String(spot.clan_name) : '';
    const mid = spot && typeof spot.map_id === 'number' ? spot.map_id : -1;
    const zid = spot && typeof spot.zone_id === 'number' ? spot.zone_id : -1;
    const isSlotTag = cname.startsWith('#');
    const info = onlineMap && !isSlotTag ? onlineMap.get(cname.toLowerCase()) : null;
    const onlineBadge = isSlotTag
      ? `<span class="badge b-tag" title="Slot thứ tự Bang">#Thứ tự</span>`
      : (info && info.count > 0
          ? `<span class="badge b-farm" title="${info.count} acc đang online trong Bang này">🟢 ${info.count} onl</span>`
          : `<span class="badge b-idle" title="Hiện không có acc nào online trong Bang này">0 onl</span>`);
    return `
      <tr class="cf-row">
        <td style="padding:4px 6px;">
          <input type="text" class="cf-name" value="${esc(cname)}" placeholder="Tên Bang hoặc #1, #2..." style="width:100%;min-width:110px;" />
        </td>
        <td style="padding:4px 6px;width:82px;text-align:center;white-space:nowrap;">${onlineBadge}</td>
        <td style="padding:4px 6px;">
          <select class="cf-map" style="width:100%;min-width:185px;">${renderMapSelect(mid)}</select>
        </td>
        <td style="padding:4px 6px;width:90px;">
          <input type="number" class="cf-zone" value="${zid}" min="-1" max="99" style="width:100%;" title="-1 = tự tách khu riêng" />
        </td>
        <td style="padding:4px 4px;width:36px;text-align:center;">
          <button type="button" class="btn btn-danger-ghost btn-sm cf-del" title="Xóa dòng">✕</button>
        </td>
      </tr>
    `;
  }

  function renderSection(p, opts) {
    const cfg = opts || {};
    const px = cfg.prefix || 'p';
    const rows = typeof cfg.rowsGetter === 'function'
      ? cfg.rowsGetter()
      : ((window.MX.state && Array.isArray(window.MX.state.rows)) ? window.MX.state.rows : []);
    const onlineMap = computeOnlineClanCounts(rows);
    const spots = Array.isArray(p.clan_farm_spots) ? p.clan_farm_spots : [];
    const byClan = p.group_by_clan !== false;
    return `
      <div id="${px}-clan-farm-box" class="cf-box" style="margin-top:8px;padding:8px 10px;border:1px solid var(--border);border-radius:8px;background:rgba(255,255,255,0.02);">
        <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap;">
          <label class="check-row" style="margin:0;">
            <input type="checkbox" id="${px}-groupbyclan" ${byClan ? 'checked' : ''} />
            🏰 <b>Tách Up chung &amp; Vệ tinh riêng theo từng Bang</b> (Bang A khu A · Bang B khu B, tự né đụng khu khi nhiều bang)
          </label>
          <div style="display:flex;gap:6px;">
            <button type="button" class="btn btn-sky btn-sm cf-detect" title="Chỉ lấy các Bang thực sự đang có acc online &amp; tự xóa Bang 0 acc online">📡 Lấy Bang đang chạy</button>
            <button type="button" class="btn btn-secondary btn-sm cf-add">+ Thêm Bang</button>
          </div>
        </div>
        <div style="font-size:11px;color:var(--text-dim);margin-top:4px;">
          Gán riêng Map + Khu cho từng Bang (nhập <b>tên Bang</b> thật hoặc <b>#1, #2, #3</b> theo thứ tự Bang; Khu = <code>-1</code> để tự chia khu không trùng bang khác). Bấm <b>📡 Lấy Bang đang chạy</b> sẽ tự lọc đúng Bang có acc đang online và dọn sạch Bang cũ đã tắt.
        </div>
        <div style="overflow-x:auto;margin-top:6px;">
          <table style="width:100%;border-collapse:collapse;font-size:12px;">
            <thead>
              <tr style="text-align:left;color:var(--text-dim);border-bottom:1px solid var(--border);">
                <th style="padding:4px 6px;">Tên Bang / #Thứ tự</th>
                <th style="padding:4px 6px;text-align:center;">Online</th>
                <th style="padding:4px 6px;">Map Up riêng (-1 = theo cài đặt chung)</th>
                <th style="padding:4px 6px;">Khu riêng</th>
                <th style="padding:4px 4px;text-align:center;">Xóa</th>
              </tr>
            </thead>
            <tbody class="cf-tbody">
              ${spots.map((s) => renderRow(s, onlineMap)).join('')}
            </tbody>
          </table>
        </div>
      </div>
    `;
  }

  function bindEvents(root, opts) {
    if (!root) return;
    const cfg = opts || {};
    const tbody = root.querySelector('.cf-tbody');
    const addBtn = root.querySelector('.cf-add');
    const detBtn = root.querySelector('.cf-detect');
    const getRows = typeof cfg.rowsGetter === 'function'
      ? cfg.rowsGetter
      : () => ((window.MX.state && Array.isArray(window.MX.state.rows)) ? window.MX.state.rows : []);

    const wireDeletes = () => {
      root.querySelectorAll('.cf-del').forEach((btn) => {
        btn.onclick = () => btn.closest('tr')?.remove();
      });
    };
    wireDeletes();

    if (addBtn && tbody) {
      addBtn.onclick = () => {
        const nextIdx = tbody.querySelectorAll('tr.cf-row').length + 1;
        tbody.insertAdjacentHTML('beforeend', renderRow({ clan_name: `#${nextIdx}`, map_id: -1, zone_id: -1 }, null));
        wireDeletes();
      };
    }

    if (detBtn && tbody) {
      detBtn.onclick = () => {
        const rows = getRows();
        const onlineMap = computeOnlineClanCounts(rows);
        const curSpots = readSpots(root);
        const oldByKey = new Map();
        const manualSlots = [];
        let pruned = 0;

        for (const sp of curSpots) {
          if (sp.clan_name.startsWith('#')) {
            manualSlots.push(sp);
            continue;
          }
          const key = sp.clan_name.toLowerCase();
          if (onlineMap.has(key)) {
            oldByKey.set(key, sp);
          } else {
            pruned += 1;
          }
        }

        const baseZone = parseInt(document.getElementById(cfg.zoneInputId || 'p-farmzone')?.value || '-1', 10);
        const baseMap = parseInt(document.getElementById(cfg.mapInputId || 'p-farmmap-id')?.value || '-1', 10);
        const nextSpots = [];
        let added = 0;
        let idx = 0;

        for (const [key, info] of onlineMap.entries()) {
          const prev = oldByKey.get(key);
          if (prev) {
            nextSpots.push({ clan_name: info.name, map_id: prev.map_id, zone_id: prev.zone_id });
          } else {
            const z = !Number.isNaN(baseZone) && baseZone >= 0 ? (baseZone + idx) % 15 : -1;
            nextSpots.push({ clan_name: info.name, map_id: Number.isNaN(baseMap) ? -1 : baseMap, zone_id: z });
            added += 1;
          }
          idx += 1;
        }
        for (const ms of manualSlots) {
          nextSpots.push(ms);
        }

        tbody.innerHTML = nextSpots.map((s) => renderRow(s, onlineMap)).join('');
        wireDeletes();

        if (window.MX.toast) {
          if (onlineMap.size === 0 && pruned === 0) {
            window.MX.toast('Chưa có Bang nào đang online.', 'info');
          } else if (onlineMap.size === 0 && pruned > 0) {
            window.MX.toast(`Đã dọn ${pruned} Bang 0 acc online — hiện chưa có Bang nào chạy.`, 'ok');
          } else {
            const pruneTxt = pruned > 0 ? `, dọn ${pruned} Bang cũ đã tắt` : '';
            window.MX.toast(`📡 Đã cập nhật ${onlineMap.size} Bang đang online (thêm ${added}${pruneTxt})!`, 'ok');
          }
        }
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
