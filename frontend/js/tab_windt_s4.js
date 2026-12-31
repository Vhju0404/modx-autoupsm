// Khung Đội Hình Bang · Chặng 4 (Trung Úy Trắng · Doanh Trại NV #21 -> #22)
// Gom toàn bộ acc đã xong ĐHVT (NV #20.2 / #21+) theo từng Bang — MỖI BANG 1 MÀU riêng biệt.
window.MX = window.MX || {};

window.MX.WinDtStage4UI = (function () {
  const PALETTE = [
    { hex: '#38bdf8', bg: 'rgba(56,189,248,0.12)', border: 'rgba(56,189,248,0.45)' },  // 0 Sky
    { hex: '#f59e0b', bg: 'rgba(245,158,11,0.12)', border: 'rgba(245,158,11,0.45)' },  // 1 Amber
    { hex: '#a78bfa', bg: 'rgba(167,139,250,0.13)', border: 'rgba(167,139,250,0.48)' }, // 2 Violet
    { hex: '#34d399', bg: 'rgba(52,211,153,0.12)', border: 'rgba(52,211,153,0.45)' },  // 3 Emerald
    { hex: '#fb7185', bg: 'rgba(251,113,133,0.13)', border: 'rgba(251,113,133,0.48)' }, // 4 Rose
    { hex: '#fb923c', bg: 'rgba(251,146,60,0.13)', border: 'rgba(251,146,60,0.46)' },  // 5 Orange
    { hex: '#2dd4bf', bg: 'rgba(45,212,191,0.12)', border: 'rgba(45,212,191,0.45)' },  // 6 Teal
    { hex: '#f472b6', bg: 'rgba(244,114,182,0.13)', border: 'rgba(244,114,182,0.48)' }, // 7 Pink
    { hex: '#818cf8', bg: 'rgba(129,140,248,0.13)', border: 'rgba(129,140,248,0.48)' }, // 8 Indigo
    { hex: '#a3e635', bg: 'rgba(163,230,53,0.12)', border: 'rgba(163,230,53,0.45)' },  // 9 Lime
    { hex: '#facc15', bg: 'rgba(250,204,21,0.12)', border: 'rgba(250,204,21,0.45)' },  // 10 Yellow
    { hex: '#22d3ee', bg: 'rgba(34,211,238,0.12)', border: 'rgba(34,211,238,0.45)' },  // 11 Cyan
  ];
  const UNKNOWN_COLOR = { hex: '#94a3b8', bg: 'rgba(148,163,184,0.11)', border: 'rgba(148,163,184,0.38)' };

  function hashClanIdx(serverId, clanId, clanName) {
    const key = Number(clanId || 0) > 0
      ? `${String(serverId || '').toLowerCase()}#${clanId}`
      : `${String(serverId || '').toLowerCase()}@${String(clanName || '').trim().toLowerCase()}`;
    let h = 2166136261 >>> 0;
    for (let i = 0; i < key.length; i++) {
      h ^= key.charCodeAt(i);
      h = Math.imul(h, 16777619) >>> 0;
    }
    return h % PALETTE.length;
  }

  function getColor(colorIdx, unknown) {
    if (unknown || colorIdx === 255 || colorIdx < 0) return UNKNOWN_COLOR;
    return PALETTE[Math.abs(Number(colorIdx || 0)) % PALETTE.length];
  }

  function buildClanColorMap(snap) {
    const map = new Map();
    const squads = (snap && snap.stage4_squads) || [];
    for (const sq of squads) {
      if (sq.unknown_clan) continue;
      const col = getColor(sq.color_idx, false);
      if (sq.clan_id > 0) map.set(`${sq.server_id}|c${sq.clan_id}`, col);
      if (sq.clan_name) map.set(`${sq.server_id}|n:${sq.clan_name.toLowerCase()}`, col);
    }
    return map;
  }

  function resolveRowColor(row, colorMap) {
    const a = row.account || {};
    const rt = row.runtime || {};
    const cid = Number(rt.clan_id || a.last_clan_id || 0);
    const cname = String(rt.clan_name || a.last_clan_name || '').trim();
    if (cid <= 0 && !cname) return null;
    if (colorMap) {
      if (cid > 0 && colorMap.has(`${a.server_id}|c${cid}`)) return colorMap.get(`${a.server_id}|c${cid}`);
      if (cname && colorMap.has(`${a.server_id}|n:${cname.toLowerCase()}`)) return colorMap.get(`${a.server_id}|n:${cname.toLowerCase()}`);
    }
    return getColor(hashClanIdx(a.server_id, cid, cname), false);
  }

  function renderClanPillHtml(clanName, color, privOn, fallbackIdx) {
    const esc = window.MX.esc;
    if (!clanName) return '<span class="small-sub text-dim">🏰 —</span>';
    const disp = privOn ? `Bang #${fallbackIdx || '•'}` : clanName;
    if (!color) return `<span class="small-sub text-gold">🏰 ${esc(disp)}</span>`;
    return `<span class="s4-clan-pill" style="--s4-color:${color.hex};--s4-bg:${color.bg};--s4-border:${color.border};" title="${esc(disp)}"><span class="s4-dot" style="width:7px;height:7px;"></span>${esc(disp)}</span>`;
  }

  function render(box, snap, opts) {
    if (!box || box.matches(':active')) return;
    const savedScroll = new Map();
    box.querySelectorAll('.s4-squad-card[data-squad]').forEach((card) => {
      const list = card.querySelector('.s4-member-list');
      if (list && list.scrollTop > 0) savedScroll.set(card.dataset.squad, list.scrollTop);
    });
    const esc = window.MX.esc;
    const priv = window.MX.privacy;
    const squads = (snap && snap.stage4_squads) || [];
    const rows = (snap && snap.rows) || [];
    const rowById = new Map();
    const rowIdxById = new Map();
    rows.forEach((r, i) => {
      if (r && r.account) {
        rowById.set(r.account.id, r);
        rowIdxById.set(r.account.id, i + 1);
      }
    });

    const knownSquads = squads.filter((s) => !s.unknown_clan);
    const unknownSquads = squads.filter((s) => s.unknown_clan);
    const totalAccs = squads.reduce((acc, s) => acc + (s.total || 0), 0);
    const totalReport = squads.reduce((acc, s) => acc + (s.need_report_dhvt || 0), 0);
    const total25m = squads.reduce((acc, s) => acc + (s.need_25m_count || 0), 0);
    const totalReady = squads.reduce((acc, s) => acc + (s.ready_count || 0), 0);
    const totalRunning = squads.reduce((acc, s) => acc + (s.running_count || 0), 0);
    const totalCamp = squads.reduce((acc, s) => acc + (s.in_camp_count || 0), 0);
    const totalDone = squads.reduce((acc, s) => acc + (s.done_count || 0), 0);

    const allEligibleIds = [];
    const allRunningIds = [];
    const unknownIds = [];
    for (const sq of squads) {
      for (const id of sq.account_ids || []) {
        const r = rowById.get(id);
        const tid = r ? Math.max(Number(r.runtime?.task_id || 0), Number(r.account?.reached_task || 0)) : 0;
        const tidx = r ? (Number(r.runtime?.task_id || 0) > 0 ? Number(r.runtime?.task_index || 0) : Number(r.account?.reached_task_index || 0)) : 0;
        if (!(tid >= 22 || (tid === 21 && tidx >= 3))) allEligibleIds.push(id);
        if (r && r.runtime && r.runtime.running) allRunningIds.push(id);
        if (sq.unknown_clan && !(tid >= 22 || (tid === 21 && tidx >= 3))) unknownIds.push(id);
      }
    }

    const compact = Boolean(opts && opts.compactHeader);
    const headHtml = compact ? '' : `
      <div class="s4-top-card">
        <div class="s4-top-info">
          <div class="s4-top-title">🏰 Đội Hình Bang · Chặng 4 (Trung Úy Trắng · Doanh Trại NV #21 → #22)</div>
          <div class="s4-top-sub">
            Gom <b>${totalAccs}</b> acc đã xong ĐHVT vào <b>${knownSquads.length}</b> khung Bang (mỗi Bang 1 màu riêng)${unknownSquads.length ? ` + <b>${unknownIds.length}</b> acc chưa đọc tên Bang` : ''} ·
            Sẵn sàng DT (#21.1): <b class="text-sky">${totalReady}</b>${total25m ? ` · Cần up 25M (#21.0): <b class="text-gold">${total25m}</b>` : ''}${totalReport ? ` · Chờ BC ĐHVT (#20.2): <b class="text-gold">${totalReport}</b>` : ''} ·
            Đang chạy: <b>${totalRunning}</b>${totalCamp ? ` (trong DT: <b class="text-green">${totalCamp}</b>)` : ''} ·
            ✓ Xong NV #21: <b class="text-green">${totalDone}</b>.<br/>
            ⚔️ <i>Quy trình tự động:</i> Báo cáo xong ĐHVT (#20.2) → Tự up đủ <b>25M SM</b> (#21.0) → Cả Bang lên <b>NV #21.1</b> ra Rừng Bamboo M27 cùng khu mở/tham gia DT (0 ngọc) → Dọn M53 &amp; M58 → M59 đánh thẳng <b>2 Bulon</b> rồi hội đồng <b>Trung Úy Trắng</b> → Xong Trung Úy bỏ hết ra đi báo cáo NV #21.2 luôn.
          </div>
        </div>
        <div class="s4-top-actions">
          ${unknownIds.length > 0 ? `<button type="button" class="btn btn-secondary btn-sm" id="btn-s4-scan-clan" title="Mở chạy ẩn nhóm chưa có tên Bang để QLTK đọc tên Bang từ server và tự tách màu">🔄 Đọc Bang (${unknownIds.length})</button>` : ''}
          <button type="button" class="btn btn-sky btn-sm" id="btn-s4-all-hl" ${allEligibleIds.length ? '' : 'disabled'}>👻 Đi DT Ẩn Toàn Bộ (${allEligibleIds.length})</button>
          <button type="button" class="btn btn-primary btn-sm" id="btn-s4-all-vis" ${allEligibleIds.length ? '' : 'disabled'}>👁 Đi DT Hiện Toàn Bộ</button>
          <button type="button" class="btn btn-danger-ghost btn-sm" id="btn-s4-all-stop" ${allRunningIds.length ? '' : 'disabled'}>⏹ Dừng Chặng 4 (${allRunningIds.length})</button>
        </div>
      </div>
    `;

    if (squads.length === 0) {
      box.innerHTML = `${headHtml}
        <div class="s4-empty">
          <div style="font-size:24px;margin-bottom:6px;">🏰</div>
          <b>Chưa có acc nào xong Trạm 3 (ĐHVT).</b><br/>
          Acc thắng Vòng 2 ĐHVT sẽ tự đẩy sang đây và gom đúng khung màu theo từng Bang!
        </div>`;
      bindTopEvents(box, allEligibleIds, allRunningIds, unknownIds, opts);
      return;
    }

    const cardsHtml = squads.map((sq, sqIdx) => {
      const col = getColor(sq.color_idx, sq.unknown_clan);
      const dispClan = sq.unknown_clan
        ? 'Chưa đồng bộ tên Bang (vào game sẽ tự tách)'
        : (priv.isOn() ? `Bang #${sqIdx + 1} (•••)` : sq.clan_name);
      const readyDtIds = [];
      const up25Ids = [];
      const pendingIds = [];
      const runningIds = [];
      const membersHtml = (sq.account_ids || []).map((id) => {
        const r = rowById.get(id);
        if (!r) return '';
        const a = r.account;
        const rt = r.runtime;
        const idx = rowIdxById.get(id) || 0;
        const tid = Math.max(Number(rt.task_id || 0), Number(a.reached_task || 0));
        const tidx = Number(rt.task_id || 0) > 0 ? Number(rt.task_index || 0) : Number(a.reached_task_index || 0);
        const pow = Math.max(Number(rt.power || 0), Number(a.reached_power || 0));
        const isDoneS4 = tid >= 22 || (tid === 21 && tidx >= 3);
        if (!isDoneS4) {
          pendingIds.push(id);
          if ((tid === 21 && tidx === 0 && pow < 25000000) || (tid === 20 && tidx >= 2)) up25Ids.push(id);
          else readyDtIds.push(id);
        }
        if (rt.running || rt.sleeping || rt.fsm_state === 'SLEEP') runningIds.push(id);

        const nameDisp = priv.isOn()
          ? `WinDT #${idx}${a.last_planet ? ` (${a.last_planet})` : ''}`
          : `${a.username}${rt.char_name ? ` · ${rt.char_name}` : ''}`;
        let stepBadge = `<span class="badge b-sky" style="font-size:10px;padding:1px 5px;">DT #21.1</span>`;
        if (isDoneS4) stepBadge = `<span class="badge b-done" style="font-size:10px;padding:1px 5px;">✓ XONG TR.ÚY</span>`;
        else if (rt.sleeping || rt.fsm_state === 'SLEEP') stepBadge = `<span class="badge b-idle" style="font-size:10px;padding:1px 5px;">💤 NGỦ DT</span>`;
        else if (tid === 20 && tidx >= 2) stepBadge = `<span class="badge b-buff" style="font-size:10px;padding:1px 5px;">BC ĐHVT</span>`;
        else if (tid === 21 && tidx === 2) stepBadge = `<span class="badge b-done" style="font-size:10px;padding:1px 5px;">BC NV#21</span>`;
        else if (rt.running && rt.map_id >= 53 && rt.map_id <= 62) stepBadge = `<span class="badge b-farm" style="font-size:10px;padding:1px 5px;">🔥 M${rt.map_id}</span>`;
        else if (tid === 21 && tidx === 0 && pow < 25000000) stepBadge = `<span class="badge b-buff" style="font-size:10px;padding:1px 5px;">Up 25M</span>`;

        const powTxt = window.MX.fmtPower ? window.MX.fmtPower(pow) : String(pow);
        const liveTxt = rt.running
          ? priv.maskText(rt.status_text || (rt.map_name ? `${rt.map_name} K${rt.zone_id}` : 'Đang chạy'))
          : ((rt.sleeping || rt.fsm_state === 'SLEEP') && rt.status_text
            ? priv.maskText(rt.status_text)
            : (isDoneS4 ? `Đã xong Trung Úy (#${tid}.${tidx})`
              : (tid === 20 && tidx >= 2 ? 'Chờ báo cáo ĐHVT'
                : (tid === 21 && tidx === 0 && pow < 25000000 ? `${powTxt}/25M SM -> tự up` : 'Sẵn sàng ra M27'))));
        return `
          <div class="s4-member-row">
            <div class="s4-member-name" title="${esc(nameDisp)}">${esc(nameDisp)}</div>
            <div>${stepBadge}</div>
            <div class="s4-member-st" title="${esc(liveTxt)}">${esc(liveTxt)}</div>
          </div>`;
      }).join('');

      const liveTag = sq.camp_open
        ? `<span class="badge b-farm" style="font-size:10.5px;">🔥 Đang trong DT (${sq.in_camp_count})</span>`
        : (sq.zone_27 >= 0 ? `<span class="badge b-sky" style="font-size:10.5px;">M27 · K${sq.zone_27}</span>` : '');

      return `
        <div class="s4-squad-card" data-squad="${esc(sq.squad_key)}" style="--s4-color:${col.hex};--s4-bg:${col.bg};--s4-border:${col.border};">
          <div class="s4-squad-head">
            <div class="s4-squad-title">
              <span class="s4-dot"></span>
              <span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap;" title="${esc(dispClan)}">${esc(dispClan)}</span>
              <span class="badge b-idle" style="font-size:10.5px;">${esc(sq.server_name || sq.server_id)}</span>
            </div>
            <div style="display:flex;align-items:center;gap:5px;">${liveTag}<span class="badge" style="background:${col.bg};color:${col.hex};border:1px solid ${col.border};font-weight:700;">${sq.total} acc</span></div>
          </div>
          <div class="s4-squad-meta">
            <span>🏰 Sẵn DT: <b class="text-sky">${sq.ready_count}</b></span>
            ${sq.need_25m_count > 0 ? `<span>· ⚡ Up 25M: <b class="text-gold">${sq.need_25m_count}</b></span>` : ''}
            ${sq.need_report_dhvt > 0 ? `<span>· BC ĐHVT: <b class="text-gold">${sq.need_report_dhvt}</b></span>` : ''}
            <span>· Chạy: <b>${sq.running_count}</b></span>
            <span>· ✓ Xong: <b class="text-green">${sq.done_count}</b></span>
          </div>
          <div class="s4-squad-actions">
            ${readyDtIds.length > 0 ? `<button type="button" class="btn btn-xs btn-sky" data-s4act="dt_hl" data-sq="${sqIdx}" title="Chạy ẩn các acc đã đủ 25M vào M27 hội quân đi DT">🏰 Đi DT (${readyDtIds.length})</button>` : ''}
            ${up25Ids.length > 0 ? `<button type="button" class="btn btn-xs btn-secondary" data-s4act="up25_hl" data-sq="${sqIdx}" title="Chạy ẩn các acc dưới 25M ra bãi cày 25M (đủ 25M tự vào DT)">⚡ Up 25M (${up25Ids.length})</button>` : ''}
            <button type="button" class="btn btn-xs btn-primary" data-s4act="vis" data-sq="${sqIdx}" ${pendingIds.length ? '' : 'disabled'} title="Mở có hình cho các acc chưa xong trong Bang này">👁 Hiện</button>
            ${runningIds.length > 0 ? `<button type="button" class="btn btn-xs btn-danger-ghost" data-s4act="stop" data-sq="${sqIdx}">⏹ (${runningIds.length})</button>` : ''}
            ${!sq.unknown_clan ? `<button type="button" class="btn btn-xs btn-secondary" data-s4act="filter" data-sq="${sqIdx}" style="margin-left:auto;" title="Lọc đúng Bang này ở Bảng Chi Tiết">🔎 Lọc</button>` : ''}
          </div>
          <div class="s4-member-list">${membersHtml}</div>
        </div>
      `;
    }).join('');

    box.innerHTML = `${headHtml}<div class="s4-grid">${cardsHtml}</div>`;
    if (savedScroll.size > 0) {
      box.querySelectorAll('.s4-squad-card[data-squad]').forEach((card) => {
        const prev = savedScroll.get(card.dataset.squad);
        const list = card.querySelector('.s4-member-list');
        if (prev && list) list.scrollTop = prev;
      });
    }
    bindTopEvents(box, allEligibleIds, allRunningIds, unknownIds, opts);

    box.querySelectorAll('button[data-s4act]').forEach((btn) => {
      btn.onclick = async () => {
        const sq = squads[parseInt(btn.dataset.sq, 10)];
        if (!sq) return;
        const act = btn.dataset.s4act;
        if (act === 'filter') {
          const disp = priv.isOn() ? `Bang #${parseInt(btn.dataset.sq, 10) + 1}` : sq.clan_name;
          if (opts && typeof opts.onFilterClan === 'function') opts.onFilterClan(sq, disp);
          return;
        }
        try {
          const idsOfPhase = (phase) => (sq.account_ids || []).filter((id) => {
            const r = rowById.get(id);
            if (!r) return false;
            const tid = Math.max(Number(r.runtime?.task_id || 0), Number(r.account?.reached_task || 0));
            const tidx = Number(r.runtime?.task_id || 0) > 0 ? Number(r.runtime?.task_index || 0) : Number(r.account?.reached_task_index || 0);
            const pow = Math.max(Number(r.runtime?.power || 0), Number(r.account?.reached_power || 0));
            if (tid >= 22 || (tid === 21 && tidx >= 3)) return false;
            const isUp25 = (tid === 21 && tidx === 0 && pow < 25000000) || (tid === 20 && tidx >= 2);
            return phase === 'up25' ? isUp25 : (phase === 'dt' ? !isUp25 : true);
          });
          if (act === 'stop') {
            await window.MX.api.StopWinDtAccounts(sq.account_ids || []);
            window.MX.toast(`⏹ Đã dừng Bang ${priv.isOn() ? '•••' : sq.clan_name}.`, 'info');
          } else if (act === 'up25_hl') {
            const target = idsOfPhase('up25');
            const n = await window.MX.api.StartWinDtStage4Squad(target, false);
            window.MX.toast(n > 0 ? `⚡ Đang cho ${n} acc Bang ${priv.isOn() ? '•••' : sq.clan_name} ra bãi Up 25M SM (đủ 25M tự vào DT)!` : 'Không còn acc nào dưới 25M!', n > 0 ? 'ok' : 'info');
            await window.MX.refreshBootstrap();
          } else {
            const visible = act === 'vis';
            const target = act === 'dt_hl' ? idsOfPhase('dt') : idsOfPhase('all');
            const n = await window.MX.api.StartWinDtStage4Squad(target, visible);
            window.MX.toast(
              n > 0
                ? `🏰 Đang chạy ${n} acc Bang ${priv.isOn() ? '•••' : sq.clan_name} (≥25M hội quân M27 · <25M tự up 25M)!`
                : 'Tất cả acc Bang này đã hoàn thành NV #21 (Trung Úy Trắng)!',
              n > 0 ? 'ok' : 'info'
            );
            await window.MX.refreshBootstrap();
          }
        } catch (err) { window.MX.toast(String(err), 'err'); }
      };
    });
  }

  function bindTopEvents(box, allEligibleIds, allRunningIds, unknownIds, _opts) {
    const runBatch = async (ids, visible, msgOk) => {
      if (!ids.length) return;
      try {
        const n = await window.MX.api.StartWinDtStage4Squad(ids, visible);
        window.MX.toast(n > 0 ? `${msgOk} (${n} acc)!` : 'Không có acc nào cần chạy Chặng 4.', n > 0 ? 'ok' : 'info');
        await window.MX.refreshBootstrap();
      } catch (err) { window.MX.toast(String(err), 'err'); }
    };
    const bHl = box.querySelector('#btn-s4-all-hl');
    if (bHl) bHl.onclick = () => runBatch(allEligibleIds, false, '👻 Đang dẫn toàn bộ Bang Chặng 4 đi Doanh Trại ẩn');
    const bVis = box.querySelector('#btn-s4-all-vis');
    if (bVis) bVis.onclick = () => runBatch(allEligibleIds, true, '👁 Đang dẫn toàn bộ Bang Chặng 4 đi Doanh Trại hiện');
    const bScan = box.querySelector('#btn-s4-scan-clan');
    if (bScan) bScan.onclick = () => runBatch(unknownIds, false, '🔄 Đang mở ẩn đọc tên Bang & đi Chặng 4');
    const bStop = box.querySelector('#btn-s4-all-stop');
    if (bStop) {
      bStop.onclick = async () => {
        try {
          await window.MX.api.StopWinDtAccounts(allRunningIds);
          window.MX.toast(`⏹ Đã dừng ${allRunningIds.length} acc Chặng 4.`, 'info');
        } catch (err) { window.MX.toast(String(err), 'err'); }
      };
    }
  }

  return { render, buildClanColorMap, resolveRowColor, renderClanPillHtml, getColor, PALETTE };
})();
