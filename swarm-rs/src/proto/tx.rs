use super::codec::{Packet, Writer};

pub const CLIENT_VERSION: &str = "2.5.0";
pub const CLIENT_PLATFORM: &str = "Pc platform xxx";
pub const CLIENT_TYPE_PC: i8 = 4;

fn pkt(cmd: i8, w: Writer) -> Packet {
    Packet { cmd, data: w.into_bytes() }
}

pub fn get_session_key() -> Packet {
    Packet { cmd: -27, data: Vec::new() }
}

/// `Service.setClientType()` -> `cmd=-29, sub=2`.
pub fn set_client_type(info_blob: &[u8]) -> Packet {
    let mut w = Writer::with_capacity(64 + info_blob.len());
    w.write_i8(2); // messageNotLogin(2)
    w.write_i8(CLIENT_TYPE_PC);
    w.write_i8(1); // zoomLevel = 1
    w.write_bool(false); // isGPRS
    w.write_i32(380); // GameCanvas.w
    w.write_i32(240); // GameCanvas.h
    w.write_bool(true); // isQwerty
    w.write_bool(false); // isTouch
    w.write_utf(&format!("{}|{}", CLIENT_PLATFORM, CLIENT_VERSION));
    if !info_blob.is_empty() {
        w.write_i16(info_blob.len() as i16);
        w.write_raw(info_blob);
    }
    pkt(-29, w)
}

/// `Service.login(user, pass, "2.5.0", type)` -> `cmd=-29, sub=0`.
pub fn login_with_type(username: &str, password: &str, login_type: i8) -> Packet {
    let mut w = Writer::with_capacity(64);
    w.write_i8(0);
    w.write_utf(username);
    w.write_utf(password);
    w.write_utf(CLIENT_VERSION);
    w.write_i8(login_type);
    pkt(-29, w)
}

/// `Service.login(user, pass, "2.5.0", 0)` -> `cmd=-29, sub=0`.
pub fn login(username: &str, password: &str) -> Packet {
    login_with_type(username, password, 0)
}

/// `Service.login2(user)` -> `cmd=-101, writeUTF(user), writeByte(1)`.
pub fn login2(username: &str) -> Packet {
    let mut w = Writer::with_capacity(username.len() + 8);
    w.write_utf(username);
    w.write_i8(1);
    pkt(-101, w)
}

/// `Service.createChar(name, gender, hair)` -> `cmd=-28, sub=2`.
pub fn create_char(name: &str, gender: i8, hair: i8) -> Packet {
    let mut w = Writer::with_capacity(24);
    w.write_i8(2);
    w.write_utf(name);
    w.write_i8(gender);
    w.write_i8(hair);
    pkt(-28, w)
}

/// `Service.charInfo(...)` KYC 18+ -> `cmd=42`.
pub fn kyc_char_info() -> Packet {
    let mut w = Writer::with_capacity(128);
    w.write_utf("01");
    w.write_utf("01");
    w.write_utf("2000");
    w.write_utf("abc");
    w.write_utf("010101010101");
    w.write_utf("01/01/2020");
    w.write_utf("abc");
    w.write_utf("0123456789");
    w.write_utf("nguyen van a");
    pkt(42, w)
}

pub fn update_data() -> Packet {
    Packet { cmd: -87, data: Vec::new() }
}

pub fn update_map() -> Packet {
    let mut w = Writer::with_capacity(2);
    w.write_i8(6);
    pkt(-28, w)
}

pub fn update_skill() -> Packet {
    let mut w = Writer::with_capacity(2);
    w.write_i8(7);
    pkt(-28, w)
}

pub fn update_item() -> Packet {
    let mut w = Writer::with_capacity(2);
    w.write_i8(8);
    pkt(-28, w)
}

/// `Service.clientOk()` -> `cmd=-28, sub=13`.
pub fn client_ok() -> Packet {
    let mut w = Writer::with_capacity(2);
    w.write_i8(13);
    pkt(-28, w)
}

/// `Service.finishUpdate()` -> `cmd=-38` (empty payload — triggers server to send CreateChar/KYC/ChooseChar/World).
pub fn finish_update() -> Packet {
    Packet { cmd: -38, data: Vec::new() }
}

