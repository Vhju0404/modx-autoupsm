use super::*;
use crate::bot::profile::FarmProfile;

#[test]
fn relay_s2c_big_and_normal_frames_match_cs_rt_decoder_exact() {
    let f_norm = encode_relay_s2c_frame(-24, &[0xAB; 300]);
    assert_eq!(f_norm[0], (-24i8) as u8);
    assert_eq!(((f_norm[1] as usize) << 8) | (f_norm[2] as usize), 300);
    assert_eq!(f_norm.len(), 303);

    let f_big = encode_relay_s2c_frame(-87, &[0x5A; 70000]);
    assert_eq!(f_big[0], (-87i8) as u8);
    let n1 = (f_big[1] as i8 as i32) + 128;
    let n2 = (f_big[2] as i8 as i32) + 128;
    let n3 = (f_big[3] as i8 as i32) + 128;
    assert_eq!((n3 * 256 + n2) * 256 + n1, 70000);
    assert_eq!(f_big.len(), 70004);
}

#[test]
fn relay_sync_payload_round_trip() {
    let orig = RelaySyncFrame {
        cx: 456, cy: 312, cdir: -1, paused: true, target_mob_id: 7, total_hits: 123,
        privacy: true, visual_flags: 0b10111, game_speed_x10: 30, target_fps: 30,
        char_speed: 7, c_flag: 8, status: "Đang đánh Ốc mượn hồn".into(),
    };
    let raw = encode_relay_sync_frame(&orig);
    let dec = decode_relay_sync_frame(&raw).unwrap();
    assert_eq!(dec, orig);
    assert!(dec.freeze_mobs() && dec.show_mob_graphics() && dec.show_char_graphics() && !dec.black_screen_vps() && dec.fast_attack_no_anim());
    assert!((dec.game_speed() - 3.0).abs() < 1e-6);
}

#[test]
fn relay_handshake_replays_snapshot_and_detaches_without_breaking_state() {
    let world = SharedWorld::load(std::path::Path::new("nonexistent"));
    {
        let mut rs = world.raw_static.write().unwrap();
        rs.record_packet(-82, &[1, 0]);
        rs.record_packet(-28, &[4, 1, 2, 3, 4, 0, 0]);
        rs.record_packet(-87, &[1, 2, 3]);
    }
    let mut cache = SessionRelayCache::default();
    cache.record_rx(&Packet { cmd: -30, data: vec![0, 1, 2, 3, 4] }, 99);
    cache.record_rx(&Packet { cmd: -24, data: vec![42, 0, 1, 1] }, 99);

    let mut st = SessionState::default();
    st.cx = 320;
    st.cy = 240;
    st.cdir = 1;
    let mut fsm = BotFsm::new(FarmProfile::default());
    fsm.set_state("FARM", "Đang đánh quái");

    let mut srv = LiveRelayServer::open().unwrap();
    let mut cli = TcpStream::connect(("127.0.0.1", srv.port())).unwrap();
    cli.set_read_timeout(Some(Duration::from_secs(2))).unwrap();

    cli.write_all(&[(-27i8) as u8, 0, 0]).unwrap();
    let _ = srv.poll_step(&world, &cache, &mut st, &mut fsm, false);
    let mut key_buf = [0u8; 5];
    cli.read_exact(&mut key_buf).unwrap();
    assert_eq!(key_buf, RELAY_KEY_REPLY);

    cli.write_all(&[(-29i8) as u8, 0, 1, 2]).unwrap();
    std::thread::sleep(Duration::from_millis(15));
    let _ = srv.poll_step(&world, &cache, &mut st, &mut fsm, false);
    let mut boot_buf = vec![0u8; 512];
    let n_boot = cli.read(&mut boot_buf).unwrap();
    let boot_str = String::from_utf8_lossy(&boot_buf[..n_boot]);
    assert!(boot_str.contains("MODX Relay:127.0.0.1:14445:0:0:0,0,0"));

    cli.write_all(&[(-29i8) as u8, 0, 1, 0]).unwrap();
    cli.write_all(&[(-38i8) as u8, 0, 0]).unwrap();
    cli.write_all(&[RELAY_SYNC_CMD as u8, 0, 1, 1]).unwrap();
    std::thread::sleep(Duration::from_millis(20));
    let res = srv.poll_step(&world, &cache, &mut st, &mut fsm, false);
    assert!(!res.client_disconnected);
    assert!(res.forward_to_server.is_empty());
    assert!(srv.is_live());
    assert!(fsm.paused);
    assert!(srv.paused_by_relay);

    drop(cli);
    std::thread::sleep(Duration::from_millis(20));
    let res2 = srv.poll_step(&world, &cache, &mut st, &mut fsm, false);
    assert!(res2.client_disconnected);
}
