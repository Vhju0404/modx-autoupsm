# Spec: Rust IOCP Multi-Session Swarm (`swarm-rs/nro-swarm.exe`)

## 1. Goal & Resource Envelope
- Single native Windows Rust process (`tokio` multi-thread runtime backed by Win32 IOCP via `mio`) running **N concurrent NRO v250 sessions** with **0 GUI, 0 HWND, 0 GDI handles, 0 visual assets**.
- Target steady-state marginal memory: **`~25–80 KB` Private RAM per session** (shared read-only `Arc<SharedWorld>` for map grids, tile sets, skill/mob/npc/item templates).
- Hybrid QLTK integration: `ModX_HTeam_AutoUpSM.exe` runs headless/background accounts inside `nro-swarm.exe`; clicking **"Mở có hình"** cleanly releases a single account from `nro-swarm.exe` and opens `game\NroClient250.exe` for visual/manual control.

## 2. Verified NRO v250 Wire Protocol (`client\src\Game\Network\*`)
- **Initial handshake:** TCP connect (Direct / SOCKS5 RFC 1928+1929 / HTTP CONNECT, fail-closed) -> TX unencrypted `[-27, 0x00, 0x00]` -> RX `cmd=-27`: `len: i8`, `key[0..len]` decoded in-place by `for j in 0..len-1 { key[j+1] ^= key[j]; }`, followed by `secondary_host: UTF`, `secondary_port: i32`, `use_secondary: u8`.
- **Encrypted TX framing (`MessageFrameWriter.cs`):** `xor_w(cmd)`, `xor_w((len >> 8) as u8)`, `xor_w((len & 0xFF) as u8)`, then `xor_w(payload[i])`, `cur_w = (cur_w + 1) % key.len()`.
- **Encrypted RX framing (`Session_ME.cs`):**
  - `cmd = xor_r(b) as i8`.
  - Big-message cmds `{-32, -66, 11, -67, -74, -87, 66, 12}` use 3-byte signed length: `((n2 * 256 + n1) * 256 + n0)` where `ni = (xor_r(bi) as i8 as i32) + 128`.
  - Normal cmds use 2-byte big-endian unsigned length `(xor_r(hi) << 8) | xor_r(lo)`.
  - Visual-only cmds `{-32, -66, -67, 66, -74, 11}` discard payload directly off the TCP stream while advancing `cur_r = (cur_r + (len % key.len())) % key.len()` (0 heap allocation).
- **Login & Static Data (`Service.cs` + `Controller.cs`):**
  - TX `setClientType`: `cmd=-29, sub=2`, `clientType=4: i8`, `zoom=1: i8`, `isGprs=false`, `w=380: i32`, `h=240: i32`, `isQwerty=true`, `isTouch=false`, `"Pc platform xxx|2.5.0": UTF`, `info_len: i16`, `info_bytes[130]` (`game\assets\files\res\info`).
  - TX `login`: `cmd=-29, sub=0`, `user: UTF`, `pass: UTF`, `"2.5.0": UTF`, `type=0: i8`.
  - RX `cmd=-28 sub=4`: `(vsData, vsMap, vsSkill, vsItem)`. If `SharedWorld` already matches versions, immediately TX `clientOk` (`cmd=-28 sub=13`); otherwise request missing `updateData (-87)` / `updateMap (-28 sub=6)` / `updateSkill (-28 sub=7)` / `updateItem (-28 sub=8)` once and populate `SharedWorld`, then TX `clientOk`.
  - RX `cmd=42`: KYC 18+ required -> TX `cmd=42` (`"01","01","2000","abc","010101010101","01/01/2020","abc","0123456789","nguyen van a"`) -> wait ack/6.5s -> clean reconnect.
  - RX `cmd=2`: `CreateCharScr` -> TX `cmd=-28 sub=2` (`name: UTF`, `gender: i8`, `hair: i8`). Wait up to 35s; classify RX `cmd=-26` / `-25`: `(6)/(9)` -> `IpLimitReopen` (rotate sticky `-session-` immediately), `(2)` -> `DataSyncReopen`, duplicate name -> retry with fresh `[a-z0-9]` name.
  - RX `cmd=-30 sub=0`: `MY_INFO` (charID, taskId, gender, head, name, pk, power, skills, xu, gems, body/bag/box) -> TX `updateCaption (-41, gender)`.
  - RX `cmd=-24`: `MAP_INFO` -> load/request `MapGrid` (`cmd=-28 sub=10` if missing from `SharedWorld`), parse waypoints, mobs, NPCs, ground items -> TX `finishLoadMap (-39)`.

## 3. Proxy & Anti-Detection Invariants
- **Fail-closed proxy:** if proxy configured and handshake fails, NEVER fall back to host IP.
- **Sticky IP discipline:** keep 1 steady `-session-` per account throughout farming; rotate `-session-` ONLY in CreateChar phase on `(6)/(9)` or after reaching per-session create-char cap (`<= 3`).
- **Zero secret leaks:** never print or commit account passwords or proxy credentials.
- **Per-session panic isolation:** every session runs in its own supervised `tokio` task; errors/panics never affect sibling sessions.

## 4. Verification Tiers
1. **Unit / DST (`cargo test`):** codec roundtrip, XOR key decode, `accounts.txt` parser (with missing-`|` rows), sticky proxy session rotation, `TileMap` collision + `ComputeSafeStepY`, `MapRouter` BFS + locked-edge replan, `UpSmHitWatchdog`, maintenance classifier, Tàu 77 armor FSM.
2. **Live Pre-World & Benchmark:** 30–1000 concurrent sessions in 1 `nro-swarm.exe` over sticky SOCKS5 proxy to Teamobi `sv1..sv7`, measuring real Private Working Set & CPU.
3. **Live End-to-End Farm & Hybrid QLTK:** fresh accounts completing `CreateChar -> KYC 18+ -> NV#0 -> TAN THU NRO -> Mốc 1 & Mốc 2` inside `nro-swarm.exe`, plus live QLTK handoff to `NroClient250.exe`.
