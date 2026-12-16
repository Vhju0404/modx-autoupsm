// Profile UI Card: Lọc đồ SKH, Số sao tối thiểu, Xử lý khi Rương đầy, Nhặt đồ & Bán đồ ID tùy chọn.
window.MX = window.MX || {};

window.MX.ProfileLootUI = (() => {
  const esc = (s) => String(s == null ? '' : s)
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');

  const SKH_SETS = [
    'Songoku',
    'Kirin',
    'Thiên Xin Hăng',
    'Thần Vũ Trụ Kaio',
    'Ốc Tiêu',
    'Pikkoro Daimao',
    'Picolo',
    'Nail Chiến Binh Namếc',
    'Kakarot',
    'Cadic M',
    'Cadic',
    'Nappa',
    'Gohan',
    'Thần Hủy Diệt Champa',
    'Thần Hủy Diệt Beerus',
  ];

  function renderSection(p) {
    const keepAll = p.keep_all_skh !== false;
    const selectedSets = new Set(Array.isArray(p.keep_skh_sets) && p.keep_skh_sets.length ? p.keep_skh_sets : SKH_SETS);
    const minStars = typeof p.min_keep_stars === 'number' ? p.min_keep_stars : 3;
    const onBoxFull = p.on_box_full || 'keep_farming';
    const pickAll = Boolean(p.pick_all);
    const pickIds = Array.isArray(p.pick_item_ids) ? p.pick_item_ids : [73, 74, 77, 78, 85, 190, 861];
    const sellIds = Array.isArray(p.sell_item_ids) ? p.sell_item_ids : [];

    return `
      <div style="margin-top:10px;padding-top:8px;border-top:1px dashed var(--border);">
        <div class="small-sub" style="margin-bottom:6px;color:var(--gold);"><b>💎 Lọc SKH · Đồ Sao · Rương Nhà · Nhặt / Bán Theo ID</b></div>
        <div class="form-grid">
          <div class="field">
            <label>Giữ đồ từ N sao trở lên (0 = bỏ đồ sao thường)</label>
            <input type="number" id="p-minstars" value="${minStars}" min="0" max="7" />
          </div>
          <div class="field">
            <label>Khi Rương nhà đã đầy</label>
            <select id="p-onboxfull">
              <option value="keep_farming" ${onBoxFull === 'keep_farming' ? 'selected' : ''}>⚔ Tiếp tục cày bình thường</option>
              <option value="mark_done_rotate" ${onBoxFull === 'mark_done_rotate' ? 'selected' : ''}>✓ Đánh dấu Xong → Đóng tab &amp; xoay acc khác</option>
              <option value="stop_at_home" ${onBoxFull === 'stop_at_home' ? 'selected' : ''}>🏠 Đứng nghỉ tại nhà chờ dọn rương</option>
            </select>
          </div>
          <div class="field" style="grid-column:span 2;">
            <label class="check-row"><input type="checkbox" id="p-keepallskh" ${keepAll ? 'checked' : ''} /> ✨ <b>Giữ tất cả Set Kích Hoạt (SKH)</b> (tắt nếu chỉ muốn chọn giữ vài bộ SKH riêng)</label>
            <div id="p-skhsets-wrap" class="check-grid" style="margin-top:6px;${keepAll ? 'opacity:0.55;' : ''}">
              ${SKH_SETS.map((name) => `
                <label class="check-row"><input type="checkbox" class="chk-skhset" value="${esc(name)}" ${selectedSets.has(name) ? 'checked' : ''} /> ${esc(name)}</label>
              `).join('')}
            </div>
          </div>
          <div class="field" style="grid-column:span 2;">
            <label class="check-row"><input type="checkbox" id="p-pickall" ${pickAll ? 'checked' : ''} /> 🧲 <b>Nhặt mọi vật phẩm rơi</b> (tắt = chỉ nhặt đồ SKH/Sao + các ID bên dưới)</label>
          </div>
          <div class="field">
            <label>ID vật phẩm luôn nhặt (ngăn cách dấu phẩy)</label>
            <input type="text" id="p-pickids" value="${esc(pickIds.join(', '))}" placeholder="73, 74, 77, 78, 85, 190, 861" />
          </div>
          <div class="field">
            <label>ID vật phẩm bán thêm ở NPC Cửa hàng</label>
            <input type="text" id="p-sellids" value="${esc(sellIds.join(', '))}" placeholder="Vd: 12, 13, 200" />
          </div>
        </div>
      </div>
    `;
  }

  function bindEvents() {
    const chk = document.getElementById('p-keepallskh');
    const wrap = document.getElementById('p-skhsets-wrap');
    if (chk && wrap) {
      chk.onchange = () => {
        wrap.style.opacity = chk.checked ? '0.55' : '1';
      };
    }
  }

  function readValues(parseIntIdListFn) {
    const parseIds = typeof parseIntIdListFn === 'function' ? parseIntIdListFn : () => [];
    const keepAllEl = document.getElementById('p-keepallskh');
    const minStarsEl = document.getElementById('p-minstars');
    const onBoxEl = document.getElementById('p-onboxfull');
    const pickAllEl = document.getElementById('p-pickall');
    const pickIdsEl = document.getElementById('p-pickids');
    const sellIdsEl = document.getElementById('p-sellids');

    const keepSets = Array.from(document.querySelectorAll('.chk-skhset:checked')).map((el) => el.value);
    const minStarsRaw = parseInt(minStarsEl ? minStarsEl.value : '3', 10);
    return {
      keep_all_skh: keepAllEl ? keepAllEl.checked : true,
      keep_skh_sets: keepSets.length > 0 ? keepSets : SKH_SETS.slice(),
      min_keep_stars: Number.isNaN(minStarsRaw) ? 3 : Math.max(0, Math.min(7, minStarsRaw)),
      on_box_full: onBoxEl ? (onBoxEl.value || 'keep_farming') : 'keep_farming',
      pick_all: pickAllEl ? pickAllEl.checked : false,
      pick_item_ids: parseIds(pickIdsEl ? pickIdsEl.value : ''),
      sell_item_ids: parseIds(sellIdsEl ? sellIdsEl.value : ''),
    };
  }

  return { renderSection, bindEvents, readValues, SKH_SETS };
})();
