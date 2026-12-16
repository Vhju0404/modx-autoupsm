// Tab 3: Bảng Thống Kê Tiến Độ 3 Mốc Toàn Dàn Clone
window.MX = window.MX || {};

window.MX.LootTab = (function () {
  function renderCodeDigits(code) {
    return String(code || '0-0-0-0-0');
  }

  function render() {
    const root = document.getElementById('tab-loot');
    const st = window.MX.state;
    const rows = (st.rows || []).filter((r) => {
      const role = r.account?.account_role || '';
      return role !== 'clan_leader' && role !== 'gold_mule';
    });
    const sum = st.summary || {};
    const esc = window.MX.esc;
    const priv = window.MX.privacy;

    const sortedRows = [...rows].sort((a, b) => {
      const pa = Math.max(Number(a.runtime?.power || 0), Number(a.account?.reached_power || 0));
      const pb = Math.max(Number(b.runtime?.power || 0), Number(b.account?.reached_power || 0));
      return pb - pa;
    });

    root.innerHTML = `
      <div class="milestone-cards">
        <div class="milestone-card">
          <h4>🥇 Mốc 1: Đến Nhiệm Vụ Thần Mèo</h4>
          <div style="font-size:22px;font-weight:800;" class="text-gold">${sum.moc1_count || 0} acc</div>
          <div class="small-sub">Đã hoàn thành chuỗi tân thủ tới Nhiệm vụ Thần Mèo Karin</div>
        </div>
        <div class="milestone-card">
          <h4>🥈 Mốc 2: Đến Nhiệm Vụ Vào 1 Bang Hội</h4>
          <div style="font-size:22px;font-weight:800;" class="text-sky">${sum.moc2_count || 0} acc</div>
          <div class="small-sub">Đã xong Thần Mèo, Tàu 77 &amp; giao truyện → tới NV Vào 1 bang hội</div>
        </div>
        <div class="milestone-card">
          <h4>🥉 Mốc 3: Train Quái Đạt ≥ 1.500.000 SM</h4>
          <div style="font-size:22px;font-weight:800;" class="text-emerald">${sum.moc3_count || 0} acc</div>
          <div class="small-sub">Acc clone hoàn chỉnh ≥ 1tr5 SM · Tiến độ TB toàn dàn: <b>${sum.avg_progress_pct || 0}%</b></div>
        </div>
      </div>

      <div class="card">
        <div class="card-title">
          <span>📈 Bảng Xếp Hạng Sức Mạnh &amp; Nhiệm Vụ Toàn Dàn Clone (${sortedRows.length} acc)</span>
          <span class="badge b-tag">Tốc độ toàn dàn: +${window.MX.fmtPower ? window.MX.fmtPower(sum.total_power_rate || 0) : (sum.total_power_rate || 0)} SM/phút</span>
        </div>
        <div class="table-wrap" style="max-height:480px;">
          <table class="data-table">
            <thead>
              <tr>
                <th>Hạng</th>
                <th>Tài khoản / Nhân vật</th>
                <th>Server</th>
                <th>Sức Mạnh</th>
                <th>Nhiệm Vụ</th>
                <th>Mốc Đạt</th>
              </tr>
            </thead>
            <tbody>
              ${sortedRows.length === 0
                ? `<tr><td colspan="6" style="text-align:center;padding:24px;color:var(--text-dim);">Chưa có tài khoản nào trong danh sách.</td></tr>`
                : sortedRows.map((r, i) => {
                    const a = r.account;
                    const rt = r.runtime;
                    const pow = Math.max(Number(rt.power || 0), Number(a.reached_power || 0));
                    const tid = Math.max(Number(rt.task_id || 0), Number(a.reached_task || 0));
                    const titleLow = String(rt.task_title || '').toLowerCase();
                    const isClan = tid >= 12 || rt.has_clan || titleLow.includes('bang hội') || titleLow.includes('bang hoi') || titleLow.includes('vào 1 bang') || titleLow.includes('clan') || titleLow.includes('klan') || titleLow.includes('guild');
                    let tierBadge = `<span class="badge b-idle">Đang cày</span>`;
                    if (tid >= 17 || pow >= 1500000) tierBadge = `<span class="badge b-done">🥉 Mốc 3 (≥1.5M)</span>`;
                    else if (isClan) tierBadge = `<span class="badge b-quest">🥈 Mốc 2 (Vào Bang)</span>`;
                    else if (tid >= 10) tierBadge = `<span class="badge b-sell">🥇 Mốc 1 (NV Thần Mèo)</span>`;
                    return `
                      <tr>
                        <td class="text-dim">#${i + 1}</td>
                        <td><b>${esc(priv.maskUser(a.username, a.id))}</b> ${rt.char_name ? `<span class="text-dim">(${esc(priv.maskChar(rt.char_name))})</span>` : ''}</td>
                        <td>${esc(r.server_name || a.server_id)}</td>
                        <td><b class="text-gold">${pow.toLocaleString('vi-VN')}</b></td>
                        <td>${esc(priv.maskText(rt.task_title || (tid > 0 ? 'NV #' + tid : '—')))}</td>
                        <td>${tierBadge}</td>
                      </tr>
                    `;
                  }).join('')}
            </tbody>
          </table>
        </div>
      </div>
    `;
  }

  return { render, renderCodeDigits };
})();
