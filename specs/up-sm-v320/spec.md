# Spec: MOD X Auto Up Sức Mạnh v3.2.0-beta

> Repo: `modx-autoupsm`
> Clean-room 100% Pure Rust (`qltk-rs` + `swarm-rs` + `client-rs` + vanilla JS Chrome 109 / Win2012R2).
> Hard boundary: NEVER mutate live `data/` during tests; all verification runs use `-data-dir %TEMP%\...`.

## 1. Strict 3-Zone Data Isolation (Shared: Servers, Proxies, Vault)

| Zone | UI Tab | Storage Files | Lifecycle / Stop Gate |
|---|---|---|---|
| **Zone 1** | `Dàn Clone` + `Profile Theo Mốc` | `data/accounts.json`, `data/profiles.json` | Fixed 3-stage potential (`stage3_auto`); stops & marks `DONE` upon **NV #16** complete (`task_id >= 17`); auto-feeds completed acc (`user@sv` deduped) into Zone 3 (`data/windt_accounts.json`). |
| **Zone 2** | `Tự Tham Gia Bang` (replaces `Dây Chuyền Bang`) | `data/clan_join_leaders.json`, `data/clan_join_members.json`, `data/clan_join_config.json` | Standalone mini-tool: Leaders with per-clan `quota` (`joined + inflight <= min(quota, max_member - curr_member)`), Members with optional `☑ Rời bang cũ` (`cmd = -55`), auto-close Leader on DONE & Member on joined. |
| **Zone 3** | `🏆 Setup Tới Win DT` (new bottom sidebar tab) | `data/windt_accounts.json`, `data/windt_config.json` | Banner: *Chỉ áp dụng cho acc đã xong NV #16 (Thách Đấu 10 người)*. Rejects/warns `task_id < 17`. Holds full **Potential Strategy** + **Skill Learn** + isolated **Clan Farm Map/Zone** + **Group Quest Mode**. Default (no setup): farm to `HP 10,000 / KI 1,000 / SĐ 300` → finish **NV #17** (Tambourine `M6` · Drum `M10` · Akkuman `M19` → Master) → `task_id >= 18` DONE (or optional `target_power`). |

## 2. Ground-Truth TeaMobi v250 Contracts & Callees
- **Guest `User` Login (SSOT parser matching `mod pc` v2.0.2-beta):** `User||sv`, `User|sv`, `User|sv|`, `User`, or blank password on add/edit → `is_guest_user = true` (`login_with_type(..., 1)`). Applies to ALL 3 zones.
- **Leave Clan (`Service.cs` / `Panel.cs:3525-3545`):** `cmd = -55` (0-byte payload). Solo Clan Leader (`role == 0 && curr_member <= 1`) cannot leave → fail-fast `LỖI (Chủ bang 1 mình không rời được)`. Already in target clan (`clan_id == target_clan_id`) → `ĐÃ VÀO`, never leave.
- **Mount / Hoverboard Slot 10 (`Item.cs:384`, `Panel.cs:8018, 9370, 9380`):**
  - Check `st.body` for `item_type == 23 || item_type == 24` (slot 9 / 10th UI slot).
  - If missing and bag has matching gender & `str_require <= st.power`: `item_type == 23` → `tx::get_item(4, ui_idx)`; `item_type == 24` → `tx::use_item(0, 1, ui_idx, -1)`.
  - Protect `item_type 23 | 24` from auto-drop & auto-sell.
