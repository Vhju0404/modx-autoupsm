// Context menu chuột phải & thao tác hàng loạt (Bulk Actions) cho Tab 1 Dàn Clone
window.MX = window.MX || {};

window.MX.AccountActions = (function () {
  function splitPendingAndDoneIds(ids) {
    const rows = window.MX.state.rows || [];
    const doneMap = new Map(rows.map((r) => [r.account.id, Boolean(r.account.done)]));
    const pending = [];
    let doneCount = 0;
    for (const id of ids) {
      if (doneMap.get(id)) doneCount++;
      else pending.push(id);
    }
    return { pending, doneCount };
  }

  function openContextMenu(x, y, ids, ctx) {
    const cm = document.getElementById('ctx-menu');
    const items = [
      { label: `▶ Chạy theo Mốc Profile (${ids.length} acc)`, act: 'start' },
      { label: `👻 Chuyển/Chạy ẩn 0ms (${ids.length} acc)`, act: 'start_headless' },
      { label: `👁 Chuyển/Mở hiện 30 FPS 0ms (${ids.length} acc)`, act: 'open_visible' },
      { label: '📊 Thông Tin Úp Live (quái/p · ACK%)', act: 'stats' },
      { label: '🩻 Soi X-Quang chi tiết acc', act: 'xray' },
      { label: `⏹ Dừng (${ids.length} acc)`, act: 'stop' },
      { label: '↻ Khởi động lại', act: 'restart' },
      { sep: true },
      { label: '🔄 Gửi lệnh: Reset Xmap (gỡ kẹt đường đi)', act: 'reset_xmap' },
      { label: '🔀 Gửi lệnh: Đổi khu vắng ngay', act: 'switch_zone' },
      { label: '🏠 Gửi lệnh: Ép về nhà cất đồ', act: 'force_store' },
      { label: '💰 Gửi lệnh: Ép đi bán rác', act: 'force_sell' },
      { label: '🎁 Gửi lệnh: Về nhà nhập mã tân thủ (tan thu nro)', act: 'force_giftcode' },
      { label: '⏸ Tạm dừng Auto (cầm tay)', act: 'pause' },
      { label: '▶ Tiếp tục Auto', act: 'resume' },
      { label: '🕶 Ẩn/Hiện tab game (Hide Window)', act: 'black' },
      { label: '⚡ Eco Siêu Nhẹ Xem Lưới (tắt nền + người lạ)', act: 'eco_grid' },
      { label: '🌿 Eco Nhẹ (Khuyên dùng)', act: 'eco_lite' },
      { label: '🎨 Đồ họa Đầy Đủ', act: 'eco_full' },
      { label: '🏴 Bật Cờ Đen (+10% TNSM)', act: 'flag_8' },
      { label: '🏳 Tắt Cờ PK', act: 'flag_0' },
      { sep: true },
      { label: '🏷️ Gán Mốc Profile / Hành Tinh / Proxy', act: 'assign' },
      { label: '↺ Cày lại mốc tiếp theo (Reset Done)', act: 'reset_done' },
      { label: '🗑 Xóa tài khoản đã chọn', act: 'delete', danger: true },
    ];
    cm.innerHTML = items.map((it) => it.sep
      ? `<div class="ctx-sep"></div>`
      : `<button class="ctx-item ${it.danger ? 'danger' : ''}" data-act="${it.act}">${it.label}</button>`
    ).join('');
    cm.style.left = `${Math.min(x, window.innerWidth - 240)}px`;
    cm.style.top = `${Math.min(y, window.innerHeight - 360)}px`;
    cm.classList.remove('hidden');

    cm.querySelectorAll('.ctx-item').forEach((btn) => {
      btn.onclick = async () => {
        cm.classList.add('hidden');
        await executeBulkAction(btn.dataset.act, ids, ctx);
      };
    });
  }

  async function executeBulkAction(act, ids, ctx) {
    try {
      const maxTabs = Number((window.MX.state.settings && window.MX.state.settings.max_tabs) || (window.MX.state.summary && window.MX.state.summary.max_tabs) || 5);
      if (act === 'start' || act === 'start_headless' || act === 'open_visible' || act === 'restart') {
        const { pending, doneCount } = splitPendingAndDoneIds(ids);
        if (pending.length === 0) {
          window.MX.toast(`ℹ Tất cả ${ids.length} acc đã ĐẠT MỐC — bỏ qua không log lại (bấm ↺ Cày lại nếu muốn chạy tiếp).`, 'info');
          return;
        }
        const skipNote = doneCount > 0 ? ` (bỏ qua ${doneCount} acc đã đạt mốc)` : '';
        if (act === 'start') {
          if (typeof window.MX.chooseRunModeModal === 'function') {
            window.MX.chooseRunModeModal({
              title: `▶ Chạy ${pending.length} acc — Chọn Chế Độ`,
              subtitle: `Giới hạn hiện tại: ${maxTabs} luồng song song${skipNote}.`,
              onChoose: async (mode) => {
                try {
                  if (mode === 'headless') {
                    await window.MX.api.StartHeadless(pending);
                    window.MX.toast(pending.length > maxTabs
                      ? `👻 Chạy ${pending.length} acc ẩn tab (tối đa ${maxTabs} luồng, phần dư xếp hàng)${skipNote}`
                      : `👻 Đang mở ${pending.length} acc ẩn tab Rust Master${skipNote}...`, 'ok');
                  } else {
                    await window.MX.api.StartVisible(pending);
                    window.MX.toast(pending.length > maxTabs
                      ? `👁 Chạy ${pending.length} acc hiện tab 30 FPS (tối đa ${maxTabs} luồng, phần dư xếp hàng)${skipNote}`
                      : `👁 Đang mở ${pending.length} acc hiện tab 30 FPS${skipNote}...`, 'ok');
                  }
                } catch (err) {
                  window.MX.toast(String(err), 'err');
                }
              },
            });
            return;
          }
          await window.MX.api.StartSelected(pending);
          window.MX.toast(pending.length > maxTabs
            ? `🚦 Chạy ${pending.length} acc (tối đa ${maxTabs} luồng, phần dư tự xếp hàng)${skipNote}`
            : `▶ Đang mở ${pending.length} acc chưa xong${skipNote}...`, 'ok');
        } else if (act === 'start_headless') {
          await window.MX.api.StartHeadless(pending);
          window.MX.toast(pending.length > maxTabs
            ? `👻 Chuyển/Chạy ẩn ${pending.length} acc (0ms · tối đa ${maxTabs} luồng)${skipNote}`
            : `👻 Đã chuyển/mở ${pending.length} acc chạy ẩn 0ms${skipNote}!`, 'ok');
        } else if (act === 'open_visible') {
          await window.MX.api.StartVisible(pending);
          window.MX.toast(pending.length > maxTabs
            ? `👁 Chuyển/Mở hiện ${pending.length} acc 30 FPS (0ms · tối đa ${maxTabs} luồng)${skipNote}`
            : `👁 Đã chuyển/mở ${pending.length} acc hiện 30 FPS 0ms${skipNote}!`, 'ok');
        } else if (act === 'restart') {
          await window.MX.api.RestartSelected(pending);
          window.MX.toast(`↻ Đang khởi động lại ${pending.length} acc${skipNote}...`, 'ok');
        }
      } else if (act === 'stop') {
        await window.MX.api.StopSelected(ids);
        window.MX.toast(`⏹ Đã dừng ${ids.length} tab.`);
      } else if (act === 'stats') {
        if (ids.length > 0 && window.MX.LootTab) window.MX.LootTab.openForAccount(ids[0]);
      } else if (act === 'xray') {
        if (ids.length > 0 && ctx && ctx.openXRay) ctx.openXRay(ids[0]);
      } else if (act === 'assign') {
        window.MX.AccountModals.openBulkAssignModal(ids);
      } else if (act === 'reset_xmap') {
        const n = await window.MX.api.SendHotCommand(ids, 'reset_xmap', '');
        window.MX.toast(`🔄 Đã gửi lệnh Reset Xmap tới ${n} tab.`, 'ok');
      } else if (act === 'switch_zone') {
        const n = await window.MX.api.SendHotCommand(ids, 'switch_zone', '');
        window.MX.toast(`Đã gửi lệnh đổi khu vắng tới ${n} tab.`, 'ok');
      } else if (act === 'force_store') {
        const n = await window.MX.api.SendHotCommand(ids, 'force_store', '');
        window.MX.toast(`Đã ép ${n} tab về nhà cất đồ.`, 'ok');
      } else if (act === 'force_sell') {
        const n = await window.MX.api.SendHotCommand(ids, 'force_sell', '');
        window.MX.toast(`Đã ép ${n} tab đi bán đồ rác.`, 'ok');
      } else if (act === 'force_giftcode') {
        const n = await window.MX.api.SendHotCommand(ids, 'force_giftcode', '');
        window.MX.toast(`Đã lệnh ${n} tab về nhà nhập mã tân thủ (tan thu nro) & mở cải trang.`, 'ok');
      } else if (act === 'pause') {
        const n = await window.MX.api.SendHotCommand(ids, 'pause', '');
        window.MX.toast(`Đã tạm dừng auto trên ${n} tab.`);
      } else if (act === 'resume') {
        const n = await window.MX.api.SendHotCommand(ids, 'resume', '');
        window.MX.toast(`Đã tiếp tục auto trên ${n} tab.`);
      } else if (act === 'black') {
        const n = await window.MX.api.SendHotCommand(ids, 'toggle_black_screen', '');
        window.MX.toast(`🕶 Đã Ẩn/Hiện tab game cho ${n} tab.`, 'ok');
      } else if (act === 'toggle_mob') {
        const n = await window.MX.api.SendHotCommand(ids, 'toggle_mob_graphics', '');
        window.MX.toast(`Đã chuyển Ẩn/Hiện quái cho ${n} tab.`);
      } else if (act === 'toggle_char') {
        const n = await window.MX.api.SendHotCommand(ids, 'toggle_char_graphics', '');
        window.MX.toast(`Đã chuyển Ẩn/Hiện nhân vật cho ${n} tab.`);
      } else if (act === 'eco_lite' || act === 'eco_grid' || act === 'eco_full') {
        const mode = act.replace('eco_', '');
        const n = await window.MX.api.SendHotCommand(ids, 'set_eco_mode', mode);
        const lbl = mode === 'grid' ? 'Eco Siêu Nhẹ Xem Lưới' : (mode === 'lite' ? 'Eco Nhẹ' : 'Đồ họa Đầy Đủ');
        window.MX.toast(`Đã áp ${lbl} cho ${n} tab.`, 'ok');
      } else if (act === 'flag_8' || act === 'flag_0') {
        const fl = act === 'flag_8' ? '8' : '0';
        const n = await window.MX.api.SendHotCommand(ids, 'set_flag', fl);
        window.MX.toast(fl === '8' ? `Đã gửi bật Cờ Đen cho ${n} tab.` : `Đã gửi tắt Cờ cho ${n} tab.`, 'ok');
      } else if (act === 'reset_done') {
        await window.MX.api.ResetDoneAccounts(ids);
        window.MX.toast(`Đã mở khóa Done cho ${ids.length} acc để cày mốc tiếp theo!`, 'ok');
      } else if (act === 'delete') {
        if (!confirm(`Xóa vĩnh viễn ${ids.length} tài khoản đã chọn?`)) return;
        await window.MX.api.DeleteAccounts(ids);
        if (ctx && ctx.onDeleted) ctx.onDeleted(ids);
        window.MX.toast(`Đã xóa sạch ${ids.length} tài khoản.`);
        await window.MX.refreshBootstrap();
      }
    } catch (err) {
      window.MX.toast(String(err), 'err');
    }
  }

  function syncT1Chrome() {
    const s = (window.MX.state && window.MX.state.summary) || {};
    const cfg = (window.MX.state && window.MX.state.settings) || {};
    const inp = document.getElementById('t1-max-tabs');
    if (inp && document.activeElement !== inp) {
      const n = Number(s.max_tabs || cfg.max_tabs || 5);
      if (Number(inp.value) !== n) inp.value = String(n);
    }
    const btn = document.getElementById('btn-t1-autorun');
    if (btn) {
      btn.disabled = Boolean(s.sync_locked);
      if (s.auto_running) {
        btn.className = 'btn btn-danger-ghost btn-sm';
        btn.textContent = `⏸ Dừng Xoay (${s.auto_run_mode === 'headless' ? 'Ẩn' : 'Hiện'})`;
      } else {
        btn.className = 'btn btn-primary btn-sm';
        btn.textContent = '▶ Xoay Vòng';
      }
    }
  }

  function bindT1ToolbarControls() {
    const moreBtn = document.getElementById('btn-t1-more');
    const morePop = document.getElementById('t1-more-pop');
    if (moreBtn && morePop) {
      moreBtn.onclick = (e) => {
        e.stopPropagation();
        document.querySelectorAll('.more-pop').forEach((el) => { if (el !== morePop) el.classList.add('hidden'); });
        morePop.classList.toggle('hidden');
      };
      morePop.addEventListener('click', () => morePop.classList.add('hidden'));
      document.addEventListener('click', () => morePop.classList.add('hidden'));
    }
    const profJump = document.getElementById('btn-t1-open-prof');
    if (profJump) profJump.onclick = () => { if (window.MX.navigateToConfig) window.MX.navigateToConfig('profiles'); };
    const t1Max = document.getElementById('t1-max-tabs');
    if (t1Max) {
      const commitMax = async () => {
        let n = parseInt(t1Max.value, 10);
        if (Number.isNaN(n) || n < 1) n = 1;
        if (n > 2000) n = 2000;
        t1Max.value = String(n);
        try {
          const applied = await window.MX.api.SetMaxTabs(n);
          window.MX.state.settings.max_tabs = Number(applied || n);
          window.MX.state.summary.max_tabs = Number(applied || n);
          window.MX.toast(`Đã đặt Luồng Trạm 1 = ${applied || n}.`, 'ok');
        } catch (err) { window.MX.toast(String(err), 'err'); }
      };
      t1Max.onchange = commitMax;
      t1Max.onkeydown = (ev) => { if (ev.key === 'Enter') t1Max.blur(); };
    }
    const t1Auto = document.getElementById('btn-t1-autorun');
    if (t1Auto) {
      t1Auto.onclick = async () => {
        const s = window.MX.state.summary || {};
        if (s.auto_running) {
          try {
            await window.MX.api.ToggleAutoRun(false, '');
            window.MX.state.summary.auto_running = false;
            window.MX.state.summary.auto_run_mode = '';
            syncT1Chrome();
            window.MX.toast('Đã tắt xoay vòng Trạm 1.', 'info');
          } catch (err) { window.MX.toast(String(err), 'err'); }
          return;
        }
        const maxTabs = Number(window.MX.state.settings?.max_tabs || s.max_tabs || 5);
        const pendingCnt = Math.max(0, Number(s.total_accounts || 0) - Number(s.done_accounts || 0));
        window.MX.chooseRunModeModal({
          title: '▶ Xoay Vòng Trạm 1 — Chọn Chế Độ',
          subtitle: `Sẽ xoay vòng ${pendingCnt} nick chưa xong NV #16 (tối đa ${maxTabs} luồng).`,
          onChoose: async (mode) => {
            try {
              await window.MX.api.ToggleAutoRun(true, mode);
              window.MX.state.summary.auto_running = true;
              window.MX.state.summary.auto_run_mode = mode;
              syncT1Chrome();
              window.MX.toast(`Đã bật xoay vòng Trạm 1 (${mode === 'headless' ? 'Ẩn' : 'Hiện'}).`, 'ok');
            } catch (err) { window.MX.toast(String(err), 'err'); }
          },
        });
      };
    }
    const t1Stop = document.getElementById('btn-t1-stop-all');
    if (t1Stop) {
      t1Stop.onclick = async () => {
        try {
          await window.MX.api.StopAllTabs();
          window.MX.toast('Đã dừng toàn bộ tab Trạm 1.');
        } catch (err) { window.MX.toast(String(err), 'err'); }
      };
    }
  }

  return { openContextMenu, executeBulkAction, syncT1Chrome, bindT1ToolbarControls };
})();