/// `Service.finishUpdate(playerID)` -> `cmd=-38, writeInt(playerID)` (ChooseCharScr confirm).
pub fn finish_update_char(player_id: i32) -> Packet {
    let mut w = Writer::with_capacity(4);
    w.write_i32(player_id);
    pkt(-38, w)
}

/// `Service.searchClan(text)` -> `cmd=-47`.
pub fn search_clan(text: &str) -> Packet {
    let mut w = Writer::with_capacity(text.len() + 4);
    w.write_utf(text);
    pkt(-47, w)
}

/// `Service.requestMaptemplate(mapId)` -> `cmd=-28, sub=10`.
pub fn request_map_template(map_id: u16) -> Packet {
    let mut w = Writer::with_capacity(4);
    w.write_i8(10);
    w.write_u8(map_id as u8);
    pkt(-28, w)
}

/// `Service.updateCaption(gender)` -> `cmd=-41`.
pub fn update_caption(gender: i8) -> Packet {
    let mut w = Writer::with_capacity(2);
    w.write_i8(gender);
    pkt(-41, w)
}

/// `Service.finishLoadMap()` -> `cmd=-39`.
pub fn finish_load_map() -> Packet {
    Packet { cmd: -39, data: Vec::new() }
}

/// `Service.charMove()` -> `cmd=-7`.
pub fn char_move(on_air: bool, x: i16, y: Option<i16>) -> Packet {
    let mut w = Writer::with_capacity(6);
    w.write_i8(if on_air { 1 } else { 0 });
    w.write_i16(x);
    if let Some(yv) = y {
        w.write_i16(yv);
    }
    pkt(-7, w)
}

pub fn request_change_map() -> Packet {
    Packet { cmd: -23, data: Vec::new() }
}

pub fn get_map_offline() -> Packet {
    Packet { cmd: -33, data: Vec::new() }
}

pub fn open_ui_zone() -> Packet {
    Packet { cmd: 29, data: Vec::new() }
}

pub fn request_change_zone(zone_id: i8) -> Packet {
    let mut w = Writer::with_capacity(2);
    w.write_i8(zone_id);
    pkt(21, w)
}

pub fn select_skill(skill_template_id: i16) -> Packet {
    let mut w = Writer::with_capacity(2);
    w.write_i16(skill_template_id);
    pkt(34, w)
}

/// `Service.sendPlayerAttack(vMob, empty)` -> `cmd=54`.
#[allow(dead_code)]
pub fn attack_mob(mob_id: u8, cdir: i8) -> Packet {
    attack_mobs(&[mob_id], cdir)
}

/// `Service.sendPlayerAttack(vMob, empty)` -> `cmd=54` supporting multi-mob AOE (`maxFight > 1`).
pub fn attack_mobs(mob_ids: &[u8], cdir: i8) -> Packet {
    let mut w = Writer::with_capacity(mob_ids.len() + 2);
    for &id in mob_ids {
        w.write_u8(id);
    }
    w.write_i8(cdir);
    pkt(54, w)
}

/// `Service.sendPlayerAttack(empty, vChar)` -> `cmd=-60`.
pub fn attack_char(char_id: i32, cdir: i8) -> Packet {
    let mut w = Writer::with_capacity(6);
    w.write_i32(char_id);
    w.write_i8(cdir);
    pkt(-60, w)
}

/// Namek `Trị thương` (skill 7) self-heal on TeaMobi v250: exact 4-byte `char_id` on `cmd=-60` (NO trailing `cdir`).
pub fn self_heal_char(char_id: i32) -> Packet {
    let mut w = Writer::with_capacity(4);
    w.write_i32(char_id);
    pkt(-60, w)
}

/// `Service.skill_not_focus(status)` -> `cmd=-45` (TTNL: 1=start, 2=tick, 3=stop).
pub fn skill_not_focus(status: i8) -> Packet {
    let mut w = Writer::with_capacity(1);
    w.write_i8(status);
    pkt(-45, w)
}

/// `Service.changeOnKeyScr(sbyte[10])` -> `cmd=-113` (persist 10-slot skill hotbar on server).
pub fn change_on_key_scr(slots: &[i8; 10]) -> Packet {
    let mut w = Writer::with_capacity(10);
    for &s in slots {
        w.write_i8(s);
    }
    pkt(-113, w)
}

