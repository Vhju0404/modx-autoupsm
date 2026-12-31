// Config sub-view for Tab "🏆 Setup Tới Win DT" — Per-Stage Stepper (Chặng 1 -> 2 -> 3 -> 4 + Chung)
window.MX = window.MX || {};

window.MX.WinDtCfgUI = (function () {
  let activeStep = 's1'; // 's1' | 's2' | 's3' | 's4' | 'common'

  const CHARM_LIST = [
    { id: 213, name: 'Trí Tuệ' }, { id: 214, name: 'Mạnh Mẽ' }, { id: 215, name: 'Da Trâu' },
    { id: 216, name: 'Oai Hùng' }, { id: 217, name: 'Bất Tử' }, { id: 218, name: 'Dẻo Dai' },
    { id: 219, name: 'Thu Hút' }, { id: 671, name: 'Trí Tuệ x3' }, { id: 672, name: 'Trí Tuệ x4' },
  ];
  const SATELLITE_LIST = [
    { id: 343, name: '🛰️ Vệ tinh Trí Tuệ (343 · +20% TNSM)' },
    { id: 342, name: '🛰️ Vệ tinh Trí Lực (342 · hồi KI)' },
    { id: 344, name: '🛰️ Vệ tinh Phòng Thủ (344 · +Giáp)' },
    { id: 345, name: '🛰️ Vệ tinh Sinh Lực (345 · hồi HP)' },
  ];
  const DHVT_TOURS = [
    { id: 0, name: 'Nhi đồng (8,14,18h)' },
    { id: 1, name: 'Siêu cấp 1 (9,13,19h)' },
    { id: 2, name: 'Siêu cấp 2 (10,15,20h)' },
    { id: 3, name: 'Siêu cấp 3 (11,16,21h)' },
    { id: 4, name: 'Ngoại hạng (12,17,22,23h)' },
  ];
  const DHVT_SUP_SKILLS = [
    { id: 6, name: '[6] TDHS' }, { id: 8, name: '[8] TTNL' }, { id: 12, name: '[12] Đẻ trứng' },
    { id: 13, name: '[13] Biến khỉ' }, { id: 19, name: '[19] Khiên' }, { id: 20, name: '[20] DCTT' },
    { id: 21, name: '[21] Huýt sáo' }, { id: 22, name: '[22] Thôi miên' }, { id: 23, name: '[23] Trói' },
  ];

  function parseIntList(raw) {
    const out = [];
    const seen = new Set();
    for (const part of String(raw || '').split(/[\s,;|]+/)) {
      const n = parseInt(part.trim(), 10);
      if (!Number.isNaN(n) && n > 0 && !seen.has(n)) { seen.add(n); out.push(n); }
    }
    return out;
  }

  function parsePowList(raw) {
    const out = [];
    const seen = new Set();
    for (const tok of String(raw || '').split(/[,;|\n]+/)) {
      const s = tok.trim().toLowerCase().replace(/\s+/g, '');
      if (!s) continue;
      let mult = 1;
      let numStr = s;
      if (s.endsWith('tr') || s.endsWith('m')) { mult = 1e6; numStr = s.replace(/(tr|m)$/, ''); }
      else if (s.endsWith('k')) { mult = 1e3; numStr = s.replace(/k$/, ''); }
      const f = parseFloat(mult > 1 ? numStr.replace(/,/g, '.') : numStr.replace(/[.,_]/g, ''));
      if (!Number.isFinite(f) || f <= 0) continue;
      const val = Math.round(f * mult);
      if (val > 0 && !seen.has(val)) { seen.add(val); out.push(val); }
    }
    return out.sort((a, b) => a - b);
  }

  function stageLevel(st) {
    if (st === 'free_farm' || st === 'st5') return 5;
    if (st === 'nv21_trung_uy' || st === 'nv20_trung_uy') return 4;
    if (st === 'nv20_dhvt') return 3;
    if (st === 'nv20_15m') return 2;
    return 1;
  }

  function formatSharedDropBadge(sharedOn, src) {
    const esc = window.MX.esc;
    if (!sharedOn) {
      return `<span class="badge" style="background:rgba(148,163,184,0.16);color:#cbd5e1;border:1px solid rgba(148,163,184,0.35);">Đang dùng danh sách riêng cho Win DT</span>`;
    }
    const name = (src && src.profile_name) ? src.profile_name : 'Tab 1';
    const ids = (src && Array.isArray(src.drop_item_ids)) ? src.drop_item_ids : [];
    const spd = (src && src.drop_speed_ms) || 1000;
    const active = Boolean(src && src.auto_drop_items) && ids.length > 0;
    if (active) {
      return `<span class="badge b-done">🔗 Theo Profile "${esc(name)}" · BẬT · ${ids.length} ID · ${spd}ms</span>`;
    }
    const reason = (src && src.auto_drop_items) ? 'chưa nhập ID' : 'đang TẮT';
    return `<span class="badge" style="background:rgba(245,158,11,0.16);color:#fde68a;border:1px solid rgba(245,158,11,0.35);">🔗 Theo Profile "${esc(name)}" · ${reason} (${ids.length} ID)</span>`;
  }

  function bindMapPicker(searchId, selId, numId) {
    const mSearch = document.getElementById(searchId);
    const mSel = document.getElementById(selId);
    const mId = document.getElementById(numId);
    if (!mSel || !mId) return;
    mSel.onchange = () => { mId.value = mSel.value; };
    mId.oninput = () => {
      const v = parseInt(mId.value, 10);
      if (!Number.isNaN(v) && window.MX.renderAllMapOptions) {
        mSel.innerHTML = window.MX.renderAllMapOptions(v, mSearch ? mSearch.value : '');
        mSel.value = String(v);
      }
    };
    if (mSearch) {
      mSearch.oninput = () => {
        const curId = parseInt(mId.value, 10);
        if (window.MX.renderAllMapOptions) {
          mSel.innerHTML = window.MX.renderAllMapOptions(Number.isNaN(curId) ? -1 : curId, mSearch.value);
        }
      };
    }
  }

  function setStep(step) {
    if (step === 's1' || step === 's3' || step === 's4' || step === 's5' || step === 'common') {
      activeStep = step;
    }
  }

  function render(box, snap) {
    if (!box) return;
    if (activeStep === 's2') activeStep = 's1';
    const cfg = (snap && snap.config) || {};
    const sharedSrc = (snap && snap.shared_drop_source) || {
      profile_name: '', auto_drop_items: false, drop_speed_ms: 1000, drop_item_ids: [],
    };
    const esc = window.MX.esc;
    const charmSet = new Set(cfg.charm_ids || []);
    const pMode = cfg.potential_mode || 'custom';
    const mapId = typeof cfg.farm_map_id === 'number' ? cfg.farm_map_id : 37;
    const s4Up25MapId = typeof cfg.stage4_up25_map_id === 'number' ? cfg.stage4_up25_map_id : -1;
    const s4Up25ZoneId = typeof cfg.stage4_up25_zone_id === 'number' ? cfg.stage4_up25_zone_id : -1;
    const stage = cfg.target_stage === 'nv19_done' ? 'nv20_15m' : (cfg.target_stage || 'nv20_15m');
    const sLvl = stageLevel(stage);
    const powOn = Boolean(cfg.target_power_enabled);
    const autoAdv = Boolean(cfg.auto_advance_stage);
    const autoAdvMax = cfg.auto_advance_max_stage || 'nv21_trung_uy';
    const shareDrop = cfg.share_drop_with_tab1 !== false;
    const dispDropOn = shareDrop ? Boolean(sharedSrc.auto_drop_items) : Boolean(cfg.auto_drop_items);
    const dispDropIds = shareDrop ? (sharedSrc.drop_item_ids || []) : (cfg.drop_item_ids || []);
    const dispDropSpd = shareDrop ? (sharedSrc.drop_speed_ms || 1000) : (cfg.drop_speed_ms || 1000);
    const dhvtTourSet = new Set((cfg.dhvt_tournament_types && cfg.dhvt_tournament_types.length) ? cfg.dhvt_tournament_types : [2, 3, 4]);
    const dhvtSupSet = new Set((cfg.dhvt_support_skills && cfg.dhvt_support_skills.length) ? cfg.dhvt_support_skills : [6, 8, 12, 13, 19, 20, 21, 22, 23]);
    const dhvtWait = cfg.dhvt_wait_mode || 'sleep';
    const dhvtWake = typeof cfg.dhvt_wake_before_min === 'number' ? cfg.dhvt_wake_before_min : 2;
    const mapOpts = (id) => (window.MX.renderAllMapOptions ? window.MX.renderAllMapOptions(id, '') : '');

    box.innerHTML = `
      <div class="card">
        <div class="card-title">
          <span>Cài Đặt Dây Chuyền Trạm 2 → 3 → 4 (Sau NV #16 → Mở Nappa NV #22)</span>
          <button type="button" class="btn btn-primary btn-sm" id="btn-wdt-save-cfg">💾 Lưu &amp; Đồng Bộ</button>
        </div>
        <div class="form-grid">
          <div class="field" style="grid-column:span 2;">
            <label>Mục tiêu mặc định khi acc mới vào dây chuyền</label>
            <select id="wdt-stage">
              <option value="nv20_15m" ${(stage === 'nv20_15m' || stage === 'nv19_done') ? 'selected' : ''}>Trạm 2 — Xong NV #17–19 &amp; đạt 15.000.000 SM (tới cửa ĐHVT)</option>
              <option value="nv20_dhvt" ${stage === 'nv20_dhvt' ? 'selected' : ''}>Trạm 3 — Xong ĐHVT Vòng 2 &amp; báo cáo NV #20.2 (lên NV #21)</option>
              <option value="nv21_trung_uy" ${(stage === 'nv21_trung_uy' || stage === 'nv20_trung_uy') ? 'selected' : ''}>Trạm 4 — Up 25M SM &amp; diệt Trung Úy Trắng Doanh Trại (lên NV #22)</option>
              <option value="free_farm" ${(stage === 'free_farm' || stage === 'st5') ? 'selected' : ''}>Trạm 5 — Up Tự Do (Theo Bang / Tách 1 acc 1 khu · 0% NV/ĐHVT/DT)</option>
            </select>
          </div>
          <div class="field">
            <label>Khi xong mục tiêu</label>
            <select id="wdt-miledone">
              <option value="stop_rotate" ${(!cfg.on_milestone_done || cfg.on_milestone_done === 'stop_rotate') ? 'selected' : ''}>Đánh dấu Xong → Đóng tab &amp; xoay acc kế</option>
              <option value="stand_home" ${cfg.on_milestone_done === 'stand_home' ? 'selected' : ''}>Về nhà đứng chờ</option>
              <option value="keep_farming" ${cfg.on_milestone_done === 'keep_farming' ? 'selected' : ''}>Giữ nguyên cày tiếp</option>
            </select>
          </div>
          <div class="field">
            <label>Số luồng tối đa Trạm 2–4 (1–500)</label>
            <input type="number" id="wdt-cfg-maxtabs" value="${cfg.max_tabs || 10}" min="1" max="500" />
          </div>
        </div>
        <div style="margin-top:8px;padding:8px 12px;border-radius:8px;border:1px solid rgba(56,189,248,0.3);background:rgba(14,165,233,0.06);display:flex;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap;">
          <div style="display:flex;gap:16px;flex-wrap:wrap;align-items:center;">
            <label class="check-row" style="margin:0;">
              <input type="checkbox" id="wdt-cfg-auto-advance" ${autoAdv ? 'checked' : ''} />
              <b>Tự đẩy sang trạm kế tiếp khi xong</b>
            </label>
            <label class="check-row" style="margin:0;">
              <input type="checkbox" id="wdt-autostart-fed" ${cfg.auto_start_fed ? 'checked' : ''} />
              Tự chạy khi Trạm 1 đẩy acc sang
            </label>
          </div>
          <div id="wdt-cfg-adv-wrap" style="display:flex;align-items:center;gap:6px;${autoAdv ? '' : 'opacity:0.5;'}">
            <span class="small-sub">Tự đẩy tới:</span>
            <select id="wdt-cfg-auto-advance-max" ${autoAdv ? '' : 'disabled'} style="min-width:170px;">
              <option value="nv20_dhvt" ${autoAdvMax === 'nv20_dhvt' ? 'selected' : ''}>Trạm 3 · Auto ĐHVT</option>
              <option value="nv21_trung_uy" ${(autoAdvMax === 'nv21_trung_uy' || autoAdvMax === 'nv20_trung_uy') ? 'selected' : ''}>Trạm 4 · Trung Úy Trắng (Xuyên suốt)</option>
              <option value="free_farm" ${autoAdvMax === 'free_farm' ? 'selected' : ''}>Trạm 5 · Up Tự Do (Xong Tr.Úy tự sang cày SM)</option>
            </select>
          </div>
        </div>
        <div style="margin-top:8px;padding:8px 12px;border-radius:8px;border:1px solid var(--border);background:rgba(15,23,42,0.35);display:flex;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap;">
          <label class="check-row" style="margin:0;">
            <input type="checkbox" id="wdt-tpow-en" ${powOn ? 'checked' : ''} />
            <b>Cài thêm mốc SM phụ</b> <span class="small-sub">(mặc định tắt)</span>
          </label>
          <div id="wdt-tpow-wrap" style="display:flex;align-items:center;gap:6px;flex-wrap:wrap;${powOn ? '' : 'opacity:0.45;'}">
            <input type="number" id="wdt-tpow" value="${cfg.target_power || 0}" min="0" step="500000" style="width:145px;" ${powOn ? '' : 'disabled'} placeholder="Vd: 20000000" />
            <button type="button" class="btn btn-xs btn-secondary wdt-pow-preset" data-v="15000000" ${powOn ? '' : 'disabled'}>15M</button>
            <button type="button" class="btn btn-xs btn-secondary wdt-pow-preset" data-v="20000000" ${powOn ? '' : 'disabled'}>20M</button>
            <button type="button" class="btn btn-xs btn-secondary wdt-pow-preset" data-v="50000000" ${powOn ? '' : 'disabled'}>50M</button>
          </div>
        </div>
      </div>

      <div class="wdt-stepper" id="wdt-stepper">
        <button type="button" class="wdt-step-pill ${activeStep === 's1' ? 'active' : ''}" data-step="s1">
          <span class="step-dot on" data-req="1"></span>Trạm 2 · Tiền ĐHVT (15M)
        </button>
        <button type="button" class="wdt-step-pill ${activeStep === 's3' ? 'active' : ''}" data-step="s3">
          <span class="step-dot ${sLvl >= 3 ? 'on' : ''}" data-req="3"></span>Trạm 3 · Auto ĐHVT
        </button>
        <button type="button" class="wdt-step-pill ${activeStep === 's4' ? 'active' : ''}" data-step="s4">
          <span class="step-dot ${sLvl >= 4 ? 'on' : ''}" data-req="4"></span>Trạm 4 · Trung Úy DT
        </button>
        <button type="button" class="wdt-step-pill ${activeStep === 's5' ? 'active' : ''}" data-step="s5">
          <span class="step-dot ${sLvl >= 5 ? 'on' : ''}" data-req="5"></span>Trạm 5 · Up Tự Do
        </button>
        <button type="button" class="wdt-step-pill wdt-step-common ${activeStep === 'common' ? 'active' : ''}" data-step="common">
          Chung · TĐLT · Bùa · Đồ · Skill
        </button>
      </div>

      <div id="wdt-pane-s1" class="wdt-step-pane" style="display:${activeStep === 's1' ? 'flex' : 'none'};flex-direction:column;gap:10px;">
        <div class="card">
          <div class="card-title">Trạm 2 — Chỉ Số Gốc (NV #17–19 → 15M SM · dùng chung khi Trạm 4 up nốt 25M)</div>
          <div class="form-grid">
            <div class="field" style="grid-column:span 2;">
              <label class="check-row"><input type="checkbox" id="wdt-uppot" ${cfg.auto_up_potential !== false ? 'checked' : ''} /> <b>Bật Tự Động Cộng Tiềm Năng (x100 · x10 · x1)</b></label>
            </div>
            <div class="field" style="grid-column:span 2;">
              <label>Chiến thuật cộng chỉ số</label>
              <select id="wdt-potmode">
                <option value="custom" ${pMode === 'custom' ? 'selected' : ''}>🎯 Cộng đúng tới mốc HP / KI / SĐ rồi dừng (Mặc định 10K / 1K / 300)</option>
                <option value="default_400_sd" ${pMode === 'default_400_sd' ? 'selected' : ''}>⚡ HP → KI → còn lại dồn Full Sức Đánh</option>
                <option value="sd_first" ${pMode === 'sd_first' ? 'selected' : ''}>🗡️ Cộng Sức Đánh trước → HP → KI</option>
                <option value="hp_first" ${pMode === 'hp_first' ? 'selected' : ''}>❤️ Cộng HP trước → KI → Sức Đánh</option>
                <option value="ki_first" ${pMode === 'ki_first' ? 'selected' : ''}>💙 Cộng KI trước → HP → Sức Đánh</option>
              </select>
            </div>
            <div class="field"><label>Mốc HP Gốc (Chặng 1)</label><input type="number" id="wdt-thp" value="${cfg.target_hp || 10000}" min="0" /></div>
            <div class="field"><label>Mốc KI Gốc (Chặng 1)</label><input type="number" id="wdt-tki" value="${cfg.target_ki || 1000}" min="0" /></div>
            <div class="field"><label>Giới hạn SĐ Gốc (Chặng 1)</label><input type="number" id="wdt-tsd" value="${cfg.target_sd || 300}" min="0" /></div>
          </div>
        </div>

        <div class="card">
          <div class="card-title">🗺️ Chặng 1 — Bãi Up · Tách Khu Theo Bang · Vệ Tinh · Điều Phối NV #19</div>
          <div class="form-grid">
            <div class="field" style="grid-column:span 2;">
              <label>📍 Map Up chung (-1 = tự động)</label>
              <div style="display:flex;gap:6px;flex-wrap:wrap;">
                <input type="text" id="wdt-farmmap-search" placeholder="🔎 Tìm tên / ID map..." style="width:165px;" />
                <select id="wdt-farmmap-sel" style="flex:1;min-width:220px;">${mapOpts(mapId)}</select>
                <input type="number" id="wdt-farmmap-id" value="${mapId}" min="-1" max="300" style="width:74px;" />
              </div>
            </div>
            <div class="field">
              <label>🚪 Khu Up chung (-1 = tự tìm khu trống)</label>
              <input type="number" id="wdt-farmzone" value="${typeof cfg.farm_zone_id === 'number' ? cfg.farm_zone_id : -1}" min="-1" max="99" />
            </div>
            <div class="field">
              <label>🛰️ Vệ tinh &amp; số cái duy trì (1–3)</label>
              <div style="display:flex;gap:6px;">
                <select id="wdt-satid" style="flex:1;">${SATELLITE_LIST.map((s) => `<option value="${s.id}" ${(cfg.satellite_item_id || 343) === s.id ? 'selected' : ''}>${esc(s.name)}</option>`).join('')}</select>
                <input type="number" id="wdt-satcnt" value="${cfg.satellite_target_count || 3}" min="1" max="3" style="width:60px;" />
              </div>
            </div>
          </div>
          <div class="check-grid" style="margin-top:8px;">
            <label class="check-row"><input type="checkbox" id="wdt-groupfarm" ${cfg.group_farm_enabled !== false ? 'checked' : ''} /> 🤝 <b>Up cùng nhau theo nhóm / Bang</b></label>
            <label class="check-row"><input type="checkbox" id="wdt-autosat" ${cfg.auto_satellite !== false ? 'checked' : ''} /> 🛰️ <b>Tự cắm Vệ tinh luân phiên</b></label>
          </div>
          ${window.MX.ClanFarmUI.renderSection(cfg, { prefix: 'wdt', rowsGetter: () => ((window.MX.state && window.MX.state.windt && window.MX.state.windt.rows) || []) })}
          <div class="form-grid" style="margin-top:8px;">
            <div class="field" style="grid-column:span 2;">
              <label>🧭 Điều phối làm NV #19 (Tambourine · Drum · Akkuman)</label>
              <select id="wdt-gqm">
                <option value="quest_first" ${cfg.group_quest_mode !== 'farm_first_sync' ? 'selected' : ''}>⚡ 1. Acc nào đạt mốc chỉ số trước tự đi làm NV #19 trước (không chờ nhau)</option>
                <option value="farm_first_sync" ${cfg.group_quest_mode === 'farm_first_sync' ? 'selected' : ''}>🛡️ 2. Chờ nhau cùng làm NV #19 — cùng đạt mốc → làm chung 1 khu → ai xong trước hít TNSM chờ</option>
              </select>
            </div>
          </div>
        </div>
      </div>

      <div id="wdt-pane-s3" class="wdt-step-pane" style="display:${activeStep === 's3' ? 'flex' : 'none'};flex-direction:column;gap:10px;">
        <div class="card" id="wdt-dhvt-card" style="${sLvl >= 3 ? 'border-color:rgba(56,189,248,0.45);' : ''}">
          <div class="card-title">
            <span>🏟️ Chặng 3 — Auto Đại Hội Võ Thuật (NV #20.1 Thắng Vòng 2 → NV #20.2 Báo Cáo → Lên NV #21)</span>
            <span class="small-sub" id="wdt-dhvt-active-note">${sLvl >= 3 ? '✅ Đang kích hoạt khi acc đạt 15M SM (NV #20.1)' : 'ℹ️ Chọn Mốc Chặng 3 hoặc 4 ở trên để bật tự đi ĐHVT'}</span>
          </div>
          <div class="field" style="margin-bottom:8px;">
            <label>📅 Giải ĐHVT tham gia (giờ VN UTC+7 · acc ≥15M SM đi được Siêu cấp 2, Siêu cấp 3, Ngoại hạng)</label>
            <div class="check-grid">
              ${DHVT_TOURS.map((t) => `<label class="check-row"><input type="checkbox" class="wdt-dhvt-tour" value="${t.id}" ${dhvtTourSet.has(t.id) ? 'checked' : ''} /> ${esc(t.name)}</label>`).join('')}
            </div>
          </div>
          <div class="form-grid">
            <div class="field" style="grid-column:span 2;">
              <label>⏰ Xử lý acc NV #20.1 khi ngoài giờ giải / vừa thua khung</label>
              <select id="wdt-dhvt-wait">
                <option value="sleep" ${dhvtWait === 'sleep' ? 'selected' : ''}>💤 Tự tắt acc hẹn giờ ON/OFF (nhường luồng, tiết kiệm time on · tới giờ tự bật)</option>
                <option value="map52" ${dhvtWait === 'map52' ? 'selected' : ''}>🏟️ Đứng sẵn Map 52 cạnh NPC 23 chờ giờ (anti-AFK, an toàn)</option>
                <option value="farm" ${dhvtWait === 'farm' ? 'selected' : ''}>⚔️ Cày tiếp ở bãi Win DT cho mạnh thêm, trước giờ giải tự chạy về Map 52</option>
              </select>
            </div>
            <div class="field">
              <label>⏱ Bật sớm / về Map 52 trước giờ ĐK (phút · 0–15)</label>
              <input type="number" id="wdt-dhvt-wake" value="${dhvtWake}" min="0" max="15" />
            </div>
            <div class="field">
              <label>⚔️ Vai trò Đánh / 🛡️ Kẹp từng acc</label>
              <div class="small-sub" style="padding-top:6px;">Đổi trực tiếp trên từng dòng ở tab <b>Dàn Acc Win DT</b> (Kẹp đứng im cho acc Đánh ăn vòng 2, Kẹp gặp Kẹp tự đánh sau 8s).</div>
            </div>
          </div>
          <div class="field" style="margin-top:8px;">
            <label>✨ Chiêu hỗ trợ tự kích trên đài [51] (Namek tự Trị thương + tự ăn đậu luôn bật)</label>
            <div class="check-grid">
              ${DHVT_SUP_SKILLS.map((s) => `<label class="check-row"><input type="checkbox" class="wdt-dhvt-sup" value="${s.id}" ${dhvtSupSet.has(s.id) ? 'checked' : ''} /> ${esc(s.name)}</label>`).join('')}
            </div>
          </div>
        </div>
      </div>

      <div id="wdt-pane-s4" class="wdt-step-pane" style="display:${activeStep === 's4' ? 'flex' : 'none'};flex-direction:column;gap:10px;">
        <div class="card" style="border-color:rgba(245,158,11,0.42);">
          <div class="card-title">
            <span>⚡ Pha 1 · Up Đủ 25.000.000 SM (NV #21.0 — Acc xong ĐHVT nhưng chưa đủ 25M)</span>
            <span class="small-sub text-gold">Đủ 25M SM tự dừng up → sang Pha 2 hội quân M27</span>
          </div>
          <div class="small-sub" style="margin-bottom:8px;line-height:1.45;">
            Chọn bãi up riêng cho acc <b>15M → 25M SM</b> (vd: <i>Thành phố Vegeta [19]</i>, <i>Bờ vực đen [38]</i>, <i>Thung lũng đen [37]</i>). Để <code>-1</code> sẽ dùng chung bãi Trạm 2.
          </div>
          <div class="form-grid">
            <div class="field" style="grid-column:span 2;">
              <label>📍 Map Up 25M SM (-1 = dùng chung bãi Trạm 2)</label>
              <div style="display:flex;gap:6px;flex-wrap:wrap;">
                <input type="text" id="wdt-s4-up25-search" placeholder="🔎 Tìm tên / ID map..." style="width:165px;" />
                <select id="wdt-s4-up25-sel" style="flex:1;min-width:220px;">${mapOpts(s4Up25MapId)}</select>
                <input type="number" id="wdt-s4-up25-map" value="${s4Up25MapId}" min="-1" max="300" style="width:74px;" />
              </div>
            </div>
            <div class="field">
              <label>🚪 Khu Up 25M (-1 = tự tìm khu trống)</label>
              <input type="number" id="wdt-s4-up25-zone" value="${s4Up25ZoneId}" min="-1" max="99" />
            </div>
            <div class="field">
              <label>Mốc HP Gốc Up 25M (0 = giữ theo Trạm 2)</label>
              <input type="number" id="wdt-s4-up25-hp" value="${cfg.stage4_up25_hp || 0}" min="0" step="1000" />
            </div>
            <div class="field">
              <label>Mốc KI Gốc Up 25M (0 = giữ theo Trạm 2)</label>
              <input type="number" id="wdt-s4-up25-ki" value="${cfg.stage4_up25_ki || 0}" min="0" step="500" />
            </div>
            <div class="field">
              <label>Giới hạn SĐ Gốc Up 25M (0 = giữ theo Trạm 2)</label>
              <input type="number" id="wdt-s4-up25-sd" value="${cfg.stage4_up25_sd || 0}" min="0" step="50" />
            </div>
          </div>
        </div>

        <div class="card" id="wdt-s4-card" style="${sLvl >= 4 ? 'border-color:rgba(52,211,153,0.5);' : ''}">
          <div class="card-title">
            <span>🏰 Pha 2 · Hội Quân Rừng Bamboo M27 &amp; Doanh Trại (NV #21.1 → #22)</span>
            <span class="small-sub" id="wdt-s4-active-note">${sLvl >= 4 ? '✅ Đang kích hoạt cho acc ≥25M SM (NV #21.1)' : 'ℹ️ Acc đạt 25M SM sẽ tự tụ họp theo Bang tại đây'}</span>
          </div>
          <div class="small-sub" style="margin-bottom:10px;line-height:1.5;padding:8px 10px;border-radius:8px;background:rgba(16,185,129,0.08);border:1px solid rgba(52,211,153,0.3);">
            <b>⚔️ Luồng tự động Pha 2 (0 ngọc):</b><br/>
            1) Gom acc cùng Bang đã đủ 25M SM (<b>NV #21.1</b>) ra <b>Rừng Bamboo M27</b> cùng 1 khu cạnh Lính Canh (NPC 25) → 1 acc mở trại miễn phí, cả Bang bấm <b>Tham gia</b>.<br/>
            2) Dọn sạch <b>M53 → M58</b> → sang <b>M59</b> bỏ qua quái thường, tập trung diệt <b>2 Bulon</b> rồi hội đồng <b>Trung Úy Trắng</b>.<br/>
            3) Trung Úy Trắng chết (<b>NV #21.2</b>) → thoát trại ngay (không đi M60) về báo cáo hoàn thành <b>NV #22</b>!
          </div>
          <div class="form-grid">
            <div class="field">
              <label>🚪 Khu hội quân Rừng Bamboo M27 (-1 = tự gom khu theo Bang)</label>
              <input type="number" id="wdt-s4-zone27" value="${typeof cfg.stage4_zone27 === 'number' ? cfg.stage4_zone27 : -1}" min="-1" max="99" />
            </div>
            <div class="field">
              <label>🤝 Số acc cùng Bang đứng cạnh Lính Canh trước khi mở (2–10)</label>
              <input type="number" id="wdt-s4-minparty" value="${cfg.stage4_min_party || 2}" min="2" max="10" />
            </div>
            <div class="field">
              <label>⏱ Chờ đồng đội cùng Bang gom đủ ở M27 tối đa (giây · 5–120)</label>
              <input type="number" id="wdt-s4-waitsec" value="${cfg.stage4_wait_party_sec || 25}" min="5" max="120" />
            </div>
            <div class="field" style="display:flex;align-items:flex-end;">
              <label class="check-row" style="margin:0;">
                <input type="checkbox" id="wdt-s4-gems" ${cfg.stage4_allow_gems ? 'checked' : ''} />
                💎 Cho phép mở lượt tốn ngọc xanh (mặc định TẮT — 0 ngọc)
              </label>
            </div>
          </div>
        </div>
      </div>

      <div id="wdt-pane-s5" class="wdt-step-pane" style="display:${activeStep === 's5' ? 'flex' : 'none'};flex-direction:column;gap:10px;">
        <div class="card">
          <div class="card-title">
            <span>⚡ Trạm 5 · Up Tự Do — Bãi Mặc Định · Tách Khu · Chỉ Số Gốc Riêng</span>
            <span class="small-sub">Tắt cứng NV / ĐHVT / Doanh Trại · dùng chung TĐLT · Bùa · Cờ · Đồ · Skill</span>
          </div>
          <div class="form-grid">
            <div class="field">
              <label>Chế độ chia khu Trạm 5</label>
              <select id="wdt-s5-mode">
                <option value="clan" ${cfg.stage5_mode !== 'solo_split' ? 'selected' : ''}>🏰 Up Theo Bang (chỉnh Map + Khu riêng từng Bang)</option>
                <option value="solo_split" ${cfg.stage5_mode === 'solo_split' ? 'selected' : ''}>👤 Tách Lẻ 1 Acc / 1 Khu (tự chia khu không trùng)</option>
              </select>
            </div>
            <div class="field"><label>⚡ Mốc SM dừng (0 = treo 24/7 vô hạn)</label><input type="number" id="wdt-s5-tpow" value="${cfg.stage5_target_power || 0}" min="0" step="1000000" /></div>
            <div class="field" style="grid-column:span 2;">
              <label>📍 Map mặc định Trạm 5</label>
              <div style="display:flex;gap:6px;flex-wrap:wrap;">
                <input type="text" id="wdt-s5-msearch" placeholder="🔎 Tìm tên / ID map..." style="width:155px;" />
                <select id="wdt-s5-msel" style="flex:1;min-width:210px;">${mapOpts(typeof cfg.stage5_map_id === 'number' ? cfg.stage5_map_id : 19)}</select>
                <input type="number" id="wdt-s5-mid" value="${typeof cfg.stage5_map_id === 'number' ? cfg.stage5_map_id : 19}" min="0" max="300" style="width:74px;" />
              </div>
            </div>
            <div class="field"><label>🚪 Khu mặc định chế độ Bang (-1 = tự gom trống)</label><input type="number" id="wdt-s5-zid" value="${typeof cfg.stage5_zone_id === 'number' ? cfg.stage5_zone_id : -1}" min="-1" max="99" /></div>
            <div class="field"><label>🔀 Dải khu Tách Lẻ (Từ K → Đến K)</label>
              <div style="display:flex;gap:6px;">
                <input type="number" id="wdt-s5-smin" value="${typeof cfg.stage5_solo_min_zone === 'number' ? cfg.stage5_solo_min_zone : 0}" min="0" max="99" style="width:50%;" />
                <input type="number" id="wdt-s5-smax" value="${typeof cfg.stage5_solo_max_zone === 'number' ? cfg.stage5_solo_max_zone : 25}" min="0" max="99" style="width:50%;" />
              </div>
            </div>
            <div class="field"><label>Mốc HP Gốc Trạm 5 (0 = theo Trạm 2)</label><input type="number" id="wdt-s5-hp" value="${cfg.stage5_target_hp || 0}" min="0" /></div>
            <div class="field"><label>Mốc KI Gốc Trạm 5 (0 = theo Trạm 2)</label><input type="number" id="wdt-s5-ki" value="${cfg.stage5_target_ki || 0}" min="0" /></div>
            <div class="field"><label>Giới hạn SĐ Gốc Trạm 5 (0 = theo Trạm 2)</label><input type="number" id="wdt-s5-sd" value="${cfg.stage5_target_sd || 0}" min="0" /></div>
          </div>
        </div>
      </div>

      <div id="wdt-pane-common" class="wdt-step-pane" style="display:${activeStep === 'common' ? 'flex' : 'none'};flex-direction:column;gap:10px;">
        <div class="card">
          <div class="card-title">✨ Chung Cho Các Chặng — Chiến Đấu · Cờ PK · TĐLT · Bùa · Đồ · Vứt Đồ · Chiêu Đánh</div>
          <div class="form-grid">
            <div class="field">
              <label>Chế độ Chiến Đấu</label>
              <select id="wdt-farmmode">
                <option value="sp_tdlt" ${cfg.farm_mode !== 'sp_normal' ? 'selected' : ''}>Dùng TĐLT (Hết ngọc tự đánh thường)</option>
                <option value="sp_normal" ${cfg.farm_mode === 'sp_normal' ? 'selected' : ''}>Đánh Thường Free 0 Ngọc</option>
              </select>
            </div>
            <div class="field">
              <label>🚩 Tự động Bật Cờ PK</label>
              <select id="wdt-flag">
                <option value="0" ${!cfg.auto_flag_type ? 'selected' : ''}>🏳 Tắt</option>
                <option value="8" ${(cfg.auto_flag_type === 8 || cfg.auto_flag_type === undefined) ? 'selected' : ''}>🏴 Cờ Đen (+10% TNSM)</option>
                <option value="1" ${cfg.auto_flag_type === 1 ? 'selected' : ''}>🟦 Cờ Xanh dương (+5%)</option>
                <option value="2" ${cfg.auto_flag_type === 2 ? 'selected' : ''}>🟥 Cờ Đỏ (+5%)</option>
                <option value="3" ${cfg.auto_flag_type === 3 ? 'selected' : ''}>🟪 Cờ Tím (+5%)</option>
                <option value="4" ${cfg.auto_flag_type === 4 ? 'selected' : ''}>🟨 Cờ Vàng (+5%)</option>
                <option value="5" ${cfg.auto_flag_type === 5 ? 'selected' : ''}>🟩 Cờ Xanh lá (+5%)</option>
                <option value="6" ${cfg.auto_flag_type === 6 ? 'selected' : ''}>🩷 Cờ Hồng (+5%)</option>
                <option value="7" ${cfg.auto_flag_type === 7 ? 'selected' : ''}>🟧 Cờ Cam (+5%)</option>
              </select>
            </div>
            <div class="field">
              <label class="check-row"><input type="checkbox" id="wdt-buytdlt" ${cfg.auto_buy_tdlt !== false ? 'checked' : ''} /> Tự mua &amp; dùng TĐLT</label>
              <select id="wdt-tdltid">
                <option value="521" ${(cfg.tdlt_item_id || 521) === 521 ? 'selected' : ''}>TĐLT 1 (521 — 1 ngọc)</option>
                <option value="1523" ${cfg.tdlt_item_id === 1523 ? 'selected' : ''}>TĐLT 2 (1523 — 9 ngọc)</option>
                <option value="1524" ${cfg.tdlt_item_id === 1524 ? 'selected' : ''}>TĐLT 3 (1524 — 22 ngọc)</option>
              </select>
            </div>
            <div class="field"><label>TĐLT tối thiểu (phút)</label><input type="number" id="wdt-tdltmin" value="${cfg.tdlt_min_minutes || 60}" min="0" /></div>
            <div class="field"><label>Giữ tối thiểu (Ngọc)</label><input type="number" id="wdt-mingem" value="${cfg.min_gem_keep || 0}" min="0" /></div>
            <div class="field"><label>Ăn đậu HP &lt; (%) / MP &lt; (%)</label>
              <div style="display:flex;gap:6px;">
                <input type="number" id="wdt-beanhp" value="${cfg.auto_bean_hp || 30}" min="0" max="95" style="width:50%;" />
                <input type="number" id="wdt-beanmp" value="${cfg.auto_bean_mp || 20}" min="0" max="95" style="width:50%;" />
              </div>
            </div>
            <div class="field" style="grid-column:span 2;"><label>Mốc SM mua đồ shop làng (K / M)</label><input type="text" id="wdt-sgmiles" value="${esc((cfg.auto_shop_gear_milestones || []).join(', '))}" placeholder="Vd: 1.5M, 3.2M, 5M" /></div>
          </div>

          <div style="margin-top:10px;padding:10px 12px;border-radius:8px;border:1px solid rgba(56,189,248,0.28);background:rgba(56,189,248,0.05);">
            <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;flex-wrap:wrap;margin-bottom:8px;">
              <label class="check-row" style="margin:0;">
                <input type="checkbox" id="wdt-sharedrop" ${shareDrop ? 'checked' : ''} />
                🔗 <b>Dùng chung Auto vứt đồ rác với Profile Tab 1</b> <span class="small-sub">(bỏ tích nếu muốn nhập riêng)</span>
              </label>
              <span id="wdt-sharedrop-badge">${formatSharedDropBadge(shareDrop, sharedSrc)}</span>
            </div>
            <div id="wdt-drop-wrap" class="form-grid" style="${shareDrop ? 'opacity:0.65;' : ''}">
              <div class="field" style="grid-column:span 2;">
                <label class="check-row" style="margin:0;"><input type="checkbox" id="wdt-autodrop" ${dispDropOn ? 'checked' : ''} ${shareDrop ? 'disabled' : ''} /> 🗑 <b>Auto vứt đồ rác theo ID ngay tại bãi</b></label>
              </div>
              <div class="field">
                <label>ID đồ rác cần vứt (ngăn cách phẩy)</label>
                <input type="text" id="wdt-dropids" value="${esc(dispDropIds.join(', '))}" placeholder="Vd: 18, 19, 20, 225, 441" ${shareDrop ? 'disabled' : ''} />
              </div>
              <div class="field">
                <label>⏱ Tốc độ vứt đồ (ms · 300–60000)</label>
                <input type="number" id="wdt-dropspd" value="${dispDropSpd}" min="300" max="60000" step="100" ${shareDrop ? 'disabled' : ''} />
              </div>
            </div>
          </div>

          <div class="check-grid" style="margin-top:8px;">
            <label class="check-row"><input type="checkbox" id="wdt-equip" ${cfg.auto_equip_gear !== false ? 'checked' : ''} /> 🥋 Tự mặc đồ mạnh &amp; ván bay ô 10</label>
            <label class="check-row"><input type="checkbox" id="wdt-sell" ${cfg.auto_sell_trash !== false ? 'checked' : ''} /> 💰 Tự bán rác</label>
            <label class="check-row"><input type="checkbox" id="wdt-store" ${cfg.auto_store_house !== false ? 'checked' : ''} /> 🏠 Tự cất đồ hiếm</label>
            <label class="check-row"><input type="checkbox" id="wdt-shopgear" ${cfg.auto_shop_gear_enabled ? 'checked' : ''} /> 🛒 Tự mua đồ shop làng</label>
            <label class="check-row"><input type="checkbox" id="wdt-buycharm" ${cfg.auto_buy_charm ? 'checked' : ''} /> 🔮 Tự mua Bùa Hạt Mít</label>
            <label class="check-row"><input type="checkbox" id="wdt-skill3" ${cfg.auto_skill3 !== false ? 'checked' : ''} /> ✨ Tự dùng Skill 3</label>
            <label class="check-row"><input type="checkbox" id="wdt-nmheal" ${cfg.nm_heal_team !== false ? 'checked' : ''} /> 💚 Namek buff đồng đội</label>
          </div>
          <div class="check-grid" style="margin-top:6px;">
            ${CHARM_LIST.map((c) => `<label class="check-row"><input type="checkbox" class="wdt-charm" value="${c.id}" ${charmSet.has(c.id) ? 'checked' : ''} /> ${c.name}</label>`).join('')}
          </div>
          <div class="field" style="margin-top:10px;">
            <label>👊 Chiêu đánh quái</label>
            <select id="wdt-skillmode">
              <option value="auto_all" ${(!cfg.attack_skill_mode || cfg.attack_skill_mode === 'auto_all') ? 'selected' : ''}>⚡ Tự động (Đấm + Chưởng + Liên Hoàn)</option>
              <option value="punch_only" ${cfg.attack_skill_mode === 'punch_only' ? 'selected' : ''}>👊 Chỉ Đấm cơ bản</option>
              <option value="melee_only" ${cfg.attack_skill_mode === 'melee_only' ? 'selected' : ''}>🥊 Đấm + Liên Hoàn</option>
              <option value="slots" ${cfg.attack_skill_mode === 'slots' ? 'selected' : ''}>🥋 Tùy chọn Combo 27 Skill bên dưới</option>
            </select>
            ${window.MX.SkillCatalog.renderPicker(cfg.attack_skill_ids && cfg.attack_skill_ids.length ? cfg.attack_skill_ids : [0, 2, 4, 17], 'wdt-skill-combo-box')}
          </div>
          <div class="small-sub" style="margin-top:8px;">
            📚 Muốn tự học kỹ năng tại Sư Phụ? Đã tách thành tool riêng tại tab <b>📚 Auto Học Skill</b> ở cuối menu trái (mặc định tắt, không lẫn vào Win DT).
          </div>
        </div>
      </div>
    `;

    bindEvents(box, cfg, sharedSrc);
  }

  function bindEvents(box, cfg, sharedSrc) {
    const stepper = document.getElementById('wdt-stepper');
    if (stepper) {
      stepper.addEventListener('click', (e) => {
        const pill = e.target.closest('.wdt-step-pill');
        if (!pill) return;
        activeStep = pill.dataset.step;
        stepper.querySelectorAll('.wdt-step-pill').forEach((p) => p.classList.toggle('active', p === pill));
        ['s1', 's3', 's4', 's5', 'common'].forEach((k) => {
          const pane = document.getElementById(`wdt-pane-${k}`);
          if (pane) pane.style.display = k === activeStep ? 'flex' : 'none';
        });
      });
    }

    window.MX.ClanFarmUI.bindEvents(document.getElementById('wdt-clan-farm-box'), {
      prefix: 'wdt',
      rowsGetter: () => ((window.MX.state && window.MX.state.windt && window.MX.state.windt.rows) || []),
      mapInputId: 'wdt-farmmap-id',
      zoneInputId: 'wdt-farmzone',
    });
    window.MX.SkillCatalog.bindPicker(document.getElementById('wdt-skill-combo-box'), () => {
      const sel = document.getElementById('wdt-skillmode');
      if (sel && sel.value !== 'slots') sel.value = 'slots';
    });

    bindMapPicker('wdt-farmmap-search', 'wdt-farmmap-sel', 'wdt-farmmap-id');
    bindMapPicker('wdt-s4-up25-search', 'wdt-s4-up25-sel', 'wdt-s4-up25-map');
    bindMapPicker('wdt-s5-msearch', 'wdt-s5-msel', 'wdt-s5-mid');

    const stageEl = document.getElementById('wdt-stage');
    if (stageEl) {
      stageEl.onchange = () => {
        const lvl = stageLevel(stageEl.value);
        document.querySelectorAll('#wdt-stepper .step-dot[data-req]').forEach((d) => {
          d.classList.toggle('on', lvl >= parseInt(d.dataset.req, 10));
        });
        const dhvtCard = document.getElementById('wdt-dhvt-card');
        const dhvtNote = document.getElementById('wdt-dhvt-active-note');
        if (dhvtCard) dhvtCard.style.borderColor = lvl >= 3 ? 'rgba(56,189,248,0.45)' : '';
        if (dhvtNote) dhvtNote.textContent = lvl >= 3 ? '✅ Đang kích hoạt khi acc đạt 15M SM (NV #20.1)' : 'ℹ️ Hoặc bấm chạy thẳng từ Trạm 3 · Auto ĐHVT';
        const s4Card = document.getElementById('wdt-s4-card');
        const s4Note = document.getElementById('wdt-s4-active-note');
        if (s4Card) s4Card.style.borderColor = lvl >= 4 ? 'rgba(52,211,153,0.5)' : '';
        if (s4Note) s4Note.textContent = lvl >= 4 ? '✅ Đang kích hoạt cho acc đã xong ĐHVT (NV #21)' : 'ℹ️ Hoặc bấm Đi DT thẳng từ Trạm 4 · Trung Úy DT';
      };
    }

    const advEnEl = document.getElementById('wdt-cfg-auto-advance');
    const advSelEl = document.getElementById('wdt-cfg-auto-advance-max');
    const advWrap = document.getElementById('wdt-cfg-adv-wrap');
    if (advEnEl && advSelEl && advWrap) {
      advEnEl.onchange = () => {
        const on = advEnEl.checked;
        advWrap.style.opacity = on ? '1' : '0.5';
        advSelEl.disabled = !on;
      };
    }

    const powEnEl = document.getElementById('wdt-tpow-en');
    const powInEl = document.getElementById('wdt-tpow');
    const powWrap = document.getElementById('wdt-tpow-wrap');
    if (powEnEl && powInEl && powWrap) {
      powEnEl.onchange = () => {
        const on = powEnEl.checked;
        powWrap.style.opacity = on ? '1' : '0.45';
        powInEl.disabled = !on;
        powWrap.querySelectorAll('.wdt-pow-preset').forEach((b) => { b.disabled = !on; });
        if (on && !(parseInt(powInEl.value, 10) > 0)) powInEl.value = '20000000';
      };
      powWrap.querySelectorAll('.wdt-pow-preset').forEach((b) => {
        b.onclick = () => { powInEl.value = b.dataset.v; };
      });
    }

    const customDrop = {
      on: Boolean(cfg.auto_drop_items),
      ids: (cfg.drop_item_ids || []).join(', '),
      spd: String(cfg.drop_speed_ms || 1000),
    };
    const shEl = document.getElementById('wdt-sharedrop');
    const drWrap = document.getElementById('wdt-drop-wrap');
    const drOn = document.getElementById('wdt-autodrop');
    const drIds = document.getElementById('wdt-dropids');
    const drSpd = document.getElementById('wdt-dropspd');
    const drBadge = document.getElementById('wdt-sharedrop-badge');
    if (shEl && drWrap && drOn && drIds && drSpd) {
      const saveDraft = () => {
        if (!shEl.checked) {
          customDrop.on = drOn.checked;
          customDrop.ids = drIds.value;
          customDrop.spd = drSpd.value;
        }
      };
      drOn.onchange = saveDraft;
      drIds.oninput = saveDraft;
      drSpd.oninput = saveDraft;
      shEl.onchange = () => {
        const sharedOn = shEl.checked;
        drWrap.style.opacity = sharedOn ? '0.65' : '1';
        drOn.disabled = sharedOn;
        drIds.disabled = sharedOn;
        drSpd.disabled = sharedOn;
        if (sharedOn) {
          drOn.checked = Boolean(sharedSrc.auto_drop_items);
          drIds.value = (sharedSrc.drop_item_ids || []).join(', ');
          drSpd.value = String(sharedSrc.drop_speed_ms || 1000);
        } else {
          drOn.checked = customDrop.on;
          drIds.value = customDrop.ids;
          drSpd.value = customDrop.spd;
        }
        if (drBadge) drBadge.innerHTML = formatSharedDropBadge(sharedOn, sharedSrc);
      };
    }

    document.getElementById('btn-wdt-save-cfg').onclick = async () => {
      const iVal = (id, def) => { const n = parseInt(document.getElementById(id)?.value, 10); return Number.isNaN(n) ? def : n; };
      const chk = (id) => Boolean(document.getElementById(id)?.checked);
      const val = (id, def = '') => document.getElementById(id)?.value || def;
      const charmIds = Array.from(box.querySelectorAll('.wdt-charm:checked')).map((el) => parseInt(el.value, 10));
      const dhvtTours = Array.from(box.querySelectorAll('.wdt-dhvt-tour:checked')).map((el) => parseInt(el.value, 10));
      const dhvtSup = Array.from(box.querySelectorAll('.wdt-dhvt-sup:checked')).map((el) => parseInt(el.value, 10));
      const skillIds = window.MX.SkillCatalog.readSelectedIds(document.getElementById('wdt-skill-combo-box'));
      const shareDropOn = chk('wdt-sharedrop');
      const effCustomSpd = Math.max(300, Math.min(60000, parseInt(shareDropOn ? customDrop.spd : val('wdt-dropspd', '1000'), 10) || 1000));
      const payload = {
        ...cfg,
        auto_start_fed: chk('wdt-autostart-fed'),
        auto_advance_stage: chk('wdt-cfg-auto-advance'),
        auto_advance_max_stage: val('wdt-cfg-auto-advance-max', 'nv21_trung_uy'),
        max_tabs: Math.max(1, Math.min(500, iVal('wdt-cfg-maxtabs', cfg.max_tabs || 10))),
        target_stage: val('wdt-stage', 'nv20_15m'),
        target_power_enabled: chk('wdt-tpow-en'),
        farm_mode: val('wdt-farmmode', 'sp_tdlt'),
        target_power: Math.max(0, iVal('wdt-tpow', 0)),
        on_milestone_done: val('wdt-miledone', 'stop_rotate'),
        auto_flag_type: Math.max(0, Math.min(8, iVal('wdt-flag', 8))),
        farm_map_id: iVal('wdt-farmmap-id', 37), farm_zone_id: iVal('wdt-farmzone', -1),
        group_farm_enabled: chk('wdt-groupfarm'), group_by_clan: document.getElementById('wdt-groupbyclan')?.checked !== false,
        clan_farm_spots: window.MX.ClanFarmUI.readSpots(document.getElementById('wdt-clan-farm-box')),
        group_quest_mode: val('wdt-gqm', 'quest_first'),
        auto_satellite: chk('wdt-autosat'), satellite_item_id: iVal('wdt-satid', 343),
        satellite_target_count: Math.max(1, Math.min(3, iVal('wdt-satcnt', 3))),
        auto_up_potential: chk('wdt-uppot'), potential_mode: val('wdt-potmode', 'custom'),
        target_hp: Math.max(0, iVal('wdt-thp', 10000)), target_ki: Math.max(0, iVal('wdt-tki', 1000)), target_sd: Math.max(0, iVal('wdt-tsd', 300)),
        auto_learn_skills: false,
        learn_skill_plan: [],
        stage2_use_stage1: true,
        auto_buy_tdlt: chk('wdt-buytdlt'), tdlt_item_id: iVal('wdt-tdltid', 521),
        tdlt_min_minutes: Math.max(0, iVal('wdt-tdltmin', 60)), min_gem_keep: Math.max(0, iVal('wdt-mingem', 0)),
        auto_bean_hp: Math.max(0, iVal('wdt-beanhp', 30)), auto_bean_mp: Math.max(0, iVal('wdt-beanmp', 20)),
        auto_equip_gear: chk('wdt-equip'), auto_sell_trash: chk('wdt-sell'), auto_store_house: chk('wdt-store'),
        share_drop_with_tab1: shareDropOn,
        auto_drop_items: shareDropOn ? customDrop.on : chk('wdt-autodrop'),
        drop_item_ids: parseIntList(shareDropOn ? customDrop.ids : val('wdt-dropids')),
        drop_speed_ms: effCustomSpd,
        auto_shop_gear_enabled: chk('wdt-shopgear'), auto_shop_gear_milestones: parsePowList(val('wdt-sgmiles')),
        auto_buy_charm: chk('wdt-buycharm'), charm_ids: charmIds,
        auto_skill3: chk('wdt-skill3'), nm_heal_team: chk('wdt-nmheal'),
        attack_skill_mode: val('wdt-skillmode', 'auto_all'),
        attack_skill_ids: skillIds.length > 0 ? skillIds : [0, 2, 4, 17],
        dhvt_tournament_types: dhvtTours.length > 0 ? dhvtTours : [2, 3, 4],
        dhvt_wait_mode: val('wdt-dhvt-wait', 'sleep'),
        dhvt_wake_before_min: Math.max(0, Math.min(15, iVal('wdt-dhvt-wake', 2))),
        dhvt_support_skills: dhvtSup,
        stage4_up25_map_id: iVal('wdt-s4-up25-map', -1),
        stage4_up25_zone_id: iVal('wdt-s4-up25-zone', -1),
        stage4_up25_hp: Math.max(0, iVal('wdt-s4-up25-hp', 0)),
        stage4_up25_ki: Math.max(0, iVal('wdt-s4-up25-ki', 0)),
        stage4_up25_sd: Math.max(0, iVal('wdt-s4-up25-sd', 0)),
        stage4_zone27: iVal('wdt-s4-zone27', -1),
        stage4_min_party: Math.max(2, Math.min(10, iVal('wdt-s4-minparty', 2))),
        stage4_wait_party_sec: Math.max(5, Math.min(120, iVal('wdt-s4-waitsec', 25))),
        stage4_allow_gems: chk('wdt-s4-gems'),
        stage5_mode: val('wdt-s5-mode', cfg.stage5_mode || 'clan'),
        stage5_map_id: Math.max(0, Math.min(300, iVal('wdt-s5-mid', cfg.stage5_map_id ?? 19))),
        stage5_zone_id: Math.max(-1, Math.min(99, iVal('wdt-s5-zid', cfg.stage5_zone_id ?? -1))),
        stage5_solo_min_zone: Math.max(0, Math.min(99, iVal('wdt-s5-smin', cfg.stage5_solo_min_zone ?? 0))),
        stage5_solo_max_zone: Math.max(0, Math.min(99, iVal('wdt-s5-smax', cfg.stage5_solo_max_zone ?? 25))),
        stage5_target_power: Math.max(0, iVal('wdt-s5-tpow', cfg.stage5_target_power || 0)),
        stage5_target_hp: Math.max(0, iVal('wdt-s5-hp', cfg.stage5_target_hp || 0)),
        stage5_target_ki: Math.max(0, iVal('wdt-s5-ki', cfg.stage5_target_ki || 0)),
        stage5_target_sd: Math.max(0, iVal('wdt-s5-sd', cfg.stage5_target_sd || 0)),
      };
      try {
        await window.MX.api.SaveWinDtConfig(payload);
        window.MX.toast('✅ Đã lưu & đồng bộ cài đặt Win DT theo từng chặng!', 'ok');
        await window.MX.refreshBootstrap();
      } catch (e) { window.MX.toast(String(e), 'err'); }
    };
  }

  return { render, setStep };
})();
