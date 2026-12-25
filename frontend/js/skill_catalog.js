// Bảng Combo 27 Skill chuẩn TeaMobi NRO chia theo 3 hành tinh (khớp 1-1 SkillTemplate.id)
window.MX = window.MX || {};

window.MX.SkillCatalog = (function () {
  const GROUPS = [
    {
      planet: '🌍 Trái Đất (TĐ)',
      items: [
        { id: 0, name: 'Đấm Dragon', kind: 'atk' },
        { id: 1, name: 'Kamejoko', kind: 'atk' },
        { id: 6, name: 'Thái Dương Hạ San', kind: 'sup' },
        { id: 9, name: 'Kaioken', kind: 'atk' },
        { id: 10, name: 'Quả Cầu Kênh Khi', kind: 'atk' },
        { id: 19, name: 'Khiên Năng Lượng', kind: 'sup' },
        { id: 20, name: 'Dịch Chuyển Tức Thời', kind: 'sup' },
        { id: 22, name: 'Thôi Miên', kind: 'sup' },
        { id: 24, name: 'Super Kamejoko', kind: 'atk' },
      ],
    },
    {
      planet: '🟢 Namek (NM)',
      items: [
        { id: 2, name: 'Đấm Demon', kind: 'atk' },
        { id: 17, name: 'Liên Hoàn', kind: 'atk' },
        { id: 3, name: 'Masenko', kind: 'atk' },
        { id: 7, name: 'Trị Thương', kind: 'sup' },
        { id: 11, name: 'Makankosappo', kind: 'atk' },
        { id: 12, name: 'Đẻ Trứng', kind: 'sup' },
        { id: 18, name: 'Biến Sôcôla', kind: 'atk' },
        { id: 19, name: 'Khiên Năng Lượng', kind: 'sup' },
        { id: 26, name: 'Ma Phong Ba', kind: 'atk' },
      ],
    },
    {
      planet: '🔥 Xayda (XD)',
      items: [
        { id: 4, name: 'Đấm Galick', kind: 'atk' },
        { id: 5, name: 'Antomic', kind: 'atk' },
        { id: 8, name: 'Tái Tạo Năng Lượng', kind: 'sup' },
        { id: 13, name: 'Biến Hình Khỉ', kind: 'sup' },
        { id: 14, name: 'Tự Phát Nổ', kind: 'sup' },
        { id: 19, name: 'Khiên Năng Lượng', kind: 'sup' },
        { id: 21, name: 'Huýt Sáo', kind: 'sup' },
        { id: 23, name: 'Trói', kind: 'atk' },
        { id: 25, name: 'Ca Đích Liên Hoàn Chưởng', kind: 'atk' },
      ],
    },
  ];

  function renderPicker(selectedIds, boxId) {
    const esc = window.MX.esc || ((s) => String(s));
    const sel = new Set(Array.isArray(selectedIds) && selectedIds.length ? selectedIds : [0, 2, 4, 17]);
    const cid = boxId || 'p-skill-combo-box';
    return `
      <div class="skill-combo-box" id="${esc(cid)}">
        <div style="display:flex;justify-content:space-between;align-items:center;gap:6px;flex-wrap:wrap;margin-bottom:8px;">
          <span class="small-sub">🥋 <b>Bảng Combo 27 Skill 3 Hành Tinh</b> (Vàng = Đánh · Xanh = Hỗ trợ/Buff)</span>
          <button type="button" class="btn btn-secondary btn-xs btn-sk-clear">✕ Xóa chọn</button>
        </div>
        ${GROUPS.map((grp) => `
          <div class="skill-planet-group">
            <div class="skill-planet-title">${esc(grp.planet)}</div>
            <div class="skill-chip-grid">
              ${grp.items.map((sk) => `
                <button type="button" class="skill-chip ${sk.kind === 'sup' ? 'support' : ''} ${sel.has(sk.id) ? 'active' : ''}" data-skid="${sk.id}">[${sk.id}] ${esc(sk.name)}</button>
              `).join('')}
            </div>
          </div>
        `).join('')}
      </div>
    `;
  }

  function bindPicker(rootEl, onAnyToggle) {
    if (!rootEl) return;
    const syncIdState = (id, active) => {
      rootEl.querySelectorAll(`.skill-chip[data-skid="${id}"]`).forEach((b) => b.classList.toggle('active', active));
    };
    rootEl.querySelectorAll('.skill-chip').forEach((btn) => {
      btn.onclick = () => {
        const id = parseInt(btn.dataset.skid, 10);
        const next = !btn.classList.contains('active');
        syncIdState(id, next);
        if (onAnyToggle) onAnyToggle();
      };
    });
    const clearBtn = rootEl.querySelector('.btn-sk-clear');
    if (clearBtn) {
      clearBtn.onclick = () => {
        rootEl.querySelectorAll('.skill-chip').forEach((chip) => chip.classList.remove('active'));
        if (onAnyToggle) onAnyToggle();
      };
    }
  }

  function readSelectedIds(rootEl) {
    if (!rootEl) return [];
    const seen = new Set();
    const out = [];
    rootEl.querySelectorAll('.skill-chip.active').forEach((btn) => {
      const id = parseInt(btn.dataset.skid, 10);
      if (!Number.isNaN(id) && !seen.has(id)) {
        seen.add(id);
        out.push(id);
      }
    });
    return out;
  }

  return { GROUPS, renderPicker, bindPicker, readSelectedIds };
})();
