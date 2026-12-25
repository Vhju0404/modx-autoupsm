// Bảng cấu hình Tự Học Kỹ Năng Tuần Tự tại Sư Phụ (số liệu thật đo từ server TeaMobi v250)
window.MX = window.MX || {};

window.MX.SkillLearnUI = (function () {
  // Số liệu powReq (Tiềm năng) & strRequire (Sức mạnh) thật từ UPDATE_SKILL + cmd=-44 sv7
  const LEARNABLE_SKILLS = [
    // Trái Đất (planet: 0)
    { id: 0, planet: 0, pTag: 'TĐ', name: 'Đấm Dragon', smReq: 1, tn: [1000, 10000, 22000, 66000, 200000, 600000, 1800000], note: 'Cận chiến TĐ (Lv1→7)' },
    { id: 1, planet: 0, pTag: 'TĐ', name: 'Kamejoko', smReq: 0, tn: [10000, 20000, 60000, 180000, 540000, 1600000, 4800000], note: 'Chưởng TĐ (Lv2: 20K TN · 5p)' },
    { id: 6, planet: 0, pTag: 'TĐ', name: 'Thái Dương Hạ San', smReq: 0, tn: [60000, 120000, 360000, 1000000, 3200000, 10000000, 30000000], note: 'Choáng AOE 3→9s' },
    { id: 9, planet: 0, pTag: 'TĐ', name: 'Kaioken', smReq: 10000000, tn: [150000000, 200000000, 250000000, 300000000, 350000000, 400000000, 450000000], note: 'Cần 10Tr SM' },
    { id: 10, planet: 0, pTag: 'TĐ', name: 'Quả Cầu Kênh Khi', smReq: 10000000, tn: [500000000, 600000000, 700000000, 800000000, 900000000, 1000000000, 1100000000], note: 'Cần 10Tr SM' },
    { id: 20, planet: 0, pTag: 'TĐ', name: 'Dịch Chuyển Tức Thời', smReq: 150000000, tn: [10000000, 25000000, 50000000, 125000000, 625000000, 3125000000, 15625000000], note: 'Cần 150Tr SM' },
    { id: 22, planet: 0, pTag: 'TĐ', name: 'Thôi Miên', smReq: 150000000, tn: [10000000, 25000000, 50000000, 125000000, 625000000, 3125000000, 15625000000], note: 'Cần 150Tr SM' },
    // Namek (planet: 1)
    { id: 7, planet: 1, pTag: 'NM', name: 'Trị Thương (Hồi sinh)', smReq: 0, tn: [60000, 120000, 360000, 1000000, 3200000, 10000000, 30000000], note: 'Lv1: 1 mục tiêu (50%) · Lv2+: buff cụm AOE (55→80%)' },
    { id: 2, planet: 1, pTag: 'NM', name: 'Đấm Demon', smReq: 1, tn: [1000, 10000, 22000, 66000, 200000, 600000, 1800000], note: 'Cận chiến NM nhanh 400ms' },
    { id: 3, planet: 1, pTag: 'NM', name: 'Masenko', smReq: 0, tn: [10000, 20000, 60000, 180000, 540000, 1600000, 4800000], note: 'Chưởng NM hồi nhanh' },
    { id: 17, planet: 1, pTag: 'NM', name: 'Liên Hoàn', smReq: 150000000, tn: [10000000, 25000000, 50000000, 125000000, 625000000, 3125000000, 15625000000], note: 'Cần 150Tr SM' },
    { id: 11, planet: 1, pTag: 'NM', name: 'Makankosappo', smReq: 10000000, tn: [150000000, 200000000, 250000000, 300000000, 350000000, 400000000, 450000000], note: 'Cần 10Tr SM' },
    { id: 12, planet: 1, pTag: 'NM', name: 'Đẻ Trứng', smReq: 10000000, tn: [500000000, 600000000, 700000000, 800000000, 900000000, 1000000000, 1100000000], note: 'Cần 10Tr SM' },
    { id: 18, planet: 1, pTag: 'NM', name: 'Biến Sôcôla', smReq: 150000000, tn: [10000000, 25000000, 50000000, 125000000, 625000000, 3125000000, 15625000000], note: 'Cần 150Tr SM' },
    // Xayda (planet: 2)
    { id: 8, planet: 2, pTag: 'XD', name: 'Tái Tạo Năng Lượng', smReq: 0, tn: [60000, 120000, 360000, 1000000, 3200000, 10000000, 30000000], note: 'Hồi 4→10%/s · CD 55→25s' },
    { id: 4, planet: 2, pTag: 'XD', name: 'Đấm Galick', smReq: 1, tn: [1000, 10000, 22000, 66000, 200000, 600000, 1800000], note: 'Cận chiến XD dame cao 110→170%' },
    { id: 5, planet: 2, pTag: 'XD', name: 'Antomic', smReq: 0, tn: [10000, 20000, 60000, 180000, 540000, 1600000, 4800000], note: 'Chưởng XD (Lv2: 20K TN · 5p)' },
    { id: 13, planet: 2, pTag: 'XD', name: 'Hóa Khỉ Khổng Lồ', smReq: 10000000, tn: [250000000, 350000000, 450000000, 550000000, 650000000, 750000000, 850000000], note: 'Cần 10Tr SM' },
    { id: 14, planet: 2, pTag: 'XD', name: 'Tự Phát Nổ', smReq: 10000000, tn: [250000000, 300000000, 350000000, 400000000, 450000000, 500000000, 550000000], note: 'Cần 10Tr SM' },
    { id: 21, planet: 2, pTag: 'XD', name: 'Huýt Sáo', smReq: 150000000, tn: [10000000, 25000000, 50000000, 125000000, 625000000, 3125000000, 15625000000], note: 'Cần 150Tr SM' },
    { id: 23, planet: 2, pTag: 'XD', name: 'Trói', smReq: 150000000, tn: [10000000, 25000000, 50000000, 125000000, 625000000, 3125000000, 15625000000], note: 'Cần 150Tr SM' },
    // Chung 3 hành tinh (planet: 3)
    { id: 19, planet: 3, pTag: 'Chung', name: 'Khiên Năng Lượng', smReq: 150000000, tn: [10000000, 25000000, 50000000, 125000000, 625000000, 3125000000, 15625000000], note: 'Cần 150Tr SM · 15→45s' },
  ];

  function fmtShort(n) {
    if (!n || n <= 0) return '0';
    if (n >= 1e9) return (n / 1e9).toFixed(n % 1e9 === 0 ? 0 : 1) + 'B';
    if (n >= 1e6) return (n / 1e6).toFixed(n % 1e6 === 0 ? 0 : 1) + 'M';
    if (n >= 1e3) return (n / 1e3).toFixed(n % 1e3 === 0 ? 0 : 0) + 'K';
    return String(n);
  }

  function normalizePlan(rawPlan) {
    const out = [];
    const seen = new Set();
    (Array.isArray(rawPlan) ? rawPlan : []).forEach((r) => {
      const sid = parseInt(r && r.skill_id, 10);
      const lvl = Math.max(0, Math.min(7, parseInt(r && r.target_level, 10) || 0));
      if (!Number.isNaN(sid) && lvl > 0 && !seen.has(sid)) {
        seen.add(sid);
        out.push({ skill_id: sid, target_level: lvl });
      }
    });
    return out;
  }

  function renderRows(plan, planetFilter) {
    const esc = window.MX.esc || ((s) => String(s));
    const orderMap = new Map();
    plan.forEach((r, idx) => orderMap.set(r.skill_id, { idx, lvl: r.target_level }));

    // Xếp các skill đang bật lên đầu theo đúng thứ tự tuần tự, sau đó mới tới skill chưa chọn
    const ordered = LEARNABLE_SKILLS
      .filter((s) => planetFilter === -1 || s.planet === planetFilter || s.planet === 3)
      .slice()
      .sort((a, b) => {
        const oa = orderMap.has(a.id) ? orderMap.get(a.id).idx : 9999;
        const ob = orderMap.has(b.id) ? orderMap.get(b.id).idx : 9999;
        if (oa !== ob) return oa - ob;
        return a.planet - b.planet;
      });

    return ordered.map((sk) => {
      const entry = orderMap.get(sk.id);
      const curLv = entry ? entry.lvl : 0;
      const ordBadge = entry ? `#${entry.idx + 1}` : '—';
      const tnTarget = curLv > 0 ? fmtShort(sk.tn[curLv - 1]) : `${fmtShort(sk.tn[0])}→${fmtShort(sk.tn[6])}`;
      const pCls = sk.planet === 0 ? 'color:#60a5fa;' : (sk.planet === 1 ? 'color:#4ade80;' : (sk.planet === 2 ? 'color:#fb923c;' : 'color:#c084fc;'));
      return `
        <tr class="skl-row ${curLv > 0 ? 'skl-active' : ''}" data-skid="${sk.id}">
          <td style="width:66px;white-space:nowrap;">
            <span class="badge" style="font-size:11px;min-width:24px;display:inline-block;text-align:center;">${ordBadge}</span>
            ${curLv > 0 ? `<button type="button" class="btn btn-xs btn-secondary skl-up" data-skid="${sk.id}" title="Ưu tiên học trước">↑</button><button type="button" class="btn btn-xs btn-secondary skl-dn" data-skid="${sk.id}" title="Học sau">↓</button>` : ''}
          </td>
          <td style="width:46px;font-weight:700;${pCls}">${esc(sk.pTag)}</td>
          <td>
            <b>${esc(sk.name)}</b> <span class="small-sub">[#${sk.id}]</span>
            <div class="small-sub" style="opacity:0.85;">${esc(sk.note)}</div>
          </td>
          <td style="white-space:nowrap;font-size:12px;">
            <div>${curLv > 0 ? `<b>${tnTarget} TN</b> (Lv${curLv})` : `<span class="small-sub">${tnTarget} TN</span>`}</div>
            ${sk.smReq >= 1000000 ? `<div class="small-sub">SM ≥ ${fmtShort(sk.smReq)}</div>` : ''}
          </td>
          <td style="width:118px;">
            <select class="skl-lvl" data-skid="${sk.id}" style="width:100%;padding:3px 6px;">
              <option value="0" ${curLv === 0 ? 'selected' : ''}>0 — Không học</option>
              ${[1, 2, 3, 4, 5, 6, 7].map((lv) => `<option value="${lv}" ${curLv === lv ? 'selected' : ''}>Lv${lv} (${fmtShort(sk.tn[lv - 1])} TN)</option>`).join('')}
            </select>
          </td>
        </tr>
      `;
    }).join('');
  }

  function renderCard(p, prefix, opts) {
    const px = prefix || 'p';
    const standalone = Boolean(opts && opts.standalone);
    const plan = normalizePlan(p.learn_skill_plan);
    const lMode = p.learn_skill_mode || 'excess_tn';
    const inlineControls = standalone ? '' : `
        <div class="form-grid" style="margin-bottom:8px;">
          <div class="field">
            <label class="check-row" style="margin-top:4px;">
              <input type="checkbox" id="${px}-autolearn" ${p.auto_learn_skills ? 'checked' : ''} />
              <b>Bật Tự Học Kỹ Năng theo bảng dưới</b> (tự chạy Sư Phụ gần nhất đặt học → về bãi train chờ hết giờ → quay lại nhận → học tiếp mốc sau)
            </label>
          </div>
          <div class="field">
            <label>Cách phân bổ Tiềm Năng khi học Skill</label>
            <select id="${px}-learnmode">
              <option value="excess_tn" ${lMode !== 'prioritize_skill' ? 'selected' : ''}>⚡ Thừa TN mới học (cộng HP/KI/SĐ đạt mốc trước, dư TN tự đi học)</option>
              <option value="prioritize_skill" ${lMode === 'prioritize_skill' ? 'selected' : ''}>🎯 Ưu tiên giữ TN học Skill trước (tạm ngưng cộng chỉ số để tích TN học)</option>
            </select>
          </div>
        </div>`;
    return `
      <div class="card" id="${px}-skill-learn-card">
        <div class="card-title" style="display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;">
          <span>📚 Bảng Kỹ Năng Tự Học Tuần Tự Tại Sư Phụ (Quy Lão · Guru · Vua Vegeta · 0 Tốn Ngọc)</span>
          <button type="button" class="btn btn-secondary btn-xs skl-clear">✕ Xóa hết</button>
        </div>
        ${inlineControls}
        <div style="display:flex;gap:6px;align-items:center;flex-wrap:wrap;margin-bottom:8px;">
          <span class="small-sub">Lọc hành tinh:</span>
          <button type="button" class="btn btn-xs btn-primary skl-filter" data-planet="-1">Tất cả</button>
          <button type="button" class="btn btn-xs btn-secondary skl-filter" data-planet="0">🌍 Trái Đất</button>
          <button type="button" class="btn btn-xs btn-secondary skl-filter" data-planet="1">🟢 Namek</button>
          <button type="button" class="btn btn-xs btn-secondary skl-filter" data-planet="2">🔥 Xayda</button>
          <span class="small-sub" style="margin-left:auto;">💡 Tự chọn Sư Phụ gần nhất · không bao giờ bấm Cấp tốc ngọc</span>
        </div>
        <div style="max-height:${standalone ? '380px' : '290px'};overflow-y:auto;border:1px solid var(--border);border-radius:8px;">
          <table class="data-table" style="width:100%;font-size:12.5px;">
            <thead>
              <tr>
                <th>Thứ tự</th>
                <th>HT</th>
                <th>Kỹ năng</th>
                <th>Yêu cầu TN / SM</th>
                <th>Mốc tự học</th>
              </tr>
            </thead>
            <tbody class="skl-tbody" id="${px}-skill-learn-tbody">${renderRows(plan, -1)}</tbody>
          </table>
        </div>
      </div>
    `;
  }

  function bindCard(rootEl, initialPlan) {
    if (!rootEl) return;
    let plan = normalizePlan(initialPlan);
    let planetFilter = -1;
    rootEl._skillLearnPlan = plan;

    const repaint = () => {
      rootEl._skillLearnPlan = plan;
      const tb = rootEl.querySelector('.skl-tbody');
      if (!tb) return;
      tb.innerHTML = renderRows(plan, planetFilter);
      tb.querySelectorAll('.skl-lvl').forEach((sel) => {
        sel.onchange = () => {
          const sid = parseInt(sel.dataset.skid, 10);
          const lv = Math.max(0, Math.min(7, parseInt(sel.value, 10) || 0));
          const idx = plan.findIndex((r) => r.skill_id === sid);
          if (lv <= 0) {
            if (idx >= 0) plan.splice(idx, 1);
          } else if (idx >= 0) {
            plan[idx].target_level = lv;
          } else {
            plan.push({ skill_id: sid, target_level: lv });
          }
          repaint();
        };
      });
      tb.querySelectorAll('.skl-up').forEach((btn) => {
        btn.onclick = () => {
          const sid = parseInt(btn.dataset.skid, 10);
          const idx = plan.findIndex((r) => r.skill_id === sid);
          if (idx > 0) {
            const tmp = plan[idx - 1];
            plan[idx - 1] = plan[idx];
            plan[idx] = tmp;
            repaint();
          }
        };
      });
      tb.querySelectorAll('.skl-dn').forEach((btn) => {
        btn.onclick = () => {
          const sid = parseInt(btn.dataset.skid, 10);
          const idx = plan.findIndex((r) => r.skill_id === sid);
          if (idx >= 0 && idx + 1 < plan.length) {
            const tmp = plan[idx + 1];
            plan[idx + 1] = plan[idx];
            plan[idx] = tmp;
            repaint();
          }
        };
      });
    };

    rootEl.querySelectorAll('.skl-filter').forEach((btn) => {
      btn.onclick = () => {
        planetFilter = parseInt(btn.dataset.planet, 10);
        rootEl.querySelectorAll('.skl-filter').forEach((b) => {
          const active = parseInt(b.dataset.planet, 10) === planetFilter;
          b.classList.toggle('btn-primary', active);
          b.classList.toggle('btn-secondary', !active);
        });
        repaint();
      };
    });

    const clearBtn = rootEl.querySelector('.skl-clear');
    if (clearBtn) {
      clearBtn.onclick = () => {
        plan = [];
        repaint();
      };
    }

    repaint();
  }

  function readPlan(rootEl) {
    return rootEl && Array.isArray(rootEl._skillLearnPlan)
      ? rootEl._skillLearnPlan.map((r) => ({ skill_id: r.skill_id, target_level: r.target_level }))
      : [];
  }

  return { LEARNABLE_SKILLS, renderCard, bindCard, readPlan };
})();
