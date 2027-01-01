// Tab 5: Hệ Thống Đa Tab VPS, Lịch Khung Giờ Chạy, Nghỉ Bảo Trì Thông Minh, Telegram Bot & Danh Sách Server NRO Chính
window.MX = window.MX || {};

window.MX.SettingsTab = (function () {
  function defaultShifts() {
    return [
      { start: '04:30', end: '12:30' },
      { start: '16:30', end: '00:30' },
    ];
  }

  function shiftRowHtml(idx, startVal, endVal) {
    const esc = window.MX.esc;
    return `
      <div class="sched-row">
        <span class="badge b-tag sched-idx">Ca ${idx + 1}</span>
        <input type="time" class="sched-start" value="${esc(startVal || '04:30')}" />
        <span class="text-dim">→</span>
        <input type="time" class="sched-end" value="${esc(endVal || '12:30')}" />
        <button type="button" class="btn btn-xs btn-danger-ghost sched-del" title="Xóa ca này">✕</button>
      </div>
    `;
  }

  function renumberShifts() {
    document.querySelectorAll('#sched-list .sched-row').forEach((row, i) => {
      const badge = row.querySelector('.sched-idx');
      if (badge) badge.textContent = `Ca ${i + 1}`;
    });
  }

  function bindShiftRowEvents(row) {
    const delBtn = row.querySelector('.sched-del');
    if (delBtn) {
      delBtn.onclick = () => {
        row.remove();
        renumberShifts();
      };
    }
  }

  function render() {
    const root = document.getElementById('tab-settings');
    const cfg = window.MX.state.settings || {};
    const servers = window.MX.state.servers || [];
    const esc = window.MX.esc;
    const privOn = window.MX.privacy.isOn();
    const shifts = (Array.isArray(cfg.schedule_windows) && cfg.schedule_windows.length > 0)
      ? cfg.schedule_windows
      : defaultShifts();

    root.innerHTML = `
      <div class="card">
        <div class="card-title">
          <span>🖥️ Cấu Hình Đa Tab, Xả RAM 3 Chốt &amp; Chống Quá Tải VPS</span>
          <div style="display:flex;gap:8px;">
            <button class="btn btn-secondary btn-sm" id="btn-open-data">📂 Mở Thư Mục Data</button>
            <button class="btn btn-primary btn-sm" id="btn-save-settings">💾 Lưu Cài Đặt Hệ Thống</button>
          </div>
        </div>
        <div class="form-grid">
          <div class="field"><label>Số Tab chạy đồng thời (MaxTabs)</label><input type="number" id="s-maxtabs" value="${cfg.max_tabs || 5}" min="1" max="2000" /></div>
          <div class="field">
            <label>Chọn nhanh Size Tab Game</label>
            <select id="s-size-preset">
              <option value="180x120" ${(cfg.window_width === 180 && cfg.window_height === 120) ? 'selected' : ''}>180×120 — Cực nhỏ (siêu gọn)</option>
              <option value="220x150" ${(cfg.window_width === 220 && cfg.window_height === 150) ? 'selected' : ''}>220×150 — Rất nhỏ (treo nhiều tab)</option>
              <option value="260x175" ${(cfg.window_width === 260 && cfg.window_height === 175) ? 'selected' : ''}>260×175 — Siêu nhỏ</option>
              <option value="300x200" ${(cfg.window_width === 300 && cfg.window_height === 200) ? 'selected' : ''}>300×200 — Nhỏ</option>
              <option value="380x240" ${((cfg.window_width || 380) === 380 && (cfg.window_height || 240) === 240) ? 'selected' : ''}>380×240 — Vừa (Mặc định)</option>
              <option value="480x300" ${(cfg.window_width === 480 && cfg.window_height === 300) ? 'selected' : ''}>480×300 — Trung (Dễ nhìn)</option>
              <option value="640x400" ${(cfg.window_width === 640 && cfg.window_height === 400) ? 'selected' : ''}>640×400 — Lớn (Cầm tay)</option>
              <option value="800x480" ${(cfg.window_width === 800 && cfg.window_height === 480) ? 'selected' : ''}>800×480 — Rất lớn (HD)</option>
              <option value="custom" ${!['180x120','220x150','260x175','300x200','380x240','480x300','640x400','800x480'].includes(`${cfg.window_width || 380}x${cfg.window_height || 240}`) ? 'selected' : ''}>Tùy chỉnh W × H bên cạnh</option>
            </select>
          </div>
          <div class="field"><label>Rộng cửa sổ game (px)</label><input type="number" id="s-w" value="${cfg.window_width || 380}" min="160" max="1280" /></div>
          <div class="field"><label>Cao cửa sổ game (px)</label><input type="number" id="s-h" value="${cfg.window_height || 240}" min="120" max="768" /></div>
          <div class="field"><label>Giãn nhịp mở tab Min (ms)</label><input type="number" id="s-dmin" value="${cfg.login_delay_min_ms || 2000}" min="500" /></div>
          <div class="field"><label>Giãn nhịp mở tab Max (ms)</label><input type="number" id="s-dmax" value="${cfg.login_delay_max_ms || 4000}" min="500" /></div>
          <div class="field"><label>Số Acc tối đa / 1 Proxy</label><input type="number" id="s-maxprx" value="${typeof cfg.max_acc_per_proxy === 'number' ? cfg.max_acc_per_proxy : 2}" min="0" max="50" /></div>
          <div class="field"><label>Timeout khởi động tab (giây)</label><input type="number" id="s-stimeout" value="${cfg.startup_timeout_sec || 45}" min="20" /></div>
          <div class="field"><label>Circuit Breaker (lỗi tối đa / 10 phút)</label><input type="number" id="s-cbreak" value="${cfg.max_restarts_10min || 5}" min="2" /></div>
          <div class="field">
            <label>Ngưỡng xả RAM tự động / tab (MB, 0 = tắt)</label>
            <input type="number" id="s-maxram" value="${cfg.max_tab_ram_mb !== undefined ? cfg.max_tab_ram_mb : 380}" min="0" max="2048" />
          </div>
          <div class="field"><label>Cổng Socket nội bộ (127.0.0.1)</label><input type="number" id="s-port" value="${cfg.socket_port || 20278}" min="1024" max="65535" /></div>
          <div class="field"><label>Cổng Web UI nội bộ (127.0.0.1)</label><input type="number" id="s-uiport" value="${cfg.ui_port || 20279}" min="1024" max="65535" /></div>
          <div class="field" style="grid-column:span 2;"><label>Đường dẫn file Game (.exe)</label><input type="${privOn ? 'password' : 'text'}" id="s-exe" value="${esc(cfg.game_exe_path || 'game\\nro-client.exe')}" /></div>
        </div>
        <div class="small-sub" style="margin-top:8px;">
          🛡️ <b>Chống tắt oan 3 chốt khi gặp Boss / map đông:</b> Vượt ngưỡng sẽ xả nhẹ RAM trước (EmptyWorkingSet) → chỉ restart mềm nếu giữ vượt ngưỡng <b>liên tục ≥ 3 phút</b> và đang yên ổn ở trạng thái <b>FARM</b> (không cắt ngang lúc cất đồ / bán rác / mua buff).
        </div>
        <div class="check-grid" style="margin-top:10px;">
          <label class="check-row"><input type="checkbox" id="s-grid" ${cfg.auto_arrange_grid ? 'checked' : ''} /> Tự động sắp xếp tab (cũ lên trước, mới ra sau, tắt tự dồn)</label>
          <label class="check-row"><input type="checkbox" id="s-rotprx" ${cfg.auto_rotate_proxy ? 'checked' : ''} /> Tự động đổi sang Proxy Live dự phòng khi Proxy Die</label>
        </div>
      </div>

      <div style="display:grid;grid-template-columns:1.1fr 0.9fr;gap:12px;">
        <div class="card">
          <div class="card-title">
            <span>📅 Lịch Khung Giờ Chạy Tự Chọn (Nhiều Ca)</span>
            <button type="button" class="btn btn-sky btn-xs" id="btn-sched-add">＋ Thêm ca</button>
          </div>
          <label class="check-row" style="margin-bottom:8px;">
            <input type="checkbox" id="s-sched-on" ${cfg.schedule_enabled ? 'checked' : ''} />
            Bật chạy theo khung giờ (tắt = chạy 24/7; ngoài giờ tự đóng sạch tab xả RAM)
          </label>
          <div id="sched-list" class="sched-list">
            ${shifts.map((w, i) => shiftRowHtml(i, w.start, w.end)).join('')}
          </div>
          <div class="small-sub" style="margin-top:6px;">
            Hỗ trợ chia bao nhiêu ca tùy thích và ca vắt qua nửa đêm (vd: <code>04:30 → 12:30</code> và <code>16:30 → 00:30</code>). Đến giờ mới tự mở lại có giãn nhịp.
          </div>
        </div>

        <div class="card">
          <div class="card-title">
            <span>🌙 Bảo Trì Thông Minh (Chuẩn Mod PC · Giờ VN UTC+7)</span>
            <span class="badge b-sky" style="font-size:11px;">🕒 Giờ VN: ${(() => { const d = new Date(Date.now() + 7 * 3600000); return String(d.getUTCHours()).padStart(2, '0') + ':' + String(d.getUTCMinutes()).padStart(2, '0'); })()} (UTC+7)</span>
          </div>
          <div class="small-sub" style="margin-bottom:8px;color:var(--green);">
            ✅ <b>Tự đọc thông báo bảo trì từ server (giờ/phút/giây) trên mọi Tab 1 &amp; Trạm 2–5:</b> hiện đếm ngược sống trên thanh trên, tự thoát sớm trước giờ bảo trì, giữ danh sách acc đang chạy (và cả acc bạn bấm chạy lúc đang bảo trì) rồi tự dò mở server &amp; đăng nhập lại đồng loạt!
          </div>
          <div class="form-grid" style="margin-bottom:8px;">
            <div class="field"><label>Thoát trước bảo trì (phút · 1–60)</label><input type="number" id="s-maint-exit" value="${cfg.maint_exit_before_min || 5}" min="1" max="60" /></div>
            <div class="field"><label>Online lại sau tối đa (phút · 0–240)</label><input type="number" id="s-maint-relogin" value="${typeof cfg.maint_relogin_after_min === 'number' ? cfg.maint_relogin_after_min : 30}" min="0" max="240" /></div>
          </div>
          <div class="check-grid" style="margin-bottom:8px;">
            <label class="check-row"><input type="checkbox" id="s-maint-probe" ${cfg.maint_auto_probe_relogin !== false ? 'checked' : ''} /> 🔍 Tự dò server mở lại sớm mỗi 20s để đăng nhập ngay</label>
            <label class="check-row"><input type="checkbox" id="s-maint-login" ${cfg.maint_login_on_maint !== false ? 'checked' : ''} /> 🔑 Đăng nhập khi bảo trì (bấm Chạy lúc bảo trì tự xếp hàng đợi &amp; tự vào khi mở)</label>
            <label class="check-row"><input type="checkbox" id="s-maint-tg" ${cfg.maint_notify_telegram !== false ? 'checked' : ''} /> 📣 Bắn thông báo bảo trì &amp; mở lại về Telegram</label>
            <label class="check-row"><input type="checkbox" id="s-maint-on" ${cfg.maintenance_enabled ? 'checked' : ''} /> 🕒 Bật khung giờ nghỉ định kỳ hằng ngày (VN)</label>
          </div>
          <div class="form-grid">
            <div class="field"><label>Giờ bắt đầu nghỉ (HH:MM · giờ VN)</label><input type="text" id="s-maint-s" value="${esc(cfg.maintenance_start || '03:30')}" /></div>
            <div class="field"><label>Giờ mở lại (HH:MM · giờ VN)</label><input type="text" id="s-maint-e" value="${esc(cfg.maintenance_end || '04:00')}" /></div>
          </div>
        </div>
      </div>

      <div class="card">
        <div class="card-title">
          <span>🔑 Tự Động Giải Captcha NRO (Dùng Chung Mọi Tab)</span>
          <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap;">
            <span id="s-cap-status" style="font-size:12px;font-weight:700;"></span>
            <button type="button" class="btn btn-sky btn-xs" id="btn-check-cap">🔍 Kiểm Tra Key</button>
          </div>
        </div>
        <label class="check-row" style="margin-bottom:8px;">
          <input type="checkbox" id="s-cap-on" ${cfg.captcha_auto_solve !== false ? 'checked' : ''} />
          Bật tự động giải Captcha khi tab gặp quái Captcha (để trống ô Link tự dùng mặc định <code>https://antibug.online/api/solve-text</code>)
        </label>
        <div class="form-grid">
          <div class="field">
            <label>API Key Captcha (<code>ab_...</code>)</label>
            <input type="${privOn ? 'password' : 'text'}" id="s-cap-key" value="${esc(cfg.captcha_api_key || '')}" placeholder="Dán API Key Captcha (ab_...)" autocomplete="off" />
          </div>
          <div class="field">
            <label>Link API tùy chỉnh (để trống = mặc định antibug.online)</label>
            <input type="text" id="s-cap-url" value="${esc(cfg.captcha_url || '')}" placeholder="Mặc định: https://antibug.online/api/solve-text" autocomplete="off" />
          </div>
        </div>
      </div>

      <div class="card">
        <div class="card-title">
          <span>📣 Thông Báo Telegram Real-Time</span>
          <button class="btn btn-sky btn-xs" id="btn-test-tg">✈ Gửi Tin Test</button>
        </div>
        <label class="check-row" style="margin-bottom:8px;"><input type="checkbox" id="s-tg-on" ${cfg.telegram_enabled ? 'checked' : ''} /> Bật bắn thông báo về Telegram</label>
        <div class="form-grid">
          <div class="field"><label>Bot Token</label><input type="password" id="s-tg-token" value="${esc(cfg.telegram_bot_token || '')}" placeholder="123456:ABC-DEF..." /></div>
          <div class="field"><label>Chat ID</label><input type="${privOn ? 'password' : 'text'}" id="s-tg-chat" value="${esc(cfg.telegram_chat_id || '')}" placeholder="Vd: 987654321" /></div>
        </div>
        <div class="check-grid" style="margin-top:8px;">
          <label class="check-row"><input type="checkbox" id="s-tg-mile" ${cfg.notify_on_milestone !== false ? 'checked' : ''} /> 🏆 Hoàn thành Mốc Sức Mạnh / Nhiệm Vụ</label>
          <label class="check-row"><input type="checkbox" id="s-tg-gem" ${cfg.notify_on_low_gem ? 'checked' : ''} /> 💎 Sắp hết ngọc</label>
        </div>
      </div>

      <div class="card">
        <div class="card-title">
          <span>🌍 Danh Sách Server NRO Chính (Lưu Local — Không Phụ Thuộc Web Ngoài)</span>
          <div style="display:flex;gap:6px;">
            <button class="btn btn-secondary btn-xs" id="btn-sv-reset">↺ Nạp 21 SV Chính Mặc Định</button>
            <button class="btn btn-secondary btn-xs" id="btn-sv-add">＋ Thêm Server</button>
            <button class="btn btn-primary btn-xs" id="btn-sv-save">💾 Lưu Danh Sách SV</button>
          </div>
        </div>
        <div class="table-wrap" style="max-height:260px;">
          <table class="data-table">
            <thead><tr><th>ID</th><th>Tên Server</th><th>Host / IP</th><th>Port</th><th style="width:60px;">Xóa</th></tr></thead>
            <tbody id="sv-tbody">
              ${servers.map((s, idx) => {
                const hideHost = privOn && !String(s.host || '').toLowerCase().endsWith('teamobi.com');
                return `
                <tr data-svidx="${idx}">
                  <td><input type="text" class="sv-id" value="${esc(s.id)}" style="width:90px;" /></td>
                  <td><input type="text" class="sv-name" value="${esc(s.name)}" style="width:150px;" /></td>
                  <td><input type="${hideHost ? 'password' : 'text'}" class="sv-host" value="${esc(s.host)}" style="width:230px;" /></td>
                  <td><input type="number" class="sv-port" value="${s.port}" style="width:90px;" /></td>
                  <td><button class="btn btn-xs btn-danger-ghost sv-del">✕</button></td>
                </tr>
              `;
              }).join('')}
            </tbody>
          </table>
        </div>
      </div>
    `;

    root.querySelectorAll('#sched-list .sched-row').forEach(bindShiftRowEvents);

    document.getElementById('btn-sched-add').onclick = () => {
      const listEl = document.getElementById('sched-list');
      const count = listEl.querySelectorAll('.sched-row').length;
      const wrap = document.createElement('div');
      wrap.innerHTML = shiftRowHtml(count, '08:00', '16:00').trim();
      const row = wrap.firstElementChild;
      bindShiftRowEvents(row);
      listEl.appendChild(row);
      renumberShifts();
    };

    document.getElementById('btn-open-data').onclick = () => window.MX.api.OpenDataFolder();

    const presetEl = document.getElementById('s-size-preset');
    const wEl = document.getElementById('s-w');
    const hEl = document.getElementById('s-h');
    if (presetEl && wEl && hEl) {
      presetEl.onchange = () => {
        if (presetEl.value === 'custom') return;
        const parts = presetEl.value.split('x');
        const pw = parseInt(parts[0], 10);
        const ph = parseInt(parts[1], 10);
        if (pw && ph) {
          wEl.value = pw;
          hEl.value = ph;
        }
      };
      const syncPresetFromInputs = () => {
        const key = `${parseInt(wEl.value, 10) || 0}x${parseInt(hEl.value, 10) || 0}`;
        const presets = ['180x120', '220x150', '260x175', '300x200', '380x240', '480x300', '640x400', '800x480'];
        presetEl.value = presets.includes(key) ? key : 'custom';
      };
      wEl.oninput = syncPresetFromInputs;
      hEl.oninput = syncPresetFromInputs;
    }

    document.getElementById('btn-save-settings').onclick = async () => {
      try {
        const schedWindows = Array.from(document.querySelectorAll('#sched-list .sched-row')).map((row) => ({
          start: (row.querySelector('.sched-start')?.value || '').trim(),
          end: (row.querySelector('.sched-end')?.value || '').trim(),
        })).filter((w) => w.start && w.end);

        const maxRamRaw = parseInt(document.getElementById('s-maxram').value, 10);
        const maxPrxRaw = parseInt(document.getElementById('s-maxprx').value, 10);
        const newSockPort = parseInt(document.getElementById('s-port').value, 10) || 20278;
        const newUiPort = parseInt(document.getElementById('s-uiport').value, 10) || 20279;
        const portChanged = (cfg.socket_port && newSockPort !== cfg.socket_port) || (cfg.ui_port && newUiPort !== cfg.ui_port);
        await window.MX.api.SaveSettings({
          max_tabs: parseInt(document.getElementById('s-maxtabs').value, 10) || 5,
          window_width: parseInt(document.getElementById('s-w').value, 10) || 380,
          window_height: parseInt(document.getElementById('s-h').value, 10) || 240,
          auto_arrange_grid: document.getElementById('s-grid').checked,
          login_delay_min_ms: parseInt(document.getElementById('s-dmin').value, 10) || 2000,
          login_delay_max_ms: parseInt(document.getElementById('s-dmax').value, 10) || 4000,
          max_acc_per_proxy: Number.isNaN(maxPrxRaw) ? 2 : Math.max(0, maxPrxRaw),
          auto_rotate_proxy: document.getElementById('s-rotprx').checked,
          startup_timeout_sec: parseInt(document.getElementById('s-stimeout').value, 10) || 45,
          max_restarts_10min: parseInt(document.getElementById('s-cbreak').value, 10) || 5,
          max_tab_ram_mb: Number.isNaN(maxRamRaw) ? 380 : Math.max(0, maxRamRaw),
          socket_port: newSockPort,
          ui_port: newUiPort,
          game_exe_path: document.getElementById('s-exe').value.trim(),
          schedule_enabled: document.getElementById('s-sched-on').checked,
          schedule_windows: schedWindows,
          maintenance_enabled: document.getElementById('s-maint-on').checked,
          maintenance_start: document.getElementById('s-maint-s').value.trim(),
          maintenance_end: document.getElementById('s-maint-e').value.trim(),
          maint_exit_before_min: Math.max(1, Math.min(60, parseInt(document.getElementById('s-maint-exit').value, 10) || 5)),
          maint_relogin_after_min: (() => { const n = parseInt(document.getElementById('s-maint-relogin').value, 10); return Number.isNaN(n) ? 30 : Math.max(0, Math.min(240, n)); })(),
          maint_auto_probe_relogin: document.getElementById('s-maint-probe').checked,
          maint_login_on_maint: document.getElementById('s-maint-login').checked,
          maint_notify_telegram: document.getElementById('s-maint-tg').checked,
          telegram_enabled: document.getElementById('s-tg-on').checked,
          telegram_bot_token: document.getElementById('s-tg-token').value.trim(),
          telegram_chat_id: document.getElementById('s-tg-chat').value.trim(),
          notify_on_milestone: document.getElementById('s-tg-mile').checked,
          notify_on_skh: false,
          notify_on_full_set: false,
          notify_on_box_full: false,
          notify_on_low_gem: document.getElementById('s-tg-gem').checked,
          notify_on_proxy_die: true,
          privacy_mode: Boolean(window.MX.privacy.isOn()),
          captcha_auto_solve: document.getElementById('s-cap-on').checked,
          captcha_api_key: document.getElementById('s-cap-key').value.trim(),
          captcha_url: document.getElementById('s-cap-url').value.trim(),
        });
        window.MX.toast(
          portChanged
            ? 'Đã lưu cài đặt! (Khởi động lại QLTK nếu bạn vừa đổi cổng Socket / Web UI)'
            : 'Đã lưu cài đặt hệ thống!',
          'ok'
        );
        await window.MX.refreshBootstrap();
      } catch (err) { window.MX.toast(String(err), 'err'); }
    };

    document.getElementById('btn-check-cap').onclick = async () => {
      const btn = document.getElementById('btn-check-cap');
      const stEl = document.getElementById('s-cap-status');
      const rawUrl = document.getElementById('s-cap-url').value.trim();
      const rawKey = document.getElementById('s-cap-key').value.trim();
      btn.disabled = true;
      stEl.style.color = 'var(--gold, #f59e0b)';
      stEl.textContent = 'Đang kiểm tra...';
      try {
        const res = await window.MX.api.CheckCaptchaKey(rawUrl, rawKey);
        const txt = res.detail ? `${res.message} · ${res.detail}` : (res.message || 'Không rõ');
        if (res.alive) {
          stEl.style.color = 'var(--green, #10b981)';
          stEl.textContent = `✓ ${txt}`;
          window.MX.toast(`Captcha: ${txt}`, 'ok');
        } else {
          stEl.style.color = 'var(--red, #ef4444)';
          stEl.textContent = `✕ ${txt}`;
          window.MX.toast(`Captcha: ${txt}`, 'err');
        }
      } catch (err) {
        stEl.style.color = 'var(--red, #ef4444)';
        stEl.textContent = `✕ ${String(err)}`;
        window.MX.toast(String(err), 'err');
      } finally {
        btn.disabled = false;
      }
    };

    document.getElementById('btn-test-tg').onclick = async () => {
      try {
        await document.getElementById('btn-save-settings').onclick();
        await window.MX.api.TestTelegram();
        window.MX.toast('Đã bắn tin test về Telegram thành công!', 'ok');
      } catch (err) { window.MX.toast('Lỗi Telegram: ' + String(err), 'err'); }
    };

    document.getElementById('btn-sv-add').onclick = () => {
      const tb = document.getElementById('sv-tbody');
      const tr = document.createElement('tr');
      tr.innerHTML = `
        <td><input type="text" class="sv-id" value="sv_custom" style="width:90px;" /></td>
        <td><input type="text" class="sv-name" value="Server Mới" style="width:150px;" /></td>
        <td><input type="text" class="sv-host" value="dragon1.teamobi.com" style="width:230px;" /></td>
        <td><input type="number" class="sv-port" value="14445" style="width:90px;" /></td>
        <td><button class="btn btn-xs btn-danger-ghost sv-del">✕</button></td>
      `;
      tr.querySelector('.sv-del').onclick = () => tr.remove();
      tb.appendChild(tr);
    };

    root.querySelectorAll('.sv-del').forEach((b) => {
      b.onclick = () => b.closest('tr').remove();
    });

    document.getElementById('btn-sv-save').onclick = async () => {
      const list = Array.from(document.querySelectorAll('#sv-tbody tr')).map((tr) => ({
        id: tr.querySelector('.sv-id').value.trim(),
        name: tr.querySelector('.sv-name').value.trim(),
        host: tr.querySelector('.sv-host').value.trim(),
        port: parseInt(tr.querySelector('.sv-port').value, 10) || 14445,
      })).filter((s) => s.host);
      try {
        await window.MX.api.SaveServers(list);
        window.MX.toast(`Đã lưu ${list.length} server!`, 'ok');
        await window.MX.refreshBootstrap();
      } catch (err) { window.MX.toast(String(err), 'err'); }
    };

    document.getElementById('btn-sv-reset').onclick = async () => {
      try {
        const list = await window.MX.api.ResetDefaultServers();
        const cnt = Array.isArray(list) ? list.length : 21;
        window.MX.toast(`Đã khôi phục ${cnt} Server NRO chính mặc định!`, 'ok');
        await window.MX.refreshBootstrap();
      } catch (err) { window.MX.toast(String(err), 'err'); }
    };
  }

  return { render };
})();
