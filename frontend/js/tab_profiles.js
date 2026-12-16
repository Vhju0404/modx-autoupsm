// Tab 2: Quản Lý Profile Cày Sức Mạnh & Nhiệm Vụ Theo 3 Mốc (Đồng bộ Live qua Socket)
window.MX = window.MX || {};

window.MX.ProfilesTab = (function () {
  const CHARM_LIST = [
    { id: 213, name: 'Trí Tuệ' },
    { id: 214, name: 'Mạnh Mẽ' },
    { id: 215, name: 'Da Trâu' },
    { id: 216, name: 'Oai Hùng' },
    { id: 217, name: 'Bất Tử' },
    { id: 218, name: 'Dẻo Dai' },
    { id: 219, name: 'Thu Hút' },
    { id: 671, name: 'Trí Tuệ x3' },
    { id: 672, name: 'Trí Tuệ x4' },
  ];

  const MILESTONE_MODES = {
    moc_1_karin: '🥇 Mốc 1: Đến NV đánh Thần Mèo là ngưng (NV #10)',
    moc_2_clan: '🥈 Mốc 2: Đến NV vào Bang là ngưng — không tạo bang (NV #12)',
    moc_3_map12k: '🔥 Mốc 3: Đến Map 12K → Up 20Tr SM (tự up HP 10k/KI 1k/SĐ 300 trước Bulon)',
    custom: '⚙️ Mốc Tự Chỉnh (Tự đặt Sức Mạnh & Nhiệm vụ dừng)',
  };

  const FARM_MODES = {
    sp_normal: 'Đánh Thường Free 0 Ngọc (Ăn Đùi Gà Nhà)',
    sp_tdlt: 'Dùng TDLT (Hết ngọc tự chuyển đánh thường)',
    up_pet: 'Up Đệ Tử',
    private_ticket: 'Map Riêng (Vé 1825)',
  };

  const SATELLITE_LIST = [
    { id: 343, name: '🛰️ Vệ tinh Trí Tuệ (343 · +20% TNSM)' },
    { id: 342, name: '🛰️ Vệ tinh Trí Lực (342 · hồi KI)' },
    { id: 344, name: '🛰️ Vệ tinh Phòng Thủ (344 · +Giáp)' },
    { id: 345, name: '🛰️ Vệ tinh Sinh Lực (345 · hồi HP)' },
  ];

  const SHOP_GEAR_SLOTS = [
    { id: 2, label: '🥊 Găng' },
    { id: 0, label: '🥋 Áo' },
    { id: 1, label: '👖 Quần' },
    { id: 3, label: '👟 Giày' },
    { id: 4, label: '📡 Rada' },
  ];

  let activeId = '';

  function parseIntIdList(raw) {
    if (!raw) return [];
    const seen = new Set();
    const out = [];
    for (const part of String(raw).split(/[\s,;|]+/)) {
      const n = parseInt(part.trim(), 10);
      if (!Number.isNaN(n) && n > 0 && !seen.has(n)) {
        seen.add(n);
        out.push(n);
      }
    }
    return out;
  }

  function parsePowerList(raw) {
    if (!raw) return [];
    const seen = new Set();
    const out = [];
    for (const tok of String(raw).split(/[,;|\n]+/)) {
      const s = tok.trim().toLowerCase().replace(/\s+/g, '');
      if (!s) continue;
      let mult = 1;
      let numStr = s;
      if (s.endsWith('tr') || s.endsWith('m')) {
        mult = 1000000;
        numStr = s.replace(/(tr|m)$/, '');
      } else if (s.endsWith('k')) {
        mult = 1000;
        numStr = s.replace(/k$/, '');
      } else if (s.endsWith('b') || s.endsWith('ty')) {
        mult = 1000000000;
        numStr = s.replace(/(b|ty)$/, '');
      }
      const cleaned = mult > 1 ? numStr.replace(/,/g, '.') : numStr.replace(/[.,_]/g, '');
      const f = parseFloat(cleaned);
      if (!Number.isFinite(f) || f <= 0) continue;
      const val = Math.round(f * mult);
      if (val > 0 && !seen.has(val)) {
        seen.add(val);
        out.push(val);
      }
    }
    out.sort((a, b) => a - b);
    return out;
  }

  function renderAllMapOptions(curVal, query) {
    const q = (query || '').trim().toLowerCase();
    const presets = window.MX.state.map_presets || [];
    const autoLabel = '🧭 Tự động theo Leo Thang / Map từng hành tinh (-1)';
    let html = `<option value="-1" ${curVal < 0 ? 'selected' : ''}>${autoLabel}</option>`;
    let matchedCur = curVal < 0;
    for (const m of presets) {
      if (m.id < 0) continue;
      const label = `[${m.id}] ${m.name} (${m.planet || 'Chung'})`;
      if (q && !label.toLowerCase().includes(q) && String(m.id) !== q) continue;
      if (m.id === curVal) matchedCur = true;
      html += `<option value="${m.id}" ${m.id === curVal ? 'selected' : ''}>${window.MX.esc(label)}</option>`;
    }
    if (!matchedCur && curVal >= 0) {
      html += `<option value="${curVal}" selected>[${curVal}] Map tùy chỉnh #${curVal}</option>`;
    }
    return html;
  }

  function numOr(v, def) {
    return typeof v === 'number' && !Number.isNaN(v) ? v : def;
  }

  function intInput(id, def) {
    const el = document.getElementById(id);
    if (!el) return def;
    const n = parseInt(el.value, 10);
    return Number.isNaN(n) ? def : n;
  }

  function render() {
    const root = document.getElementById('tab-profiles');
    const st = window.MX.state;
    const profiles = st.profiles || [];
    if (!activeId || !profiles.some((p) => p.id === activeId)) {
      activeId = profiles[0]?.id || '';
    }
    const cur = profiles.find((p) => p.id === activeId);
    const esc = window.MX.esc;

    root.innerHTML = `
      <div class="split-layout">
        <div class="split-left">
          <div style="display:flex;gap:6px;">
            <button class="btn btn-primary btn-sm" style="flex:1;" id="btn-prof-new">＋ Tạo Profile Mốc</button>
            <button class="btn btn-secondary btn-sm" id="btn-prof-dup" title="Nhân bản Profile đang chọn">❐</button>
          </div>
          <div id="prof-list" style="display:flex;flex-direction:column;gap:6px;">
            ${profiles.map((p) => `
              <div class="profile-card ${p.id === activeId ? 'active' : ''}" data-pid="${esc(p.id)}">
                <div class="profile-card-name">${esc(p.name)}</div>
                <div class="profile-card-mode">${esc(MILESTONE_MODES[p.milestone_mode] || p.milestone_mode || 'Mốc 1')}</div>
              </div>
            `).join('')}
          </div>
        </div>
        <div class="split-right" id="prof-editor">
          ${cur ? renderEditor(cur) : '<div class="card text-dim">Chọn hoặc tạo Profile Mốc mới.</div>'}
        </div>
      </div>
    `;

    root.querySelectorAll('.profile-card').forEach((el) => {
      el.onclick = () => {
        activeId = el.dataset.pid;
        render();
      };
    });

    document.getElementById('btn-prof-new').onclick = async () => {
      const base = cur ? { ...cur, id: '', name: 'Profile Mốc Mới' } : null;
      if (!base) return;
      try {
        const saved = await window.MX.api.SaveProfile(base);
        activeId = saved.id;
        window.MX.toast('Đã tạo Profile mới!', 'ok');
        await window.MX.refreshBootstrap();
      } catch (err) { window.MX.toast(String(err), 'err'); }
    };

    document.getElementById('btn-prof-dup').onclick = async () => {
      if (!cur) return;
      try {
        const saved = await window.MX.api.SaveProfile({ ...cur, id: '', name: `${cur.name} (Copy)` });
        activeId = saved.id;
        window.MX.toast('Đã nhân bản Profile!', 'ok');
        await window.MX.refreshBootstrap();
      } catch (err) { window.MX.toast(String(err), 'err'); }
    };

    if (cur) bindEditorEvents(cur);
  }

  function renderEditor(p) {
    const esc = window.MX.esc;
    const charmSet = new Set(p.charm_ids || []);
    const mMode = p.milestone_mode || 'custom';
    const rawPMode = p.potential_mode || 'default_400_sd';
    const pMode = (rawPMode === 'quest_smart' || rawPMode === 'max_sd') ? 'default_400_sd' : rawPMode;
    const prefG = typeof p.preferred_gender === 'number' ? p.preferred_gender : -1;

    return `
      <div class="card">
        <div class="card-title">
          <span>🎯 Cấu Hình Mốc Sức Mạnh &amp; Nhiệm Vụ Acc Clone</span>
          <div style="display:flex;gap:8px;">
            <button class="btn btn-danger-ghost btn-sm" id="btn-prof-del">🗑 Xóa</button>
            <button class="btn btn-primary btn-sm" id="btn-prof-save">💾 Lưu &amp; Đồng Bộ Live</button>
          </div>
        </div>
        <div class="form-grid">
          <div class="field"><label>Tên Profile</label><input type="text" id="p-name" value="${esc(p.name)}" /></div>
          <div class="field"><label>Chế độ Chiến Đấu</label>
            <select id="p-mode">
              ${Object.entries(FARM_MODES).map(([k, v]) => `<option value="${k}" ${p.farm_mode === k ? 'selected' : ''}>${esc(v)}</option>`).join('')}
            </select>
          </div>
          <div class="field" style="grid-column:span 2;">
            <label>🏆 Chọn Mốc Mục Tiêu Cần Đạt (Đổi mốc sẽ tự điền chuẩn thông số gợi ý)</label>
            <select id="p-milemode">
              ${Object.entries(MILESTONE_MODES).map(([k, v]) => `<option value="${k}" ${mMode === k ? 'selected' : ''}>${esc(v)}</option>`).join('')}
            </select>
          </div>
          <div class="field">
            <label>⚡ Sức Mạnh mục tiêu (0 = Mốc 3 mặc định 20Tr SM)</label>
            <input type="number" id="p-tpow" value="${numOr(p.target_power, 0)}" min="0" step="10000" />
          </div>
          <div class="field">
            <label>🧭 Mốc Nhiệm Vụ dừng (3 Mốc chuẩn)</label>
            <div style="display:flex;gap:6px;">
              <select id="p-ttask-preset" style="flex:1;">${window.MX.Milestones.renderSelectOptions(numOr(p.target_task_id, 0), '0 — Chỉ train quái (không dừng theo NV)')}</select>
              <input type="number" id="p-ttask" value="${numOr(p.target_task_id, 0)}" min="0" max="50" style="width:68px;" title="Số NV dừng" />
            </div>
          </div>
          <div class="field">
            <label>Khi Đạt Mốc Xong Sẽ Làm Gì?</label>
            <select id="p-miledone">
              <option value="stop_rotate" ${(!p.on_milestone_done || p.on_milestone_done === 'stop_rotate') ? 'selected' : ''}>✓ Đánh dấu Xong → Đóng tab → Tự xoay sang acc kế tiếp</option>
              <option value="stand_home" ${p.on_milestone_done === 'stand_home' ? 'selected' : ''}>🏠 Về nhà đứng chờ (giữ cửa sổ để giao dịch luôn)</option>
              <option value="keep_farming" ${p.on_milestone_done === 'keep_farming' ? 'selected' : ''}>⚔ Báo Telegram 1 lần rồi cứ cày tiếp</option>
            </select>
          </div>
          <div class="field">
            <label>Hành tinh mặc định khi Tự Tạo Nhân Vật</label>
            <select id="p-prefgender">
              <option value="-1" ${prefG === -1 ? 'selected' : ''}>🎲 Ngẫu nhiên đều 3 hành tinh</option>
              <option value="0" ${prefG === 0 ? 'selected' : ''}>🌍 Trái Đất</option>
              <option value="1" ${prefG === 1 ? 'selected' : ''}>🟢 Namek</option>
              <option value="2" ${prefG === 2 ? 'selected' : ''}>🔥 Xayda</option>
            </select>
          </div>
          <div class="field">
            <label>Tạo tên NV theo lô (để trống = random 7–8 ký tự)</label>
            <input type="text" id="p-cprefix" value="${esc(p.char_name_prefix === 'mx' ? '' : (p.char_name_prefix || ''))}" placeholder="Vd: qqnee → qqnee7k3a (tối đa 10 ký tự)" maxlength="9" />
          </div>
          <div class="field"><label>Mô tả ngắn</label><input type="text" id="p-desc" value="${esc(p.description || '')}" /></div>
        </div>

        <div class="check-grid" style="margin-top:10px;">
          <label class="check-row"><input type="checkbox" id="p-doquest" ${p.do_main_quest !== false ? 'checked' : ''} /> 🧭 <b>Tự làm chuỗi Nhiệm Vụ chính</b> (Mộc nhân → Đùi gà → Đứa bé → Tàu Pảy Pảy → Thần Mèo Karin → Vào Bang)</label>
          <label class="check-row"><input type="checkbox" id="p-dynmap" ${p.dynamic_power_map !== false ? 'checked' : ''} /> 📈 <b>Tự động Leo Thang Bãi Quái theo cấp Sức Mạnh</b> (nhảy TN nhanh gấp 5–10× đứng im 1 map, chết tự lùi 1 bậc)</label>
          <label class="check-row"><input type="checkbox" id="p-equip" ${p.auto_equip_gear !== false ? 'checked' : ''} /> 🥋 Tự mặc đồ tân thủ &amp; thay trang bị mạnh hơn rớt ra trong túi</label>
          <label class="check-row"><input type="checkbox" id="p-pea" ${p.auto_harvest_pea !== false ? 'checked' : ''} /> 🍗 Tiện tay thu đậu mỗi khi về nhà &amp; hết đậu/KI tự về ăn Đùi Gà Nướng (0 tốn ngọc)</label>
          <label class="check-row"><input type="checkbox" id="p-uppunch2" ${p.auto_upgrade_punch_lv2 ? 'checked' : ''} /> 👊 <b>Tự nâng Đấm lên Lv2</b> (Tích đủ TN tự gặp Sư Phụ học Đấm Lv2 — tùy chọn bật/tắt)</label>
          <label class="check-row"><input type="checkbox" id="p-uppea2" ${p.auto_upgrade_pea_lv2 ? 'checked' : ''} /> 🌱 <b>Tự nâng Cây Đậu Thần lên Lv2</b> (Về nhà đủ vàng tự nâng cây đậu Lv2 — tùy chọn bật/tắt)</label>
        </div>

        <div class="form-grid" style="margin-top:10px;">
          <div class="field" style="grid-column:span 2;">
            <label>🚩 Tự động Bật Cờ PK (+Tiềm Năng / Sức Mạnh khi đánh quái)</label>
            <select id="p-autoflag">
              <option value="0" ${!p.auto_flag_type ? 'selected' : ''}>🏳 Không tự bật cờ (mặc định)</option>
              <option value="8" ${p.auto_flag_type === 8 ? 'selected' : ''}>🏴 Cờ Đen (+10% TNSM · cày nhanh nhất)</option>
              <option value="1" ${p.auto_flag_type === 1 ? 'selected' : ''}>🟦 Cờ Xanh dương (+5% TNSM)</option>
              <option value="2" ${p.auto_flag_type === 2 ? 'selected' : ''}>🟥 Cờ Đỏ (+5% TNSM)</option>
              <option value="3" ${p.auto_flag_type === 3 ? 'selected' : ''}>🟪 Cờ Tím (+5% TNSM)</option>
              <option value="4" ${p.auto_flag_type === 4 ? 'selected' : ''}>🟨 Cờ Vàng (+5% TNSM)</option>
              <option value="5" ${p.auto_flag_type === 5 ? 'selected' : ''}>🟩 Cờ Xanh lá (+5% TNSM)</option>
              <option value="6" ${p.auto_flag_type === 6 ? 'selected' : ''}>🩷 Cờ Hồng (+5% TNSM)</option>
              <option value="7" ${p.auto_flag_type === 7 ? 'selected' : ''}>🟧 Cờ Cam (+5% TNSM)</option>
            </select>
          </div>
        </div>

        <div style="margin-top:10px;border-top:1px solid var(--border);padding-top:10px;">
          <div class="small-sub" style="margin-bottom:6px;color:var(--gold);"><b>🏰 Bang Hội &amp; NV Hằng Ngày lúc cày theo chuỗi NV</b> (tách riêng với Tạo Bang SLL bên Dây Chuyền Bang)</div>
          <div class="form-grid">
            <div class="field">
              <label>Chế độ xử lý NV #12 (Vào Bang)</label>
              <select id="p-profclanmode">
                <option value="join_list" ${(!p.profile_clan_mode || p.profile_clan_mode === 'join_list') ? 'selected' : ''}>📝 Xin vào danh sách Tên Bang bên phải</option>
                <option value="auto_create_gold_mule" ${p.profile_clan_mode === 'auto_create_gold_mule' ? 'selected' : ''}>💰 Tự Tạo Bang — Cách 1: Kẹp Acc Nhả Vàng</option>
                <option value="auto_create_daily" ${p.profile_clan_mode === 'auto_create_daily' ? 'selected' : ''}>📜 Tự Tạo Bang — Cách 2: Làm NV Hằng Ngày Bò Mộng</option>
                <option value="auto_create_farm" ${p.profile_clan_mode === 'auto_create_farm' ? 'selected' : ''}>⚔ Tự Tạo Bang — Tự cày vàng thường</option>
              </select>
              <label class="check-row" style="margin-top:8px;"><input type="checkbox" id="p-joinclan" ${p.auto_join_clan ? 'checked' : ''} /> Bật Tự Tìm &amp; Xin Vào Bang (chế độ List Tên)</label>
              <label style="margin-top:6px;">🛡 Số acc tối đa xin vào 1 Bang (1–20)</label>
              <input type="number" id="p-maxclan" value="${numOr(p.max_clones_per_clan, 3) || 3}" min="1" max="20" />
            </div>
            <div class="field">
              <label>Danh sách Tên Bang muốn xin vào (mỗi dòng 1 tên bang — để trống = dừng ở NV #12)</label>
              <textarea id="p-clanname" rows="4" placeholder="BangClone01&#10;BangClone02&#10;BangClone03">${esc(p.target_clan_name || '')}</textarea>
            </div>
          </div>

          <div style="margin-top:10px;padding-top:8px;border-top:1px dashed var(--border);">
            <div class="form-grid">
              <div class="field" style="grid-column:span 2;">
                <label class="check-row"><input type="checkbox" id="p-daily-on" ${p.auto_daily_quest ? 'checked' : ''} /> 📜 <b>Tự làm NV Hằng Ngày Bò Mộng</b> (mở từ NV #12 Vào Bang · vừa lấy SM vừa lấy vàng, map chưa mở tự hủy)</label>
              </div>
              <div class="field">
                <label>Mức NV Bò Mộng</label>
                <select id="p-daily-lvl">
                  <option value="0" ${!p.daily_level ? 'selected' : ''}>🟢 Dễ (ưu tiên map sơ sinh)</option>
                  <option value="1" ${p.daily_level === 1 ? 'selected' : ''}>🟡 Khó</option>
                  <option value="2" ${p.daily_level === 2 ? 'selected' : ''}>🔴 Siêu khó</option>
                </select>
              </div>
              <div class="field"><label>Mục tiêu vàng Bò Mộng (0 = làm hết lượt ngày)</label><input type="number" id="p-daily-gtgt" value="${p.daily_gold_target || 0}" min="0" /></div>
            </div>
            <div class="check-grid" style="margin-top:6px;">
              <label class="check-row"><input type="checkbox" id="p-daily-mob" ${p.daily_do_mob !== false ? 'checked' : ''} /> 👾 Đánh quái</label>
              <label class="check-row"><input type="checkbox" id="p-daily-kill" ${p.daily_do_kill !== false ? 'checked' : ''} /> 🏴 Đánh người (gom dàn acc cờ đen đứng im)</label>
              <label class="check-row"><input type="checkbox" id="p-daily-gold" ${p.daily_do_gold ? 'checked' : ''} /> 🪙 Nhặt vàng</label>
              <label class="check-row"><input type="checkbox" id="p-daily-thief" ${p.daily_do_thief ? 'checked' : ''} /> 🕵️ Săn ăn trộm</label>
            </div>
          </div>
          ${window.MX.ChallengeUI.renderCard(p)}
        </div>
      </div>

      <div class="card">
        <div class="card-title">🗺️ Chọn Map &amp; Khu Up · Up Cùng Nhau · Cắm Vệ Tinh Luân Phiên</div>
        <div class="form-grid">
          <div class="field" style="grid-column:span 2;">
            <label>📍 Map Up tự chọn (giống Up SM / Up Vàng — nhập tên hoặc ID để lọc nhanh; -1 = theo Leo Thang)</label>
            <div style="display:flex;gap:6px;flex-wrap:wrap;">
              <input type="text" id="p-farmmap-search" placeholder="🔎 Tìm tên / ID map..." style="width:170px;" />
              <select id="p-farmmap-sel" style="flex:1;min-width:220px;">
                ${renderAllMapOptions(typeof p.farm_map_id === 'number' ? p.farm_map_id : -1, '')}
              </select>
              <input type="number" id="p-farmmap-id" value="${typeof p.farm_map_id === 'number' ? p.farm_map_id : -1}" min="-1" max="300" style="width:76px;" title="ID Map (-1 = tự động)" />
            </div>
          </div>
          <div class="field" style="grid-column:span 2;">
            <label>🔥 Map Up sau NV #16 (Mốc 3 · Map 12K → 20Tr SM — không chọn mặc định Thung lũng Namếc)</label>
            <select id="p-post16map">
              <option value="10" ${(numOr(p.post_quest_map_id, 10) || 10) === 10 ? 'selected' : ''}>10 — Thung lũng Namếc (Mặc định · Namec · mở sau NV #16)</option>
              <option value="19" ${numOr(p.post_quest_map_id, 10) === 19 ? 'selected' : ''}>19 — Thành phố Vegeta (Xayda · mở sau NV #16)</option>
              <option value="6" ${numOr(p.post_quest_map_id, 10) === 6 ? 'selected' : ''}>6 — Đông Karin (Trái Đất · mở sau NV #16)</option>
              <option value="111" ${numOr(p.post_quest_map_id, 10) === 111 ? 'selected' : ''}>111 — Đông Nam Karin (Trái Đất)</option>
              <option value="34" ${numOr(p.post_quest_map_id, 10) === 34 ? 'selected' : ''}>34 — Đông Nam Guru (Namec · 6K HP)</option>
            </select>
          </div>
          <div class="field">
            <label>🚪 Khu Up tự chọn (-1 = tự tìm khu / khu chung nhóm)</label>
            <input type="number" id="p-farmzone" value="${typeof p.farm_zone_id === 'number' ? p.farm_zone_id : -1}" min="-1" max="99" />
          </div>
          <div class="field">
            <label>🛰️ Loại Vệ tinh &amp; số cái duy trì trong map (1–3)</label>
            <div style="display:flex;gap:6px;">
              <select id="p-satid" style="flex:1;">
                ${SATELLITE_LIST.map((s) => `<option value="${s.id}" ${(p.satellite_item_id || 343) === s.id ? 'selected' : ''}>${esc(s.name)}</option>`).join('')}
              </select>
              <input type="number" id="p-satcnt" value="${numOr(p.satellite_target_count, 3) || 3}" min="1" max="3" style="width:62px;" title="Số vệ tinh duy trì (tối đa 3)" />
            </div>
          </div>
        </div>
        <div class="check-grid" style="margin-top:8px;">
          <label class="check-row"><input type="checkbox" id="p-groupfarm" ${p.group_farm_enabled ? 'checked' : ''} /> 🤝 <b>Up cùng nhau (dồn hết vào 1 khu)</b> — tất cả acc chung server &amp; profile gom về cùng 1 khu train, đỡ chết &amp; nhiều TN cộng skill</label>
          <label class="check-row"><input type="checkbox" id="p-autosat" ${p.auto_satellite ? 'checked' : ''} /> 🛰️ <b>Tự cắm Vệ tinh luân phiên theo danh sách</b> — từng acc cắm đủ 3 cái trong map, acc này hết vệ tinh tự chuyển acc kế tiếp</label>
        </div>
        ${window.MX.ClanFarmUI.renderSection(p)}
        <div class="form-grid" style="margin-top:8px;">
          <div class="field" style="grid-column:span 2;">
            <label>🧭 Thứ tự ưu tiên khi Up cùng nhau &amp; làm Nhiệm Vụ</label>
            <select id="p-groupquestmode">
              <option value="quest_first" ${(p.group_quest_mode || 'quest_first') !== 'farm_first_sync' ? 'selected' : ''}>⚡ 1. Ưu tiên làm NV trước — acc nào đạt SM tự đi làm NV ngay, acc đạt SM khác chạy theo làm chung</option>
              <option value="farm_first_sync" ${p.group_quest_mode === 'farm_first_sync' ? 'selected' : ''}>🛡️ 2. Ưu tiên Up SM trước — chờ TẤT CẢ acc trong nhóm đạt đủ SM rồi mới đồng loạt đi làm NV (tránh làm dở quay lại up)</option>
            </select>
          </div>
          <div class="field" style="grid-column:span 2;padding:8px 10px;border:1px dashed var(--border);border-radius:8px;background:rgba(255,255,255,0.02);">
            <label class="check-row" style="margin-bottom:6px;">
              <input type="checkbox" id="p-gf-holdpow-on" ${p.group_farm_target_power_enabled ? 'checked' : ''} />
              🧱 <b>Cùng nhau Up tới mốc SM rồi mới đi làm NV</b> — khi đã mở bãi up chung, giữ cả nhóm ở lại up cùng nhau cho tới khi TẤT CẢ đạt đủ mốc SM bên dưới mới đi làm NV (tránh chạy lẻ bị quái cắn chết)
            </label>
            <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap;">
              <input type="number" id="p-gf-holdpow" value="${numOr(p.group_farm_target_power, 0)}" min="0" step="100000" style="width:190px;" placeholder="Vd: 5000000 (5Tr SM)" />
              <span class="small-sub" style="margin:0;">(0 = Mốc 3 tự giữ trước Bulon tới chỉ số HP 10k / KI 1k / SĐ 300)</span>
            </div>
          </div>
        </div>
        <div style="margin-top:10px;padding-top:8px;border-top:1px dashed var(--border);">
          <div class="form-grid">
            <div class="field" style="grid-column:span 2;">
              <label class="check-row"><input type="checkbox" id="p-autodrop" ${p.auto_drop_items ? 'checked' : ''} /> 🗑 <b>Auto vứt đồ rác theo ID ngay tại bãi</b> (tự động bảo vệ đồ SKH, đồ sao, đậu thần, TĐLT, vệ tinh, ngọc, thỏi vàng)</label>
            </div>
            <div class="field">
              <label>Danh sách ID đồ cần vứt (ngăn cách dấu phẩy, vd: 74, 225, 441)</label>
              <input type="text" id="p-dropids" value="${esc((p.drop_item_ids || []).join(', '))}" placeholder="Vd: 225, 441, 442, 443" />
            </div>
            <div class="field">
              <label>⏱ Tốc độ vứt đồ (ms giữa 2 món · 300–60000ms · mặc định 1000ms để đỡ lag)</label>
              <input type="number" id="p-dropspd" value="${numOr(p.drop_speed_ms, 1000) || 1000}" min="300" max="60000" step="100" />
            </div>
          </div>
        </div>
        ${window.MX.ProfileLootUI.renderSection(p)}
        <div style="margin-top:10px;padding-top:8px;border-top:1px dashed var(--border);">
          <div class="form-grid">
            <div class="field" style="grid-column:span 2;">
              <label class="check-row">
                <input type="checkbox" id="p-shopgear-on" ${p.auto_shop_gear_enabled ? 'checked' : ''} />
                🛒 <b>Tự về NPC làng bán rác + mua đồ mặc theo mốc SM (bằng vàng, 0 tốn ngọc)</b>
                <span class="badge" style="margin-left:6px;background:rgba(245,158,11,0.18);color:#fde68a;border:1px solid rgba(245,158,11,0.4);">⭐ Khuyến nghị dùng với các server VIP + Super</span>
              </label>
              <div class="small-sub" style="margin-top:2px;">Đạt từng mốc SM bên dưới → chạy về NPC cửa hàng làng (Bunma / Dende / Appule) bán rác gom vàng rồi xem đồ mặc được mạnh hơn đồ đang mặc; đủ vàng thì mua mặc luôn, thiếu vàng tự nhịn quay lại bãi train (tuyệt đối 0 tốn ngọc).</div>
            </div>
            <div class="field" style="grid-column:span 2;">
              <label>⚡ Các mốc SM chạy về NPC làng bán rác &amp; xem mua đồ (ngăn cách dấu phẩy, hỗ trợ K / M, vd: 100K, 500K, 1.5M, 5M)</label>
              <input type="text" id="p-shopgear-miles" value="${esc((p.auto_shop_gear_milestones || []).join(', '))}" placeholder="Vd: 100000, 500000, 1500000, 5000000" />
            </div>
            <div class="field">
              <label>🛡️ Từ SM tối thiểu (0 = mọi đồ · đặt Từ = Đến vd 3.2M tự mở trọn bộ bậc đó 40–100%)</label>
              <input type="number" id="p-shopgear-min" value="${numOr(p.auto_shop_gear_min_power, 0)}" min="0" step="10000" />
            </div>
            <div class="field">
              <label>🛡️ Đến SM tối đa (0 = ≤ SM acc · vd bậc 3.2M: Giày 1.4M · Quần 1.8M · Áo 2.2M · Rada 2.3M · Găng 3.2M)</label>
              <input type="number" id="p-shopgear-max" value="${numOr(p.auto_shop_gear_max_power, 0)}" min="0" step="10000" />
            </div>
            <div class="field" style="grid-column:span 2;">
              <label>🎯 Thứ tự ưu tiên mua trước (tích chọn loại muốn mua · bấm ◀ ▶ đổi thứ tự phòng thiếu vàng)</label>
              <div id="p-shopgear-slots" style="display:flex;gap:6px;flex-wrap:wrap;align-items:center;"></div>
            </div>
          </div>
        </div>
      </div>

      <div class="card">
        <div class="card-title">💪 Chiến Thuật Cộng Tiềm Năng Thông Minh (x100 · x10 · x1)</div>
        <div class="form-grid">
          <div class="field" style="grid-column:span 2;">
            <label class="check-row"><input type="checkbox" id="p-uppot" ${p.auto_up_potential !== false ? 'checked' : ''} /> <b>Bật Tự Động Cộng Tiềm Năng</b> (Tính chuẩn từng điểm, tự vượt NV cộng tiềm năng đầu game)</label>
          </div>
          <div class="field" style="grid-column:span 2;">
            <label>Ưu Tiên Cộng Chỉ Số Trước</label>
            <select id="p-potmode">
              <option value="default_400_sd" ${pMode === 'default_400_sd' ? 'selected' : ''}>⚡ Mặc định: HP lên 400 → KI lên 400 → còn lại dồn Full Sức Đánh</option>
              <option value="sd_first" ${pMode === 'sd_first' ? 'selected' : ''}>🗡️ Cộng Sức Đánh trước → HP → KI</option>
              <option value="hp_first" ${pMode === 'hp_first' ? 'selected' : ''}>❤️ Cộng HP trước → KI → Sức Đánh</option>
              <option value="ki_first" ${pMode === 'ki_first' ? 'selected' : ''}>💙 Cộng KI trước → HP → Sức Đánh</option>
              <option value="custom" ${pMode === 'custom' ? 'selected' : ''}>🎯 Cộng đúng tới mốc HP / KI / SĐ tự đặt rồi dừng</option>
            </select>
          </div>
          <div class="field"><label>Mốc HP Gốc (0 = Mốc 3: 10k · thường: 400)</label><input type="number" id="p-thp" value="${p.target_hp || 0}" min="0" /></div>
          <div class="field"><label>Mốc KI Gốc (0 = Mốc 3: 1k · thường: 400)</label><input type="number" id="p-tki" value="${p.target_ki || 0}" min="0" /></div>
          <div class="field"><label>Giới hạn SĐ Gốc (0 = Mốc 3: 300 · thường: full SĐ)</label><input type="number" id="p-tsd" value="${p.target_sd || 0}" min="0" /></div>
        </div>
      </div>

      ${window.MX.SkillLearnUI.renderCard(p)}

      <details class="adv-details">
        <summary>⚙️ Tùy chọn nâng cao (Watchdog · TDLT &amp; Bùa Đậu · Tốc độ / FPS / Headless)</summary>
        <div class="adv-body">
          <div class="card">
            <div class="card-title">🛡️ Watchdog &amp; Tìm Khu Vắng</div>
            <div class="form-grid">
              <div class="field" id="f-solo-maxpl"><label>Tìm khu vắng (chưa vào Bang / ngoài bãi): đổi nếu người ≥</label><input type="number" id="p-maxpl" value="${numOr(p.max_players_zone, 1)}" min="0" max="15" /></div>
              <div class="field" id="f-solo-noexpsw"><label>Đổi khu né tool phá nếu không TN (giây)</label><input type="number" id="p-noexpsw" value="${numOr(p.no_exp_switch_sec, 35)}" min="0" max="300" /></div>
              <div class="field"><label>Thoát tab nếu không TN (giây)</label><input type="number" id="p-noexprs" value="${numOr(p.no_exp_restart_sec, 95)}" min="30" max="600" /></div>
            </div>
          </div>

          <div class="card">
            <div class="card-title">✨ Buff Phụ Trợ, TDLT, Bùa, Bán Rác &amp; Cất Đồ</div>
            <div class="form-grid">
              <div class="field">
                <label class="check-row"><input type="checkbox" id="p-buytdlt" ${p.auto_buy_tdlt ? 'checked' : ''} /> Tự mua &amp; dùng TDLT (đủ ngọc mới mua, thiếu tự đánh thường)</label>
                <select id="p-tdltid">
                  <option value="521" ${p.tdlt_item_id === 521 ? 'selected' : ''}>TDLT 1 (521 — 1 ngọc)</option>
                  <option value="1523" ${p.tdlt_item_id === 1523 ? 'selected' : ''}>TDLT 2 (1523 — 9 ngọc)</option>
                  <option value="1524" ${p.tdlt_item_id === 1524 ? 'selected' : ''}>TDLT 3 (1524 — 22 ngọc)</option>
                </select>
              </div>
              <div class="field"><label>Mua TDLT đạt tối thiểu (phút)</label><input type="number" id="p-tdltmin" value="${numOr(p.tdlt_min_minutes, 20)}" min="0" /></div>
              <div class="field"><label>Giữ lại tối thiểu (Ngọc)</label><input type="number" id="p-mingem" value="${numOr(p.min_gem_keep, 2)}" min="0" /></div>
              <div class="field"><label>Ăn đậu khi HP &lt; (%)</label><input type="number" id="p-beanhp" value="${numOr(p.auto_bean_hp, 30)}" min="0" max="95" /></div>
              <div class="field"><label>Ăn đậu khi MP &lt; (%)</label><input type="number" id="p-beanmp" value="${numOr(p.auto_bean_mp, 20)}" min="0" max="95" /></div>
              <div class="field"><label>Ăn nho tím thể lực &lt; (%)</label><input type="number" id="p-grape" value="${numOr(p.auto_purple_grape, 10)}" min="0" max="95" /></div>
            </div>

            <div class="check-grid" style="margin-top:10px;">
              <label class="check-row"><input type="checkbox" id="p-store" ${p.auto_store_house !== false ? 'checked' : ''} /> Tự cất đồ hiếm / ≥ 3 sao vào rương nếu nhặt được lúc up</label>
              <label class="check-row"><input type="checkbox" id="p-sell" ${p.auto_sell_trash !== false ? 'checked' : ''} /> Full túi tự đi bán rác lấy vàng</label>
              <label class="check-row"><input type="checkbox" id="p-askbean" ${p.auto_ask_clan_bean !== false ? 'checked' : ''} /> 🫘 Tự xin đậu Bang (khi đã có Bang, mỗi 5 phút)</label>
              <label class="check-row"><input type="checkbox" id="p-donatebean" ${p.auto_donate_clan_bean !== false ? 'checked' : ''} /> 🤲 Tự cho đậu Bang (có đậu trong rương nhà mới cho, hết đậu tự ngưng không spam)</label>
              <label class="check-row"><input type="checkbox" id="p-buycharm" ${p.auto_buy_charm ? 'checked' : ''} /> Tự mua Bùa Hạt Mít (nếu có ngọc · luôn tự tiện tay nhận Bùa 1h miễn phí khi qua Vách núi / Bà Hạt Mít)</label>
            </div>
            <div style="display:flex;align-items:center;gap:8px;margin-top:6px;">
              <span class="small-sub">Thời hạn mua Bùa:</span>
              <select id="p-charmdur" style="width:150px;">
                <option value="1h" ${(!p.charm_duration || p.charm_duration === '1h') ? 'selected' : ''}>1 Giờ</option>
                <option value="8h" ${p.charm_duration === '8h' ? 'selected' : ''}>8 Giờ</option>
                <option value="1m" ${p.charm_duration === '1m' ? 'selected' : ''}>1 Tháng</option>
              </select>
            </div>
            <div class="check-grid" style="margin-top:6px;">
              ${CHARM_LIST.map((c) => `
                <label class="check-row"><input type="checkbox" class="chk-charm" value="${c.id}" ${charmSet.has(c.id) ? 'checked' : ''} /> ${c.name}</label>
              `).join('')}
            </div>
          </div>

          <div class="card">
            <div class="card-title">⚡ Tối Ưu Hiệu Năng Client &amp; Chiến Đấu</div>
            <div class="form-grid" style="margin-bottom:10px;">
              <div class="field" style="grid-column:span 2;">
                <label>👊 Chiêu đánh quái</label>
                <select id="p-skillmode">
                  <option value="auto_all" ${(!p.attack_skill_mode || p.attack_skill_mode === 'auto_all') ? 'selected' : ''}>⚡ Tự động (Đấm + Chưởng tầm xa + Liên Hoàn — tối ưu tốc độ cày SM)</option>
                  <option value="punch_only" ${p.attack_skill_mode === 'punch_only' ? 'selected' : ''}>👊 Chỉ Đấm cơ bản (Tiết kiệm KI tối đa)</option>
                  <option value="melee_only" ${p.attack_skill_mode === 'melee_only' ? 'selected' : ''}>🥊 Đấm + Liên Hoàn (Bỏ Chưởng)</option>
                  <option value="slots" ${p.attack_skill_mode === 'slots' ? 'selected' : ''}>🥋 Tùy chọn Combo 27 Skill bên dưới</option>
                </select>
                ${window.MX.SkillCatalog.renderPicker(p.attack_skill_ids && p.attack_skill_ids.length ? p.attack_skill_ids : [0, 2, 4, 17])}
                <div style="display:flex;flex-wrap:wrap;gap:12px;margin-top:8px;padding-top:8px;border-top:1px dashed var(--border);align-items:center;">
                  <label class="check-row" style="margin:0;">
                    <input type="checkbox" id="p-usepunchbook" ${p.auto_use_punch_book ? 'checked' : ''} />
                    👊 <b>Tự dùng sách Đấm miễn phí trong túi</b> (Dragon/Demon/Galick — tắt để tránh tự ăn đấm lv3 tốn KI)
                  </label>
                  <label class="check-row" style="margin:0;">
                    <input type="checkbox" id="p-useblastbook" ${p.auto_use_blast_book ? 'checked' : ''} />
                    ⚡ <b>Tự dùng sách Chưởng miễn phí trong túi</b> (Kamejoko/Masenko/Antomic)
                  </label>
                </div>
                <div style="display:flex;flex-wrap:wrap;gap:10px;margin-top:8px;padding-top:8px;border-top:1px dashed var(--border);align-items:center;">
                  <label class="check-row" style="margin:0;">
                    <input type="checkbox" id="p-autoskill3" ${p.auto_skill3 ? 'checked' : ''} />
                    ✨ <b>Tự học, tự gắn &amp; tự dùng Skill 3</b> (XD: Tái tạo NL khi HP/KI thấp · NM: tự buff Trị thương · TĐ: không học)
                  </label>
                  <label class="small-sub" style="display:inline-flex;align-items:center;gap:6px;margin:0;">
                    Ngưỡng HP/KI (%):
                    <input type="number" id="p-skill3pct" value="${numOr(p.skill3_hp_ki_pct, 30) || 30}" min="10" max="95" style="width:64px;" />
                  </label>
                </div>
                <div style="display:flex;flex-wrap:wrap;gap:10px;margin-top:6px;align-items:center;">
                  <label class="check-row" style="margin:0;">
                    <input type="checkbox" id="p-nmhealteam" ${p.nm_heal_team !== false ? 'checked' : ''} />
                    💚 <b>Namek tự buff Trị Thương cho Đồng đội / Bang cùng khu</b> (hồi sinh đồng đội chết + buff đồng đội yếu máu · Lv1 = 1 mục tiêu + bản thân, Lv2+ = ưu tiên cụm đông)
                  </label>
                  <label class="small-sub" style="display:inline-flex;align-items:center;gap:6px;margin:0;">
                    Ngưỡng HP đồng đội (%):
                    <input type="number" id="p-nmhealteampct" value="${numOr(p.nm_heal_team_pct, 55) || 55}" min="15" max="95" style="width:64px;" />
                  </label>
                </div>
              </div>
              <div class="field"><label>Tốc độ game (TimeScale)</label><input type="number" step="0.5" id="p-gspeed" value="${p.game_speed || 2}" min="1" max="4" /></div>
              <div class="field"><label>Tốc độ chạy (cspeed)</label><input type="number" id="p-cspeed" value="${p.char_speed || 7}" min="4" max="12" /></div>
              <div class="field"><label>Khóa FPS tab nền (6–30 · Tab bấm xem tự lên 30 FPS)</label><input type="number" id="p-fps" value="${p.target_fps || 12}" min="6" max="60" /></div>
            </div>
            <div class="check-grid">
              <label class="check-row"><input type="checkbox" id="p-fastatk" ${p.fast_attack_no_anim !== false ? 'checked' : ''} /> ⚡ Đánh quái xóa anim (0 frame trễ)</label>
              <label class="check-row"><input type="checkbox" id="p-freezemob" ${p.freeze_mobs !== false ? 'checked' : ''} /> ❄️ Đóng băng quái tại chỗ</label>
              <label class="check-row"><input type="checkbox" id="p-showmob" ${p.show_mob_graphics !== false ? 'checked' : ''} /> 👾 Hiện hình quái</label>
              <label class="check-row"><input type="checkbox" id="p-showchar" ${p.show_char_graphics !== false ? 'checked' : ''} /> 🧍 Hiện nhân vật</label>
              <label class="check-row"><input type="checkbox" id="p-black" ${p.black_screen_vps ? 'checked' : ''} /> 🕶 Ẩn tab game (Hide khỏi màn hình &amp; Taskbar)</label>
              <label class="check-row"><input type="checkbox" id="p-headless" ${p.headless_mode ? 'checked' : ''} /> 👻 <b>Treo ngầm 0 cửa sổ (Headless VPS ~15MB RAM/tab)</b></label>
            </div>
          </div>
        </div>
      </details>
    `;
  }

  function bindEditorEvents(cur) {
    window.MX.Milestones.bindPresetInput('p-ttask-preset', 'p-ttask');
    const skillComboBox = document.getElementById('p-skill-combo-box');
    window.MX.SkillCatalog.bindPicker(skillComboBox, () => {
      const sel = document.getElementById('p-skillmode');
      if (sel && sel.value !== 'slots') sel.value = 'slots';
    });
    window.MX.SkillLearnUI.bindCard(document.getElementById('p-skill-learn-card'), cur.learn_skill_plan || []);
    window.MX.ClanFarmUI.bindEvents(document.getElementById('p-clan-farm-box'));
    window.MX.ChallengeUI.bindEvents();
    window.MX.ProfileLootUI.bindEvents();
    const sgSlotBox = document.getElementById('p-shopgear-slots');
    if (sgSlotBox) {
      const rawOrd = Array.isArray(cur.auto_shop_gear_slot_order) && cur.auto_shop_gear_slot_order.length
        ? cur.auto_shop_gear_slot_order.filter((s) => s >= 0 && s <= 4)
        : [2, 0, 1, 3, 4];
      let activeOrder = [...new Set(rawOrd)];
      const paintSlots = () => {
        sgSlotBox._slotOrder = activeOrder;
        const inactive = SHOP_GEAR_SLOTS.map((x) => x.id).filter((id) => !activeOrder.includes(id));
        const allIds = [...activeOrder, ...inactive];
        sgSlotBox.innerHTML = allIds.map((id) => {
          const meta = SHOP_GEAR_SLOTS.find((x) => x.id === id);
          const pos = activeOrder.indexOf(id);
          const on = pos >= 0;
          return `<span style="display:inline-flex;align-items:center;gap:4px;padding:4px 7px;border-radius:6px;border:1px solid ${on ? 'rgba(245,158,11,0.5)' : 'var(--border)'};background:${on ? 'rgba(245,158,11,0.1)' : 'rgba(255,255,255,0.02)'};opacity:${on ? '1' : '0.55'};font-size:12px;">`
            + `<input type="checkbox" class="sg-slot-chk" data-slot="${id}" ${on ? 'checked' : ''} style="margin:0;" />`
            + `<b>${on ? `#${pos + 1}` : '—'}</b> ${meta.label}`
            + (on ? `<button type="button" class="btn btn-xs btn-secondary sg-slot-l" data-slot="${id}" style="padding:0 4px;" title="Mua trước">◀</button><button type="button" class="btn btn-xs btn-secondary sg-slot-r" data-slot="${id}" style="padding:0 4px;" title="Mua sau">▶</button>` : '')
            + `</span>`;
        }).join('');
        sgSlotBox.querySelectorAll('.sg-slot-chk').forEach((chk) => {
          chk.onchange = () => {
            const sid = parseInt(chk.dataset.slot, 10);
            if (chk.checked) { if (!activeOrder.includes(sid)) activeOrder.push(sid); }
            else if (activeOrder.length > 1) { activeOrder = activeOrder.filter((x) => x !== sid); }
            paintSlots();
          };
        });
        sgSlotBox.querySelectorAll('.sg-slot-l').forEach((b) => {
          b.onclick = () => {
            const idx = activeOrder.indexOf(parseInt(b.dataset.slot, 10));
            if (idx > 0) { [activeOrder[idx - 1], activeOrder[idx]] = [activeOrder[idx], activeOrder[idx - 1]]; paintSlots(); }
          };
        });
        sgSlotBox.querySelectorAll('.sg-slot-r').forEach((b) => {
          b.onclick = () => {
            const idx = activeOrder.indexOf(parseInt(b.dataset.slot, 10));
            if (idx >= 0 && idx + 1 < activeOrder.length) { [activeOrder[idx + 1], activeOrder[idx]] = [activeOrder[idx], activeOrder[idx + 1]]; paintSlots(); }
          };
        });
      };
      paintSlots();
    }
    const farmMapSearch = document.getElementById('p-farmmap-search');
    const farmMapSel = document.getElementById('p-farmmap-sel');
    const farmMapId = document.getElementById('p-farmmap-id');
    if (farmMapSel && farmMapId) {
      farmMapSel.onchange = () => {
        farmMapId.value = farmMapSel.value;
      };
      farmMapId.oninput = () => {
        const v = parseInt(farmMapId.value, 10);
        if (!Number.isNaN(v)) {
          farmMapSel.innerHTML = renderAllMapOptions(v, farmMapSearch ? farmMapSearch.value : '');
          farmMapSel.value = String(v);
        }
      };
      if (farmMapSearch) {
        farmMapSearch.oninput = () => {
          const curId = parseInt(farmMapId.value, 10);
          farmMapSel.innerHTML = renderAllMapOptions(Number.isNaN(curId) ? -1 : curId, farmMapSearch.value);
        };
      }
    }
    const mileSel = document.getElementById('p-milemode');
    if (mileSel) {
      mileSel.onchange = () => {
        const v = mileSel.value;
        const powEl = document.getElementById('p-tpow');
        const taskEl = document.getElementById('p-ttask');
        const taskPreEl = document.getElementById('p-ttask-preset');
        const doQEl = document.getElementById('p-doquest');
        if (v === 'moc_1_karin') {
          powEl.value = 0;
          taskEl.value = 10;
          if (taskPreEl) taskPreEl.value = '10';
          doQEl.checked = true;
        } else if (v === 'moc_2_clan') {
          powEl.value = 0;
          taskEl.value = 12;
          if (taskPreEl) taskPreEl.value = '12';
          doQEl.checked = true;
        } else if (v === 'moc_3_map12k') {
          taskEl.value = 17;
          if (taskPreEl) taskPreEl.value = '17';
          doQEl.checked = true;
        }
      };
    }

    document.getElementById('btn-prof-save').onclick = async () => {
      try {
        const charmIds = Array.from(document.querySelectorAll('.chk-charm:checked')).map((el) => parseInt(el.value, 10));
        const skillIds = window.MX.SkillCatalog.readSelectedIds(document.getElementById('p-skill-combo-box'));
        const payload = {
          ...cur,
          name: document.getElementById('p-name').value.trim(),
          description: document.getElementById('p-desc').value.trim(),
          farm_mode: document.getElementById('p-mode').value,
          milestone_mode: document.getElementById('p-milemode').value,
          target_power: Math.max(0, parseInt(document.getElementById('p-tpow').value, 10) || 0),
          target_task_id: Math.max(0, intInput('p-ttask', 0)),
          on_milestone_done: document.getElementById('p-miledone').value,
          preferred_gender: intInput('p-prefgender', -1),
          char_name_prefix: document.getElementById('p-cprefix').value.trim(),
          do_main_quest: document.getElementById('p-doquest').checked,
          dynamic_power_map: document.getElementById('p-dynmap').checked,
          auto_equip_gear: document.getElementById('p-equip').checked,
          auto_harvest_pea: document.getElementById('p-pea').checked,
          auto_upgrade_punch_lv2: document.getElementById('p-uppunch2').checked,
          auto_upgrade_pea_lv2: document.getElementById('p-uppea2').checked,
          auto_join_clan: document.getElementById('p-joinclan').checked,
          target_clan_name: document.getElementById('p-clanname').value.trim(),
          max_clones_per_clan: Math.max(1, Math.min(20, intInput('p-maxclan', 3))),
          profile_clan_mode: document.getElementById('p-profclanmode').value || 'join_list',
          auto_daily_quest: document.getElementById('p-daily-on').checked,
          daily_level: Math.max(0, Math.min(2, intInput('p-daily-lvl', 0))),
          daily_do_mob: document.getElementById('p-daily-mob').checked,
          daily_do_gold: document.getElementById('p-daily-gold').checked,
          daily_do_kill: document.getElementById('p-daily-kill').checked,
          daily_do_thief: document.getElementById('p-daily-thief').checked,
          daily_gold_target: Math.max(0, intInput('p-daily-gtgt', 0)),
          ...window.MX.ChallengeUI.readValues(),
          auto_up_potential: document.getElementById('p-uppot').checked,
          potential_mode: document.getElementById('p-potmode').value,
          target_hp: intInput('p-thp', 0),
          target_ki: intInput('p-tki', 0),
          target_sd: intInput('p-tsd', 0),
          default_map_td: typeof cur.default_map_td === 'number' ? cur.default_map_td : 1,
          default_map_nm: typeof cur.default_map_nm === 'number' ? cur.default_map_nm : 8,
          default_map_xd: typeof cur.default_map_xd === 'number' ? cur.default_map_xd : 15,
          farm_map_id: intInput('p-farmmap-id', -1),
          post_quest_map_id: intInput('p-post16map', 10) || 10,
          farm_zone_id: intInput('p-farmzone', -1),
          group_farm_enabled: document.getElementById('p-groupfarm').checked,
          group_by_clan: document.getElementById('p-groupbyclan') ? document.getElementById('p-groupbyclan').checked : true,
          clan_farm_spots: window.MX.ClanFarmUI.readSpots(document.getElementById('p-clan-farm-box')),
          group_quest_mode: document.getElementById('p-groupquestmode').value || 'quest_first',
          group_farm_target_power_enabled: document.getElementById('p-gf-holdpow-on') ? document.getElementById('p-gf-holdpow-on').checked : false,
          group_farm_target_power: Math.max(0, parseInt(document.getElementById('p-gf-holdpow')?.value, 10) || 0),
          auto_satellite: document.getElementById('p-autosat').checked,
          satellite_item_id: intInput('p-satid', 343),
          satellite_target_count: Math.max(1, Math.min(3, intInput('p-satcnt', 3))),
          auto_drop_items: document.getElementById('p-autodrop').checked,
          drop_item_ids: parseIntIdList(document.getElementById('p-dropids').value),
          drop_speed_ms: Math.max(300, Math.min(60000, intInput('p-dropspd', 1000))),
          auto_shop_gear_enabled: document.getElementById('p-shopgear-on') ? document.getElementById('p-shopgear-on').checked : false,
          auto_shop_gear_milestones: parsePowerList(document.getElementById('p-shopgear-miles')?.value || ''),
          auto_shop_gear_min_power: Math.max(0, parseInt(document.getElementById('p-shopgear-min')?.value, 10) || 0),
          auto_shop_gear_max_power: Math.max(0, parseInt(document.getElementById('p-shopgear-max')?.value, 10) || 0),
          auto_shop_gear_slot_order: (document.getElementById('p-shopgear-slots')?._slotOrder || [2, 0, 1, 3, 4]).slice(),
          zone_strategy: intInput('p-farmzone', -1) >= 0 ? 'fixed' : 'empty',
          fixed_zone_id: Math.max(0, intInput('p-farmzone', -1)),
          max_players_zone: Math.max(0, intInput('p-maxpl', 3)),
          no_exp_switch_sec: Math.max(0, intInput('p-noexpsw', 35)),
          no_exp_restart_sec: Math.max(30, intInput('p-noexprs', 95)),
          auto_buy_tdlt: document.getElementById('p-buytdlt').checked,
          tdlt_item_id: intInput('p-tdltid', 521),
          tdlt_min_minutes: Math.max(0, intInput('p-tdltmin', 20)),
          min_gem_keep: Math.max(0, intInput('p-mingem', 2)),
          auto_bean_hp: Math.max(0, intInput('p-beanhp', 30)),
          auto_bean_mp: Math.max(0, intInput('p-beanmp', 20)),
          auto_purple_grape: Math.max(0, intInput('p-grape', 10)),
          auto_store_house: document.getElementById('p-store').checked,
          auto_sell_trash: document.getElementById('p-sell').checked,
          ...window.MX.ProfileLootUI.readValues(parseIntIdList),
          auto_ask_clan_bean: document.getElementById('p-askbean').checked,
          auto_donate_clan_bean: document.getElementById('p-donatebean').checked,
          auto_flag_type: Math.max(0, Math.min(8, intInput('p-autoflag', 0))),
          auto_buy_charm: document.getElementById('p-buycharm').checked,
          charm_duration: document.getElementById('p-charmdur').value || '1h',
          charm_ids: charmIds,
          attack_skill_mode: document.getElementById('p-skillmode').value || 'auto_all',
          attack_skill_slots: cur.attack_skill_slots && cur.attack_skill_slots.length ? cur.attack_skill_slots : [1],
          attack_skill_ids: skillIds.length > 0 ? skillIds : [0, 2, 4, 17],
          auto_use_punch_book: document.getElementById('p-usepunchbook').checked,
          auto_use_blast_book: document.getElementById('p-useblastbook').checked,
          auto_skill3: document.getElementById('p-autoskill3').checked,
          skill3_hp_ki_pct: Math.max(10, Math.min(95, intInput('p-skill3pct', 30))),
          nm_heal_team: document.getElementById('p-nmhealteam').checked,
          nm_heal_team_pct: Math.max(15, Math.min(95, intInput('p-nmhealteampct', 55))),
          auto_learn_skills: document.getElementById('p-autolearn').checked,
          learn_skill_mode: document.getElementById('p-learnmode').value || 'excess_tn',
          learn_skill_plan: window.MX.SkillLearnUI.readPlan(document.getElementById('p-skill-learn-card')),
          game_speed: Math.max(1, Math.min(4, parseFloat(document.getElementById('p-gspeed').value) || 2.0)),
          char_speed: intInput('p-cspeed', 7),
          target_fps: intInput('p-fps', 15),
          fast_attack_no_anim: document.getElementById('p-fastatk').checked,
          freeze_mobs: document.getElementById('p-freezemob').checked,
          show_mob_graphics: document.getElementById('p-showmob').checked,
          show_char_graphics: document.getElementById('p-showchar').checked,
          black_screen_vps: document.getElementById('p-black').checked,
          headless_mode: document.getElementById('p-headless').checked,
        };
        await window.MX.api.SaveProfile(payload);
        window.MX.toast(`Đã lưu & đồng bộ live Profile "${payload.name}"!`, 'ok');
        await window.MX.refreshBootstrap();
      } catch (err) {
        window.MX.toast(String(err), 'err');
      }
    };

    document.getElementById('btn-prof-del').onclick = async () => {
      if (!confirm(`Xóa Profile "${cur.name}"?`)) return;
      try {
        await window.MX.api.DeleteProfile(cur.id);
        activeId = '';
        window.MX.toast('Đã xóa Profile.');
        await window.MX.refreshBootstrap();
      } catch (err) {
        window.MX.toast(String(err), 'err');
      }
    };
  }

  window.MX.renderAllMapOptions = renderAllMapOptions;
  return { render };
})();
