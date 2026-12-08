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
    moc_1_karin: '🥇 Mốc 1: Đến Nhiệm Vụ Thần Mèo là ngưng',
    moc_2_clan: '🥈 Mốc 2: Đến Nhiệm Vụ Vào 1 Bang Hội (sau giao truyện) là ngưng',
    moc_3_1m5: '🥉 Mốc 3: Train Quái Tới 1.500.000 SM là ngưng',
    moc_nappa: '🔥 Mốc Nappa: Zero → Qua Bang → Săn Boss Nappa (NV #22)',
    custom: '⚙️ Mốc Tự Chỉnh (Tự đặt Sức Mạnh & Nhiệm vụ dừng)',
  };

  const FARM_MODES = {
    sp_normal: 'Đánh Thường Free 0 Ngọc (Ăn Đùi Gà Nhà)',
    sp_tdlt: 'Dùng TDLT (Hết ngọc tự chuyển đánh thường)',
    up_pet: 'Up Đệ Tử',
    private_ticket: 'Map Riêng (Vé 1825)',
  };

  let activeId = '';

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

  function mapSelectHtml(id, planetFilter, curVal) {
    const presets = (window.MX.state.map_presets || []).filter((m) => m.id >= 0 && (m.planet === planetFilter || !planetFilter));
    return `<select id="${id}">` + presets.map((m) =>
      `<option value="${m.id}" ${m.id === curVal ? 'selected' : ''}>${window.MX.esc(m.name)}</option>`
    ).join('') + `</select>`;
  }

  function renderEditor(p) {
    const esc = window.MX.esc;
    const charmSet = new Set(p.charm_ids || []);
    const mMode = p.milestone_mode || 'moc_1_karin';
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
            <label>⚡ Sức Mạnh mục tiêu (0 = không ép SM, vd 1500000 cho Mốc 3)</label>
            <input type="number" id="p-tpow" value="${numOr(p.target_power, 0)}" min="0" step="10000" />
          </div>
          <div class="field">
            <label>🧭 Mốc Nhiệm Vụ chuẩn TeaMobi (Zero → Boss Nappa)</label>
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
          <div class="form-grid">
            <div class="field">
              <label class="check-row"><input type="checkbox" id="p-joinclan" ${p.auto_join_clan ? 'checked' : ''} /> 🏰 Tự động Tìm &amp; Xin Vào Bang (tự xoay vòng chống nổ bang)</label>
              <label style="margin-top:8px;">🛡 Số acc tối đa xin vào 1 Bang (1–20, chống nổ bang)</label>
              <input type="number" id="p-maxclan" value="${numOr(p.max_clones_per_clan, 3) || 3}" min="1" max="20" />
            </div>
            <div class="field">
              <label>Danh sách Tên Bang muốn xin vào (mỗi dòng 1 tên bang — để trống = dừng ở NV #12)</label>
              <textarea id="p-clanname" rows="3" placeholder="BangClone01&#10;BangClone02&#10;BangClone03">${esc(p.target_clan_name || '')}</textarea>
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
          <div class="field"><label>Mốc HP Gốc (0 = mặc định 400)</label><input type="number" id="p-thp" value="${p.target_hp || 0}" min="0" /></div>
          <div class="field"><label>Mốc KI Gốc (0 = mặc định 400)</label><input type="number" id="p-tki" value="${p.target_ki || 0}" min="0" /></div>
          <div class="field"><label>Giới hạn SĐ Gốc (0 = dồn SĐ mãi)</label><input type="number" id="p-tsd" value="${p.target_sd || 0}" min="0" /></div>
        </div>
      </div>

      <details class="adv-details">
        <summary>⚙️ Tùy chọn nâng cao (Map bãi · TDLT &amp; Bùa Đậu · Tốc độ / FPS / Headless)</summary>
        <div class="adv-body">
          <div class="card">
            <div class="card-title">🗺️ Map Cố Định (Khi tắt Leo Thang Map) &amp; Chống KS Khu</div>
            <div class="form-grid">
              <div class="field"><label>Map Trái Đất</label>${mapSelectHtml('p-map-td', 'TĐ', p.default_map_td)}</div>
              <div class="field"><label>Map Namek</label>${mapSelectHtml('p-map-nm', 'NM', p.default_map_nm)}</div>
              <div class="field"><label>Map Xayda</label>${mapSelectHtml('p-map-xd', 'XD', p.default_map_xd)}</div>
              <div class="field"><label>Chiến thuật Khu</label>
                <select id="p-zstrat">
                  <option value="empty" ${p.zone_strategy === 'empty' ? 'selected' : ''}>Tự tìm khu vắng nhất</option>
                  <option value="fixed" ${p.zone_strategy === 'fixed' ? 'selected' : ''}>Khu cố định</option>
                </select>
              </div>
              <div class="field"><label>Khu cố định</label><input type="number" id="p-fzone" value="${numOr(p.fixed_zone_id, 0)}" min="0" max="99" /></div>
              <div class="field"><label>Đổi khu nếu người &gt;</label><input type="number" id="p-maxpl" value="${numOr(p.max_players_zone, 3)}" min="0" max="15" /></div>
              <div class="field"><label>Đổi khu nếu không TN (giây)</label><input type="number" id="p-noexpsw" value="${numOr(p.no_exp_switch_sec, 35)}" min="0" max="300" /></div>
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
              <label class="check-row"><input type="checkbox" id="p-askbean" ${p.auto_ask_clan_bean !== false ? 'checked' : ''} /> Tự xin đậu Bang (khi đã có Bang)</label>
              <label class="check-row"><input type="checkbox" id="p-buycharm" ${p.auto_buy_charm ? 'checked' : ''} /> Tự mua Bùa Hạt Mít (nếu có ngọc)</label>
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
                  <option value="slots" ${p.attack_skill_mode === 'slots' ? 'selected' : ''}>🔢 Đánh theo các Ô Kỹ Năng chọn (1–5)</option>
                </select>
                <div style="display:flex;flex-wrap:wrap;gap:10px;margin-top:6px;align-items:center;">
                  <span class="small-sub">Ô kỹ năng (khi chọn Đánh theo Ô):</span>
                  ${[1, 2, 3, 4, 5].map((sl) => `<label class="check-row"><input type="checkbox" class="chk-skillslot" value="${sl}" ${(p.attack_skill_slots || [1]).includes(sl) ? 'checked' : ''} /> Ô ${sl}</label>`).join('')}
                </div>
              </div>
              <div class="field"><label>Tốc độ game (TimeScale)</label><input type="number" step="0.5" id="p-gspeed" value="${p.game_speed || 2}" min="1" max="5" /></div>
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
        } else if (v === 'moc_3_1m5') {
          powEl.value = 1500000;
          taskEl.value = 0;
          if (taskPreEl) taskPreEl.value = '0';
          doQEl.checked = false;
        } else if (v === 'moc_nappa') {
          powEl.value = 0;
          taskEl.value = 22;
          if (taskPreEl) taskPreEl.value = '22';
          doQEl.checked = true;
        }
      };
    }

    document.getElementById('btn-prof-save').onclick = async () => {
      try {
        const charmIds = Array.from(document.querySelectorAll('.chk-charm:checked')).map((el) => parseInt(el.value, 10));
        const skillSlots = Array.from(document.querySelectorAll('.chk-skillslot:checked')).map((el) => parseInt(el.value, 10));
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
          auto_up_potential: document.getElementById('p-uppot').checked,
          potential_mode: document.getElementById('p-potmode').value,
          target_hp: intInput('p-thp', 0),
          target_ki: intInput('p-tki', 0),
          target_sd: intInput('p-tsd', 0),
          default_map_td: intInput('p-map-td', 1),
          default_map_nm: intInput('p-map-nm', 8),
          default_map_xd: intInput('p-map-xd', 15),
          zone_strategy: document.getElementById('p-zstrat').value,
          fixed_zone_id: Math.max(0, intInput('p-fzone', 0)),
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
          auto_ask_clan_bean: document.getElementById('p-askbean').checked,
          auto_flag_type: Math.max(0, Math.min(8, intInput('p-autoflag', 0))),
          auto_buy_charm: document.getElementById('p-buycharm').checked,
          charm_duration: document.getElementById('p-charmdur').value || '1h',
          charm_ids: charmIds,
          attack_skill_mode: document.getElementById('p-skillmode').value || 'auto_all',
          attack_skill_slots: skillSlots.length > 0 ? skillSlots : [1],
          game_speed: parseFloat(document.getElementById('p-gspeed').value) || 2.0,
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

  return { render };
})();
