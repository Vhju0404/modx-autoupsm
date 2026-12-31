// Tab 4 (cuối menu trái): 📚 Auto Học Skill — Tool độc lập 100%, mặc định TẮT, 0 tốn ngọc
window.MX = window.MX || {};

window.MX.SkillTab = (function () {
  const ui = {
    initialized: false,
    subTab: 'accounts', // 'accounts' | 'config'
    filter: 'all', // all | running | waiting | done | error
    search: '',
    selected: new Set(),
    cfgRenderedOnce: false,
  };

  function getSnap() {
    return (window.MX.state && window.MX.state.skill_tool) || { config: {}, rows: [], summary: {} };
  }

  function serverOpts(sel) {
    return (window.MX.state.servers || []).map((s) =>
      `<option value="${window.MX.esc(s.id)}" ${s.id === sel ? 'selected' : ''}>${window.MX.esc(s.name)}</option>`
    ).join('');
  }

  function proxyOpts(sel) {
    const privOn = window.MX.privacy.isOn();
    const out = [
      `<option value="auto" ${sel === 'auto' ? 'selected' : ''}>Tự động phân bổ (Proxy Manager)</option>`,
      `<option value="home" ${sel === 'home' ? 'selected' : ''}>Home (IP gốc máy)</option>`,
      `<option value="custom" ${sel === 'custom' ? 'selected' : ''}>🌐 Proxy riêng (nhập bên dưới)</option>`,
    ];
    (window.MX.state.proxies || []).forEach((p, idx) => {
      const lbl = privOn ? `Proxy #${idx + 1} (••• · ${p.status})` : `${p.host}:${p.port} (${p.status})`;
      out.push(`<option value="${window.MX.esc(p.id)}" ${p.id === sel ? 'selected' : ''}>${window.MX.esc(lbl)}</option>`);
    });
    return out.join('');
  }

  function fmtRemTime(readyAtMs) {
    const rem = Math.max(0, Number(readyAtMs || 0) - Date.now());
    if (rem <= 0) return 'Tới giờ nhận';
    const totalSec = Math.ceil(rem / 1000);
    const h = Math.floor(totalSec / 3600);
    const m = Math.floor((totalSec % 3600) / 60);
    const s = totalSec % 60;
    if (h > 0) return `${h}g ${m}p`;
    if (m > 0) return `${m}p ${s}s`;
    return `${s}s`;
  }

  function render(force) {
    const root = document.getElementById('tab-skill');
    if (!root) return;
    if (!ui.initialized) {
      root.innerHTML = `
        <div class="skill-banner">
          <div>
            <b>📚 AUTO HỌC SKILL ĐỘC LẬP — Quy Lão · Guru · Vua Vegeta (0 Tốn Ngọc · Mặc Định Tắt)</b><br/>
            <span>Dữ liệu &amp; luồng chạy tách biệt 100% khỏi Tab 1 và Win DT. Đặt học xong tự ngủ nhường luồng → tới giờ tự bật lại nhận skill. Thiếu TN/SM tự báo rõ và dừng, không ảnh hưởng cày quái hay làm NV.</span>
          </div>
          <span class="badge b-idle" id="skl-mode-pill">● Đang Tắt (Thủ công)</span>
        </div>

        <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap;flex-shrink:0;">
          <div class="subtab-bar" id="skl-subtabs">
            <button type="button" class="subtab-btn active" data-sub="accounts">📋 Dàn Acc Học Skill (<span id="skl-cnt-tab">0</span>)</button>
            <button type="button" class="subtab-btn" data-sub="config">⚙️ Bảng Kỹ Năng &amp; Cài Đặt (<span id="skl-plan-cnt">0</span> skill)</button>
          </div>
          <span class="small-sub" id="skl-kpi-line">Tổng: 0 · Đang chạy: 0/5 · Chờ nhận: 0 · Xong: 0 · Thiếu TN/Lỗi: 0</span>
        </div>

        <div id="skl-view-accounts" style="display:flex;flex-direction:column;gap:8px;flex:1;min-height:0;">
          <div class="toolbar">
            <div class="toolbar-group">
              <input type="text" id="skl-search" placeholder="🔍 Tìm tài khoản, nhân vật, skill..." style="width:205px;" />
              <div class="chip-bar" id="skl-chips">
                <button class="chip active" data-f="all">Tất cả</button>
                <button class="chip" data-f="running">Đang chạy</button>
                <button class="chip" data-f="waiting">⏳ Chờ nhận</button>
                <button class="chip" data-f="done">✓ Xong</button>
                <button class="chip" data-f="error">⚠ Thiếu TN / Lỗi</button>
              </div>
            </div>
            <div class="toolbar-group">
              <label style="display:inline-flex;align-items:center;gap:5px;font-size:12px;color:var(--text-dim);margin:0;">
                🚀 Luồng:
                <input type="number" id="skl-max-tabs" value="5" min="1" max="500" style="width:54px;padding:3px 6px;" title="Số luồng Học Skill chạy song song tối đa (1–500)" />
              </label>
              <button class="btn btn-primary btn-sm" id="btn-skl-auto-vis">🔄 Xoay Hiện</button>
              <button class="btn btn-sky btn-sm" id="btn-skl-auto-hl">🔄 Xoay Ẩn</button>
              <button class="btn btn-danger-ghost btn-sm" id="btn-skl-auto-stop" style="display:none;">⏸ Dừng Xoay</button>
              <button class="btn btn-secondary btn-sm" id="btn-skl-add">＋ Nhập Acc</button>
              <button class="btn btn-secondary btn-sm" id="btn-skl-imp-t1" title="Chép toàn bộ danh sách acc từ Tab 1 sang (không đụng Tab 1)">⤓ Lấy Tab 1</button>
              <button class="btn btn-secondary btn-sm" id="btn-skl-imp-wdt" title="Chép toàn bộ danh sách acc từ Win DT sang (không đụng Win DT)">⤓ Lấy Win DT</button>
              <button class="btn btn-sky btn-sm" id="btn-skl-run-hl">👻 Chạy Ẩn</button>
              <button class="btn btn-secondary btn-sm" id="btn-skl-run-vis">👁 Chạy Hiện</button>
              <button class="btn btn-danger-ghost btn-sm" id="btn-skl-stop">⏹ Dừng</button>
              <button class="btn btn-secondary btn-sm" id="btn-skl-reset">↺ Reset</button>
              <button class="btn btn-secondary btn-sm" id="btn-skl-export">⤓ Xuất</button>
              <button class="btn btn-danger btn-sm" id="btn-skl-del" disabled>🗑 Xóa</button>
            </div>
          </div>
          <div class="table-wrap" style="flex:1;min-height:200px;">
            <table class="data-table">
              <thead>
                <tr>
                  <th style="width:24px;"><input type="checkbox" id="skl-chk-all" /></th>
                  <th style="width:28px;">#</th>
                  <th>Tài khoản / Nhân vật</th>
                  <th>Server · Hành tinh</th>
                  <th>SM · Tiềm năng</th>
                  <th>Skill đang chờ / hẹn giờ</th>
                  <th>Trạng thái</th>
                  <th style="width:110px;">Thao tác</th>
                </tr>
              </thead>
              <tbody id="skl-tbody"></tbody>
            </table>
          </div>
        </div>

        <div id="skl-view-config" style="display:none;flex-direction:column;gap:10px;overflow:auto;"></div>
      `;
      bindStaticEvents();
      ui.initialized = true;
    }

    paintAccounts();
    if (ui.subTab === 'config' && (force || !ui.cfgRenderedOnce)) {
      renderConfigView();
      ui.cfgRenderedOnce = true;
    }
  }

  function bindStaticEvents() {
    document.getElementById('skl-subtabs').addEventListener('click', (e) => {
      const btn = e.target.closest('.subtab-btn');
      if (!btn) return;
      ui.subTab = btn.dataset.sub;
      document.querySelectorAll('#skl-subtabs .subtab-btn').forEach((b) => b.classList.toggle('active', b === btn));
      document.getElementById('skl-view-accounts').style.display = ui.subTab === 'accounts' ? 'flex' : 'none';
      document.getElementById('skl-view-config').style.display = ui.subTab === 'config' ? 'flex' : 'none';
      if (ui.subTab === 'config') {
        renderConfigView();
        ui.cfgRenderedOnce = true;
      }
    });

    document.getElementById('skl-search').oninput = (e) => { ui.search = e.target.value; paintAccounts(); };
    document.getElementById('skl-chips').addEventListener('click', (e) => {
      const btn = e.target.closest('.chip');
      if (!btn) return;
      ui.filter = btn.dataset.f;
      document.querySelectorAll('#skl-chips .chip').forEach((c) => c.classList.toggle('active', c === btn));
      paintAccounts();
    });

    document.getElementById('skl-chk-all').onchange = (e) => {
      const rows = getFilteredRows();
      if (e.target.checked) rows.forEach((r) => ui.selected.add(r.account.id));
      else rows.forEach((r) => ui.selected.delete(r.account.id));
      paintAccounts();
    };

    document.getElementById('skl-tbody').addEventListener('change', (e) => {
      const chk = e.target.closest('.skl-chk');
      if (!chk) return;
      if (chk.checked) ui.selected.add(chk.dataset.id);
      else ui.selected.delete(chk.dataset.id);
      updateDelBtn();
    });

    document.getElementById('skl-tbody').addEventListener('click', async (e) => {
      const btn = e.target.closest('button[data-act]');
      if (!btn) return;
      const id = btn.dataset.id;
      const act = btn.dataset.act;
      try {
        if (act === 'hl') await window.MX.api.StartSkillHeadless([id]);
        else if (act === 'vis') await window.MX.api.StartSkillVisible([id]);
        else if (act === 'stop') await window.MX.api.StopSkillAccounts([id]);
        else if (act === 'focus') await window.MX.api.FocusWindow(id);
        else if (act === 'show_0ms' || act === 'peek') {
          await window.MX.api.SwitchAccountMode([id], true);
          window.MX.toast('👁 Mở cửa sổ 30 FPS Học Skill (0ms ngắt mạng — đóng X tự ẩn lại)!', 'ok');
        } else if (act === 'hide_0ms') {
          await window.MX.api.SwitchAccountMode([id], false);
          window.MX.toast('👻 Chuyển chạy ẩn Học Skill (0ms ngắt mạng, giữ nguyên phiên)!', 'ok');
        }
      } catch (err) { window.MX.toast(String(err), 'err'); }
    });

    const targetIds = () => {
      const sel = Array.from(ui.selected);
      if (sel.length > 0) return sel;
      return getFilteredRows().map((r) => r.account.id);
    };

    document.getElementById('skl-max-tabs').onchange = async (e) => {
      const n = Math.max(1, Math.min(500, parseInt(e.target.value, 10) || 5));
      e.target.value = String(n);
      try {
        await window.MX.api.SetSkillMaxTabs(n);
        window.MX.toast(`🚀 Đã lưu Luồng Học Skill = ${n} tab.`, 'ok');
      } catch (err) { window.MX.toast(String(err), 'err'); }
    };
    document.getElementById('btn-skl-auto-vis').onclick = async () => {
      const plan = (getSnap().config && getSnap().config.learn_skill_plan) || [];
      if (!plan.length) { window.MX.toast('⚠️ Chưa chọn kỹ năng nào trong tab "⚙️ Bảng Kỹ Năng & Cài Đặt"!', 'info'); return; }
      try {
        await window.MX.api.SetSkillAutoRunning(true, 'visible');
        window.MX.toast('🔄 Bật Auto Xoay Vòng Học Skill (Chạy Hiện)!', 'ok');
      } catch (e) { window.MX.toast(String(e), 'err'); }
    };
    document.getElementById('btn-skl-auto-hl').onclick = async () => {
      const plan = (getSnap().config && getSnap().config.learn_skill_plan) || [];
      if (!plan.length) { window.MX.toast('⚠️ Chưa chọn kỹ năng nào trong tab "⚙️ Bảng Kỹ Năng & Cài Đặt"!', 'info'); return; }
      try {
        await window.MX.api.SetSkillAutoRunning(true, 'headless');
        window.MX.toast('🔄 Bật Auto Xoay Vòng Học Skill (Chạy Ẩn)!', 'ok');
      } catch (e) { window.MX.toast(String(e), 'err'); }
    };
    document.getElementById('btn-skl-auto-stop').onclick = async () => {
      try {
        await window.MX.api.SetSkillAutoRunning(false, '');
        window.MX.toast('⏸ Đã dừng Auto Xoay Vòng Học Skill.', 'info');
      } catch (e) { window.MX.toast(String(e), 'err'); }
    };

    document.getElementById('btn-skl-add').onclick = openAddModal;
    document.getElementById('btn-skl-imp-t1').onclick = async () => {
      try {
        const r = await window.MX.api.ImportSkillAccountsFromZone('tab1');
        window.MX.toast(`⤓ Đã lấy ${r.added} acc từ Tab 1 (bỏ qua ${r.skipped} trùng).`, 'ok');
        await window.MX.refreshBootstrap();
      } catch (e) { window.MX.toast(String(e), 'err'); }
    };
    document.getElementById('btn-skl-imp-wdt').onclick = async () => {
      try {
        const r = await window.MX.api.ImportSkillAccountsFromZone('windt');
        window.MX.toast(`⤓ Đã lấy ${r.added} acc từ Win DT (bỏ qua ${r.skipped} trùng).`, 'ok');
        await window.MX.refreshBootstrap();
      } catch (e) { window.MX.toast(String(e), 'err'); }
    };
    document.getElementById('btn-skl-run-hl').onclick = async () => {
      const ids = targetIds();
      if (!ids.length) { window.MX.toast('Chưa có acc nào trong tab Học Skill!', 'info'); return; }
      try {
        await window.MX.api.StartSkillHeadless(ids);
        window.MX.toast(`👻 Đang chạy ẩn ${ids.length} acc Học Skill!`, 'ok');
      } catch (e) { window.MX.toast(String(e), 'err'); }
    };
    document.getElementById('btn-skl-run-vis').onclick = async () => {
      const ids = targetIds();
      if (!ids.length) { window.MX.toast('Chưa có acc nào trong tab Học Skill!', 'info'); return; }
      try {
        await window.MX.api.StartSkillVisible(ids);
        window.MX.toast(`👁 Đang chạy hiện ${ids.length} acc Học Skill!`, 'ok');
      } catch (e) { window.MX.toast(String(e), 'err'); }
    };
    document.getElementById('btn-skl-stop').onclick = async () => {
      const ids = Array.from(ui.selected);
      try {
        if (ids.length) await window.MX.api.StopSkillAccounts(ids);
        else await window.MX.api.StopAllSkillTool();
        window.MX.toast('⏹ Đã dừng tab Học Skill.');
      } catch (e) { window.MX.toast(String(e), 'err'); }
    };
    document.getElementById('btn-skl-reset').onclick = async () => {
      const ids = targetIds();
      if (!ids.length) return;
      try {
        await window.MX.api.ResetSkillDone(ids);
        window.MX.toast(`↺ Đã reset trạng thái học cho ${ids.length} acc.`, 'ok');
        await window.MX.refreshBootstrap();
      } catch (e) { window.MX.toast(String(e), 'err'); }
    };
    document.getElementById('btn-skl-del').onclick = async () => {
      const ids = Array.from(ui.selected);
      if (!ids.length || !confirm(`Xóa ${ids.length} acc khỏi tab Auto Học Skill? (Không ảnh hưởng Tab 1 / Win DT)`)) return;
      try {
        await window.MX.api.DeleteSkillAccounts(ids);
        ui.selected.clear();
        window.MX.toast(`Đã xóa ${ids.length} acc Học Skill.`);
        await window.MX.refreshBootstrap();
      } catch (e) { window.MX.toast(String(e), 'err'); }
    };
    document.getElementById('btn-skl-export').onclick = async () => {
      if (window.MX.privacy.isOn()) { window.MX.toast('🙈 Tắt Che TK trước khi xuất acc nhé!', 'info'); return; }
      try {
        const txt = await window.MX.api.ExportSkillAccountsText(ui.filter === 'done');
        window.MX.modal.open('⤓ Xuất Danh Sách Acc Học Skill', `<textarea id="skl-exp-ta" rows="10" readonly>${window.MX.esc(txt || '')}</textarea>`, [
          { label: 'Đóng', cls: 'btn-secondary', onClick: () => window.MX.modal.close() },
          {
            label: '📋 Copy',
            cls: 'btn-primary',
            onClick: async () => {
              const ta = document.getElementById('skl-exp-ta');
              if (!ta) return;
              try { await navigator.clipboard.writeText(ta.value); }
              catch (_) { ta.select(); document.execCommand('copy'); }
              window.MX.toast('📋 Đã copy!', 'ok');
            },
          },
        ]);
      } catch (e) { window.MX.toast(String(e), 'err'); }
    };
  }

  function getFilteredRows() {
    const rows = getSnap().rows || [];
    const q = ui.search.trim().toLowerCase();
    return rows.filter((r) => {
      const a = r.account;
      const rt = r.runtime;
      const waiting = !a.done && !rt.running && (rt.sleeping || Number(a.skill_learn_ready_at || 0) > Date.now());
      const isErr = rt.fsm_state === 'ERROR' || Boolean(rt.last_error) || (rt.status_text || '').includes('Thiếu TN') || (rt.status_text || '').includes('Thiếu SM');
      if (ui.filter === 'running' && !rt.running) return false;
      if (ui.filter === 'waiting' && !waiting) return false;
      if (ui.filter === 'done' && !a.done) return false;
      if (ui.filter === 'error' && !isErr) return false;
      if (q) {
        const hay = `${a.username} ${r.server_name} ${rt.char_name || ''} ${a.skill_learn_label || ''} ${rt.status_text || ''}`.toLowerCase();
        if (!hay.includes(q)) return false;
      }
      return true;
    });
  }

  function updateDelBtn() {
    const b = document.getElementById('btn-skl-del');
    if (b) b.disabled = ui.selected.size === 0;
  }

  function paintAccounts() {
    const snap = getSnap();
    const sum = snap.summary || {};
    const cfg = snap.config || {};
    const allRows = snap.rows || [];
    const rows = getFilteredRows();
    const esc = window.MX.esc;
    const priv = window.MX.privacy;
    const maxTabs = sum.max_tabs || cfg.max_tabs || 5;
    const autoOn = Boolean(sum.auto_running);
    const autoModeLbl = sum.auto_run_mode === 'visible' ? 'Hiện' : 'Ẩn';
    const planCnt = Array.isArray(cfg.learn_skill_plan) ? cfg.learn_skill_plan.length : 0;

    const pill = document.getElementById('skl-mode-pill');
    if (pill) {
      pill.className = autoOn ? 'badge b-done' : 'badge b-idle';
      pill.textContent = autoOn ? `🔄 Đang xoay (${autoModeLbl} · ${sum.running || 0}/${maxTabs})` : '● Đang Tắt (Thủ công)';
    }
    const cntEl = document.getElementById('skl-cnt-tab');
    if (cntEl) cntEl.textContent = String(allRows.length);
    const planEl = document.getElementById('skl-plan-cnt');
    if (planEl) planEl.textContent = String(planCnt);
    const mtEl = document.getElementById('skl-max-tabs');
    if (mtEl && document.activeElement !== mtEl) mtEl.value = String(maxTabs);

    const bVis = document.getElementById('btn-skl-auto-vis');
    const bHl = document.getElementById('btn-skl-auto-hl');
    const bStop = document.getElementById('btn-skl-auto-stop');
    if (bVis) bVis.style.display = autoOn ? 'none' : '';
    if (bHl) bHl.style.display = autoOn ? 'none' : '';
    if (bStop) {
      bStop.style.display = autoOn ? '' : 'none';
      bStop.textContent = `⏸ Dừng Xoay (${autoModeLbl} · ${sum.running || 0}/${maxTabs})`;
    }

    const kpi = document.getElementById('skl-kpi-line');
    if (kpi) {
      kpi.textContent = `Tổng: ${sum.total || allRows.length} · Đang chạy: ${sum.running || 0}/${maxTabs} · Chờ nhận: ${sum.waiting_timer || 0} · Xong: ${sum.done || 0} · Thiếu TN/Lỗi: ${(sum.short_tn || 0) + (sum.error || 0)}`;
    }

    const valid = new Set(allRows.map((r) => r.account.id));
    for (const id of Array.from(ui.selected)) if (!valid.has(id)) ui.selected.delete(id);

    const tbody = document.getElementById('skl-tbody');
    if (!tbody) return;
    if (rows.length === 0) {
      tbody.innerHTML = `<tr><td colspan="8" style="text-align:center;padding:30px;color:var(--text-dim);">Chưa có acc nào trong Auto Học Skill — bấm <b>⤓ Lấy Tab 1</b>, <b>⤓ Lấy Win DT</b> hoặc <b>＋ Nhập Acc</b>, rồi vào tab <b>⚙️ Bảng Kỹ Năng &amp; Cài Đặt</b> chọn các skill muốn học.</td></tr>`;
      updateDelBtn();
      return;
    }

    const fmt = (n) => (window.MX.fmtPower ? window.MX.fmtPower(n) : Number(n || 0).toLocaleString('vi-VN'));
    tbody.innerHTML = rows.map((r, idx) => {
      const a = r.account;
      const rt = r.runtime;
      const chk = ui.selected.has(a.id);
      const userDisp = priv.isOn() ? `Skill #${idx + 1}` : a.username;
      const charDisp = priv.isOn() ? (rt.char_name ? 'Nhân vật •••' : '—') : (rt.char_name || '—');
      const pow = Math.max(Number(rt.power || 0), Number(a.reached_power || 0));
      const tn = Number(rt.potential || 0);
      const readyAt = Math.max(Number(rt.skill_learn_ready_at || 0), Number(a.skill_learn_ready_at || 0));
      const sklLbl = rt.skill_learn_label || a.skill_learn_label || '';
      const waitCell = readyAt > 0
        ? `<b>${esc(sklLbl || 'Kỹ năng')}</b><div class="small-sub text-sky">⏱ ${fmtRemTime(readyAt)}</div>`
        : '<span class="text-dim">—</span>';
      const stBadge = a.done
        ? `<span class="badge b-done">✓ XONG SKILL</span>`
        : (rt.fsm_state === 'ERROR'
            ? `<span class="badge b-err">⚠ THIẾU TN / LỖI</span>`
            : (rt.sleeping || (!rt.running && readyAt > Date.now())
                ? `<span class="badge b-quest">⏳ CHỜ NHẬN</span>`
                : (rt.running
                    ? `<span class="badge b-farm">${esc(rt.fsm_state || 'CHẠY')}</span>`
                    : `<span class="badge b-idle">● NGHỈ</span>`)));
      const stTxt = priv.maskText(rt.status_text || a.done_reason || '');
      return `
        <tr class="${chk ? 'selected' : ''}">
          <td><input type="checkbox" class="skl-chk" data-id="${esc(a.id)}" ${chk ? 'checked' : ''} /></td>
          <td class="text-dim">${idx + 1}</td>
          <td><div><b>${esc(userDisp)}</b>${a.is_guest_user ? ` <span class="badge b-sky" style="font-size:9.5px;padding:1px 4px;">User</span>` : ''}</div><span class="small-sub">${esc(charDisp)}</span></td>
          <td><div>${esc(r.server_name || a.server_id)}</div><span class="small-sub">${esc(rt.planet || a.last_planet || '—')}</span></td>
          <td><b class="text-sky">⚡ ${fmt(pow)}</b><div class="small-sub">TN: ${fmt(tn)}</div></td>
          <td>${waitCell}</td>
          <td>${stBadge}<div class="small-sub cell-trunc" style="max-width:190px;" title="${esc(stTxt)}">${esc(stTxt)}</div></td>
          <td>
            <div class="act-btns">
              ${rt.running
                ? `<button class="btn btn-xs btn-danger-ghost" data-act="stop" data-id="${esc(a.id)}" title="Dừng">⏹</button>
                   ${rt.headless
                     ? `<button class="btn btn-xs btn-sky" data-act="show_0ms" data-id="${esc(a.id)}" title="👁 Mở cửa sổ 30 FPS (0ms ngắt mạng)">👁</button>`
                     : `<button class="btn btn-xs btn-sky" data-act="focus" data-id="${esc(a.id)}" title="Đưa cửa sổ lên trên">👁</button>
                        <button class="btn btn-xs btn-secondary" data-act="hide_0ms" data-id="${esc(a.id)}" title="👻 Ẩn về Rust Master (0ms ngắt mạng)">👻</button>`}`
                : `<button class="btn btn-xs btn-sky" data-act="hl" data-id="${esc(a.id)}" title="Chạy ẩn">👻</button>
                   <button class="btn btn-xs btn-success" data-act="vis" data-id="${esc(a.id)}" title="Chạy hiện">▶</button>`}
            </div>
          </td>
        </tr>
      `;
    }).join('');
    updateDelBtn();
  }

  function renderConfigView() {
    const box = document.getElementById('skl-view-config');
    if (!box) return;
    const cfg = getSnap().config || {};
    const sleepOn = cfg.sleep_during_timer !== false;
    box.innerHTML = `
      <div class="card">
        <div class="card-title">
          <span>⚙️ Thiết Lập Tool Auto Học Skill Độc Lập</span>
          <button type="button" class="btn btn-primary btn-sm" id="btn-skl-save-cfg">💾 Lưu &amp; Đồng Bộ Live</button>
        </div>
        <div class="form-grid">
          <div class="field">
            <label>🚀 Số luồng Học Skill song song tối đa (1–500)</label>
            <input type="number" id="skl-cfg-maxtabs" value="${cfg.max_tabs || 5}" min="1" max="500" />
          </div>
          <div class="field" style="grid-column:span 2;display:flex;align-items:center;">
            <label class="check-row" style="margin:0;">
              <input type="checkbox" id="skl-cfg-sleep" ${sleepOn ? 'checked' : ''} />
              💤 <b>Tự tắt tab khi Sư Phụ đang dạy (tới giờ nhận tự bật lại)</b> <span class="small-sub">(tiết kiệm RAM &amp; nhường luồng cho acc khác khi xoay vòng)</span>
            </label>
          </div>
        </div>
      </div>
      ${window.MX.SkillLearnUI.renderCard(cfg, 'skl', { standalone: true })}
    `;

    const cardEl = document.getElementById('skl-skill-learn-card');
    window.MX.SkillLearnUI.bindCard(cardEl, cfg.learn_skill_plan || []);

    document.getElementById('btn-skl-save-cfg').onclick = async () => {
      const maxTabs = Math.max(1, Math.min(500, parseInt(document.getElementById('skl-cfg-maxtabs')?.value, 10) || 5));
      const sleepDuringTimer = Boolean(document.getElementById('skl-cfg-sleep')?.checked);
      const plan = window.MX.SkillLearnUI.readPlan(cardEl);
      try {
        await window.MX.api.SaveSkillToolConfig({
          ...cfg,
          max_tabs: maxTabs,
          sleep_during_timer: sleepDuringTimer,
          learn_skill_plan: plan,
        });
        window.MX.toast(`✅ Đã lưu cài đặt Auto Học Skill (${plan.length} kỹ năng)!`, 'ok');
        await window.MX.refreshBootstrap();
      } catch (e) { window.MX.toast(String(e), 'err'); }
    };
  }

  function openAddModal() {
    const defSv = (window.MX.state.servers || [])[0]?.id || 'sv1';
    const body = `
      <div class="field">
        <label>Dán danh sách acc cần học kỹ năng (<code>tk|mk|sv</code> · <code>User||sv</code> · <code>User|sv</code> · <code>User</code>)</label>
        <textarea id="sklm-raw" rows="6" placeholder="acc01|matkhau01|sv7&#10;User16325001||sv7"></textarea>
      </div>
      <div class="form-grid">
        <div class="field"><label>Server mặc định</label><select id="sklm-sv">${serverOpts(defSv)}</select></div>
        <div class="field"><label>Nhóm / Tag</label><input type="text" id="sklm-tag" placeholder="Vd: HocSkill-Lo1" /></div>
        <div class="field" style="grid-column:span 2;">
          <label>Proxy</label>
          <select id="sklm-prx">${proxyOpts('auto')}</select>
          <input type="text" id="sklm-cprx" placeholder="Tùy chọn: dán proxy riêng host:port:user:pass" style="margin-top:6px;width:100%;" />
        </div>
      </div>
    `;
    window.MX.modal.open('📚 Nhập Acc Vào Auto Học Skill', body, [
      { label: 'Hủy', cls: 'btn-secondary', onClick: () => window.MX.modal.close() },
      {
        label: 'Thêm Acc',
        cls: 'btn-primary',
        onClick: async () => {
          const raw = document.getElementById('sklm-raw').value.trim();
          if (!raw) { window.MX.toast('Chưa nhập tài khoản nào!', 'info'); return; }
          const cprx = document.getElementById('sklm-cprx').value.trim();
          try {
            const res = await window.MX.api.AddSkillAccountsBulk({
              raw_text: raw,
              tag: document.getElementById('sklm-tag').value.trim(),
              server_id: document.getElementById('sklm-sv').value,
              proxy_id: cprx ? 'custom' : document.getElementById('sklm-prx').value,
              custom_proxy: cprx,
            });
            window.MX.modal.close();
            window.MX.toast(`📚 Đã thêm ${res.added} acc Học Skill (bỏ qua ${res.skipped}).`, 'ok');
            await window.MX.refreshBootstrap();
          } catch (e) { window.MX.toast(String(e), 'err'); }
        },
      },
    ]);
  }

  return { render };
})();
