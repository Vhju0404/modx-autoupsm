// Tab Profile Theo Mốc (v3.2.0: gộp chọn Mốc duy nhất, ẩn mục chết, cộng TN 3 giai đoạn cố định, dừng NV #16 -> tự nạp Win DT)
window.MX = window.MX || {};

window.MX.ProfilesTab = (function () {
  const CHARM_LIST = [
    { id: 213, name: 'Trí Tuệ' }, { id: 214, name: 'Mạnh Mẽ' }, { id: 215, name: 'Da Trâu' },
    { id: 216, name: 'Oai Hùng' }, { id: 217, name: 'Bất Tử' }, { id: 218, name: 'Dẻo Dai' },
    { id: 219, name: 'Thu Hút' }, { id: 671, name: 'Trí Tuệ x3' }, { id: 672, name: 'Trí Tuệ x4' },
  ];

  const MILESTONE_MODES = {
    moc_1_karin: '🥇 Mốc 1: Đến NV đánh Thần Mèo là ngưng (NV #10)',
    moc_2_clan: '🥈 Mốc 2: Đến NV vào Bang là ngưng — không tạo bang (NV #12)',
    moc_3_map12k: '🔥 Mốc 3: Đến xong NV #16 (Thách Đấu thắng 10 người) là ngưng & tự nạp sang Win DT',
    custom: '⚙️ Mốc Tự Chỉnh (Tự đặt số NV & SM dừng)',
  };

  const FARM_MODES = {
    sp_normal: 'Đánh Thường Free 0 Ngọc (Ăn Đùi Gà Nhà)',
    sp_tdlt: 'Dùng TĐLT (Hết ngọc tự chuyển đánh thường)',
  };

  const SATELLITE_LIST = [
    { id: 343, name: '🛰️ Vệ tinh Trí Tuệ (343 · +20% TNSM)' },
    { id: 342, name: '🛰️ Vệ tinh Trí Lực (342 · hồi KI)' },
    { id: 344, name: '🛰️ Vệ tinh Phòng Thủ (344 · +Giáp)' },
    { id: 345, name: '🛰️ Vệ tinh Sinh Lực (345 · hồi HP)' },
  ];

  const SHOP_GEAR_SLOTS = [
    { id: 2, label: '🥊 Găng' }, { id: 0, label: '🥋 Áo' }, { id: 1, label: '👖 Quần' },
    { id: 3, label: '👟 Giày' }, { id: 4, label: '📡 Rada' },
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
      const nm = String(m.name || '');
      const pl = m.planet || 'Chung';
      const hasPref = /^\d+\s*[—-]/.test(nm);
      const hasPl = Boolean(pl) && nm.includes(`(${pl})`);
      const label = hasPref ? (hasPl ? nm : `${nm} (${pl})`) : `[${m.id}] ${nm}${hasPl ? '' : ` (${pl})`}`;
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
                <div class="profile-card-mode">${esc(MILESTONE_MODES[p.milestone_mode] || p.milestone_mode || 'Mốc 3')}</div>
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
    const mMode = p.milestone_mode || 'moc_3_map12k';
    const farmMode = p.farm_mode === 'sp_normal' ? 'sp_normal' : 'sp_tdlt';
    const prefG = typeof p.preferred_gender === 'number' ? p.preferred_gender : -1;
    const clanMode = (!p.profile_clan_mode || p.profile_clan_mode === 'auto_create_gold_mule')
      ? 'join_list'
      : p.profile_clan_mode;
    const isCustomMile = mMode === 'custom';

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
              ${Object.entries(FARM_MODES).map(([k, v]) => `<option value="${k}" ${farmMode === k ? 'selected' : ''}>${esc(v)}</option>`).join('')}
            </select>
          </div>
          <div class="field" style="grid-column:span 2;">
            <label>🏆 Chọn Mốc Mục Tiêu Cần Đạt (Mốc 3 xong NV #16 Thách Đấu 10 người sẽ ngưng &amp; tự nạp sang Tab Win DT)</label>
            <select id="p-milemode">
              ${Object.entries(MILESTONE_MODES).map(([k, v]) => `<option value="${k}" ${mMode === k ? 'selected' : ''}>${esc(v)}</option>`).join('')}
            </select>
          </div>
          <div class="field" id="p-custom-task-wrap" style="${isCustomMile ? '' : 'display:none;'}">
            <label>🧭 Số Nhiệm Vụ dừng (chỉ dùng khi chọn Mốc Tự Chỉnh)</label>
            <input type="number" id="p-ttask" value="${numOr(p.target_task_id, 17)}" min="0" max="50" />
          </div>
          <div class="field" id="p-custom-pow-wrap" style="${isCustomMile ? '' : 'display:none;'}">
            <label>⚡ Sức Mạnh mục tiêu thêm (0 = chỉ dừng theo NV)</label>
            <input type="number" id="p-tpow" value="${numOr(p.target_power, 0)}" min="0" step="10000" />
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
          <label class="check-row"><input type="checkbox" id="p-doquest" ${p.do_main_quest !== false ? 'checked' : ''} /> 🧭 <b>Tự làm chuỗi Nhiệm Vụ chính</b> (Mộc nhân → Đùi gà → Đứa bé → Tàu 77 → Thần Mèo → Vào Bang → Bulon → Thách Đấu 10 người)</label>
          <label class="check-row"><input type="checkbox" id="p-dynmap" ${p.dynamic_power_map !== false ? 'checked' : ''} /> 📈 <b>Tự động Leo Thang Bãi Quái theo cấp Sức Mạnh</b> (chết tự lùi 1 bậc)</label>
          <label class="check-row"><input type="checkbox" id="p-equip" ${p.auto_equip_gear !== false ? 'checked' : ''} /> 🥋 Tự mặc đồ tân thủ, thay trang bị mạnh hơn &amp; tự đeo Ván bay / Cải trang ô 10</label>
          <label class="check-row"><input type="checkbox" id="p-pea" ${p.auto_harvest_pea !== false ? 'checked' : ''} /> 🍗 Tiện tay thu đậu mỗi khi về nhà &amp; hết đậu/KI tự về ăn Đùi Gà Nướng (0 tốn ngọc)</label>
          <label class="check-row"><input type="checkbox" id="p-uppunch2" ${p.auto_upgrade_punch_lv2 ? 'checked' : ''} /> 👊 <b>Tự nâng Đấm lên Lv2</b> (tích đủ TN tự gặp Sư Phụ học Đấm Lv2)</label>
          <div class="field" style="margin-top:4px;">
            <label>🌱 <b>Tự nâng Cây Đậu Thần theo cấp muốn</b> (0 ngọc — đủ vàng tự về nhà nâng cấp)</label>
            <select id="p-pea-lvl">${(() => {
              const cur = (typeof p.pea_upgrade_target_level === 'number' && p.pea_upgrade_target_level >= 2) ? Math.min(10, p.pea_upgrade_target_level) : (p.auto_upgrade_pea_lv2 ? 2 : 0);
              return [[0,'⏹ Tắt'],[2,'🌱 Cấp 2 (5K)'],[3,'🌱 Cấp 3 (10K)'],[4,'🌱 Cấp 4 (100K)'],[5,'🌱 Cấp 5 (1Tr)'],[6,'🌱 Cấp 6 (10Tr)'],[7,'🌱 Cấp 7 (20Tr)'],[8,'🌱 Cấp 8 (50Tr)'],[9,'🌱 Cấp 9 (100Tr)'],[10,'🌱 Cấp 10 (300Tr)']].map(([v,l]) => `<option value="${v}" ${cur===v?'selected':''}>${l}</option>`).join('');
            })()}</select>
          </div>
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
          <div class="small-sub" style="margin-bottom:6px;color:var(--gold);"><b>🏰 Bang Hội &amp; NV Hằng Ngày lúc cày theo chuỗi NV</b></div>
          <div class="form-grid">
            <div class="field">
              <label>Chế độ xử lý NV #12 (Vào Bang)</label>
              <select id="p-profclanmode">
                <option value="join_list" ${clanMode === 'join_list' ? 'selected' : ''}>📝 Xin vào danh sách Tên Bang</option>
                <option value="auto_create_daily" ${clanMode === 'auto_create_daily' ? 'selected' : ''}>📜 Tự Tạo Bang — Làm NV Hằng Ngày Bò Mộng</option>
                <option value="auto_create_farm" ${clanMode === 'auto_create_farm' ? 'selected' : ''}>⚔ Tự Tạo Bang — Tự cày vàng thường</option>
              </select>
              <label id="p-maxclan-lbl" style="margin-top:6px;">${clanMode === 'join_list' ? '🛡 Số acc tối đa xin vào 1 Bang (1–20)' : '🛡 Tổng số acc tối đa trong 1 Bang (1–20 · gồm cả Chủ Bang · đặt 9 để chừa 1 slot)'}</label>
              <input type="number" id="p-maxclan" value="${numOr(p.max_clones_per_clan, 3) || 3}" min="1" max="20" />
            </div>
            <div class="field" id="p-clan-list-wrap" style="${clanMode === 'join_list' ? '' : 'display:none;'}">
              <label class="check-row" style="margin-bottom:6px;"><input type="checkbox" id="p-joinclan" ${p.auto_join_clan ? 'checked' : ''} /> Bật Tự Tìm &amp; Xin Vào Bang theo danh sách bên dưới</label>
              <textarea id="p-clanname" rows="3" placeholder="BangClone01&#10;BangClone02&#10;BangClone03">${esc(p.target_clan_name || '')}</textarea>
            </div>
          </div>

          <div style="margin-top:10px;padding-top:8px;border-top:1px dashed var(--border);">
            <div class="form-grid">
              <div class="field" style="grid-column:span 2;">
                <label class="check-row"><input type="checkbox" id="p-daily-on" ${p.auto_daily_quest ? 'checked' : ''} /> 📜 <b>Tự làm NV Hằng Ngày Bò Mộng</b> (mở từ NV #12 · vừa lấy SM vừa lấy vàng, map chưa mở tự hủy)</label>
                <label class="check-row" style="margin-top:4px;"><input type="checkbox" id="p-claim-bm-gems" ${p.auto_claim_bo_mong_gems ? 'checked' : ''} /> 💎 <b>Tự nhận Ngọc Thành Tích Bò Mộng khi đạt mốc</b> (gặp Bò Mộng Map 47 mở Bảng Thành Tích nhận hết Hồng Ngọc miễn phí)</label>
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
        <div class="card-title">💪 Tự Động Cộng Tiềm Năng 3 Giai Đoạn Chuẩn (Không Xung Đột)</div>
        <label class="check-row" style="margin-bottom:8px;">
          <input type="checkbox" id="p-uppot" ${p.auto_up_potential !== false ? 'checked' : ''} />
          <b>Bật Tự Cộng Tiềm Năng tự động theo 3 giai đoạn từ tạo acc → hết NV #16</b>
        </label>
        <div style="display:grid;grid-template-columns:repeat(3,1fr);gap:8px;font-size:12px;">
          <div style="padding:8px;border:1px solid var(--border);border-radius:8px;background:rgba(255,255,255,0.02);">
            <div style="font-weight:700;color:var(--sky);">1. Tạo acc → Hết Thần Mèo / Vào Bang</div>
            <div class="small-sub" style="margin-top:3px;">HP gốc lên <b>200</b> · giữ nguyên KI · còn lại dồn hết <b>SĐ</b> để đấm nhanh Mèo + Tàu 77.</div>
          </div>
          <div style="padding:8px;border:1px solid var(--border);border-radius:8px;background:rgba(255,255,255,0.02);">
            <div style="font-weight:700;color:var(--gold);">2. Từ NV Heo rừng (#13 → #14)</div>
            <div class="small-sub" style="margin-top:3px;">HP gốc <b>1.000</b> · KI gốc <b>400</b> · SĐ gốc <b>300</b>.</div>
          </div>
          <div style="padding:8px;border:1px solid var(--border);border-radius:8px;background:rgba(255,255,255,0.02);">
            <div style="font-weight:700;color:var(--green);">3. Trước Bulon → Xong NV #16</div>
            <div class="small-sub" style="margin-top:3px;">Cả lò lôi nhau up tới <b>HP 10.000 · KI 1.000 · SĐ 300</b> rồi đi làm NV Bulon → Thách Đấu 10 người. (Chỉnh riêng chỉ số &amp; Học Skill nằm ở Tab <b>🏆 Setup Tới Win DT</b>)</div>
          </div>
        </div>
      </div>

      <div class="card">
        <div class="card-title">🗺️ Chọn Map &amp; Khu Up · Up Cùng Nhau · Cắm Vệ Tinh Luân Phiên</div>
        <div class="form-grid">
          <div class="field" style="grid-column:span 2;">
            <label>📍 Map Up tự chọn (nhập tên hoặc ID để lọc nhanh; -1 = theo Leo Thang)</label>
            <div style="display:flex;gap:6px;flex-wrap:wrap;">
              <input type="text" id="p-farmmap-search" placeholder="🔎 Tìm tên / ID map..." style="width:170px;" />
              <select id="p-farmmap-sel" style="flex:1;min-width:220px;">
                ${renderAllMapOptions(typeof p.farm_map_id === 'number' ? p.farm_map_id : -1, '')}
              </select>
              <input type="number" id="p-farmmap-id" value="${typeof p.farm_map_id === 'number' ? p.farm_map_id : -1}" min="-1" max="300" style="width:76px;" title="ID Map (-1 = tự động)" />
            </div>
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
          <label class="check-row"><input type="checkbox" id="p-groupfarm" ${p.group_farm_enabled ? 'checked' : ''} /> 🤝 <b>Up cùng nhau (dồn hết vào 1 khu)</b> — tất cả acc chung server &amp; profile gom về cùng 1 khu train</label>
          <label class="check-row"><input type="checkbox" id="p-autosat" ${p.auto_satellite ? 'checked' : ''} /> 🛰️ <b>Tự cắm Vệ tinh luân phiên theo danh sách</b> — từng acc cắm đủ 3 cái trong map</label>
        </div>
        ${window.MX.ClanFarmUI.renderSection(p, { prefix: 'p', rowsGetter: () => (window.MX.state && window.MX.state.rows) || [] })}
        <div class="form-grid" style="margin-top:8px;">
          <div class="field" style="grid-column:span 2;">
            <label>🧭 Chế độ Up cùng nhau &amp; làm Nhiệm Vụ (chỉ áp dụng acc chưa xong NV #16 · acc xong NV #16 tự ngưng &amp; chuyển sang Tab Win DT)</label>
            <select id="p-groupquestmode">
              <option value="quest_first" ${(p.group_quest_mode || 'quest_first') !== 'farm_first_sync' ? 'selected' : ''}>⚡ 1. Ai đủ chỉ số trước tự đi làm NV trước (không chờ nhau)</option>
              <option value="farm_first_sync" ${p.group_quest_mode === 'farm_first_sync' ? 'selected' : ''}>🛡️ 2. Chờ nhau cùng làm NV — cùng up tới 10k/1k/300 → đi làm chung 1 khu → ai xong trước đứng hít TNSM chờ đồng đội cùng xong</option>
            </select>
          </div>
        </div>
        <div style="margin-top:10px;padding-top:8px;border-top:1px dashed var(--border);">
          <div class="form-grid">
            <div class="field" style="grid-column:span 2;">
              <label class="check-row"><input type="checkbox" id="p-autodrop" ${p.auto_drop_items ? 'checked' : ''} /> 🗑 <b>Auto vứt đồ rác theo ID ngay tại bãi</b> (nhập ID nào vứt thẳng ID đó — xác nhận 2 bước, chạy cả khi làm NV &amp; up bãi)</label>
              <label class="check-row" style="margin-top:4px;"><input type="checkbox" id="p-drop-timed-ct" ${p.auto_drop_timed_disguise ? 'checked' : ''} /> 🎭 <b>Tự vứt Cải trang có HSD (chỉ giữ Vĩnh Viễn &amp; Cải trang tích mặc)</b></label>
            </div>
            <div class="field">
              <label>Danh sách ID đồ cần vứt ${window.MX.AccessoryPanel ? window.MX.AccessoryPanel.renderPresetDropBtn('p-dropids') : ''}</label>
              <input type="text" id="p-dropids" value="${esc((p.drop_item_ids || []).join(', '))}" placeholder="Vd: 225, 441, 1755" />
            </div>
            <div class="field">
              <label>⏱ Tốc độ vứt đồ (ms giữa 2 món · 300–60000ms)</label>
              <input type="number" id="p-dropspd" value="${numOr(p.drop_speed_ms, 1000) || 1000}" min="300" max="60000" step="100" />
            </div>
          </div>
        </div>
        <div style="margin-top:10px;padding-top:8px;border-top:1px dashed var(--border);">
          <div class="form-grid">
            <div class="field" style="grid-column:span 2;">
              <label class="check-row">
                <input type="checkbox" id="p-shopgear-on" ${p.auto_shop_gear_enabled ? 'checked' : ''} />
                🛒 <b>Tự về NPC làng bán rác + mua đồ mặc theo mốc SM (bằng vàng, 0 tốn ngọc)</b>
                <span class="badge" style="margin-left:6px;background:rgba(245,158,11,0.18);color:#fde68a;border:1px solid rgba(245,158,11,0.4);">⭐ Kiểm tra sẵn đồ mặc + giá vàng trước khi chạy về</span>
              </label>
              <div class="small-sub" style="margin-top:2px;">Chỉ chạy về NPC làng khi thực sự còn ô đồ yếu hơn ngưỡng cài đặt VÀ đủ vàng (hoặc túi có rác cần bán) — không chạy về vô ích.</div>
            </div>
            <div class="field" style="grid-column:span 2;">
              <label>⚡ Các mốc SM xem mua đồ (ngăn cách dấu phẩy, hỗ trợ K / M, vd: 100K, 500K, 1.5M, 5M)</label>
              <input type="text" id="p-shopgear-miles" value="${esc((p.auto_shop_gear_milestones || []).join(', '))}" placeholder="Vd: 100000, 500000, 1500000, 5000000" />
            </div>
            <div class="field">
              <label>🛡️ Từ SM tối thiểu (0 = mọi đồ · Từ = Đến tự mở trọn bộ bậc đó)</label>
              <input type="number" id="p-shopgear-min" value="${numOr(p.auto_shop_gear_min_power, 0)}" min="0" step="10000" />
            </div>
            <div class="field">
              <label>🛡️ Đến SM tối đa (0 = ≤ SM acc)</label>
              <input type="number" id="p-shopgear-max" value="${numOr(p.auto_shop_gear_max_power, 0)}" min="0" step="10000" />
            </div>
            <div class="field" style="grid-column:span 2;">
              <label>🎯 Thứ tự ưu tiên mua trước (tích chọn loại muốn mua · bấm ◀ ▶ đổi thứ tự)</label>
              <div id="p-shopgear-slots" style="display:flex;gap:6px;flex-wrap:wrap;align-items:center;"></div>
            </div>
          </div>
        </div>
      </div>

      <details class="adv-details">
        <summary>⚙️ Tùy chọn nâng cao (Watchdog · TĐLT &amp; Bùa Đậu · Chiêu Đánh &amp; FPS)</summary>
        <div class="adv-body">
          <div class="card">
            <div class="card-title">🛡️ Watchdog &amp; Tìm Khu Vắng</div>
            <div class="form-grid">
              <div class="field"><label>Tìm khu vắng (chưa vào Bang): đổi nếu người ≥</label><input type="number" id="p-maxpl" value="${numOr(p.max_players_zone, 1)}" min="0" max="15" /></div>
              <div class="field"><label>Đổi khu né tool phá nếu không TN (giây)</label><input type="number" id="p-noexpsw" value="${numOr(p.no_exp_switch_sec, 35)}" min="0" max="300" /></div>
              <div class="field"><label>Thoát tab nếu không TN (giây)</label><input type="number" id="p-noexprs" value="${numOr(p.no_exp_restart_sec, 95)}" min="30" max="600" /></div>
              <div class="field"><label>Khóa FPS tab nền (6–30 · bấm xem tự lên 30 FPS)</label><input type="number" id="p-fps" value="${p.target_fps || 12}" min="6" max="60" /></div>
            </div>
          </div>

          <div class="card">
            <div class="card-title">✨ Buff Phụ Trợ, TĐLT, Bùa, Bán Rác &amp; Cất Đồ</div>
            <div class="form-grid">
              <div class="field">
                <label class="check-row"><input type="checkbox" id="p-buytdlt" ${p.auto_buy_tdlt ? 'checked' : ''} /> Tự mua &amp; dùng TĐLT (đủ ngọc mới mua, thiếu tự đánh thường)</label>
                <select id="p-tdltid">
                  <option value="521" ${p.tdlt_item_id === 521 ? 'selected' : ''}>TĐLT 1 (521 — 1 ngọc)</option>
                  <option value="1523" ${p.tdlt_item_id === 1523 ? 'selected' : ''}>TĐLT 2 (1523 — 9 ngọc)</option>
                  <option value="1524" ${p.tdlt_item_id === 1524 ? 'selected' : ''}>TĐLT 3 (1524 — 22 ngọc)</option>
                </select>
              </div>
              <div class="field"><label>Mua TĐLT đạt tối thiểu (phút)</label><input type="number" id="p-tdltmin" value="${numOr(p.tdlt_min_minutes, 20)}" min="0" /></div>
              <div class="field"><label>Giữ lại tối thiểu (Ngọc)</label><input type="number" id="p-mingem" value="${numOr(p.min_gem_keep, 2)}" min="0" /></div>
              <div class="field"><label>Ăn đậu khi HP &lt; (%)</label><input type="number" id="p-beanhp" value="${numOr(p.auto_bean_hp, 30)}" min="0" max="95" /></div>
              <div class="field"><label>Ăn đậu khi MP &lt; (%)</label><input type="number" id="p-beanmp" value="${numOr(p.auto_bean_mp, 20)}" min="0" max="95" /></div>
            </div>

            <div class="check-grid" style="margin-top:10px;">
              <label class="check-row"><input type="checkbox" id="p-store" ${p.auto_store_house !== false ? 'checked' : ''} /> Tự cất đồ hiếm / ≥ 3 sao vào rương nếu nhặt được lúc up</label>
              <label class="check-row"><input type="checkbox" id="p-sell" ${p.auto_sell_trash !== false ? 'checked' : ''} /> Full túi tự đi bán rác lấy vàng</label>
              <label class="check-row"><input type="checkbox" id="p-askbean" ${p.auto_ask_clan_bean !== false ? 'checked' : ''} /> 🫘 Tự xin đậu Bang (mỗi 5 phút)</label>
              <label class="check-row"><input type="checkbox" id="p-donatebean" ${p.auto_donate_clan_bean !== false ? 'checked' : ''} /> 🤲 Tự cho đậu Bang (có đậu mới cho)</label>
              <label class="check-row"><input type="checkbox" id="p-zerostam" ${p.stop_on_zero_stamina ? 'checked' : ''} /> 🔋 <b>Hết thể lực (0/max) thì tự động Off (offline)</b></label>
              <label class="check-row"><input type="checkbox" id="p-buycharm" ${p.auto_buy_charm ? 'checked' : ''} /> Tự mua Bùa Hạt Mít (hỗ trợ cả Ngọc Xanh &amp; Hồng Ngọc · luôn tiện tay nhận Bùa 1h miễn phí · tự nhớ hạn)</label>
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
            <div class="card-title">⚔️ Chiêu Đánh Quái (Tự Bắt Nhịp Server Chống Nuốt Dame)</div>
            <div class="form-grid">
              <div class="field" style="grid-column:span 2;">
                <label>👊 Chế độ chọn chiêu</label>
                <select id="p-skillmode">
                  <option value="auto_all" ${(!p.attack_skill_mode || p.attack_skill_mode === 'auto_all') ? 'selected' : ''}>⚡ Tự động (Đấm + Chưởng + Liên Hoàn)</option>
                  <option value="punch_only" ${p.attack_skill_mode === 'punch_only' ? 'selected' : ''}>👊 Chỉ Đấm cơ bản (Tiết kiệm KI tối đa)</option>
                  <option value="melee_only" ${p.attack_skill_mode === 'melee_only' ? 'selected' : ''}>🥊 Đấm + Liên Hoàn (Bỏ Chưởng)</option>
                  <option value="slots" ${p.attack_skill_mode === 'slots' ? 'selected' : ''}>🥋 Tùy chọn Combo 27 Skill bên dưới</option>
                </select>
                ${window.MX.SkillCatalog.renderPicker(p.attack_skill_ids && p.attack_skill_ids.length ? p.attack_skill_ids : [0, 2, 4, 17], 'p-skill-combo-box')}
                <div style="display:flex;flex-wrap:wrap;gap:12px;margin-top:8px;padding-top:8px;border-top:1px dashed var(--border);align-items:center;">
                  <label class="check-row" style="margin:0;"><input type="checkbox" id="p-usepunchbook" ${p.auto_use_punch_book ? 'checked' : ''} /> 👊 Tự dùng sách Đấm miễn phí trong túi</label>
                  <label class="check-row" style="margin:0;"><input type="checkbox" id="p-useblastbook" ${p.auto_use_blast_book ? 'checked' : ''} /> ⚡ Tự dùng sách Chưởng miễn phí trong túi</label>
                </div>
                <div style="display:flex;flex-wrap:wrap;gap:10px;margin-top:8px;padding-top:8px;border-top:1px dashed var(--border);align-items:center;">
                  <label class="check-row" style="margin:0;"><input type="checkbox" id="p-autoskill3" ${p.auto_skill3 ? 'checked' : ''} /> ✨ <b>Tự học, gắn &amp; dùng Skill 3</b> (XD Tái tạo NL · NM Trị thương)</label>
                  <label class="small-sub" style="display:inline-flex;align-items:center;gap:6px;margin:0;">Ngưỡng HP/KI (%): <input type="number" id="p-skill3pct" value="${numOr(p.skill3_hp_ki_pct, 30) || 30}" min="10" max="95" style="width:64px;" /></label>
                </div>
                <div style="display:flex;flex-wrap:wrap;gap:10px;margin-top:6px;align-items:center;">
                  <label class="check-row" style="margin:0;"><input type="checkbox" id="p-nmhealteam" ${p.nm_heal_team !== false ? 'checked' : ''} /> 💚 <b>Namek tự buff Trị Thương cho Đồng đội / Bang cùng khu</b></label>
                  <label class="small-sub" style="display:inline-flex;align-items:center;gap:6px;margin:0;">Ngưỡng HP đồng đội (%): <input type="number" id="p-nmhealteampct" value="${numOr(p.nm_heal_team_pct, 55) || 55}" min="15" max="95" style="width:64px;" /></label>
                </div>
              </div>
            </div>
          </div>
        </div>
      </details>
      ${window.MX.AccessoryPanel ? window.MX.AccessoryPanel.renderHostHtml('tab1') : ''}
    `;
  }

  function bindEditorEvents(cur) {
    const skillComboBox = document.getElementById('p-skill-combo-box');
    window.MX.SkillCatalog.bindPicker(skillComboBox, () => {
      const sel = document.getElementById('p-skillmode');
      if (sel && sel.value !== 'slots') sel.value = 'slots';
    });
    window.MX.ClanFarmUI.bindEvents(document.getElementById('p-clan-farm-box'), {
      prefix: 'p',
      rowsGetter: () => (window.MX.state && window.MX.state.rows) || [],
      mapInputId: 'p-farmmap-id',
      zoneInputId: 'p-farmzone',
    });
    window.MX.ChallengeUI.bindEvents();
    if (window.MX.AccessoryPanel) window.MX.AccessoryPanel.mount();

    // Auto-hide Danh sách Tên Bang khi không chọn chế độ join_list + cập nhật nhãn sĩ số Bang
    const clanModeSel = document.getElementById('p-profclanmode');
    const clanListWrap = document.getElementById('p-clan-list-wrap');
    const maxClanLbl = document.getElementById('p-maxclan-lbl');
    if (clanModeSel && clanListWrap) {
      const syncClanVis = () => {
        const isJoin = clanModeSel.value === 'join_list';
        clanListWrap.style.display = isJoin ? '' : 'none';
        if (maxClanLbl) {
          maxClanLbl.textContent = isJoin
            ? '🛡 Số acc tối đa xin vào 1 Bang (1–20)'
            : '🛡 Tổng số acc tối đa trong 1 Bang (1–20 · gồm cả Chủ Bang · đặt 9 để chừa 1 slot)';
        }
      };
      clanModeSel.onchange = syncClanVis;
      syncClanVis();
    }

    // Gộp duy nhất 1 selector Mốc — chỉ hiện ô nhập số NV/SM khi chọn Mốc Tự Chỉnh
    const mileSel = document.getElementById('p-milemode');
    const taskWrap = document.getElementById('p-custom-task-wrap');
    const powWrap = document.getElementById('p-custom-pow-wrap');
    if (mileSel) {
      mileSel.onchange = () => {
        const v = mileSel.value;
        const powEl = document.getElementById('p-tpow');
        const taskEl = document.getElementById('p-ttask');
        const doQEl = document.getElementById('p-doquest');
        const isCust = v === 'custom';
        if (taskWrap) taskWrap.style.display = isCust ? '' : 'none';
        if (powWrap) powWrap.style.display = isCust ? '' : 'none';
        if (v === 'moc_1_karin') {
          if (powEl) powEl.value = 0;
          if (taskEl) taskEl.value = 10;
          if (doQEl) doQEl.checked = true;
        } else if (v === 'moc_2_clan') {
          if (powEl) powEl.value = 0;
          if (taskEl) taskEl.value = 12;
          if (doQEl) doQEl.checked = true;
        } else if (v === 'moc_3_map12k') {
          if (powEl) powEl.value = 0;
          if (taskEl) taskEl.value = 17;
          if (doQEl) doQEl.checked = true;
        }
      };
    }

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
      farmMapSel.onchange = () => { farmMapId.value = farmMapSel.value; };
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

    document.getElementById('btn-prof-save').onclick = async () => {
      try {
        const charmIds = Array.from(document.querySelectorAll('#prof-editor .chk-charm:checked')).map((el) => parseInt(el.value, 10));
        const skillIds = window.MX.SkillCatalog.readSelectedIds(document.getElementById('p-skill-combo-box'));
        const mModeVal = document.getElementById('p-milemode').value;
        const resolvedTask = mModeVal === 'moc_1_karin' ? 10
          : (mModeVal === 'moc_2_clan' ? 12
          : (mModeVal === 'moc_3_map12k' ? 17 : Math.max(0, intInput('p-ttask', 0))));
        const resolvedPow = mModeVal === 'custom'
          ? Math.max(0, parseInt(document.getElementById('p-tpow').value, 10) || 0)
          : 0;
        const clanModeVal = document.getElementById('p-profclanmode').value || 'join_list';
        const payload = {
          ...cur,
          name: document.getElementById('p-name').value.trim(),
          description: document.getElementById('p-desc').value.trim(),
          farm_mode: document.getElementById('p-mode').value,
          milestone_mode: mModeVal,
          target_power: resolvedPow,
          target_task_id: resolvedTask,
          on_milestone_done: document.getElementById('p-miledone').value,
          preferred_gender: intInput('p-prefgender', -1),
          char_name_prefix: document.getElementById('p-cprefix').value.trim(),
          do_main_quest: document.getElementById('p-doquest').checked,
          dynamic_power_map: document.getElementById('p-dynmap').checked,
          auto_equip_gear: document.getElementById('p-equip').checked,
          auto_harvest_pea: document.getElementById('p-pea').checked,
          auto_upgrade_punch_lv2: document.getElementById('p-uppunch2').checked,
          pea_upgrade_target_level: (() => { const v = intInput('p-pea-lvl', 0); return v >= 2 ? Math.min(10, v) : 0; })(),
          auto_upgrade_pea_lv2: intInput('p-pea-lvl', 0) >= 2,
          profile_clan_mode: clanModeVal,
          auto_join_clan: clanModeVal === 'join_list' ? document.getElementById('p-joinclan').checked : false,
          target_clan_name: clanModeVal === 'join_list' ? document.getElementById('p-clanname').value.trim() : '',
          max_clones_per_clan: Math.max(1, Math.min(20, intInput('p-maxclan', 3))),
          auto_daily_quest: document.getElementById('p-daily-on').checked,
          auto_claim_bo_mong_gems: document.getElementById('p-claim-bm-gems') ? document.getElementById('p-claim-bm-gems').checked : false,
          daily_level: Math.max(0, Math.min(2, intInput('p-daily-lvl', 0))),
          daily_do_mob: document.getElementById('p-daily-mob').checked,
          daily_do_gold: document.getElementById('p-daily-gold').checked,
          daily_do_kill: document.getElementById('p-daily-kill').checked,
          daily_do_thief: document.getElementById('p-daily-thief').checked,
          daily_gold_target: Math.max(0, intInput('p-daily-gtgt', 0)),
          ...window.MX.ChallengeUI.readValues(),
          auto_up_potential: document.getElementById('p-uppot').checked,
          potential_mode: 'stage3_auto',
          target_hp: 10000,
          target_ki: 1000,
          target_sd: 300,
          default_map_td: typeof cur.default_map_td === 'number' ? cur.default_map_td : 1,
          default_map_nm: typeof cur.default_map_nm === 'number' ? cur.default_map_nm : 8,
          default_map_xd: typeof cur.default_map_xd === 'number' ? cur.default_map_xd : 15,
          farm_map_id: intInput('p-farmmap-id', -1),
          post_quest_map_id: 10,
          farm_zone_id: intInput('p-farmzone', -1),
          group_farm_enabled: document.getElementById('p-groupfarm').checked,
          group_by_clan: document.getElementById('p-groupbyclan') ? document.getElementById('p-groupbyclan').checked : true,
          clan_farm_spots: window.MX.ClanFarmUI.readSpots(document.getElementById('p-clan-farm-box')),
          group_quest_mode: document.getElementById('p-groupquestmode').value || 'quest_first',
          group_farm_target_power_enabled: false,
          group_farm_target_power: 0,
          auto_satellite: document.getElementById('p-autosat').checked,
          satellite_item_id: intInput('p-satid', 343),
          satellite_target_count: Math.max(1, Math.min(3, intInput('p-satcnt', 3))),
          auto_drop_items: document.getElementById('p-autodrop').checked,
          auto_drop_timed_disguise: Boolean(document.getElementById('p-drop-timed-ct')?.checked),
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
          auto_purple_grape: 0,
          auto_store_house: document.getElementById('p-store').checked,
          auto_sell_trash: document.getElementById('p-sell').checked,
          auto_ask_clan_bean: document.getElementById('p-askbean').checked,
          auto_donate_clan_bean: document.getElementById('p-donatebean').checked,
          stop_on_zero_stamina: Boolean(document.getElementById('p-zerostam')?.checked),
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
          auto_learn_skills: false,
          learn_skill_mode: 'excess_tn',
          learn_skill_plan: [],
          game_speed: 1.0,
          char_speed: 7,
          target_fps: intInput('p-fps', 12),
          fast_attack_no_anim: true,
          freeze_mobs: true,
          show_mob_graphics: true,
          show_char_graphics: true,
          black_screen_vps: false,
          headless_mode: false,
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
