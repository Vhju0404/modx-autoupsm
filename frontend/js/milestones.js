// Danh mục 3 Mốc Nhiệm Vụ chuẩn TeaMobi NRO (Thần Mèo -> Vào Bang không tạo bang -> Map 12K)
window.MX = window.MX || {};

window.MX.Milestones = (function () {
  const QUEST_LIST = [
    { id: 10, label: '🥇 Mốc 1: Đến NV đánh Thần Mèo (NV #10)' },
    { id: 12, label: '🥈 Mốc 2: Đến NV vào Bang — gặp NPC xong là ngưng, không tạo bang (NV #12)' },
    { id: 17, label: '🔥 Mốc 3: Đến Map 12K → Up 20Tr SM (tới Bulon up chỉ số 10k/1k/300 → qua NV #16 dồn Map 12K)' },
  ];

  const KNOWN_IDS = new Set([0, ...QUEST_LIST.map((q) => q.id)]);

  function renderSelectOptions(selectedVal, zeroLabel) {
    const num = Number(selectedVal) || 0;
    const isKnown = KNOWN_IDS.has(num);
    const esc = window.MX.esc || ((s) => String(s));
    const opts = [
      `<option value="0" ${num === 0 ? 'selected' : ''}>${esc(zeroLabel || '0 — Chỉ train quái (không dừng theo NV)')}</option>`,
    ];
    for (const q of QUEST_LIST) {
      opts.push(`<option value="${q.id}" ${num === q.id ? 'selected' : ''}>${esc(q.label)}</option>`);
    }
    opts.push(`<option value="custom" ${!isKnown ? 'selected' : ''}>⚙ Tự nhập số NV${!isKnown ? ` (${num})` : ''}...</option>`);
    return opts.join('');
  }

  function bindPresetInput(selectId, inputId, onChange) {
    const sel = document.getElementById(selectId);
    const inp = document.getElementById(inputId);
    if (!sel || !inp) return;
    sel.addEventListener('change', () => {
      if (sel.value !== 'custom') {
        inp.value = sel.value;
      } else {
        inp.focus();
      }
      if (typeof onChange === 'function') onChange(parseInt(inp.value, 10) || 0);
    });
    inp.addEventListener('input', () => {
      const n = parseInt(inp.value, 10) || 0;
      sel.value = KNOWN_IDS.has(n) ? String(n) : 'custom';
      if (typeof onChange === 'function') onChange(n);
    });
  }

  return { QUEST_LIST, renderSelectOptions, bindPresetInput };
})();
