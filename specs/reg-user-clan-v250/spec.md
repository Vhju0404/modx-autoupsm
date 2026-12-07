# Spec: Auto-Reg User (-101), Standard Export & Clan-Fill Pipeline on NRO v2.5.0 Hybrid Engine

## 1. Provenance & Scope
- Base: Clean-room hybrid `auto-up-sm-web-v250` (`de4106e`): Rust IOCP Swarm (`game\nro-swarm.exe`, ~50 KB/acc) + `.NET 10` visible client (`game\NroClient250.exe`) + Go 1.20.14 Web QLTK (`ModX_HTeam_AutoUpSM.exe`) + HTML/JS Web UI.
- **Zero-regression invariant:** Keep 100% of v2.5.0 features intact:
  - Auto Rotation hidden/visible popup (`ToggleAutoRun(true, mode)` for Rust IOCP vs `.NET 10`)
  - Sticky FlashProxy per-account session rotation (`internal/proxy/sticky.go` + `applyStickySession`)
  - 3 standard milestones (`moc_1_karin`, `moc_2_clan`, `moc_3_1m5`), `AutoCaptcha`, `EmptyWorkingSet`, `layout_cache.go` brand integrity (`RuntimeIntegrityOK()`).
  - Never overwrite or default `target_task_override` to non-zero (`0 = follow selected Profile`).
  - When `BulkAssignAccounts` changes Profile (`SetProf == true && !SetTargetTask`), reset `TargetTaskOverride = 0` so Profile change always takes effect.
  - When `targetTaskOverride > 0`, preserve `IsKarinQuestReached` (`ov == 10`) and `IsClanQuestReached` (`ov == 12`) and never destroy Profile `TargetPower` unless `targetPowerOverride > 0` or task-only custom override is requested cleanly.
  - Never remove open-clan fallback when `TargetClanName == ""` and target task > 12.

## 2. Verified v2.5.0 Wire Protocol (Ground Truth)
Verified directly from `client/src/Game/Network/Service.cs`, `Controller.cs`, `Controller2.cs`, `Panel.cs`, `LoginScr.cs`:
1. **Auto-Reg Guest User (`-101`):**
   - TX `login2("")`: `cmd = -101`, `writeUTF("")`, `writeByte(1)` (`Service.cs:2577`).
   - RX `-101`: `readUTF()` -> server-issued `User...` (`Controller2.cs:943-951`).
   - Client immediately replies on same session: `setClientType` (`cmd = -29, sub = 2`) + `login(user, "", "2.5.0", 1)` (`cmd = -29, sub = 0, type = 1`).
   - Subsequent logins of a registered Guest User send `login(user, "", "2.5.0", 1)` with empty password and `type = 1`.
2. **Clan Info (`-53`):**
   - RX `-53`: `clanId (i32)`. If `-1`, no clan. Else: `name (utf)`, `slogan (utf)`, `imgID (i16)`, `powerPoint (utf)`, `leaderName (utf)`, `currMember (u8)`, `maxMember (u8)`, `myRole (i8; 0=Leader, 1=Deputy, 2=Member)`, `clanPoint (i32)`, `level (i8)`, then `currMember` member records (`id:i32, head:i16, headICON:i16, leg:i16, body:i16, name:utf, role:i8, powerPoint:utf, donate:i32, receive_donate:i32, clanPoint:i32, curClanPoint:i32, joinTime:i32`), then `msgCount (u8)` trailing `ClanMessage` entries (`Controller.cs:1460-1525`).
3. **Clan Message / Join Request (`-51`):**
   - TX request join: `cmd = -51`, `writeByte(2)`, `writeInt(clanID)` (`Service.cs:439-454`).
   - RX `-51` (and trailing in `-53`): `type (i8)`, `id (i32)`, `playerId (i32)`, `playerName (utf)`, `role (i8)`, `time (i32)`.
     - `type == 0`: `text (utf)`, `color (i8)`
     - `type == 1`: `recieve (i8)`, `maxCap (i8)`, `isNew (i8)`
     - `type == 2`: join request (no extra payload).
4. **Search Clan (`-47`):**
   - TX: `cmd = -47`, `writeUTF(query)` (`Service.cs:534`).
   - RX: `count (u8)` of `(id:i32, name:utf, slogan:utf, img:u8, pow:utf, leader:utf, curMem:u8, maxMem:u8, time:i32)`.
