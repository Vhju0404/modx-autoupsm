// Row & Origin-Badge renderer for Trạm 5 · Up Tự Do (extracted so `tab_windt_s5.js` stays compact < 680L).
// Shows exact native milestone (`Thuần Tr.5` / `Gốc Tr.2` / `Gốc Tr.3 ĐHVT` / `Gốc Tr.4 DT`)
// and live yield/borrow status (`Up ké Tr.5` / `⏸ Đang chạy Tr.X` / `Rảnh`).
window.MX = window.MX || {};

window.MX.WinDtStage5Rows = (function () {
  function nativeStationOf(cfg, row) {
    const rt = (row && row.runtime) || {};
    if (Number(rt.native_station || 0) >= 2) return Number(rt.native_station);
    const stOf = window.MX.WinDtStationUI && window.MX.WinDtStationUI.stationOf;
    if (stOf) return stOf(cfg, row);
    const ov = String((row && row.account && row.account.windt_stage_override) || '').trim();
    return (ov === 'free_farm' || ov === 'st5') ? 5 : 4;
  }

  function nativeShortLabel(st) {
    if (st === 2) return 'Tr.2 · 15M';
    if (st === 3) return 'Tr.3 · ĐHVT';
    if (st === 4) return 'Tr.4 · DT';
    return 'Thuần Tr.5';
  }

  function borrowKindOf(cfg, row) {
    const native = nativeStationOf(cfg, row);
    if (native === 5) return 'native';
    const rt = (row && row.runtime) || {};
    if (rt.s5_borrowed) return 'borrowing';
    if (rt.running) return 'yielded';
    return 'idle_borrow';
  }

  function renderOriginBadgeHtml(cfg, row, compact) {
    const native = nativeStationOf(cfg, row);
    const kind = borrowKindOf(cfg, row);
    const lbl = nativeShortLabel(native);
    const pad = compact ? 'padding:1px 4px;font-size:9.5px;' : 'padding:1px 5px;font-size:10px;';
    if (kind === 'native') {
      return compact ? '' : `<span class="badge b-idle" style="${pad}">Thuần Tr.5</span>`;
    }
    if (kind === 'borrowing') {
      return `<span class="badge b-sky" style="${pad}" title="Mượn từ ${lbl} đang up ké Trạm 5 — tự nhường ngay khi ${lbl} chạy">${compact ? `Tr.${native} ké` : `Gốc ${lbl} · Up ké`}</span>`;
    }
    if (kind === 'yielded') {
      return `<span class="badge b-warn" style="${pad}" title="Đang chạy mốc gốc ${lbl} — Trạm 5 đã tự ngưng nhường quyền">⏸ ${compact ? `Tr.${native}` : `Đang chạy ${lbl}`}</span>`;
    }
    const rt = (row && row.runtime) || {};
    const sleepTag = rt.sleeping ? '💤 ' : '';
    return `<span class="badge" style="${pad}background:rgba(148,163,184,0.14);color:#cbd5e1;border:1px solid rgba(148,163,184,0.35);" title="Thuộc mốc gốc ${lbl} — đang rảnh/ngủ, có thể up ké Trạm 5">${sleepTag}${compact ? `Gốc Tr.${native}` : `Gốc ${lbl} · Rảnh`}</span>`;
  }

  function renderTableRowHtml(r, idx, ctx) {
    const esc = window.MX.esc;
    const priv = window.MX.privacy;
    const fmt = (n) => (window.MX.fmtPower ? window.MX.fmtPower(n) : Number(n || 0).toLocaleString('vi-VN'));
    const a = r.account;
    const rt = r.runtime;
    const cfg = ctx.cfg || {};
    const chk = ctx.selected.has(a.id);
    const native = nativeStationOf(cfg, r);
    const kind = borrowKindOf(cfg, r);
    const isS5ActiveRun = Boolean(rt.running && (native === 5 || rt.s5_borrowed));
    const inGame = Boolean(rt.running && rt.connected && rt.char_name);
    const userDisp = priv.isOn() ? `Acc #${idx + 1}` : a.username;
    const charDisp = priv.isOn() ? (rt.char_name ? 'Nhân vật •••' : '—') : (rt.char_name || '—');
    const rawClan = rt.clan_name || a.last_clan_name || '';
    const s4UI = window.MX.WinDtStage4UI;
    const col = s4UI ? s4UI.resolveRowColor(r, ctx.clanColorMap) : null;
    const clanHtml = s4UI
      ? s4UI.renderClanPillHtml(rawClan, col, priv.isOn(), a.last_clan_id || rt.clan_id || '')
      : `<span class="small-sub">${esc(rawClan || '—')}</span>`;
    const pow = Math.max(Number(rt.power || 0), Number(a.reached_power || 0));
    const statsTxt = inGame
      ? `HP:${fmt(rt.hp_goc)} · KI:${fmt(rt.mp_goc)} · SĐ:${rt.sd_goc || 0}${rt.max_stamina > 0 ? ` · TL:${rt.stamina}/${rt.max_stamina}` : ''}`
      : 'Chưa vào game';
    const nowMs = Date.now();
    const charmCnt = Object.values(rt.charm_expiries || a.charm_expiries || {}).filter((e) => Number(e) > nowMs + 30000).length;
    const charmLine = rt.charm_summary
      ? `<div class="small-sub" style="color:#67e8f9;max-width:210px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;" title="${esc(rt.charm_summary)}">🔮 ${esc(rt.charm_summary)}</div>`
      : (charmCnt > 0 ? `<div class="small-sub" style="color:#67e8f9;">🔮 Nhớ ${charmCnt} bùa còn hạn</div>` : '');
    const goalPow = a.target_power_override > 0 ? a.target_power_override : ctx.tPow;
    const goalTxt = goalPow > 0 ? fmt(goalPow) : '∞ 24/7';
    const mapLine = rt.map_name || (a.map_id > 0 ? ctx.formatMapName(a.map_id) : ctx.formatMapName(ctx.defMap));
    const zoneLine = rt.running && rt.map_id >= 0
      ? `K${rt.zone_id}`
      : (a.zone_mode === 'fixed' && a.zone_id >= 0 ? `Cố định K${a.zone_id}` : (ctx.mode === 'solo_split' ? 'Tự tách khu' : 'Theo Bang'));

    let stBadge = `<span class="badge b-idle">Chờ</span>`;
    if (kind === 'yielded') stBadge = `<span class="badge b-warn">⏸ NHƯỜNG TR.${native}</span>`;
    else if (native === 5 && a.done) stBadge = `<span class="badge b-done">✓ ĐẠT SM</span>`;
    else if (rt.fsm_state === 'OFFLINE') stBadge = `<span class="badge b-idle" style="color:#fde68a;border-color:rgba(245,158,11,0.45);">🔋 HẾT TL</span>`;
    else if (rt.fsm_state === 'MAINT') stBadge = `<span class="badge b-warn">🌙 CHỜ BT</span>`;
    else if (rt.fsm_state === 'ERROR') stBadge = `<span class="badge b-err">LỖI</span>`;
    else if (rt.sleeping || rt.fsm_state === 'SLEEP') stBadge = `<span class="badge b-sky">💤 NGỦ TR.${native}</span>`;
    else if (isS5ActiveRun) stBadge = `<span class="badge b-farm">${esc(rt.fsm_state || 'FARM')}${kind === 'borrowing' ? ' · KÉ' : ''}</span>`;

    const originBadge = renderOriginBadgeHtml(cfg, r, false);
    const subStatus = (kind === 'yielded' || kind === 'borrowing' || kind === 'idle_borrow') && rt.s5_yield_reason
      ? `${rt.s5_yield_reason}${rt.running && rt.status_text ? ` · ${rt.status_text}` : ''}`
      : (rt.status_text || '');

    let actionsHtml;
    if (kind === 'yielded') {
      actionsHtml = `
        <button class="btn btn-xs btn-sky" data-act="peek" data-id="${esc(a.id)}" title="Soi tab đang chạy ở ${nativeShortLabel(native)}">👁</button>
        <button class="btn btn-xs btn-secondary" data-act="edit" data-id="${esc(a.id)}" title="Sửa acc">✎</button>`;
    } else if (isS5ActiveRun) {
      actionsHtml = `
        <button class="btn btn-xs btn-danger-ghost" data-act="stop" data-id="${esc(a.id)}" title="${kind === 'borrowing' ? 'Dừng up ké Trạm 5 (giữ lịch mốc gốc)' : 'Dừng'}">⏹</button>
        <button class="btn btn-xs btn-sky" data-act="peek" data-id="${esc(a.id)}" title="Soi / Ẩn 0ms">👁</button>
        <button class="btn btn-xs btn-secondary" data-act="edit" data-id="${esc(a.id)}" title="Sửa acc">✎</button>`;
    } else {
      actionsHtml = `
        <button class="btn btn-xs btn-secondary" data-act="hl" data-id="${esc(a.id)}" title="${kind === 'idle_borrow' ? 'Mượn up ké Ẩn (giữ nguyên mốc gốc)' : 'Chạy Ẩn'}">👻</button>
        <button class="btn btn-xs btn-primary" data-act="vis" data-id="${esc(a.id)}" title="${kind === 'idle_borrow' ? 'Mượn up ké Hiện (giữ nguyên mốc gốc)' : 'Chạy Hiện'}">▶</button>
        <button class="btn btn-xs btn-secondary" data-act="edit" data-id="${esc(a.id)}" title="Sửa acc">✎</button>`;
    }

    const rowStyle = col ? `--s4-color:${col.hex};` : '';
    return `
      <tr data-id="${esc(a.id)}" class="${chk ? 'row-sel' : ''} ${col ? 'wdt-row-clan-tint' : ''}" style="${rowStyle}">
        <td><input type="checkbox" class="s5-row-chk" data-id="${esc(a.id)}" ${chk ? 'checked' : ''} /></td>
        <td class="text-dim">${idx + 1}</td>
        <td>
          <div style="font-weight:600;display:flex;align-items:center;gap:4px;flex-wrap:wrap;">
            <span>${esc(userDisp)}</span>${a.is_guest_user ? `<span class="badge b-sky" style="font-size:9.5px;padding:1px 4px;">User</span>` : ''}
          </div>
          <div class="small-sub text-dim">${esc(charDisp)}${a.last_planet ? ` · ${esc(a.last_planet)}` : ''}</div>
          <div style="margin-top:2px;">${originBadge}</div>
        </td>
        <td>
          <div style="font-weight:500;">${esc(r.server_name)}</div>
          <div>${clanHtml}</div>
        </td>
        <td>
          <div>${esc(mapLine)}</div>
          <div class="small-sub text-dim">${esc(zoneLine)}</div>
        </td>
        <td>
          <div style="font-weight:600;color:var(--accent-hover);">${fmt(pow)}</div>
          <div class="small-sub text-dim">${statsTxt}</div>
          ${charmLine}
        </td>
        <td>
          <div style="font-weight:600;">${esc(goalTxt)}</div>
          <div class="small-sub text-dim">${ctx.mode === 'solo_split' ? '👤 Tách khu' : '🏰 Theo Bang'}</div>
        </td>
        <td>
          ${stBadge}
          <div class="small-sub text-dim" style="max-width:215px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;" title="${esc(priv.maskText(subStatus))}">${esc(priv.maskText(subStatus))}</div>
        </td>
        <td><div class="act-row">${actionsHtml}</div></td>
      </tr>`;
  }

  return { nativeStationOf, nativeShortLabel, borrowKindOf, renderOriginBadgeHtml, renderTableRowHtml };
})();
