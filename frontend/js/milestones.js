// Danh mục Mốc Nhiệm Vụ chuẩn TeaMobi NRO (từ Zero -> Thần Mèo -> Vào Bang -> Mở & Săn Boss Nappa)
window.MX = window.MX || {};

window.MX.Milestones = (function () {
  const QUEST_LIST = [
    { id: 1, label: 'NV #1 — Tập đánh Mộc nhân (5)' },
    { id: 2, label: 'NV #2 — Đùi gà / Đùi heo (10)' },
    { id: 3, label: 'NV #3 — Tìm Đứa bé / Sao băng' },
    { id: 4, label: 'NV #4–6 — Quái mẹ 3 hành tinh (TĐ/NM/XD)' },
    { id: 7, label: 'NV #7 — Quái bay (20 con)' },
    { id: 8, label: 'NV #8 — Tìm NRO 7 sao (40K SM)' },
    { id: 9, label: 'NV #9 — Đụng độ Tàu Pảy Pảy / Lên Tháp' },
    { id: 10, label: '🥇 NV #10 — Thần Mèo Karin & Hạ Tàu 77 (Mốc 1)' },
    { id: 11, label: 'NV #11 — Bái sư (Kamê / Guru / Vegeta)' },
    { id: 12, label: '🥈 NV #12 — Vào 1 Bang hội (Mốc 2)' },
    { id: 13, label: 'NV #13 — NV Bang 1: Heo rừng / Da xanh / Xayda' },
    { id: 14, label: 'NV #14 — Tìm Truyện Đôrêmon (1M SM)' },
    { id: 15, label: 'NV #15 — NV Bang 2: Bulon / Ukulele / Quỷ mập (2M SM)' },
    { id: 16, label: 'NV #16 — Thách đấu thắng 10 người' },
    { id: 17, label: 'NV #17–19 — Đánh Trùm 6M SM (Mở Nappa)' },
    { id: 20, label: 'NV #20 — ĐHVT / Doanh Trại (15M SM)' },
    { id: 21, label: '🔥 NV #21 — Quái Nappa (Map 68–83)' },
    { id: 22, label: '🔥 NV #22 — Boss Nappa 1: Kuku / Mập Đầu Đinh / Rambo' },
    { id: 23, label: '🔥 NV #23 — Boss Nappa 2: Tiểu Đội Sát Thủ' },
    { id: 24, label: '🔥 NV #24 — Boss Nappa 3: Fide Đại Ca (1→3)' },
  ];

  const KNOWN_IDS = new Set([0, ...QUEST_LIST.map((q) => q.id)]);

  function renderSelectOptions(selectedVal, zeroLabel) {
    const num = Number(selectedVal) || 0;
    const isKnown = KNOWN_IDS.has(num);
    const esc = window.MX.esc || ((s) => String(s));
    const opts = [
      `<option value="0" ${num === 0 ? 'selected' : ''}>${esc(zeroLabel || '0 — Theo Profile / Chỉ train SM')}</option>`,
    ];
    for (const q of QUEST_LIST) {
      opts.push(`<option value="${q.id}" ${num === q.id ? 'selected' : ''}>${esc(q.label)}</option>`);
    }
    opts.push(`<option value="custom" ${!isKnown ? 'selected' : ''}>⚙ Tự nhập số NV...</option>`);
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