pub fn pick_item(item_map_id: i16) -> Packet {
    let mut w = Writer::with_capacity(2);
    w.write_i16(item_map_id);
    pkt(-20, w)
}

pub fn open_menu(npc_id: i16) -> Packet {
    let mut w = Writer::with_capacity(2);
    w.write_i16(npc_id);
    pkt(33, w)
}

pub fn confirm_menu(npc_id: i16, select: i8) -> Packet {
    let mut w = Writer::with_capacity(4);
    w.write_i16(npc_id);
    w.write_i8(select);
    pkt(32, w)
}

/// `Service.menu(npcId, menuId, optionId)` -> `cmd=22` (used by MagicTree action `888392`).
pub fn menu(npc_id: i8, menu_id: i8, option_id: i8) -> Packet {
    let mut w = Writer::with_capacity(3);
    w.write_i8(npc_id);
    w.write_i8(menu_id);
    w.write_i8(option_id);
    pkt(22, w)
}

/// `Service.getItem(type, index)` -> `cmd=-40` (`type`: 4=bag->body, 5=body->bag, 1=bag->box, 0=box->bag).
pub fn get_item(action_type: i8, index: i8) -> Packet {
    let mut w = Writer::with_capacity(2);
    w.write_i8(action_type);
    w.write_i8(index);
    pkt(-40, w)
}

/// `Service.useItem(type, where, index, template)` -> `cmd=-43` (e.g. eat bean: `(0, 1, -1, 13)`).
pub fn use_item(use_type: i8, where_loc: i8, index: i8, template_id: i16) -> Packet {
    let mut w = Writer::with_capacity(6);
    w.write_i8(use_type);
    w.write_i8(where_loc);
    w.write_i8(index);
    if index == -1 {
        w.write_i16(template_id);
    }
    pkt(-43, w)
}

/// `Service.upPotential(typePotential, num)` -> `cmd=-30, sub=16` (`0=HP, 1=MP, 2=SD, 3=Def, 4=Crit`).
pub fn up_potential(pot_type: i8, num: i16) -> Packet {
    let mut w = Writer::with_capacity(4);
    w.write_i8(16);
    w.write_i8(pot_type);
    w.write_i16(num);
    pkt(-30, w)
}

pub fn magic_tree(action: i8) -> Packet {
    let mut w = Writer::with_capacity(2);
    w.write_i8(action);
    pkt(-34, w)
}

/// `Service.getArchivemnt(int index)` -> `cmd=-76` (claim Bò Mộng achievement ruby).
pub fn get_achievement(index: i8) -> Packet {
    let mut w = Writer::with_capacity(1);
    w.write_i8(index);
    pkt(-76, w)
}

pub fn send_client_input(fields: &[&str]) -> Packet {
    let mut w = Writer::with_capacity(32);
    w.write_u8(fields.len() as u8);
    for f in fields {
        w.write_utf(f);
    }
    pkt(-125, w)
}

pub fn mob_captcha_char(ch: char) -> Packet {
    let mut w = Writer::with_capacity(2);
    w.write_char_be(ch);
    pkt(-85, w)
}

pub fn sale_item(action: i8, item_type: i8, index: i16) -> Packet {
    let mut w = Writer::with_capacity(4);
    w.write_i8(action);
    w.write_i8(item_type);
    w.write_i16(index);
    pkt(7, w)
}

/// `Service.buyItem(type, id, qty)` -> `cmd=6` (`type=1` mua bằng ngọc tại Cửa hàng làng/Santa).
pub fn buy_item(buy_type: i8, item_id: i16, qty: i16) -> Packet {
    let mut w = Writer::with_capacity(6);
    w.write_i8(buy_type);
    w.write_i16(item_id);
    if qty > 1 {
        w.write_i16(qty);
    }
    pkt(6, w)
}

/// `Service.getFlag(action, flagType)` -> `cmd=-103` (`action=1`, `flagType`: `0`=tắt, `1..7`=cờ màu, `8`=cờ đen).
pub fn get_flag(action: i8, flag_type: i8) -> Packet {
    let mut w = Writer::with_capacity(2);
    w.write_i8(action);
    if action != 0 {
        w.write_i8(flag_type);
    }
    pkt(-103, w)
}

pub fn return_town_from_dead() -> Packet {
    Packet { cmd: -15, data: Vec::new() }
}

