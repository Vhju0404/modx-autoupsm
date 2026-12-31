//! SSOT NRO v250 AutoUpSM engine library shared by BOTH:
//! 1. `game\nro-swarm.exe` (headless IOCP swarm ~0.6 MB/tab for 200-1000 tabs)
//! 2. `game\nro-client.exe` (100% full interactive 1-to-1 `nro-game` Pure Rust client)

pub mod accounts;
pub mod bot;
pub mod daemon;
pub mod fresh_dns;
pub mod ipc;
pub mod proto;
pub mod proxy;
pub mod relay;
pub mod relay_cache;
pub mod session;
pub mod session_conn;
pub mod state;
pub mod text;
pub mod viewer_wire;
pub mod world;
