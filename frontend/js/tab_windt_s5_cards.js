// Khung Màu Bang cho Trạm 5 · Up Tự Do (setup Map + Khu trực tiếp trên từng khung Bang)
window.MX = window.MX || {};

window.MX.WinDtStage5Cards = (function () {
  const dirtyDrafts = new Map(); // clan_name -> { mapId, zoneId } survives 1s SSE ticks until saved!
  const state = {
    squads: [],
    hooks: null,
    lastHtmlSig: '',
    pointerHoldUntil: 0,
  };

  function mapOpts(curId) {
    if (typeof window.MX.renderAllMapOptions === 'function') {
      return window.MX.renderAllMapOptions(curId, '');
    }
    return `<option value="${curId}">Map ${curId}</option>`;
  }

  function isEditingInside(el) {
    if (!el) return false;
    const ae = document.activeElement;
    if (!ae || !el.contains(ae)) return false;
    const tag = (ae.tagName || '').toUpperCase();
    return tag === 'INPUT' || tag === 'SELECT' || tag === 'TEXTAREA';
  }

  function bindDelegatedEvents(box) {
    if (!box || box.dataset.s5Bound === '1') return;
    box.dataset.s5Bound = '1';

    box.addEventListener('pointerdown', (e) => {
      if (e.target.closest('button[data-s5act]')) {
        state.pointerHoldUntil = Date.now() + 500;
      }
    }, true);

    const recordDraftFromTarget = (target) => {
      const row = target && target.closest ? target.closest('.s5-spot-row') : null;
      if (!row) return;
      const cn = row.dataset.clan;
      const mSel = row.querySelector('.s5-c-map');
      const zInp = row.querySelector('.s5-c-zone');
      if (!cn || !mSel || !zInp) return;
      const m = parseInt(mSel.value, 10);
      const z = parseInt(zInp.value, 10);
      dirtyDrafts.set(cn, { mapId: Number.isNaN(m) ? 19 : m, zoneId: Number.isNaN(z) ? -1 : z });
      const saveBtn = row.querySelector('button[data-s5act="save_spot"]');
      if (saveBtn && !saveBtn.textContent.includes('*')) saveBtn.textContent = '💾 Lưu *';
    };

    box.addEventListener('change', (e) => {
      if (e.target.classList.contains('s5-c-map') || e.target.classList.contains('s5-c-zone')) {
        recordDraftFromTarget(e.target);
      }
    });
    box.addEventListener('input', (e) => {
      if (e.target.classList.contains('s5-c-zone')) {
        recordDraftFromTarget(e.target);
      }
    });

    box.addEventListener('click', async (e) => {
      const btn = e.target.closest('button[data-s5act]');
      if (!btn || btn.disabled) return;
      state.pointerHoldUntil = 0;
      const sqIdx = parseInt(btn.dataset.sq, 10);
      const sq = state.squads[sqIdx];
      if (!sq) return;
      const act = btn.dataset.s5act;
      const priv = window.MX.privacy;
      const hooks = state.hooks;

      if (act === 'filter') {
        const disp = priv.isOn() ? `Bang #${sqIdx + 1}` : sq.clan_name;
        if (hooks && hooks.onFilterClan) hooks.onFilterClan(sq, disp);
        return;
      }
      if (act === 'save_spot' || act === 'clear_spot') {
        if (document.activeElement && box.contains(document.activeElement) && document.activeElement.blur) {
          document.activeElement.blur();
        }
        const card = btn.closest('.s4-squad-card');
        const mid = act === 'clear_spot' ? -1 : parseInt(card?.querySelector('.s5-c-map')?.value, 10);
        const zid = act === 'clear_spot' ? -1 : parseInt(card?.querySelector('.s5-c-zone')?.value, 10);
        btn.disabled = true;
        try {
          await window.MX.api.SetStage5ClanSpot(
            sq.clan_name,
            Number.isNaN(mid) ? -1 : mid,
            Number.isNaN(zid) ? -1 : zid
          );
          dirtyDrafts.delete(sq.clan_name);
          state.lastHtmlSig = '';
          await window.MX.refreshBootstrap();
          render(box, window.MX.state && window.MX.state.windt, hooks, true);
          window.MX.toast(
            act === 'clear_spot'
              ? `↺ Đã trả Bang ${priv.isOn() ? '•••' : sq.clan_name} về bãi mặc định Trạm 5.`
              : `✅ Đã lưu bãi Bang ${priv.isOn() ? '•••' : sq.clan_name}: Map ${mid} · ${zid >= 0 ? `K${zid}` : 'Tự gom trống'}!`,
            'ok'
          );
        } catch (err) {
          window.MX.toast(String(err), 'err');
        } finally {
          btn.disabled = false;
        }
        return;
      }
      if (act === 'scan') {
        btn.disabled = true;
        try {
          const n = await window.MX.api.ScanWinDtStage5Clans(sq.account_ids || []);
          window.MX.toast(n > 0 ? `🔍 Đang quét Bang ẩn cho ${n} acc...` : 'Không có acc nào cần quét.', n > 0 ? 'ok' : 'info');
          state.lastHtmlSig = '';
          await window.MX.refreshBootstrap();
        } catch (err) {
          window.MX.toast(String(err), 'err');
        } finally {
          btn.disabled = false;
        }
        return;
      }
      if (hooks && hooks.onRunBulk) await hooks.onRunBulk(act, sq.account_ids || [], btn);
    });
  }

  function render(box, snap, hooks, force) {
    if (!box) return;
    bindDelegatedEvents(box);
    state.hooks = hooks || state.hooks;
    if (!force && (box.matches(':active') || isEditingInside(box) || Date.now() < state.pointerHoldUntil)) return;
    const esc = window.MX.esc;
    const priv = window.MX.privacy;
    const s4UI = window.MX.WinDtStage4UI;
    const squads = (snap && snap.stage5_squads) || [];
    state.squads = squads;
    const rows = (snap && snap.rows) || [];
    const rowById = new Map();
    const rowIdxById = new Map();
    rows.forEach((r, i) => {
      if (r && r.account) { rowById.set(r.account.id, r); rowIdxById.set(r.account.id, i + 1); }
    });

    if (squads.length === 0) {
      const emptyHtml = `
        <div class="s4-empty">
          <div style="font-size:24px;margin-bottom:6px;">⚡</div>
          <b>Trạm 5 · Up Tự Do đang trống.</b><br/>
          Bấm <b>＋ Nhập Acc</b> (nhận cả <code>tk|mk|sv</code> và <code>User|sv</code>) rồi bấm <b>🔍 Quét Bang</b> để tự tách khung màu theo Bang, hoặc chuyển sang <b>👤 Tách 1 Acc / 1 Khu</b>!
        </div>`;
      if (force || state.lastHtmlSig !== emptyHtml) {
        state.lastHtmlSig = emptyHtml;
        box.innerHTML = emptyHtml;
      }
      return;
    }

    const fmt = (n) => (window.MX.fmtPower ? window.MX.fmtPower(n) : String(n || 0));
    const rUI = window.MX.WinDtStage5Rows;
    const cfg = (snap && snap.config) || {};
    const cardsHtml = squads.map((sq, sqIdx) => {
      const col = s4UI ? s4UI.getColor(sq.color_idx, sq.unknown_clan) : { hex: '#22d3ee', bg: 'rgba(34,211,238,0.12)', border: 'rgba(34,211,238,0.45)' };
      const dispClan = sq.unknown_clan
        ? 'Chưa đồng bộ / Không có Bang'
        : (priv.isOn() ? `Bang #${sqIdx + 1} (•••)` : sq.clan_name);
      const runningIds = [];
      const membersHtml = (sq.account_ids || []).map((id) => {
        const r = rowById.get(id);
        if (!r) return '';
        const a = r.account;
        const rt = r.runtime;
        const idx = rowIdxById.get(id) || 0;
        const kind = rUI ? rUI.borrowKindOf(cfg, r) : 'native';
        const isS5Run = Boolean(rt.running && (kind === 'native' || kind === 'borrowing'));
        if (isS5Run) runningIds.push(id);
        const nameDisp = priv.isOn()
          ? `Acc #${idx}${a.last_planet ? ` (${a.last_planet})` : ''}`
          : `${a.username}${rt.char_name ? ` · ${rt.char_name}` : ''}`;
        const pow = Math.max(Number(rt.power || 0), Number(a.reached_power || 0));
        const originTag = rUI ? rUI.renderOriginBadgeHtml(cfg, r, true) : '';
        const loc = kind === 'yielded'
          ? originTag
          : (isS5Run && rt.map_id >= 0
            ? `<span class="badge b-farm" style="font-size:10px;padding:1px 5px;">M${rt.map_id} K${rt.zone_id}</span>`
            : (kind === 'native' && a.done
              ? `<span class="badge b-done" style="font-size:10px;padding:1px 5px;">✓ XONG</span>`
              : `<span class="badge b-idle" style="font-size:10px;padding:1px 5px;">${fmt(pow)}</span>`));
        const liveTxt = kind === 'yielded'
          ? (rt.s5_yield_reason || 'Đang chạy mốc gốc')
          : (isS5Run
            ? priv.maskText((kind === 'borrowing' && rt.s5_yield_reason ? `${rt.s5_yield_reason} · ` : '') + (rt.status_text || `${rt.map_name || ''} K${rt.zone_id}`))
            : (kind !== 'native' && rt.s5_yield_reason
              ? rt.s5_yield_reason
              : (a.done ? 'Đạt mốc SM' : (a.map_id > 0 ? `Map riêng M${a.map_id}` : `M${sq.assigned_map_id} · ${sq.assigned_zone_id >= 0 ? `K${sq.assigned_zone_id}` : 'K trống'}`))));
        return `
          <div class="s4-member-row">
            <div class="s4-member-name" title="${esc(nameDisp)}">${esc(nameDisp)}${kind !== 'yielded' && originTag ? ` ${originTag}` : ''}</div>
            <div>${loc}</div>
            <div class="s4-member-st" title="${esc(liveTxt)}">${esc(liveTxt)}</div>
          </div>`;
      }).join('');

      const spotBadge = sq.has_custom_spot
        ? `<span class="badge b-sky" style="font-size:10.5px;">★ M${sq.assigned_map_id} · ${sq.assigned_zone_id >= 0 ? `K${sq.assigned_zone_id}` : 'Trống'}</span>`
        : `<span class="badge b-idle" style="font-size:10.5px;">M${sq.assigned_map_id} · ${sq.assigned_zone_id >= 0 ? `K${sq.assigned_zone_id}` : 'Trống'}</span>`;

      const draft = !sq.unknown_clan ? dirtyDrafts.get(sq.clan_name) : null;
      const dispMap = draft ? draft.mapId : sq.assigned_map_id;
      const dispZone = draft ? draft.zoneId : sq.assigned_zone_id;
      const spotEditor = !sq.unknown_clan
        ? `<div class="s5-spot-row" data-clan="${esc(sq.clan_name)}">
             <select class="s5-c-map" title="Chọn Map riêng cho Bang này">${mapOpts(dispMap)}</select>
             <input type="number" class="s5-c-zone" value="${dispZone}" min="-1" max="99" title="Khu riêng (-1 = tự gom khu trống chung)" />
             <button type="button" class="btn btn-xs btn-primary" data-s5act="save_spot" data-sq="${sqIdx}" title="Lưu bãi Map + Khu riêng cho Bang này">💾 Lưu${draft ? ' *' : ''}</button>
             ${sq.has_custom_spot ? `<button type="button" class="btn btn-xs btn-secondary" data-s5act="clear_spot" data-sq="${sqIdx}" title="Trả về Map/Khu mặc định Trạm 5">↺</button>` : ''}
           </div>`
        : '';

      return `
        <div class="s4-squad-card" data-squad="${esc(sq.squad_key)}" style="--s4-color:${col.hex};--s4-bg:${col.bg};--s4-border:${col.border};">
          <div class="s4-squad-head">
            <div class="s4-squad-title">
              <span class="s4-dot"></span>
              <span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap;" title="${esc(dispClan)}">${esc(dispClan)}</span>
              <span class="badge b-idle" style="font-size:10.5px;">${esc(sq.server_name || sq.server_id)}</span>
            </div>
            <div style="display:flex;align-items:center;gap:5px;">
              ${spotBadge}
              ${Number(sq.borrowed_count || 0) > 0 ? `<span class="badge b-sky" style="font-size:10px;" title="Số acc mượn từ Trạm 2/3/4 trong Bang này">+${sq.borrowed_count} ké</span>` : ''}
              ${Number(sq.yielded_count || 0) > 0 ? `<span class="badge b-warn" style="font-size:10px;" title="Số acc đang chạy mốc gốc (Trạm 5 tự nhường)">⏸ ${sq.yielded_count}</span>` : ''}
              <span class="badge" style="background:${col.bg};color:${col.hex};border:1px solid ${col.border};font-weight:700;">${sq.total} acc</span>
            </div>
          </div>
          ${spotEditor}
          <div class="s4-squad-actions">
            ${sq.unknown_clan ? `<button type="button" class="btn btn-xs btn-sky" data-s5act="scan" data-sq="${sqIdx}">🔍 Quét (${sq.total})</button>` : ''}
            <button type="button" class="btn btn-xs btn-primary" data-s5act="hl" data-sq="${sqIdx}">👻 Ẩn (${sq.total})</button>
            <button type="button" class="btn btn-xs btn-secondary" data-s5act="vis" data-sq="${sqIdx}">👁 Hiện</button>
            ${runningIds.length > 0 ? `<button type="button" class="btn btn-xs btn-danger-ghost" data-s5act="stop" data-sq="${sqIdx}">⏹ (${runningIds.length})</button>` : ''}
            <button type="button" class="btn btn-xs btn-secondary" data-s5act="filter" data-sq="${sqIdx}" style="margin-left:auto;" title="Xem ở Bảng Chi Tiết">🔎 Lọc</button>
          </div>
          <div class="s4-member-list">${membersHtml}</div>
        </div>
      `;
    }).join('');

    const fullHtml = `<div class="s4-grid">${cardsHtml}</div>`;
    if (!force && fullHtml === state.lastHtmlSig) return;

    const savedScroll = new Map();
    box.querySelectorAll('.s4-squad-card[data-squad]').forEach((card) => {
      const list = card.querySelector('.s4-member-list');
      if (list && list.scrollTop > 0) savedScroll.set(card.dataset.squad, list.scrollTop);
    });

    state.lastHtmlSig = fullHtml;
    box.innerHTML = fullHtml;
    if (savedScroll.size > 0) {
      box.querySelectorAll('.s4-squad-card[data-squad]').forEach((card) => {
        const prev = savedScroll.get(card.dataset.squad);
        const list = card.querySelector('.s4-member-list');
        if (prev && list) list.scrollTop = prev;
      });
    }
  }

  return { render, isEditingInside };
})();
