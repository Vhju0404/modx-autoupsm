// Dedicated Config Pane for Trạm 5 · Up Tự Do (Tự nhận Trạm 4 · Cộng chỉ số riêng · Mua Bùa riêng & Nhớ hạn · Vứt rác riêng · Hết thể lực tự Off)
window.MX = window.MX || {};

window.MX.WinDtS5CfgUI = (function () {
  const CHARM_LIST = [
    { id: 213, name: 'Trí Tuệ' }, { id: 214, name: 'Mạnh Mẽ' }, { id: 215, name: 'Da Trâu' },
    { id: 216, name: 'Oai Hùng' }, { id: 217, name: 'Bất Tử' }, { id: 218, name: 'Dẻo Dai' },
    { id: 219, name: 'Thu Hút' }, { id: 671, name: 'Trí Tuệ x3' }, { id: 672, name: 'Trí Tuệ x4' },
  ];

  function renderPane(cfg, activeStep, mapOpts) {
    const esc = window.MX.esc;
    const s5PotMode = cfg.stage5_potential_mode || 'custom';
    const s5CharmCommon = Boolean(cfg.stage5_charm_use_common);
    const s5CharmDur = cfg.stage5_charm_duration || '1h';
    const s5CharmSet = new Set(cfg.stage5_charm_ids || []);
    const s5DropCommon = cfg.stage5_drop_use_common !== false;
    const s5DropIds = Array.isArray(cfg.stage5_drop_item_ids) ? cfg.stage5_drop_item_ids : [];
    const s5DropSpd = cfg.stage5_drop_speed_ms || 1000;
    const s5AcceptS4 = Boolean(cfg.stage5_auto_accept_from_s4);
    const s5StartFed = Boolean(cfg.stage5_auto_start_fed);

    return `
      <div id="wdt-pane-s5" class="wdt-step-pane" style="display:${activeStep === 's5' ? 'flex' : 'none'};flex-direction:column;gap:10px;">
        <div class="card">
          <div class="card-title">
            <span>⚡ Trạm 5 · Up Tự Do — Bãi Mặc Định · Nhận Acc Trạm 4 · Tự Off Hết Thể Lực</span>
            <span class="small-sub">Tắt cứng NV / ĐHVT / Doanh Trại · độc lập 100%</span>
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
          </div>
          <div class="check-grid" style="margin-top:10px;padding-top:8px;border-top:1px dashed var(--border);">
            <label class="check-row"><input type="checkbox" id="wdt-s5-accept-s4" ${s5AcceptS4 ? 'checked' : ''} /> 📥 <b>Tự động nhận nick xong từ Trạm 4 (NV #21.3 / #22) đẩy sang Trạm 5</b> <span class="small-sub">(bỏ tích nếu chỉ tự nhập acc riêng vào Trạm 5)</span></label>
            <label class="check-row"><input type="checkbox" id="wdt-s5-start-fed" ${s5StartFed ? 'checked' : ''} ${s5AcceptS4 ? '' : 'disabled'} /> ▶ <b>Tự động chạy Ẩn ngay</b> khi acc từ Trạm 4 vừa chuyển sang Trạm 5</label>
            <label class="check-row"><input type="checkbox" id="wdt-s5-zero-stam" ${cfg.stage5_stop_on_zero_stamina ? 'checked' : ''} /> 🔋 <b>Nếu hết thể lực (0/max) thì tự động Off (offline)</b> — không lặp chạy về nhà, hiện rõ trạng thái Hết thể lực</label>
          </div>
        </div>

        <div class="card">
          <div class="card-title">
            <span>💪 Cộng Chỉ Số Riêng Cho Trạm 5 (HP · KI · SĐ)</span>
            <span class="small-sub">Tách riêng hoàn toàn khỏi Trạm 2–4</span>
          </div>
          <div class="form-grid">
            <div class="field" style="grid-column:span 2;">
              <label class="check-row" style="margin:0;"><input type="checkbox" id="wdt-s5-uppot" ${cfg.stage5_auto_up_potential !== false ? 'checked' : ''} /> <b>Bật tự cộng tiềm năng riêng cho Trạm 5</b></label>
            </div>
            <div class="field" style="grid-column:span 2;">
              <label>Chiến lược cộng chỉ số Trạm 5</label>
              <select id="wdt-s5-potmode">
                <option value="custom" ${s5PotMode === 'custom' ? 'selected' : ''}>⚖️ Cân bằng tới đúng mốc HP / KI / SĐ bên dưới</option>
                <option value="sd_first" ${s5PotMode === 'sd_first' ? 'selected' : ''}>⚔️ Ưu tiên SĐ trước → HP → KI</option>
                <option value="hp_first" ${s5PotMode === 'hp_first' ? 'selected' : ''}>❤️ Ưu tiên HP trước → KI → SĐ</option>
                <option value="ki_first" ${s5PotMode === 'ki_first' ? 'selected' : ''}>💙 Ưu tiên KI trước → HP → SĐ</option>
                <option value="default_400_sd" ${s5PotMode === 'default_400_sd' ? 'selected' : ''}>🎯 HP 400 · KI 400 · còn lại dồn SĐ</option>
              </select>
            </div>
            <div class="field"><label>Mốc HP Gốc Trạm 5 (0 = không nâng nếu có nhập KI/SĐ)</label><input type="number" id="wdt-s5-hp" value="${cfg.stage5_target_hp || 0}" min="0" /></div>
            <div class="field"><label>Mốc KI Gốc Trạm 5 (0 = không nâng nếu có nhập HP/SĐ)</label><input type="number" id="wdt-s5-ki" value="${cfg.stage5_target_ki || 0}" min="0" /></div>
            <div class="field"><label>Giới hạn SĐ Gốc Trạm 5 (0 = không nâng / vô hạn với SĐ trước)</label><input type="number" id="wdt-s5-sd" value="${cfg.stage5_target_sd || 0}" min="0" /></div>
            <div class="field" style="display:flex;align-items:flex-end;">
              <div class="small-sub text-dim">Mẹo: Để cả 3 ô = <code>0</code> thì kế thừa chỉ số Trạm 2; điền riêng (vd <code>HP=0, KI=0, SĐ=5000</code>) sẽ chỉ cộng đúng chỉ số bạn đặt.</div>
            </div>
          </div>
        </div>

        <div class="card">
          <div class="card-title">
            <span>🔮 Tự Mua Bùa Bà Hạt Mít Riêng Cho Trạm 5 (Giống Trạm 1)</span>
            <span class="badge b-done" style="font-size:11px;">✓ Tự nhớ hạn bùa xuống đĩa · bật lại không chạy đi check</span>
          </div>
          <label class="check-row" style="margin-bottom:8px;">
            <input type="checkbox" id="wdt-s5-charm-common" ${s5CharmCommon ? 'checked' : ''} />
            🔗 Dùng chung cài đặt Bùa từ mục <b>Chung</b> (bỏ tích để chỉnh riêng ngay tại Trạm 5)
          </label>
          <div id="wdt-s5-charm-wrap" style="${s5CharmCommon ? 'opacity:0.5;pointer-events:none;' : ''}">
            <div class="form-grid">
              <div class="field" style="grid-column:span 2;">
                <label class="check-row" style="margin:0;"><input type="checkbox" id="wdt-s5-buycharm" ${cfg.stage5_auto_buy_charm ? 'checked' : ''} /> <b>Bật Tự mua Bùa Bà Hạt Mít cho Trạm 5</b> (hỗ trợ Ngọc Xanh &amp; Hồng Ngọc · luôn tiện tay nhận Bùa 1h miễn phí)</label>
              </div>
              <div class="field">
                <label>Thời hạn mua Bùa</label>
                <select id="wdt-s5-charmdur">
                  <option value="1h" ${s5CharmDur === '1h' ? 'selected' : ''}>1 Giờ</option>
                  <option value="8h" ${s5CharmDur === '8h' ? 'selected' : ''}>8 Giờ</option>
                  <option value="1m" ${s5CharmDur === '1m' ? 'selected' : ''}>1 Tháng</option>
                </select>
              </div>
              <div class="field">
                <label>Giữ lại tối thiểu (Ngọc)</label>
                <input type="number" id="wdt-s5-mingem" value="${cfg.stage5_min_gem_keep || 0}" min="0" />
              </div>
            </div>
            <div class="check-grid" style="margin-top:8px;">
              ${CHARM_LIST.map((c) => `<label class="check-row"><input type="checkbox" class="wdt-s5-charm" value="${c.id}" ${s5CharmSet.has(c.id) ? 'checked' : ''} /> ${c.name}</label>`).join('')}
            </div>
            <div class="small-sub" style="margin-top:6px;color:var(--green);">
              ✅ Sau khi mua hoặc đọc hạn bùa từ shop, hạn bùa được lưu bền vào <code>data/windt_accounts.json</code> và nạp ngay 0ms khi khởi động lại — chỉ chạy ra Bà Hạt Mít khi bùa còn ≤ 3 phút!
            </div>
          </div>
        </div>

        <div class="card">
          <div class="card-title">
            <span>🗑 Auto Vứt Rác Theo ID Riêng Cho Trạm 5</span>
            <span class="small-sub">Tự động xác nhận 2 bước · bảo vệ đồ SKH &amp; ≥ 3 sao</span>
          </div>
          <label class="check-row" style="margin-bottom:8px;">
            <input type="checkbox" id="wdt-s5-drop-common" ${s5DropCommon ? 'checked' : ''} />
            🔗 Dùng chung danh sách vứt rác với mục <b>Chung / Tab 1</b> (bỏ tích để nhập ID rác riêng cho Trạm 5)
          </label>
          <div id="wdt-s5-drop-wrap" class="form-grid" style="${s5DropCommon ? 'opacity:0.5;pointer-events:none;' : ''}">
            <div class="field" style="grid-column:span 2;">
              <label class="check-row" style="margin:0;"><input type="checkbox" id="wdt-s5-autodrop" ${cfg.stage5_auto_drop_items ? 'checked' : ''} /> <b>Bật Auto vứt đồ rác theo ID ngay tại bãi (Trạm 5)</b></label>
              <label class="check-row" style="margin:6px 0 0;"><input type="checkbox" id="wdt-s5-drop-timed-ct" ${cfg.stage5_auto_drop_timed_disguise ? 'checked' : ''} /> 🎭 <b>Tự vứt Cải trang có HSD (chỉ giữ Cải trang Vĩnh Viễn &amp; Cải trang đang tích mặc)</b></label>
            </div>
            <div class="field">
              <label>Danh sách ID đồ rác cần vứt ${window.MX.AccessoryPanel ? window.MX.AccessoryPanel.renderPresetDropBtn('wdt-s5-dropids') : ''}</label>
              <input type="text" id="wdt-s5-dropids" value="${esc(s5DropIds.join(', '))}" placeholder="Vd: 18, 19, 20, 225, 226, 1755" />
            </div>
            <div class="field">
              <label>⏱ Tốc độ vứt đồ (ms · 300–60000)</label>
              <input type="number" id="wdt-s5-dropspd" value="${s5DropSpd}" min="300" max="60000" step="100" />
            </div>
          </div>
        </div>
        ${window.MX.AccessoryPanel ? window.MX.AccessoryPanel.renderHostHtml('s5') : ''}
      </div>
    `;
  }

  function bindPane(box, _cfg, bindMapPicker) {
    bindMapPicker('wdt-s5-msearch', 'wdt-s5-msel', 'wdt-s5-mid');

    const accS4 = document.getElementById('wdt-s5-accept-s4');
    const startFed = document.getElementById('wdt-s5-start-fed');
    if (accS4 && startFed) {
      accS4.onchange = () => { startFed.disabled = !accS4.checked; if (!accS4.checked) startFed.checked = false; };
    }
    const charmCommon = document.getElementById('wdt-s5-charm-common');
    const charmWrap = document.getElementById('wdt-s5-charm-wrap');
    if (charmCommon && charmWrap) {
      charmCommon.onchange = () => {
        const off = charmCommon.checked;
        charmWrap.style.opacity = off ? '0.5' : '1';
        charmWrap.style.pointerEvents = off ? 'none' : '';
      };
    }
    const dropCommon = document.getElementById('wdt-s5-drop-common');
    const dropWrap = document.getElementById('wdt-s5-drop-wrap');
    if (dropCommon && dropWrap) {
      dropCommon.onchange = () => {
        const off = dropCommon.checked;
        dropWrap.style.opacity = off ? '0.5' : '1';
        dropWrap.style.pointerEvents = off ? 'none' : '';
      };
    }
  }

  function readPayload(box, cfg, parseIntList) {
    const iVal = (id, def) => { const n = parseInt(document.getElementById(id)?.value, 10); return Number.isNaN(n) ? def : n; };
    const chk = (id) => Boolean(document.getElementById(id)?.checked);
    const val = (id, def = '') => document.getElementById(id)?.value || def;
    const s5CharmIds = Array.from(box.querySelectorAll('.wdt-s5-charm:checked')).map((el) => parseInt(el.value, 10));
    return {
      stage5_mode: val('wdt-s5-mode', cfg.stage5_mode || 'clan'),
      stage5_map_id: Math.max(0, Math.min(300, iVal('wdt-s5-mid', cfg.stage5_map_id ?? 19))),
      stage5_zone_id: Math.max(-1, Math.min(99, iVal('wdt-s5-zid', cfg.stage5_zone_id ?? -1))),
      stage5_solo_min_zone: Math.max(0, Math.min(99, iVal('wdt-s5-smin', cfg.stage5_solo_min_zone ?? 0))),
      stage5_solo_max_zone: Math.max(0, Math.min(99, iVal('wdt-s5-smax', cfg.stage5_solo_max_zone ?? 25))),
      stage5_target_power: Math.max(0, iVal('wdt-s5-tpow', cfg.stage5_target_power || 0)),
      stage5_auto_accept_from_s4: chk('wdt-s5-accept-s4'),
      stage5_auto_start_fed: chk('wdt-s5-accept-s4') && chk('wdt-s5-start-fed'),
      stage5_stop_on_zero_stamina: chk('wdt-s5-zero-stam'),
      stage5_auto_up_potential: chk('wdt-s5-uppot'),
      stage5_potential_mode: val('wdt-s5-potmode', 'custom'),
      stage5_target_hp: Math.max(0, iVal('wdt-s5-hp', cfg.stage5_target_hp || 0)),
      stage5_target_ki: Math.max(0, iVal('wdt-s5-ki', cfg.stage5_target_ki || 0)),
      stage5_target_sd: Math.max(0, iVal('wdt-s5-sd', cfg.stage5_target_sd || 0)),
      stage5_charm_use_common: chk('wdt-s5-charm-common'),
      stage5_auto_buy_charm: chk('wdt-s5-buycharm'),
      stage5_charm_duration: val('wdt-s5-charmdur', '1h'),
      stage5_charm_ids: s5CharmIds,
      stage5_min_gem_keep: Math.max(0, iVal('wdt-s5-mingem', 0)),
      stage5_drop_use_common: chk('wdt-s5-drop-common'),
      stage5_auto_drop_items: chk('wdt-s5-autodrop'),
      stage5_auto_drop_timed_disguise: chk('wdt-s5-drop-timed-ct'),
      stage5_drop_item_ids: parseIntList(val('wdt-s5-dropids')),
      stage5_drop_speed_ms: Math.max(300, Math.min(60000, iVal('wdt-s5-dropspd', 1000))),
    };
  }

  return { renderPane, bindPane, readPayload };
})();
