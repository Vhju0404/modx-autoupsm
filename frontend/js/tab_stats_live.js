// Thông Tin Úp Live — Chuẩn 100% gói server (Quái/phút, Lasthit, ACK%, 5 phút gần nhất, từng loại quái)
window.MX = window.MX || {};

window.MX.StatsLiveUI = (function () {
  let selectedId = '';

  function intFmt(v) {
    const n = Number(v || 0);
    return Number.isFinite(n) ? Math.round(n).toLocaleString('vi-VN') : '0';
  }

  function decFmt(v, digits = 1) {
    const n = Number(v || 0);
    const val = Number.isFinite(n) ? n : 0;
    return val.toLocaleString('vi-VN', { minimumFractionDigits: digits, maximumFractionDigits: digits });
  }

  function compact(v, exactBelow = 10000) {
    const n = Number(v || 0);
    if (!Number.isFinite(n)) return '0';
    const abs = Math.abs(n);
    if (abs >= 1e9) return decFmt(n / 1e9, 2).replace(/,00$/, '') + 'B';
    if (abs >= 1e6) return decFmt(n / 1e6, 1).replace(/,0$/, '') + 'M';
    if (abs >= exactBelow) {
      const k = n / 1e3;
      return (Math.abs(k) >= 100 ? Math.round(k).toLocaleString('vi-VN') : decFmt(k, 1).replace(/,0$/, '')) + 'k';
    }
    return intFmt(n);
  }

  function clock(sec) {
    const s = Math.max(0, Math.floor(Number(sec || 0)));
    const h = Math.floor(s / 3600);
    const m = Math.floor((s % 3600) / 60);
    const r = s % 60;
    const p = (x) => String(x).padStart(2, '0');
    return h > 0 ? `${p(h)}:${p(m)}:${p(r)}` : `${p(m)}:${p(r)}`;
  }

  function dur(sec) {
    const s = Math.max(0, Math.floor(Number(sec || 0)));
    const h = Math.floor(s / 3600);
    const m = Math.floor((s % 3600) / 60);
    if (h > 0) return `${h}g ${m}p`;
    if (m > 0) return `${m}p ${s % 60}s`;
    return `${s}s`;
  }

  function planetName(rt) {
    if (rt.planet === 'TĐ' || rt.gender === 0) return 'Trái Đất';
    if (rt.planet === 'NM' || rt.gender === 1) return 'Namek';
    if (rt.planet === 'XD' || rt.gender === 2) return 'Xayda';
    return '—';
  }

  function collectAllEntries() {
    const st = window.MX.state || {};
    const out = [];
    (st.rows || []).forEach((r) => {
      if (r.account && !['clan_leader', 'gold_mule'].includes(r.account.account_role)) {
        out.push({ row: r, zone: 'tab1' });
      }
    });
    ((st.windt && st.windt.rows) || []).forEach((r) => {
      if (r.account) out.push({ row: r, zone: 'windt' });
    });
    return out;
  }

  function pickEntry(entries) {
    if (!entries.length) return { entry: null, idx: -1 };
    if (selectedId) {
      const idx = entries.findIndex((e) => e.row.account.id === selectedId);
      if (idx >= 0) return { entry: entries[idx], idx };
    }
    const runIdx = entries.findIndex((e) => e.row.runtime && e.row.runtime.running);
    const idx = runIdx >= 0 ? runIdx : 0;
    selectedId = entries[idx].row.account.id;
    return { entry: entries[idx], idx };
  }

  function selectAccount(id) {
    selectedId = id || '';
    if (window.MX.LootTab) window.MX.LootTab.render();
  }

  async function doAction(act, id, zone) {
    try {
      if (act === 'show') {
        await window.MX.api.SwitchAccountMode([id], true);
        window.MX.toast('👁 Mở cửa sổ 30 FPS (0ms ngắt mạng, không out game)!', 'ok');
      } else if (act === 'hide') {
        await window.MX.api.SwitchAccountMode([id], false);
        window.MX.toast('👻 Chuyển chạy ẩn ~3MB RAM (0ms ngắt mạng, giữ nguyên phiên)!', 'ok');
      } else if (act === 'pause' || act === 'resume') {
        await window.MX.api.SendHotCommand([id], act, '');
        window.MX.toast(act === 'pause' ? '⏸ Đã tạm dừng auto.' : '▶ Đã tiếp tục auto.', 'ok');
      } else if (act === 'stop') {
        if (zone === 'windt') await window.MX.api.StopWinDtAccounts([id]);
        else await window.MX.api.StopSelected([id]);
        window.MX.toast('⏹ Đã dừng tài khoản.', 'info');
      } else if (act === 'reset_stats') {
        await window.MX.api.SendHotCommand([id], 'reset_stats', '');
        window.MX.toast('↺ Đã đặt lại bộ đếm từ đầu!', 'ok');
      }
    } catch (err) {
      window.MX.toast(String(err), 'err');
    }
  }

  function renderInto(container) {
    if (!container) return;
    const esc = window.MX.esc;
    const priv = window.MX.privacy;
    const entries = collectAllEntries();
    if (!entries.length) {
      container.innerHTML = `<div class="card" style="text-align:center;padding:32px;color:var(--text-dim);">Chưa có tài khoản nào — thêm tài khoản ở <b>Dàn Clone</b> hoặc <b>Setup Tới Win DT</b> để xem Thông Tin Úp trực tiếp.</div>`;
      return;
    }

    const { entry, idx } = pickEntry(entries);
    const r = entry.row;
    const a = r.account;
    const rt = r.runtime || {};
    const s = rt.train_stats || {};
    const running = Boolean(rt.running);
    const inGame = running && rt.connected && Boolean(rt.char_name);

    const pillsHtml = entries.length > 1
      ? `<div class="up-acc-pills">${entries.map((e, i) => {
          const er = e.row;
          const ert = er.runtime || {};
          const es = ert.train_stats || {};
          const isRun = Boolean(ert.running);
          const active = er.account.id === a.id ? 'active' : '';
          const name = priv.isOn()
            ? (e.zone === 'windt' ? `WinDT #${i + 1}` : `Acc #${i + 1}`)
            : (ert.char_name || er.account.username);
          const rateTag = isRun ? `${Math.round(es.mobs_per_min || 0)} q/p` : 'dừng';
          const zBadge = e.zone === 'windt' ? `<span class="up-pill-zone">WinDT</span>` : '';
          return `<button type="button" class="up-acc-pill ${active}" data-up-pick="${esc(er.account.id)}">
            <span class="up-pill-idx">${i + 1}</span>
            <span class="up-dot ${isRun ? (ert.paused ? 'warn' : 'on') : 'off'}"></span>
            <span class="up-pill-name">${esc(name)}</span>${zBadge}
            <span class="up-pill-meta">${esc(er.server_name || er.account.server_id)} · ${rateTag}</span>
          </button>`;
        }).join('')}</div>`
      : '';

    const dispName = priv.isOn()
      ? (entry.zone === 'windt' ? `WinDT #${idx + 1}` : priv.accAlias(a.username, a.id))
      : (rt.char_name || a.username);
    const hpMax = Math.max(1, Number(rt.hp_max || rt.hp || 1));
    const hpPct = Math.max(0, Math.min(100, Math.round((Number(rt.hp || 0) / hpMax) * 100)));
    const mpMax = Math.max(1, Number(rt.mp_max || rt.mp || 1));
    const mpPct = Math.max(0, Math.min(100, Math.round((Number(rt.mp || 0) / mpMax) * 100)));
    const locText = inGame
      ? `${rt.map_name || ('Map ' + rt.map_id)} khu ${rt.zone_id >= 0 ? rt.zone_id : '—'}`
      : 'Chưa vào game';
    const dotCls = running ? (rt.paused ? 'warn' : 'on') : 'off';
    const stText = priv.maskText(running ? (rt.status_text || 'Đang úp') : (rt.fsm_state === 'ERROR' ? (rt.last_error || 'Lỗi') : 'Đang dừng'));
    const runSec = running && rt.started_at > 0 ? Math.max(0, Math.floor((Date.now() - rt.started_at) / 1000)) : Number(s.elapsed_sec || 0);

    const ctrlHtml = running
      ? `<button type="button" class="btn btn-xs btn-secondary" data-up-act="${rt.paused ? 'resume' : 'pause'}" data-up-id="${esc(a.id)}" data-up-zone="${entry.zone}">${rt.paused ? '▶ Tiếp tục' : '⏸ Dừng auto'}</button>
         ${rt.headless
           ? `<button type="button" class="btn btn-xs btn-sky" data-up-act="show" data-up-id="${esc(a.id)}" data-up-zone="${entry.zone}" title="Mở cửa sổ 30 FPS — 0ms ngắt mạng, không out game">👁 Hiện game</button>`
           : `<button type="button" class="btn btn-xs btn-secondary" data-up-act="hide" data-up-id="${esc(a.id)}" data-up-zone="${entry.zone}" title="Ẩn về chạy ngầm — 0ms ngắt mạng, không out game">👻 Ẩn game</button>`}
         <button type="button" class="btn btn-xs btn-danger-ghost" data-up-act="stop" data-up-id="${esc(a.id)}" data-up-zone="${entry.zone}">⏹ Đóng game</button>`
      : `<button type="button" class="btn btn-xs btn-primary" data-up-act="show" data-up-id="${esc(a.id)}" data-up-zone="${entry.zone}">👁 Chạy hiện</button>
         <button type="button" class="btn btn-xs btn-sky" data-up-act="hide" data-up-id="${esc(a.id)}" data-up-zone="${entry.zone}">👻 Chạy ẩn</button>`;

    const cdMs = Number(s.effective_cd_ms || 0);
    const mgMs = Number(s.extra_margin_ms || 0);
    const paceText = cdMs > 0
      ? `${decFmt(cdMs / 1000, 3)} giây / đòn (mg=${mgMs}ms)`
      : 'đang đo nhịp...';

    const mobList = Array.isArray(s.mob_breakdown) ? s.mob_breakdown : [];
    const mobRowsHtml = mobList.length
      ? mobList.map((m) => `
          <div class="up-row">
            <span class="up-k">${esc(m.name || ('Quái #' + m.template_id))}</span>
            <span class="up-v up-mono">chạm ${intFmt(m.touches)}, last ${intFmt(m.lasthits)}, ${decFmt(m.hits_per_mob, 1)} đòn</span>
          </div>`).join('')
      : `<div class="up-empty">Chưa ghi nhận đòn đánh nào lên quái.</div>`;

    const relogExtra = (s.relogs || 0) > 0 ? ` <span class="text-dim">(relog ${s.relogs})</span>` : '';

    container.innerHTML = `
      ${pillsHtml}
      <div class="up-hero-card">
        <div class="up-hero-top">
          <div class="up-identity">
            <span class="up-idx-badge">${idx + 1}</span>
            <span class="up-char-name">${esc(dispName)}</span>
            <span class="up-meta-sub">${esc(planetName(rt))}, ${esc(r.server_name || a.server_id)}</span>
            <span class="up-live-pill ${dotCls}"><span class="up-dot ${dotCls}"></span>${esc(stText)}</span>
          </div>
          <div class="up-hero-actions">${ctrlHtml}</div>
        </div>
        <div class="up-res-strip">
          <div class="up-res-item"><div class="up-res-lbl">Sức mạnh</div><div class="up-res-val up-mono">${intFmt(Math.max(Number(rt.power || 0), Number(a.reached_power || 0)))}</div></div>
          <div class="up-res-item up-res-bar"><div class="up-res-lbl">HP</div><div class="up-res-val up-mono">${compact(rt.hp, 1000)} / ${compact(rt.hp_max, 1000)}</div><div class="up-bar"><span class="up-bar-fill hp" style="width:${hpPct}%"></span></div></div>
          <div class="up-res-item up-res-bar"><div class="up-res-lbl">KI</div><div class="up-res-val up-mono">${compact(rt.mp, 1000)} / ${compact(rt.mp_max, 1000)}</div><div class="up-bar"><span class="up-bar-fill mp" style="width:${mpPct}%"></span></div></div>
          <div class="up-res-item"><div class="up-res-lbl">Vàng</div><div class="up-res-val up-mono up-val-gold">${compact(rt.gold, 1000)}</div></div>
          <div class="up-res-item"><div class="up-res-lbl">Ngọc xanh</div><div class="up-res-val up-mono">${intFmt(rt.gem)}</div></div>
          <div class="up-res-item"><div class="up-res-lbl">Hồng ngọc</div><div class="up-res-val up-mono">${intFmt(rt.gem_lock)}</div></div>
          <div class="up-res-item up-res-loc"><div class="up-res-lbl">Vị trí</div><div class="up-res-val">${esc(locText)}</div></div>
          <div class="up-res-item"><div class="up-res-lbl">Đã chạy</div><div class="up-res-val up-mono">${dur(runSec)}</div></div>
        </div>
      </div>

      <div class="up-panel">
        <div class="up-toolbar">
          <div class="up-timer">
            <span class="text-dim">Thời gian úp</span>
            <strong class="up-clock">${clock(s.elapsed_sec)}</strong>
          </div>
          <div class="up-toolbar-btns">
            <button type="button" class="btn btn-xs btn-secondary" data-up-act="reset_stats" data-up-id="${esc(a.id)}" data-up-zone="${entry.zone}">↺ Đếm lại từ đầu</button>
          </div>
        </div>

        <div class="up-kpi-grid">
          <div class="up-kpi">
            <div class="up-kpi-lbl">Sức mạnh đã úp</div>
            <div class="up-kpi-val up-val-orange">${compact(s.gained_power, 10000)}</div>
            <div class="up-kpi-sub">${compact(s.power_per_hour, 10000)} mỗi giờ</div>
          </div>
          <div class="up-kpi">
            <div class="up-kpi-lbl">Vàng đã úp</div>
            <div class="up-kpi-val up-val-gold">${compact(s.gained_gold, 10000)}</div>
            <div class="up-kpi-sub">${compact(s.gold_per_hour, 10000)} mỗi giờ</div>
          </div>
          <div class="up-kpi">
            <div class="up-kpi-lbl">Quái hạ</div>
            <div class="up-kpi-val">${intFmt(s.mobs_killed)}</div>
            <div class="up-kpi-sub">${Math.round(s.mobs_per_min || 0)} mỗi phút</div>
          </div>
          <div class="up-kpi">
            <div class="up-kpi-lbl">Lasthit quái</div>
            <div class="up-kpi-val">${intFmt(s.mob_lasthits)}</div>
            <div class="up-kpi-sub">${Math.round(s.lasthits_per_min || 0)} mỗi phút</div>
          </div>
        </div>

        <div class="up-cols">
          <div class="up-col">
            <div class="up-sec-title">Đã úp được</div>
            <div class="up-list">
              <div class="up-row"><span class="up-k">Vàng</span><span class="up-v up-val-gold up-mono">${intFmt(s.gained_gold)}</span></div>
              <div class="up-row sub"><span class="up-k">Vàng / 1h</span><span class="up-v up-val-green up-mono">${intFmt(s.gold_per_hour)}</span></div>
              <div class="up-row"><span class="up-k">SM</span><span class="up-v up-val-orange up-mono">${intFmt(s.gained_power)}</span></div>
              <div class="up-row sub"><span class="up-k">SM / 1h</span><span class="up-v up-val-green up-mono">${intFmt(s.power_per_hour)}</span></div>
              <div class="up-row"><span class="up-k">TN</span><span class="up-v up-mono">${intFmt(s.gained_potential)}</span></div>
              <div class="up-row sub"><span class="up-k">TN / 1h</span><span class="up-v up-val-green up-mono">${intFmt(s.potential_per_hour)}</span></div>
              <div class="up-row"><span class="up-k">Quái hạ</span><span class="up-v up-mono">${intFmt(s.mobs_killed)}</span></div>
              <div class="up-row sub"><span class="up-k">Quái hạ / phút</span><span class="up-v up-val-green up-mono">${Math.round(s.mobs_per_min || 0)}</span></div>
              <div class="up-row sub"><span class="up-k">Quái hạ / 1h</span><span class="up-v up-val-green up-mono">${intFmt(s.mobs_per_hour)}</span></div>
              <div class="up-row"><span class="up-k">Nhặt được</span><span class="up-v up-mono">${intFmt(s.items_picked)} món</span></div>
              <div class="up-row"><span class="up-k">Chết</span><span class="up-v up-mono">${intFmt(s.deaths)} lần${relogExtra}</span></div>
            </div>

            <div class="up-sec-title" style="margin-top:16px;">5 phút gần nhất</div>
            <div class="up-list">
              <div class="up-row"><span class="up-k">Quái hạ / phút</span><span class="up-v up-mono">${decFmt(s.recent_5m_mobs_per_min, 1)}</span></div>
              <div class="up-row"><span class="up-k">Đòn gửi / phút</span><span class="up-v up-mono">${decFmt(s.recent_5m_shots_per_min, 1)}</span></div>
              <div class="up-row"><span class="up-k">Máy chủ nhận</span><span class="up-v up-mono">${Math.round(s.recent_5m_ack_pct || 0)}% số đòn</span></div>
            </div>
          </div>

          <div class="up-col">
            <div class="up-sec-title">Đòn đánh</div>
            <div class="up-list">
              <div class="up-row"><span class="up-k">Chạm quái</span><span class="up-v up-mono">${decFmt(s.touches_per_min, 1)} / phút (tổng ${intFmt(s.mob_touches)})</span></div>
              <div class="up-row"><span class="up-k">Lasthit quái</span><span class="up-v up-mono">${decFmt(s.lasthits_per_min, 1)} / phút (tổng ${intFmt(s.mob_lasthits)})</span></div>
              <div class="up-row"><span class="up-k">Chạm quái (Đệ)</span><span class="up-v up-mono">${decFmt(s.pet_touches_per_min, 1)} / phút (tổng ${intFmt(s.pet_touches)})</span></div>
              <div class="up-row"><span class="up-k">Lasthit quái (Đệ)</span><span class="up-v up-mono">${decFmt(s.pet_lasthits_per_min, 1)} / phút (tổng ${intFmt(s.pet_lasthits)})</span></div>
              <div class="up-row"><span class="up-k">Đòn / quái</span><span class="up-v up-mono">${decFmt(s.hits_per_mob, 1)} trúng, ${decFmt(s.shots_per_mob, 1)} gửi</span></div>
              <div class="up-row"><span class="up-k">1 cú chết</span><span class="up-v up-mono">${decFmt(s.one_shot_pct, 1)}% (${intFmt(s.one_shot_kills)}/${intFmt(s.mob_lasthits)})</span></div>
              <div class="up-row"><span class="up-k">Trúng chưa chết</span><span class="up-v up-mono">${decFmt(s.hit_not_dead_pct, 1)}%</span></div>
              <div class="up-row"><span class="up-k">Hụt</span><span class="up-v up-mono">${decFmt(s.miss_pct, 1)}%</span></div>
              <div class="up-row"><span class="up-k">Đòn thừa (quái đã chết)</span><span class="up-v up-mono">${decFmt(s.corpse_shot_pct, 1)}%</span></div>
              <div class="up-row"><span class="up-k">Server không nhận</span><span class="up-v up-mono">${decFmt(s.unack_pct, 1)}%</span></div>
              <div class="up-row"><span class="up-k">Nhịp đánh</span><span class="up-v up-mono">${esc(paceText)}</span></div>
            </div>

            <div class="up-sec-title" style="margin-top:16px;">Từng loại quái</div>
            <div class="up-list">${mobRowsHtml}</div>
          </div>
        </div>
      </div>`;

    container.querySelectorAll('[data-up-pick]').forEach((btn) => {
      btn.onclick = () => selectAccount(btn.dataset.upPick);
    });
    container.querySelectorAll('[data-up-act]').forEach((btn) => {
      btn.onclick = () => doAction(btn.dataset.upAct, btn.dataset.upId, btn.dataset.upZone);
    });
  }

  return { renderInto, selectAccount };
})();
