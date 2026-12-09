// Profile UI Card: Cấu hình Auto Nhiệm Vụ Thách Đấu (NV #16 — Thắng 10 người) với 3 mốc tùy chọn.
window.MX = window.MX || {};

window.MX.ChallengeUI = (() => {
  const esc = (s) => String(s == null ? '' : s)
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');

  function normalizeMode(raw) {
    const v = String(raw || '').trim().toLowerCase();
    if (v === 'custom_helper' || v === 'self_spar' || v === 'off') return v;
    return 'auto_guest_user';
  }

  function renderCard(p) {
    const mode = normalizeMode(p && p.challenge_quest_mode);
    const helpers = Array.isArray(p && p.challenge_helper_accounts)
      ? p.challenge_helper_accounts.join('\n')
      : '';
    const showHelpers = mode === 'custom_helper';
    return `
      <div style="margin-top:10px;padding-top:10px;border-top:1px dashed var(--border);">
        <div class="small-sub" style="margin-bottom:6px;color:var(--gold);">
          <b>🥊 Nhiệm Vụ Thách Đấu (NV #16 — Thắng 10 người)</b>
          <span style="color:var(--text-dim);font-weight:400;"> · Tự tắt ăn đậu &amp; đùi gà ở nhà trong lúc làm bia, xong NV tự bật ăn lại bình thường</span>
        </div>
        <div class="form-grid">
          <div class="field" style="grid-column:span 2;">
            <label>Cách xử lý khi dàn acc tới NV #16 (Thách đấu thắng 10 người)</label>
            <select id="p-challengemode">
              <option value="auto_guest_user" ${mode === 'auto_guest_user' ? 'selected' : ''}>🤖 Mốc 1: Tự tạo 1 acc User (-101) chạy ngầm làm bia ở Làng khu vắng, xong tự vứt (Khuyến nghị · 0 tốn đậu)</option>
              <option value="custom_helper" ${mode === 'custom_helper' ? 'selected' : ''}>👤 Mốc 2: Dùng acc phụ tự nhập làm bia (dự phòng nếu game fix tạo User)</option>
              <option value="self_spar" ${mode === 'self_spar' ? 'selected' : ''}>🥊 Mốc 3: Các acc trong dàn tự ghép cặp xoay tua đấm nhau ở Làng khu vắng</option>
              <option value="off" ${mode === 'off' ? 'selected' : ''}>⏸ Tắt tự làm NV Thách Đấu (giữ nguyên bãi up)</option>
            </select>
          </div>
          <div class="field" id="p-challenge-helper-wrap" style="grid-column:span 2;${showHelpers ? '' : 'display:none;'}">
            <label>Danh sách acc phụ làm bia (mỗi dòng 1 acc: <code>taikhoan|matkhau</code> hoặc <code>User...</code> không cần mật khẩu)</label>
            <textarea id="p-challenge-helpers" rows="3" placeholder="accbia01@gmail.com|matkhau123&#10;User12345678">${esc(helpers)}</textarea>
            <div class="small-sub" style="margin-top:4px;color:var(--text-dim);">
              Tool chỉ gọi 1 acc phụ chạy ngầm Rust (~50 KB RAM, 0 cửa sổ) đúng lúc có acc tới NV #16, không lưu đè danh sách Dàn Clone, làm xong tự tắt ngay.
            </div>
          </div>
        </div>
      </div>
    `;
  }

  function bindEvents() {
    const sel = document.getElementById('p-challengemode');
    const wrap = document.getElementById('p-challenge-helper-wrap');
    if (sel && wrap) {
      sel.onchange = () => {
        wrap.style.display = sel.value === 'custom_helper' ? '' : 'none';
      };
    }
  }

  function readValues() {
    const sel = document.getElementById('p-challengemode');
    const ta = document.getElementById('p-challenge-helpers');
    const mode = normalizeMode(sel ? sel.value : 'auto_guest_user');
    const helpers = ta
      ? ta.value
          .split(/\r?\n/)
          .map((s) => s.trim())
          .filter((s) => s.length > 0)
      : [];
    return {
      challenge_quest_mode: mode,
      challenge_helper_accounts: helpers,
    };
  }

  return { renderCard, bindEvents, readValues, normalizeMode };
})();