pub fn send_server_data_empty(id: i32) -> Packet {
    let mut w = Writer::with_capacity(6);
    w.write_i8(1);
    w.write_i32(id);
    pkt(-110, w)
}

/// `Service.imageSource(empty)` dummy ack for headless mode -> `cmd=-111, writeShort(0)`.
pub fn image_source_ack() -> Packet {
    let mut w = Writer::with_capacity(2);
    w.write_i16(0);
    pkt(-111, w)
}

/// `Service.friend(action, playerId)` -> `cmd=-80` (`action=1` add friend).
pub fn friend(action: i8, player_id: i32) -> Packet {
    let mut w = Writer::with_capacity(6);
    w.write_i8(action);
    if player_id != -1 {
        w.write_i32(player_id);
    }
    pkt(-80, w)
}

/// `Service.clanDonate(id)` -> `cmd=-54` (cho đậu Bang).
pub fn clan_donate(msg_id: i32) -> Packet {
    let mut w = Writer::with_capacity(4);
    w.write_i32(msg_id);
    pkt(-54, w)
}

/// `Service.clanMessage(type, text, clanID)` -> `cmd=-51` (`type=1` xin đậu, `type=2` request join clan).
pub fn clan_message(msg_type: i8, text: Option<&str>, clan_id: i32) -> Packet {
    let mut w = Writer::with_capacity(16);
    w.write_i8(msg_type);
    if msg_type == 0 {
        w.write_utf(text.unwrap_or(""));
    }
    if msg_type == 2 {
        w.write_i32(clan_id);
    }
    pkt(-51, w)
}

/// `Service.joinClan(id, action)` -> `cmd=-49` (`action=0` ACCEPT, `action=1` REJECT).
pub fn join_clan(msg_id: i32, action: i8) -> Packet {
    let mut w = Writer::with_capacity(6);
    w.write_i32(msg_id);
    w.write_i8(action);
    pkt(-49, w)
}

/// `Service.getClan(action, id, text)` -> `cmd=-46` (`action=1` list emblems, `action=2` create clan).
pub fn get_clan(action: i8, id: i16, text: &str) -> Packet {
    let mut w = Writer::with_capacity(24);
    w.write_i8(action);
    if action == 2 || action == 4 {
        w.write_i16(id);
        w.write_utf(text);
    }
    pkt(-46, w)
}

/// `Service.player_vs_player(action, type, playerId)` -> `cmd=-59`.
/// `action=0, type=3`: gửi lời mời Thách đấu; `action=1, type=3`: chấp nhận Thách đấu.
#[allow(dead_code)]
pub fn player_vs_player(action: i8, pk_type: i8, player_id: i32) -> Packet {
    let mut w = Writer::with_capacity(6);
    w.write_i8(action);
    w.write_i8(pk_type);
    w.write_i32(player_id);
    pkt(-59, w)
}

/// `Service.requestIcon(id)` -> `cmd=-67` (on-demand small icon download when live viewer attached).
pub fn request_icon(id: i32) -> Packet {
    let mut w = Writer::with_capacity(4);
    w.write_i32(id);
    pkt(-67, w)
}

/// `Service.requestModTemplate(id)` -> `cmd=11` (on-demand mob EffectData download when live viewer attached).
pub fn request_mob_template(id: i16) -> Packet {
    let mut w = Writer::with_capacity(2);
    w.write_i16(id);
    pkt(11, w)
}

/// `Service.transportNow()` -> `cmd=-105` (instant spaceship travel skip, 0 gems).
pub fn transport_now() -> Packet {
    Packet { cmd: -105, data: Vec::new() }
}

/// `Service.leaveClan()` -> `cmd=-55` (empty payload, verified against `Service.cs`).
pub fn leave_clan() -> Packet {
    Packet { cmd: -55, data: Vec::new() }
}

/// `Service.requestMapSelect(index)` -> `cmd=-91` (chọn điểm đến Capsule bay).
pub fn capsule_select(index: i8) -> Packet {
    let mut w = Writer::with_capacity(1);
    w.write_i8(index);
    pkt(-91, w)
}

/// `Service.petStatus(status)` -> `cmd=-108` (`3` = Về nhà).
pub fn pet_status(status: i8) -> Packet {
    let mut w = Writer::with_capacity(1);
    w.write_i8(status);
    pkt(-108, w)
}