5. **Accept / Reject Join Request (`-49`):**
   - TX `joinClan(msgId, action)`: `cmd = -49`, `writeInt(msgId)`, `writeByte(action)` (`Service.cs:495-503`, `Panel.cs:8773-8777`).
   - **`action = 0` = ACCEPT (`receive`), `action = 1` = REJECT (`CANCEL`).**

## 3. Control-Plane Contracts (Go QLTK <-> Rust Swarm & .NET 10 Client)
- Launch payload (`SwarmDaemon` STDIN JSON & `NroClient250` `--stdin-launch` `extra`):
  - `auto_reg` / `autoRegUser` (`bool` / `"1"`/`"0"`)
  - `is_guest_user` / `isGuestUser` (`bool` / `"1"`/`"0"`)
  - `target_task_override` / `targetTaskOverride` (`int`, `0` = follow Profile)
  - `target_power_override` / `targetPowerOverride` (`int64`, `0` = follow Profile)
  - `account_role` / `accountRole` (`"clone"` | `"clan_leader"`)
  - `assigned_clan_name` / `assignedClanName` (`string`)
  - `assigned_clan_id` / `assignedClanId` (`int`)
  - `clan_join_mode` / `clanJoinMode` (`""` | `"pipeline_wait"` | `"wait_accept"` | `"send_only"`)
- Client -> Go events (`type: "event"`):
  - `user_registered`: `message = "<realUser>"` (retried every 3s until `user_registered_ack`)
  - `clan_leader_info`: `message = "<clanId>|<clanName>|<currMem>|<maxMem>|<charName>|<role>"`
  - `clan_leader_error`: `message = "<reason>"`
  - `clan_leader_accepted`: `message = "<playerName>|<playerId>|<clanId>|<clanName>"`
  - `clan_ready`: `message = "<charName>|<taskId>"`
  - `clan_request_sent`: `message = "<clanName>|<clanId>|<charName>"`
  - `clan_joined`: `message = "<clanName>|<clanId>|<charName>"`
  - `clan_full`: `message = "<clanName>|<clanId>"`
  - `clan_not_found`: `message = "<clanName>"`
- Go -> Client commands (`ServerCmd`):
  - `user_registered_ack`: `{"username": "<realUser>"}`
  - `clan_assign`: `{"clan_id": int, "clan_name": string, "mode": "wait_accept"|"send_only"}`
  - `clan_leader_config`: `{"accept_all": bool, "allowed_chars": [string]}`
  - `account_update`: adds `is_guest_user`, `target_task_override`, `target_power_override`.

## 4. Safety & Concurrency Invariants
- **Leader Isolation:** `account_role == "clan_leader"` runs ONLY leader probe/accept loop in BOTH Rust IOCP and `.NET 10` (zero combat, zero quest, zero movement, zero spending). Excluded from `AutoRunning`, `ExportGuestUsers`, `Dàn Clone` table and `DashboardSummary.TotalAccounts`.
- **No Lock Inversion / No Lost Updates:**
  - All clan state updates go through atomic `Store.MutateClan` / `MutateClanByLeader` / `MutateClans` under `Store.mu`.
  - `CoordinateClanPoolNow` is serialized via `coordMu` and NEVER acquires `m.mu` inside `Store.MutateClans` callbacks.
  - Delayed leader shutdown re-checks `latest.Status` before calling `StopOne`.
- **Auto-Reg Crash Safety & Recovery:**
  - Receiving `-101` resets login timeouts immediately, writes crash-backup via cross-process Mutex (`Local\ModX_NRO_RegBackup_Lock`) or safe append, persists atomically in `accounts.json` + `data/registered_users.txt`, clears placeholder note, and retries `user_registered` until `user_registered_ack`.
  - Pre-world dialog handlers NEVER swallow `Maintenance`, `FatalAuth`, `DataSyncReopen`, `IpLimitReopen`, or `Xin chờ Xs`.

## 5. Verification Plan
1. `cargo test` in `swarm-rs` (unit + DST tests covering `-101`, `-53` member/msg parsing, `-51`, `-49` leader accept, clone clan pipeline).
2. `dotnet publish` + `game\NroClient250.exe --selftest` (including new self-tests for guest login2 & clan coordinator).
3. `go test -race -count=1 ./...` & `go test -count=10 -run "TestClan|TestAutoRegUser" .` & `go vet ./...`.
4. `node --check` on all frontend JS files + RPC 1-to-1 cross-check.
5. Full `cmd.exe /c build.bat` (5/5 steps PASS) + file-size audit (all edited/added files clean).