- **Auto-Drop 2-Step Confirmation (`Panel.cs:9418`):** Handle BOTH `act != 0` (`useItem(2, wh, idx, -1)`) AND `act == 0` (`useItem(3, wh, idx, -1)`). Execute pending confirm high-priority at top of `fsm.tick()` before nav/combat early returns; blacklist un-droppable slot fingerprint after timeout/reject.
- **Spaceship Skip (`Service.transportNow`, `auto-up-sm-pro`):** RX `cmd = -105` sets `transport_pending = true`; TX `cmd = -105` (empty payload, 0 gems) skips travel cutscene immediately.
- **Smooth TĐLT Next-Map (`auto-up-sm-pro/world/nav_move.rs`):** When TĐLT active (`can_auto_play` or buff icon `4387`) & `reset_point_count < 2`, use single-hop `fast_nav_move_to` to portal + `MAP_LOAD_SETTLE_MS = 300`; fallback to step-walk on `RESET_POINT`.
- **AIMD Server Combat Pacing (`auto-up-sm-pro/bot/tuner.rs`):** `INITIAL_EXTRA_MARGIN_MS = 64`, solo miss `+8ms`, crowded `>=2` / `>=2/8` `+8ms`, cap `140ms`, tighten `(8->5, 14->3, 24->2)`, 64-shot ring. **Invariant:** ZERO OverkillGuard / NEVER switch off alive `1 HP` mob before server confirms death.
- **Smart Village Shop (`shop_gear.rs` + `shop_gear_cache.rs`):** Inspect equipped `st.body[0..5]` + `st.bag` against `[eff_min..eff_max]` first; cache real gold prices per `(gender, slot_type, str_require)` from `cmd = -44` (`data/shop_gear_cache.json`); skip village trips when `spendable_xu < min_needed_price` (unless bag full of sellable trash).
- **Shop Gem Currency Parity (`auto-up-sm-pro/bot/shop_bag.rs`):** `resolve_shop_buy_type` picks `buyType = 3` (Hồng Ngọc) when `is_buy_spec || buy_spec > 0` instead of hardcoding `1` (Ngọc Xanh) for TĐLT/Charm.
- **3-Stage Potential Ramp (Zone 1 `stage3_auto`):**
  - `NV #0..12`: `HP -> 200`, keep KI untouched, dump rest into `SĐ`.
  - `NV #13..14`: `HP -> 1,000`, `KI -> 400`, `SĐ -> 300`.
  - `NV #15+`: `HP -> 10,000`, `KI -> 1,000`, `SĐ -> 300` (group farm hold before Bulon; individual vs wait-all per user setting).

## 3. UI & Visual Contracts
- **`client-rs` + `nro-game` Grid Mode (default):** `EcoMode::Grid` (`set_grid_map(true)`), skips `BgItem` trees/props, `BackgroudEffect` snow/rain, sunbeams, and `Char` power auras (`paintAuraBehind`/`Front`/`2`) while keeping chars, mobs, NPCs, ground items, menus, and HUD crisp.
- **PK Flag Visibility:** Replay `cmd = -103` (`type=2` flag images + `type=1` `cFlag`) in `SessionRelayCache`; sync `cFlag` in `RelaySyncFrame` + draw fallback colored/black flag indicator above character head if sprite not yet cached; show `🏴 CĐ` / `🚩 C#1..7` badge in QLTK tables.
- **Online-Only Clan List (`📡 Lấy Bang đang chạy`):** Filter `r.runtime.running && r.runtime.connected`, prune 0-online clans (preserve `#1/#2` manual tags and existing Map/Zone for online clans), display online count badge.
- **Removed Dead UI:** `Up Đệ Tử`, `Map Riêng (Vé 1825)`, duplicate milestone selector, `Kẹp Acc Nhả Vàng` option, `Danh sách Tên Bang` hidden when `auto_create_*`, 6 dead bottom checkboxes, `TimeScale/cspeed/Nho tím`, `Map Up sau NV#16` on Tab 1, 2 old SKH Telegram checkboxes, old Tab 2 pipeline (`Tự Sinh User`, `List Tên Bang CĐ2`, `Acc Nhả Vàng`). Excluded per user: SMS OTP, Bò Mộng gem changes.

## 4. 3-Tier Convergence Criteria
1. **Tier 1 (Unit/DST/Static):** `cargo +1.77.2 test --workspace` all PASS (covering all 12 new invariants + regression tests), `node --check frontend/js/*.js` EXIT=0, `checksize.exe .` 0 FAIL.
2. **Tier 2 (Build & Win2012R2 ABI):** `cmd /c build.bat` PASS, all 3 EXEs (`ModX_HTeam_AutoUpSM.exe`, `game\nro-swarm.exe`, `game\nro-client.exe`) pure `msvcrt.dll` (0 UCRT, 0 `ProcessPrng`, 0 `WaitOnAddress`, `DevPath=False`), `nro-client.exe --selftest` & `--smoke-window-ms 400` PASS.
3. **Tier 3 (Live UI + Live TeaMobi in `-data-dir %TEMP%`):** Browser audit on 3 viewports (`1920×1080`, `1360×840`, `980×720`) across all tabs (0 console errors, 0px overflow/shift, full 3-zone CRUD isolation), live TeaMobi login + visible Grid Map screenshot (no trees/snow/aura + PK flag) + clean release ZIP (`BAD_ENTRIES=0`, repo `data/` untouched).
