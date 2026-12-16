// Modal Cài Đặt Tự Tạo Bang SLL & Quản Lý Acc Nhả Vàng cho Tab Dây Chuyền Bang
window.MX = window.MX || {};

window.MX.ClanModals = (function () {
  function serverOpts(sel) {
    return (window.MX.state.servers || []).map((s) =>
      `<option value="${window.MX.esc(s.id)}" ${s.id === sel ? 'selected' : ''}>${window.MX.esc(s.name)}</option>`
    ).join('');
  }

  function openConfigModal() {
    const cfg = window.MX.state.clan_config || {};
    const acMode = cfg.auto_create_mode || 'off';
    const dLvl = typeof cfg.daily_level === 'number' ? cfg.daily_level : 0;
    const spotMap = typeof cfg.gold_mule_spot_map === 'number' ? cfg.gold_mule_spot_map : -1;
    const spotZone = typeof cfg.gold_mule_zone_id === 'number' ? cfg.gold_mule_zone_id : -1;

    const body = `
      <div class="form-grid">
        <div class="field">
          <label>Tổng số acc xin vào / 1 Bang (Quota K)</label>
          <input type="number" id="ccfg-k" value="${cfg.clones_per_clan || 3}" min="1" max="20" />
        </div>
        <div class="field">
          <label>🛡 Đơn chờ cùng lúc tối đa / 1 Bang (chống nổ)</label>
          <input type="number" id="ccfg-inflight" value="${cfg.max_inflight_per_clan || 2}" min="1" max="20" />
        </div>
        <div class="field">
          <label>⏱ Giãn nhịp gửi đơn cùng Bang (giây)</label>
          <input type="number" id="ccfg-stagger" value="${typeof cfg.join_stagger_sec === 'number' ? cfg.join_stagger_sec : 2}" min="0" max="30" />
        </div>
        <div class="field">
          <label>Timeout chờ Chủ Bang duyệt (giây)</label>
          <input type="number" id="ccfg-timeout" value="${cfg.leader_accept_timeout_sec || 90}" min="20" max="600" />
        </div>
      </div>
      <div class="check-grid" style="margin-top:8px;">
        <label class="check-row"><input type="checkbox" id="ccfg-ldr-hl" ${cfg.leader_headless !== false ? 'checked' : ''} /> 👻 Mở Chủ Bang &amp; Acc Nhả Vàng bằng Rust IOCP ẩn (~50KB RAM)</label>
        <label class="check-row"><input type="checkbox" id="ccfg-ldr-all" ${cfg.leader_accept_all ? 'checked' : ''} /> Duyệt TẤT CẢ đơn xin vào bang (mặc định: chỉ duyệt clone của tool)</label>
        <label class="check-row"><input type="checkbox" id="ccfg-man-wait" ${cfg.manual_wait_accept ? 'checked' : ''} /> Chế độ 2 (List Tên Bang): Chờ vào bang xong mới đổi acc</label>
      </div>

      <div style="margin-top:12px;padding-top:10px;border-top:1px solid var(--border);">
        <div style="font-weight:700;margin-bottom:6px;color:var(--gold);">🏰 Tự Tạo Bang SLL (tách riêng với Tạo Bang theo chuỗi NV trong Profile)</div>
        <div class="small-sub" style="margin-bottom:8px;line-height:1.4;">
          Khi Dây Chuyền Bang bật mà hết Bang trống trên SV, tự bầu clone NV #12 gom vàng tạo Bang mới rồi tự duyệt các clone khác trong pool vào Bang!
        </div>
        <div class="form-grid">
          <div class="field" style="grid-column:span 2;">
            <label>Phương thức Tự Tạo Bang SLL</label>
            <select id="ccfg-ac-mode">
              <option value="off" ${acMode === 'off' ? 'selected' : ''}>⏸ Tắt — Chỉ bơm vào Bang CĐ 1 &amp; CĐ 2 đã nhập</option>
              <option value="gold_mule" ${acMode === 'gold_mule' ? 'selected' : ''}>💰 Cách 1: Kẹp Acc Clone Nhả Vàng (chết về nhà chờ, acc nhận nhặt 2s/lần)</option>
              <option value="daily_quest" ${acMode === 'daily_quest' ? 'selected' : ''}>📜 Cách 2: Làm NV Hằng Ngày Bò Mộng (từ Rừng Karin, map khóa tự hủy)</option>
            </select>
          </div>
          <div class="field"><label>Số Bang tự tạo tối đa / SV (0 = không giới hạn)</label><input type="number" id="ccfg-ac-count" value="${cfg.auto_create_target_count || 0}" min="0" max="500" /></div>
          <div class="field"><label>Vàng tối thiểu tạo Bang (mặc định 10.000)</label><input type="number" id="ccfg-ac-gold" value="${cfg.auto_create_gold_need || 10000}" min="1000" /></div>
          <div class="field" style="grid-column:span 2;"><label>Tiền tố tên Bang tự tạo (để trống = lấy tên nhân vật)</label><input type="text" id="ccfg-ac-prefix" value="${window.MX.esc(cfg.auto_create_name_prefix || '')}" placeholder="Vd: HTeam -> HTeam01, HTeam02..." maxlength="12" /></div>
        </div>

        <div id="ccfg-gm-box" class="form-grid" style="margin-top:8px;${acMode === 'gold_mule' ? '' : 'display:none;'}">
          <div class="field"><label>Map hẹn Nhả Vàng (-1 = tự chọn Vách núi 42/43/44)</label><input type="number" id="ccfg-gm-map" value="${spotMap}" min="-1" max="200" /></div>
          <div class="field"><label>Khu hẹn Nhả Vàng (-1 = tự chọn khu trống 0 người)</label><input type="number" id="ccfg-gm-zone" value="${spotZone}" min="-1" max="99" /></div>
        </div>

        <div id="ccfg-dq-box" style="margin-top:8px;${acMode === 'daily_quest' ? '' : 'display:none;'}">
          <div class="form-grid">
            <div class="field" style="grid-column:span 2;">
              <label>Mức NV Hằng Ngày Bò Mộng</label>
              <select id="ccfg-dq-lvl">
                <option value="0" ${dLvl === 0 ? 'selected' : ''}>🟢 Dễ (nhiều map sơ sinh đã mở, khuyến nghị)</option>
                <option value="1" ${dLvl === 1 ? 'selected' : ''}>🟡 Khó</option>
                <option value="2" ${dLvl === 2 ? 'selected' : ''}>🔴 Siêu khó</option>
              </select>
            </div>
          </div>
          <div class="check-grid" style="margin-top:6px;">
            <label class="check-row"><input type="checkbox" id="ccfg-dq-mob" ${cfg.daily_do_mob !== false ? 'checked' : ''} /> 👾 Đánh quái (map chưa mở tự hủy)</label>
            <label class="check-row"><input type="checkbox" id="ccfg-dq-kill" ${cfg.daily_do_kill !== false ? 'checked' : ''} /> 🏴 Đánh người (gom dàn acc cờ đen đứng im)</label>
            <label class="check-row"><input type="checkbox" id="ccfg-dq-gold" ${cfg.daily_do_gold ? 'checked' : ''} /> 🪙 Nhặt vàng</label>
            <label class="check-row"><input type="checkbox" id="ccfg-dq-thief" ${cfg.daily_do_thief ? 'checked' : ''} /> 🕵️ Săn ăn trộm</label>
          </div>
        </div>
      </div>
    `;

    window.MX.modal.open('⚙ Cài Đặt Dây Chuyền Bang & Tự Tạo Bang SLL', body, [
      { label: 'Hủy', cls: 'btn-secondary', onClick: () => window.MX.modal.close() },
      {
        label: 'Lưu Cài Đặt',
        cls: 'btn-primary',
        onClick: async () => {
          try {
            await window.MX.api.SaveClanPipelineConfig({
              enabled: Boolean(cfg.enabled),
              clones_per_clan: Math.max(1, Math.min(20, parseInt(document.getElementById('ccfg-k').value, 10) || 3)),
              max_inflight_per_clan: Math.max(1, Math.min(20, parseInt(document.getElementById('ccfg-inflight').value, 10) || 2)),
              join_stagger_sec: Math.max(0, Math.min(30, parseInt(document.getElementById('ccfg-stagger').value, 10) || 0)),
              leader_headless: document.getElementById('ccfg-ldr-hl').checked,
              leader_accept_all: document.getElementById('ccfg-ldr-all').checked,
              manual_wait_accept: document.getElementById('ccfg-man-wait').checked,
              leader_accept_timeout_sec: Math.max(20, parseInt(document.getElementById('ccfg-timeout').value, 10) || 90),
              auto_create_mode: document.getElementById('ccfg-ac-mode').value || 'off',
              auto_create_target_count: Math.max(0, parseInt(document.getElementById('ccfg-ac-count').value, 10) || 0),
              auto_create_gold_need: Math.max(1000, parseInt(document.getElementById('ccfg-ac-gold').value, 10) || 10000),
              auto_create_name_prefix: document.getElementById('ccfg-ac-prefix').value.trim(),
              gold_mule_spot_map: (() => { const v = parseInt(document.getElementById('ccfg-gm-map').value, 10); return Number.isNaN(v) ? -1 : v; })(),
              gold_mule_zone_id: (() => { const v = parseInt(document.getElementById('ccfg-gm-zone').value, 10); return Number.isNaN(v) ? -1 : v; })(),
              daily_level: Math.max(0, Math.min(2, parseInt(document.getElementById('ccfg-dq-lvl').value, 10) || 0)),
              daily_do_mob: document.getElementById('ccfg-dq-mob').checked,
              daily_do_gold: document.getElementById('ccfg-dq-gold').checked,
              daily_do_kill: document.getElementById('ccfg-dq-kill').checked,
              daily_do_thief: document.getElementById('ccfg-dq-thief').checked,
            });
            window.MX.modal.close();
            window.MX.toast('✅ Đã lưu cài đặt Dây Chuyền Bang & Tự Tạo Bang SLL!', 'ok');
            await window.MX.refreshBootstrap();
          } catch (e) { window.MX.toast(String(e), 'err'); }
        },
      },
    ]);

    const sel = document.getElementById('ccfg-ac-mode');
    if (sel) {
      sel.onchange = () => {
        document.getElementById('ccfg-gm-box').style.display = sel.value === 'gold_mule' ? '' : 'none';
        document.getElementById('ccfg-dq-box').style.display = sel.value === 'daily_quest' ? '' : 'none';
      };
    }
  }

  function openGoldMuleModal() {
    const esc = window.MX.esc;
    const priv = window.MX.privacy;
    const defSv = (window.MX.state.servers || [])[0]?.id || 'sv7';
    const mules = window.MX.state.gold_mules || [];

    const rowsHtml = mules.length === 0
      ? `<tr><td colspan="6" style="text-align:center;color:var(--text-dim);padding:12px;">Chưa có acc Nhả Vàng nào.</td></tr>`
      : mules.map((m) => `
        <tr>
          <td><b>${esc(priv.maskUser(m.username, m.account_id))}</b></td>
          <td>${esc(m.server_name || m.server_id)}</td>
          <td>${esc(priv.maskChar(m.char_name, '—'))}</td>
          <td class="text-gold">${Number(m.gold || 0).toLocaleString('en-US')}</td>
          <td>${m.running ? '<span class="badge b-farm">ON</span>' : '<span class="badge b-idle">OFF</span>'} <span class="small-sub">${esc(priv.maskText(m.status_text || ''))}</span></td>
          <td>
            <button class="btn btn-xs btn-success gm-act" data-act="start" data-id="${esc(m.account_id)}">▶</button>
            <button class="btn btn-xs btn-secondary gm-act" data-act="stop" data-id="${esc(m.account_id)}">⏹</button>
            <button class="btn btn-xs btn-danger gm-act" data-act="del" data-id="${esc(m.account_id)}">🗑</button>
          </td>
        </tr>`).join('');

    const body = `
      <div class="small-sub" style="margin-bottom:8px;line-height:1.45;">
        Acc Nhả Vàng (tách riêng khỏi Dàn Clone) tự chọn map/khu vắng 0 người, chờ acc nhận tới rồi tự đánh chết bản thân &amp; về nhà chờ tới khi acc kia nhặt xong (2s/nhịp).
      </div>
      <div class="table-wrap" style="max-height:160px;overflow:auto;margin-bottom:10px;">
        <table class="data-table">
          <thead><tr><th>Tài khoản</th><th>SV</th><th>Nhân vật</th><th>Vàng</th><th>Trạng thái</th><th></th></tr></thead>
          <tbody id="gm-tbody">${rowsHtml}</tbody>
        </table>
      </div>
      <div class="field">
        <label>Thêm acc Nhả Vàng (mỗi dòng: <code>user|pass</code> hoặc <code>user|pass|sv7</code>)</label>
        <textarea id="gm-raw" rows="4" placeholder="nhavang01|matkhau01|sv7&#10;nhavang02|matkhau02|sv7"></textarea>
      </div>
      <div class="form-grid">
        <div class="field"><label>Server mặc định</label><select id="gm-sv">${serverOpts(defSv)}</select></div>
        <div class="field"><label>Proxy riêng (để trống = Auto)</label><input type="text" id="gm-prx" placeholder="host:port:user:pass" /></div>
      </div>
    `;

    window.MX.modal.open('💰 Quản Lý Acc Nhả Vàng (Tạo Bang Cách 1)', body, [
      { label: 'Đóng', cls: 'btn-secondary', onClick: () => window.MX.modal.close() },
      {
        label: '💰 Thêm Acc Nhả Vàng',
        cls: 'btn-primary',
        onClick: async () => {
          try {
            const raw = document.getElementById('gm-raw').value.trim();
            if (!raw) { window.MX.toast('Chưa nhập tài khoản Nhả Vàng!', 'warn'); return; }
            const res = await window.MX.api.ImportGoldMules({
              raw_text: raw,
              server_id: document.getElementById('gm-sv').value,
              proxy_id: 'auto',
              custom_proxy: document.getElementById('gm-prx').value.trim(),
            });
            window.MX.toast(`💰 Đã thêm ${res.added} acc Nhả Vàng (bỏ qua ${res.skipped}).`, 'ok');
            await window.MX.refreshBootstrap();
            openGoldMuleModal();
          } catch (e) { window.MX.toast(String(e), 'err'); }
        },
      },
    ]);

    const tbody = document.getElementById('gm-tbody');
    if (tbody) {
      tbody.onclick = async (e) => {
        const btn = e.target.closest('.gm-act');
        if (!btn) return;
        const id = btn.dataset.id;
        const act = btn.dataset.act;
        try {
          if (act === 'start') await window.MX.api.StartGoldMules([id]);
          else if (act === 'stop') await window.MX.api.StopGoldMules([id]);
          else if (act === 'del') {
            if (!confirm('Xóa acc Nhả Vàng này?')) return;
            await window.MX.api.DeleteGoldMules([id]);
          }
          await window.MX.refreshBootstrap();
          openGoldMuleModal();
        } catch (err) { window.MX.toast(String(err), 'err'); }
      };
    }
  }

  return { openConfigModal, openGoldMuleModal };
})();
