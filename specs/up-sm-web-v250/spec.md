# Spec: Auto Up SM Web v2.0 (Clean-Room `.NET 10` NRO v250 Migration)

## 1. Provenance & Clean-Room Guarantee
- **Client Engine:** 100% clean-room `.NET 10` zero-Unity `nro-client-v250-base` (`client/src/`, output `game/NroClient250.exe`).
- **Clean Architecture:** Zero Unity runtime, zero third-party community mod skeletons; 100% self-authored engine host, router, proxy, and IPC layers.
- **Preserved 100%:** H TEAM Go Web QLTK (`main.go`, `app.go`, `internal/`, `frontend/`), Telegram/Proxy/Captcha/Loot/Store pipelines, and H TEAM's 3-milestone Up SM & Quest business logic re-implemented clean-room as `Mod.UpSm` plugin suite on `ModKit` + `Mod.Core`.

## 2. Control Plane & IPC Contract
- **Launch:** `game\NroClient250.exe --size {W}x{H} --stdin-launch` (zero credentials on OS command line; `cmd.Stdin` receives single-line JSON with `accountId`, `username`, `password`, `customHost`, `customPort`, `proxy`, `ipcPort`, `hidden`, `ecoMode`, `maskCred`, `windowTitle`, `extra.profileFile`, `extra.upsmProtocol="1"`, `extra.mapId`, `extra.zoneMode`, `extra.zoneId`, `extra.gender`, `extra.cx`, `extra.cy`).
- **Window Class:** `NroClient250_HostClass` (replaces `UnityWndClass`).
- **IPC Wire Protocol (`127.0.0.1:{SocketPort}` NDJSON — 1:1 with `internal/protocol/hub.go`):**
  - Outbound (`UpSmBridge` -> Go Hub): `hello` (with FNV-1a 64-bit `sig` matching `store.ComputeSessionSig`), `telemetry` (full `TelemetryPayload` + bag/box `Loot[]`), `event` (`milestone_done`, `create_char`, `quest_info`, `kyc_reopen`, `data_sync_reopen`, `server_maintenance`, `fatal_error`, `skh_drop`, `box_full`, `stuck`, `login_status`, `login_heartbeat`), `captcha` (`request_id`, `image_b64`, `hint`).
  - Inbound (Go Hub -> `UpSmBridge` -> Main Thread `FrameQueue`): `session_sync`, `profile_update`, `account_update`, `pause`, `resume`, `set_black_screen`, `set_privacy`, `resize_window`, `switch_zone`, `force_sell`, `force_store`, `force_giftcode`, `reset_milestone`, `trim_memory`, `captcha_answer` (fed to tick-paced `CaptchaSender`), `exit`.

## 3. Hierarchical FSM & Lease Arbitration
- `LeaseTier.Critical (0)`: `SessionGuard` (login/relog/backoff) & `UpSmCreateChar` (`CreateCharScr` + `RegisterScreen` 18+ KYC).
- `LeaseTier.Survival (20)`: `SurvivalGuard` (revive/bean) & `UpSmSurvival` (zero-gem suicide/home chicken-leg `[74]` + silent `magicTree(1)` + box bean withdraw + wild boss dodge/5-min zone blacklist).
- `LeaseTier.Navigation (50)`: `MapRouter` (atomic portal/drop + `setChangingMapByRouter` + full clean-room `MapGraph`).
- `LeaseTier.Task (80)`: `UpSmPlugin` -> Milestone check (`moc_1_karin` / `moc_2_clan` / `moc_3_1m5` / `custom`) -> Forced/Starter Giftcode (`"tan thu nro"` + `[963]` cap + disguise/mount) -> Main Quest (`NV #0..12`, Tàu Pảy Pảy armor trick, Karin/Tàu 77 boss battle, Heo rừng `28->27` fix, MakeFriend, AutoJoinClan) -> House Store SKH/Star / Trash Sell -> Dynamic Power Map Ladder Combat (`UpSmCombatAndZone`) + Background Potential `x100/x10/x1` + Gear Equip (`UpSmPotentialAndGear`).
- `CaptchaSender`: independent tick-paced (`150ms/char`) queue on Main Thread.

## 4. Verification Plan (3 Tiers)
- **Tier 1 (Pure/DST):** `go test -count=1 ./...` + `game\NroClient250.exe --selftest` (33 existing + UpSm Contract/DST checks: FNV-1a sig parity, `UpSmProfile` JSON parse, Potential `x100/x10/x1`, Power Map Ladder, Milestone rules, Clean Char Name, Live loopback TCP `UpSmBridge` <-> mock Go Hub).
- **Tier 2 (Build/Binary/Clean-Room):** `build.bat` (Go tests + Rust IOCP `game\nro-swarm.exe` + `dotnet publish` `game\NroClient250.exe` + `ModX_HTeam_AutoUpSM.exe`), `checksize` (`0 WARN / 0 LEGACY` on all `ModKit` + `Mod` + `swarm-rs` files), recursive clean-room scan on `client/src/` + `swarm-rs/` + Go + frontend + raw binary scan on `game\NroClient250.exe`, `game\nro-swarm.exe`, and `ModX_HTeam_AutoUpSM.exe` (`0` foreign/path hits).
- **Tier 3 (Live Target):** Not verified at runtime by AI; requires live account run on NRO v250 server.
