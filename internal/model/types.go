package model

import "time"

// ServerConfig lưu thông tin cụm máy chủ NRO chính (hoặc tự thêm IP:Port).
type ServerConfig struct {
	ID   string `json:"id"`
	Name string `json:"name"`
	Host string `json:"host"`
	Port int    `json:"port"`
}

// Account lưu cấu hình 1 tài khoản (mật khẩu lưu mã hóa trong PasswordEnc, không serialize plaintext ra disk).
type Account struct {
	ID          string `json:"id"`
	Tag         string `json:"tag"`
	Username    string `json:"username"`
	Password    string `json:"password,omitempty"`     // chỉ dùng khi giao tiếp UI/RAM, store tự mã hóa trước khi lưu
	PasswordEnc string `json:"password_enc,omitempty"` // lưu trên đĩa
	ServerID    string `json:"server_id"`
	ProfileID   string `json:"profile_id"`
	MapID       int    `json:"map_id"`        // -1 = dùng map mặc định theo Profile/Hành tinh
	ZoneMode    string `json:"zone_mode"`     // "profile" | "empty" | "fixed"
	ZoneID      int    `json:"zone_id"`       // dùng khi zone_mode == "fixed"
	CoordX          int    `json:"coord_x"`                    // dùng cho up đệ đứng tọa độ
	CoordY          int    `json:"coord_y"`
	PreferredGender int    `json:"preferred_gender"`           // -1=Theo Profile/Ngẫu nhiên, 0=TĐ, 1=NM, 2=XD (khi tự tạo NV mới)
	ProxyID         string `json:"proxy_id"`                   // "auto" | "home" | "custom" | proxy.ID
	CustomProxy     string `json:"custom_proxy,omitempty"`     // Proxy riêng gắn trực tiếp cho acc (nhận đủ định dạng)
	TitleName       string `json:"title_name,omitempty"`       // Tên danh hiệu gần nhất
	TitleExpiryMs   int64  `json:"title_expiry_ms,omitempty"`  // Mốc Unix ms hết hạn danh hiệu
	ReachedPower        int64  `json:"reached_power,omitempty"`         // Sức mạnh ghi nhận lúc hoàn thành mốc
	ReachedTask         int    `json:"reached_task,omitempty"`          // Nhiệm vụ ghi nhận lúc hoàn thành mốc
	IsGuestUser         bool   `json:"is_guest_user,omitempty"`         // Acc User (-101 / login type=1, không cần mật khẩu)
	PendingReg          bool   `json:"pending_reg,omitempty"`           // Slot chờ server cấp User... qua -101
	TargetTaskOverride  int    `json:"target_task_override,omitempty"`  // 0 = theo Profile Mốc đã chọn; >0 = dừng ở NV chỉ định
	TargetPowerOverride int64  `json:"target_power_override,omitempty"` // 0 = theo Profile; >0 = yêu cầu SM chỉ định
	LastCharName        string `json:"last_char_name,omitempty"`        // Tên nhân vật gần nhất (phục vụ xuất User chuẩn)
	LastPlanet          string `json:"last_planet,omitempty"`           // Hành tinh gần nhất (TĐ/NM/XD)
	AccountRole         string `json:"account_role,omitempty"`          // ""|"clone"|"clan_leader"|"gold_mule"
	AssignedClanKey     string `json:"assigned_clan_key,omitempty"`     // ClanTarget.ID được phân bổ
	AssignedClanName    string `json:"assigned_clan_name,omitempty"`    // Tên Bang mục tiêu
	AssignedClanID      int    `json:"assigned_clan_id,omitempty"`      // ID Bang mục tiêu (>0 nếu biết từ Chủ Bang)
	Done                bool   `json:"done"`
	DoneReason      string           `json:"done_reason"`
	Note            string           `json:"note"`
	CharmExpiries       map[string]int64 `json:"charm_expiries,omitempty"` // map[charmIdStr]expireUnixMs để nhớ hạn bùa qua restart
	SkillLearnReadyAt   int64            `json:"skill_learn_ready_at,omitempty"`
	SkillLearnLabel     string           `json:"skill_learn_label,omitempty"`
	SkillLearnMasterMap int              `json:"skill_learn_master_map,omitempty"`
	SkillLearnMasterNpc int              `json:"skill_learn_master_npc,omitempty"`
	CreatedAt           int64            `json:"created_at"`
}

// SkillLearnRule cấu hình 1 kỹ năng cần tự học tuần tự tại Sư Phụ (Quy Lão / Guru / Vua Vegeta).
type SkillLearnRule struct {
	SkillID     int `json:"skill_id"`
	TargetLevel int `json:"target_level"`
}

// ClanFarmSpot gán riêng Map & Khu Up cho từng Bang khi bật Up cùng nhau nhiều Bang.
type ClanFarmSpot struct {
	ClanName string `json:"clan_name"` // Tên bang (vd "by57rytu") hoặc "#1", "#2" theo thứ tự bang
	MapID    int    `json:"map_id"`    // -1 = theo Map Up chung của profile
	ZoneID   int    `json:"zone_id"`   // -1 = tự tách khu riêng không trùng bang khác
}

// FarmProfile định nghĩa 1 bộ luật Cày Sức Mạnh & Nhiệm Vụ Theo Mốc độc lập.
type FarmProfile struct {
	ID          string `json:"id"`
	Name        string `json:"name"`
	Description string `json:"description"`

	// Chế độ đánh: "sp_normal" | "sp_tdlt" | "up_pet" | "private_ticket"
	FarmMode string `json:"farm_mode"`

	// Cấu hình Mốc Sức Mạnh & Nhiệm Vụ Clone:
	//   "moc_1_karin" : Mốc 1 — 340.000 SM & Đánh Thần Mèo Karin (Mở giao dịch)
	//   "moc_2_clan"  : Mốc 2 — Tới Nhiệm Vụ Vào Bang (Xin đậu / Đi Doanh Trại)
	//   "moc_3_1m5"   : Mốc 3 — Đạt 1.500.000 Sức Mạnh (1tr5 SM)
	//   "custom"      : Tự đặt TargetPower + TargetTaskID
	MilestoneMode    string `json:"milestone_mode"`
	TargetPower      int64  `json:"target_power"`
	TargetTaskID     int    `json:"target_task_id"`
	DoMainQuest      bool   `json:"do_main_quest"`
	DynamicPowerMap  bool   `json:"dynamic_power_map"`
	OnMilestoneDone  string `json:"on_milestone_done"` // "stop_rotate" | "stand_home" | "keep_farming"
	PreferredGender  int    `json:"preferred_gender"`  // -1=Ngẫu nhiên, 0=TĐ, 1=NM, 2=XD
	CharNamePrefix   string `json:"char_name_prefix"`
	AutoEquipGear       bool   `json:"auto_equip_gear"`
	AutoHarvestPea      bool   `json:"auto_harvest_pea"`
	AutoUpgradePunchLv2 bool   `json:"auto_upgrade_punch_lv2"`
	AutoUpgradePeaLv2   bool   `json:"auto_upgrade_pea_lv2"`
	AutoJoinClan        bool   `json:"auto_join_clan"`
	TargetClanName      string `json:"target_clan_name"`
	MaxClonesPerClan    int    `json:"max_clones_per_clan,omitempty"` // Giới hạn số acc tối đa xin vào 1 bang khi dùng Profile (mặc định 3, chống nổ bang)
	// Tách riêng: Tạo Bang lúc cày theo chuỗi NV + NV Hằng Ngày Bò Mộng (trong Profile)
	ProfileClanMode     string `json:"profile_clan_mode,omitempty"`   // "join_list" | "auto_create_gold_mule" | "auto_create_daily" | "auto_create_farm"
	AutoDailyQuest      bool   `json:"auto_daily_quest"`              // Làm NV Hằng Ngày Bò Mộng từ khi tới Rừng Karin (vừa lấy SM vừa lấy vàng)
	DailyLevel          int    `json:"daily_level,omitempty"`         // 0=Dễ, 1=Khó, 2=Siêu khó
	DailyDoMob          bool   `json:"daily_do_mob"`                  // Đánh quái (map chưa mở tự hủy)
	DailyDoGold         bool   `json:"daily_do_gold"`                 // Nhặt vàng
	DailyDoKill         bool   `json:"daily_do_kill"`                 // Đánh người (gom dàn acc cờ đen)
	DailyDoThief        bool   `json:"daily_do_thief"`                // Săn ăn trộm
	DailyGoldTarget         int64    `json:"daily_gold_target,omitempty"`          // 0 = làm hết lượt ngày; >0 = làm tới khi đủ N vàng
	ChallengeQuestMode      string   `json:"challenge_quest_mode,omitempty"`       // "auto_guest_user" (mặc định) | "custom_helper" | "self_spar" | "off"
	ChallengeHelperAccounts []string `json:"challenge_helper_accounts,omitempty"`  // Danh sách acc phụ làm bia NV #16 (mỗi dòng "tk|mk" hoặc "User...")

	// Map & Khu
	FarmMapID            int            `json:"farm_map_id"`            // -1 = theo Leo Thang / Map từng hành tinh; >= 0 = ép đúng Map Up người chơi chọn
	PostQuestMapID       int            `json:"post_quest_map_id,omitempty"` // Mốc 3: Map dồn up SM sau khi xong NV#16 (mặc định 34 = Đông Nam Guru; hỗ trợ 19/6/10/111)
	FarmZoneID           int            `json:"farm_zone_id"`           // -1 = tự chọn khu (khu vắng / khu chung); >= 0 = cố định Khu người chơi chọn
	GroupFarmEnabled     bool           `json:"group_farm_enabled"`     // Bật Up cùng nhau: dồn toàn bộ acc chung server + profile vào cùng 1 khu
	GroupByClan          bool           `json:"group_by_clan"`          // Tách Up cùng nhau & Vệ tinh riêng theo từng Bang (mỗi Bang 1 khu/map riêng!)
	ClanFarmSpots        []ClanFarmSpot `json:"clan_farm_spots,omitempty"` // Chọn riêng: Bang này up map/khu này, Bang kia up map/khu kia
	GroupQuestMode              string         `json:"group_quest_mode"`              // "quest_first" (đạt SM đi làm NV ngay) | "farm_first_sync" (chờ cả nhóm đạt SM mới cùng đi làm NV)
	GroupFarmTargetPowerEnabled bool           `json:"group_farm_target_power_enabled"` // Tích chọn: cùng nhau up tới mốc SM rồi mới đi làm NV
	GroupFarmTargetPower        int64          `json:"group_farm_target_power"`         // Mốc SM cần up tới trước khi đi làm NV (0 = theo SM của NV game)
	AutoSatellite        bool   `json:"auto_satellite"`         // Tự cắm Vệ tinh (Up cùng nhau = luân phiên từng acc theo danh sách, hết tự chuyển acc kế)
	SatelliteItemID      int    `json:"satellite_item_id"`      // 343=Vệ tinh Trí tuệ (+20% TNSM), 342=Trí lực, 344=Phòng thủ, 345=Sinh lực
	SatelliteTargetCount int    `json:"satellite_target_count"` // Số vệ tinh duy trì trong map (1..3, mặc định 3)
	DefaultMapTD         int    `json:"default_map_td"`         // Mặc định Trái Đất (vd 0: Làng Aru / 1: Đồi hoa cúc / 2: Thung lũng tre)
	DefaultMapNM     int    `json:"default_map_nm"`     // Mặc định Namek (vd 7: Làng Mori / 8: Đồi nấm tím / 9: Thị trấn Moori)
	DefaultMapXD     int    `json:"default_map_xd"`     // Mặc định Xayda (vd 14: Làng Kakarot / 15: Đồi hoang / 16: Làng Plant)
	ZoneStrategy     string `json:"zone_strategy"`      // "empty" | "fixed"
	FixedZoneID      int    `json:"fixed_zone_id"`      // khu cố định nếu ZoneStrategy=="fixed"
	MaxPlayersInZone int    `json:"max_players_zone"`   // khu đông hơn mức này -> đổi khu vắng
	NoExpSwitchSec   int    `json:"no_exp_switch_sec"`  // X giây không nhảy TN -> đổi khu trước
	NoExpRestartSec  int    `json:"no_exp_restart_sec"` // Y giây vẫn không nhảy TN -> thoát tab mở lại

	// Buff & Tài nguyên
	AutoBuyTDLT          bool   `json:"auto_buy_tdlt"`
	TDLTItemID           int    `json:"tdlt_item_id"`         // 521 (10p), 1523 (100p), 1524 (300p)
	TDLTMinMinutes       int    `json:"tdlt_min_minutes"`     // mua tới khi đạt ít nhất N phút
	AutoBuyLuckyGrass    bool   `json:"auto_buy_lucky"`       // Cỏ 4 lá (1635)
	LuckyGrassQty        int    `json:"lucky_grass_qty"`      // số lượng mua mỗi lần
	AutoBuyPrivateTicket bool   `json:"auto_buy_ticket"`      // Tự mua vé map riêng (1823) khi còn mầm
	AutoBuyGoldBar       bool   `json:"auto_buy_goldbar"`     // Tự đổi thỏi vàng (457) khi vàng >= 1.5 tỷ
	AutoGetTitle         bool   `json:"auto_get_title"`       // Tự mua 10 loa (1653) + nhận danh hiệu Tay nhanh hơn não (1673, +20% MM, 7 ngày)
	PetWiggle            bool   `json:"pet_wiggle"`           // Nhích qua lại chống đứng im khi Up Đệ
	MinGemKeep           int    `json:"min_gem_keep"`         // không mua nếu ngọc < mức này
	AutoBuyCharm      bool   `json:"auto_buy_charm"`    // Bùa Hạt Mít
	CharmDuration     string `json:"charm_duration"`    // "1h" | "8h" | "1m"
	CharmIDs          []int  `json:"charm_ids"`         // 213..219, 671, 672
	AutoBeanHP        int    `json:"auto_bean_hp"`      // % HP ăn đậu
	AutoBeanMP        int    `json:"auto_bean_mp"`      // % MP ăn đậu
	AutoPurpleGrape   int    `json:"auto_purple_grape"` // % thể lực ăn nho tím (211/212)
	AutoAskClanBean    bool   `json:"auto_ask_clan_bean"`
	AutoDonateClanBean bool   `json:"auto_donate_clan_bean"` // Cho đậu bang nếu trong túi có đậu (hết đậu tự ngưng, không spam)
	AutoFlagType      int    `json:"auto_flag_type"`    // 0=Tắt, 1..7=Cờ màu (+5% TNSM), 8=Cờ Đen (+10% TNSM)
	AutoUpPotential   bool   `json:"auto_up_potential"`
	PotentialMode     string `json:"potential_mode"` // "quest_smart" | "max_sd" | "custom"
	TargetHP          int    `json:"target_hp"`
	TargetKI          int    `json:"target_ki"`
	TargetSD          int    `json:"target_sd"`

	// Lọc đồ SKH & Đồ Sao
	KeepAllSKH     bool     `json:"keep_all_skh"`     // true = giữ mọi SKH; false = chỉ giữ KeepSKHSets
	KeepSKHSets    []string `json:"keep_skh_sets"`    // vd ["Songoku","Kirin","Kakarot","Cadic","Picolo"]
	MinKeepStars   int      `json:"min_keep_stars"`   // giữ đồ >= N sao (vd 3 => giữ 3,4,5,6,7 sao; 0 = không giữ đồ sao thường)
	AutoStoreHouse bool     `json:"auto_store_house"` // về nhà cất đồ đạt chuẩn vào rương
	OnBoxFull      string   `json:"on_box_full"`      // "keep_farming" | "mark_done_rotate" | "stop_at_home"
	AutoSellTrash          bool    `json:"auto_sell_trash"`  // full hành trang đi bán đồ rác ở làng
	AutoShopGearEnabled    bool    `json:"auto_shop_gear_enabled"`              // Khuyến nghị SV VIP/Super: tới mốc SM tự về NPC làng bán rác + mua đồ mặc bằng vàng (0 tốn ngọc)
	AutoShopGearMilestones []int64 `json:"auto_shop_gear_milestones,omitempty"` // Các mốc SM chạy về NPC làng kiểm tra bán rác & mua đồ
	AutoShopGearMinPower   int64   `json:"auto_shop_gear_min_power"`            // Chỉ mua đồ có strRequire >= mốc này (0 = không giới hạn dưới)
	AutoShopGearMaxPower   int64   `json:"auto_shop_gear_max_power"`            // Chỉ mua đồ có strRequire <= mốc này (0 = không giới hạn trên, luôn <= SM nhân vật)
	AutoShopGearSlotOrder  []int   `json:"auto_shop_gear_slot_order,omitempty"` // Thứ tự & loại đồ muốn mua trước (0=Áo,1=Quần,2=Găng,3=Giày,4=Rada; rỗng = [2,0,1,3,4])
	AutoDropItems  bool     `json:"auto_drop_items"`  // tự vứt vật phẩm rác theo ID ngay tại bãi
	DropSpeedMs    int      `json:"drop_speed_ms"`    // tốc độ vứt đồ (ms giữa 2 món, 300..60000, mặc định 1000ms)
	PickAll        bool     `json:"pick_all"`
	PickItemIDs    []int    `json:"pick_item_ids"`
	SellItemIDs    []int    `json:"sell_item_ids"`
	DropItemIDs    []int    `json:"drop_item_ids"`

	// Tối ưu hiệu năng client & chiến đấu
	GameSpeed        float64 `json:"game_speed"`          // Time.timeScale (1.0 - 3.0)
	CharSpeed        int     `json:"char_speed"`          // tốc độ chạy (mặc định 6)
	TargetFPS        int     `json:"target_fps"`          // mặc định 15 cho VPS
	BlackScreenVPS   bool    `json:"black_screen_vps"`    // chế độ màn đen siêu nhẹ
	ShowMobGraphics  bool    `json:"show_mob_graphics"`   // true = hiện hình ảnh quái; false = ẩn quái cho nhẹ VPS
	ShowCharGraphics bool    `json:"show_char_graphics"`  // true = hiện hình nhân vật & NPC; false = khung nhẹ
	FastAttackNoAnim    bool    `json:"fast_attack_no_anim"` // true = Xóa Anim (gửi gói 54 trực tiếp không doFire/anim, TDLT đứng chỗ đánh toàn map)
	AttackSkillMode     string  `json:"attack_skill_mode"`   // "punch_only" | "melee_only" | "auto_all" | "slots"
	AttackSkillSlots    []int   `json:"attack_skill_slots"`  // Danh sách ô phím 1..5 (tương thích cũ)
	AttackSkillIDs      []int   `json:"attack_skill_ids"`    // Combo 27 Skill theo SkillTemplate.id (0=Đấm Dragon, 1=Kame, 2=Demon, 4=Galick, ...)
	AutoUsePunchBook    bool             `json:"auto_use_punch_book"` // Tự dùng sách Đấm miễn phí trong hành trang (Dragon/Demon/Galick — mặc định tắt tránh tốn KI đấm lv3)
	AutoUseBlastBook    bool             `json:"auto_use_blast_book"` // Tự dùng sách Chưởng miễn phí trong hành trang (Kamejoko/Masenko/Antomic — mặc định tắt)
	AutoSkill3          bool             `json:"auto_skill3"`         // Tự học, tự gắn Ô 3 & tự dùng Skill 3 (XD: TTNL < ngưỡng, NM: tự buff Trị thương, TĐ: bỏ qua)
	Skill3HpKiPct       int              `json:"skill3_hp_ki_pct"`    // Ngưỡng % HP/KI dùng Skill 3 (mặc định 30%)
	NmHealTeam          bool             `json:"nm_heal_team"`        // Namek tự buff Trị Thương cho Đồng đội / Bang cùng khu (hồi sinh + buff máu thấp)
	NmHealTeamPct       int              `json:"nm_heal_team_pct"`    // Ngưỡng % HP đồng đội kích hoạt buff (mặc định 55%; đồng đội chết luôn hồi sinh ngay)
	AutoLearnSkills     bool             `json:"auto_learn_skills"`   // Tự học Kỹ năng tuần tự tại Sư Phụ (0 tốn ngọc)
	LearnSkillMode      string           `json:"learn_skill_mode"`    // "excess_tn" (thừa TN tự học) | "prioritize_skill" (giữ TN học trước)
	LearnSkillPlan      []SkillLearnRule `json:"learn_skill_plan"`    // Thứ tự & cấp mục tiêu (1..7) theo SkillTemplate.id
	TeleToMobTDLT       bool    `json:"tele_to_mob_tdlt"`    // false = đứng 1 chỗ đánh toàn map khi có TDLT (max tốc độ); true = dịch tới quái
	FreezeMobs          bool    `json:"freeze_mobs"`          // true = đóng băng quái tại (xFirst, yFirst) không chạy lung tung
	HorizontalInventory bool    `json:"horizontal_inventory"` // true = Hành trang ngang lưới 5 cột; false = Hành trang dọc chi tiết
	HeadlessMode        bool    `json:"headless_mode"`        // true = NroClient250 --hidden + EcoMode Blackout (treo ngầm 0 cửa sổ siêu nhẹ VPS)
}

// ProxyItem lưu thông tin 1 proxy HTTP hoặc SOCKS5.
type ProxyItem struct {
	ID          string `json:"id"`
	Raw         string `json:"raw"`
	Type        string `json:"type"` // "http" | "socks5"
	Host        string `json:"host"`
	Port        int    `json:"port"`
	Username    string `json:"username"`
	Password    string `json:"password"`
	Status      string `json:"status"` // "unknown" | "live" | "die"
	PingMs      int64  `json:"ping_ms"`
	LastCheckAt int64  `json:"last_check_at"`
}

// LootItem mô tả 1 món đồ SKH hoặc đồ Sao nằm trong rương / hành trang của acc.
type LootItem struct {
	TemplateID int      `json:"template_id"`
	Name       string   `json:"name"`
	Type       int      `json:"type"`       // 0=Áo, 1=Quần, 2=Găng, 3=Giày, 4=Rada
	Slot       string   `json:"slot"`       // "Áo" | "Quần" | "Găng" | "Giày" | "Rada"
	IsSKH      bool     `json:"is_skh"`
	SetName    string   `json:"set_name"`   // Chuẩn hóa: Songoku, Kirin, Thiên Xin Hăng, Kakarot, Cadic, Nappa, Ốc Tiêu, Pikkoro Daimao, Picolo
	Stars      int      `json:"stars"`      // Số sao pha lê (option 107)
	Location   string   `json:"location"`   // "bag" | "box"
	Options    []string `json:"options,omitempty"`
}

// LootHistoryEntry ghi nhận lịch sử rớt đồ SKH/Sao để theo dõi theo ngày.
type LootHistoryEntry struct {
	ID         string   `json:"id"`
	AccountID  string   `json:"account_id"`
	Username   string   `json:"username"`
	ServerName string   `json:"server_name"`
	Item       LootItem `json:"item"`
	FoundAt    int64    `json:"found_at"`
}

// AccountRuntime là trạng thái live nhận từ client game qua TCP NDJSON.
type AccountRuntime struct {
	AccountID     string     `json:"account_id"`
	Running       bool       `json:"running"`
	Connected     bool       `json:"connected"`
	Paused        bool       `json:"paused"`
	PID           int        `json:"pid"`
	HWND          uintptr    `json:"hwnd"`
	CharName      string     `json:"char_name"`
	Planet        string     `json:"planet"` // "TĐ" | "NM" | "XD"
	Gender        int        `json:"gender"` // 0=TĐ, 1=NM, 2=XD
	MapID         int        `json:"map_id"`
	MapName       string     `json:"map_name"`
	ZoneID        int        `json:"zone_id"`
	ZonePlayers   int        `json:"zone_players"`
	ZoneMax       int        `json:"zone_max"`
	CX            int        `json:"cx"`
	CY            int        `json:"cy"`
	InPrivateMap  bool       `json:"in_private_map"`
	TicketRemain  string     `json:"ticket_remain"`
	LastExpSec    int        `json:"last_exp_sec"`
	HitsPerMin    int        `json:"hits_per_min"`
	TotalHits         int        `json:"total_hits"`
	PickTx            int        `json:"pick_tx,omitempty"`
	PickOk            int        `json:"pick_ok,omitempty"`
	ResetPointCount   int        `json:"reset_point_count,omitempty"`
	MobBlacklistCount int        `json:"mob_blacklist_count,omitempty"`
	TargetMob         string     `json:"target_mob"`
	ActiveSkill   string     `json:"active_skill"`
	HP            int64      `json:"hp"`
	HPMax         int64      `json:"hp_max"`
	MP            int64      `json:"mp"`
	MPMax         int64      `json:"mp_max"`
	Power         int64      `json:"power"`
	Potential     int64      `json:"potential"`
	HPGoc         int        `json:"hp_goc"`
	MPGoc         int        `json:"mp_goc"`
	SDGoc         int        `json:"sd_goc"`
	TaskID        int        `json:"task_id"`
	TaskIndex     int        `json:"task_index"`
	TaskTitle     string     `json:"task_title"`
	MilestoneMode string     `json:"milestone_mode"`
	TargetPower   int64      `json:"target_power"`
	ProgressPct   int        `json:"progress_pct"`
	PowerPerMin   int64      `json:"power_per_min"`
	HasClan       bool       `json:"has_clan"`
	ClanID        int        `json:"clan_id,omitempty"`
	ClanName      string     `json:"clan_name"`
	ClanCurr      int        `json:"clan_curr,omitempty"`
	ClanMax       int        `json:"clan_max,omitempty"`
	ClanRole      int        `json:"clan_role,omitempty"`
	Gold          int64      `json:"gold"`
	Gem           int        `json:"gem"`
	GemLock       int        `json:"gem_lock"`
	TDLTMinutes   int              `json:"tdlt_minutes"`
	HasTDLTActive bool             `json:"has_tdlt_active"`
	CharmSummary        string           `json:"charm_summary,omitempty"`
	CharmExpiries       map[string]int64 `json:"charm_expiries,omitempty"`
	SkillLearnReadyAt   int64            `json:"skill_learn_ready_at,omitempty"`
	SkillLearnLabel     string           `json:"skill_learn_label,omitempty"`
	SkillLearnMasterMap int              `json:"skill_learn_master_map,omitempty"`
	SkillLearnMasterNpc int              `json:"skill_learn_master_npc,omitempty"`
	CFlag               int              `json:"c_flag"`
	HasLuckyGrass bool       `json:"has_lucky_grass"`
	IsNewMember   bool       `json:"is_new_member"` // Còn mầm tìm SKH (isNewMember == 1)
	MamRemain     string     `json:"mam_remain"`    // Đếm ngược hạn mầm ("2 ngày 14 giờ")
	LuckPercent   int        `json:"luck_percent"`  // Tổng % May Mắn (phụ kiện + danh hiệu + Gohan + Cỏ)
	LuckDetail    string     `json:"luck_detail"`   // Chi tiết vd "PK:0% DH:20% Co:100%"
	TitleName     string     `json:"title_name"`    // Danh hiệu đang đeo (vd: Tay nhanh hơn não)
	TitleRemain   string     `json:"title_remain"`  // Thời gian còn lại của danh hiệu (vd: "6n 23g")
	TitleExpiryMs int64      `json:"title_expiry_ms"`
	BagUsed       int        `json:"bag_used"`
	BagMax        int        `json:"bag_max"`
	BoxUsed       int        `json:"box_used"`
	BoxMax        int        `json:"box_max"`
	SatBagCount   int        `json:"sat_bag_count,omitempty"` // Số vệ tinh mục tiêu còn trong hành trang
	SatMapCount   int        `json:"sat_map_count,omitempty"` // Số vệ tinh mục tiêu đang cắm trên khu hiện tại
	FSMState      string     `json:"fsm_state"` // IDLE | LOGIN | TRAVEL | ZONE | FARM | STORE | SELL | BUFF | DEAD | PAUSED | DONE | ERROR
	StatusText    string     `json:"status_text"`
	ActiveProxy   string     `json:"active_proxy"`
	BlackScreen   bool       `json:"black_screen"`
	Headless      bool       `json:"headless"`
	Loot          []LootItem `json:"loot"`
	SKHCount      int        `json:"skh_count"`
	StarCount     int        `json:"star_count"`
	StartedAt     int64      `json:"started_at"`
	LaunchSeq     uint64     `json:"launch_seq"`
	LastHeartbeat int64      `json:"last_heartbeat"`
	RestartCount  int        `json:"restart_count"`
	RamMB         int        `json:"ram_mb"`
	RamKB         int        `json:"ram_kb,omitempty"`
	SwarmTotalKB  int        `json:"swarm_total_kb,omitempty"`
	LastError     string     `json:"last_error"`
	RecentEvents  []string   `json:"recent_events,omitempty"`
}

// TimeWindow mô tả 1 ca chạy tự chọn trong ngày (HH:MM -> HH:MM, hỗ trợ vắt qua nửa đêm).
type TimeWindow struct {
	Start string `json:"start"`
	End   string `json:"end"`
}

// AccountRow ghép Account (config) + AccountRuntime (live) để trả 1 cục sạch cho UI.
type AccountRow struct {
	Account     Account        `json:"account"`
	Runtime     AccountRuntime `json:"runtime"`
	ServerName  string         `json:"server_name"`
	ProfileName string         `json:"profile_name"`
	ProxyLabel  string         `json:"proxy_label"`
	ProxyStatus string         `json:"proxy_status"`
}

// AppSettings lưu cài đặt toàn cục (VPS, Socket, Lịch ca, Bảo trì, Xả RAM, Telegram).
type AppSettings struct {
	SocketPort        int    `json:"socket_port"`
	UIPort            int    `json:"ui_port"`
	GameExePath       string `json:"game_exe_path"`
	MaxTabs           int    `json:"max_tabs"`
	WindowWidth       int    `json:"window_width"`
	WindowHeight      int    `json:"window_height"`
	AutoArrangeGrid   bool   `json:"auto_arrange_grid"`
	LoginDelayMinMs   int    `json:"login_delay_min_ms"`
	LoginDelayMaxMs   int    `json:"login_delay_max_ms"`
	MaxAccPerProxy    int    `json:"max_acc_per_proxy"`
	AutoRotateProxy   bool   `json:"auto_rotate_proxy"`
	StartupTimeoutSec int    `json:"startup_timeout_sec"`
	MaxRestarts10Min  int    `json:"max_restarts_10min"`
	MaxTabRamMB       int    `json:"max_tab_ram_mb"` // 0 = tắt; >0 = tự xả nhẹ & restart mềm khi vượt ngưỡng liên tục >= 3p lúc FARM

	ScheduleEnabled bool         `json:"schedule_enabled"`
	ScheduleWindows []TimeWindow `json:"schedule_windows"`

	MaintenanceEnabled bool   `json:"maintenance_enabled"`
	MaintenanceStart   string `json:"maintenance_start"` // "HH:MM"
	MaintenanceEnd     string `json:"maintenance_end"`   // "HH:MM"

	TelegramEnabled   bool   `json:"telegram_enabled"`
	TelegramBotToken  string `json:"telegram_bot_token"`
	TelegramChatID    string `json:"telegram_chat_id"`
	NotifyOnMilestone bool   `json:"notify_on_milestone"`
	NotifyOnSKH       bool   `json:"notify_on_skh"`
	NotifyOnFullSet   bool   `json:"notify_on_full_set"`
	NotifyOnBoxFull   bool   `json:"notify_on_box_full"`
	NotifyOnLowGem    bool   `json:"notify_on_low_gem"`
	NotifyOnProxyDie  bool   `json:"notify_on_proxy_die"`
	PrivacyMode       bool   `json:"privacy_mode"`

	CaptchaAutoSolve bool   `json:"captcha_auto_solve"`
	CaptchaURL       string `json:"captcha_url"`
	CaptchaAPIKey    string `json:"captcha_api_key"`
}

// LogEntry 1 dòng log sự kiện cho UI (không spam frame).
type LogEntry struct {
	Time      string `json:"time"`
	Level     string `json:"level"` // INFO | WARN | ERROR | LOOT
	Account   string `json:"account"`
	Message   string `json:"message"`
	Timestamp int64  `json:"timestamp"`
}

// DashboardSummary thống kê KPI trên thanh đầu trang.
type DashboardSummary struct {
	AutoRunning     bool   `json:"auto_running"`
	AutoRunMode     string `json:"auto_run_mode,omitempty"` // "" | "visible" | "headless"
	InMaintenance   bool   `json:"in_maintenance"`
	OutsideSchedule bool   `json:"outside_schedule"`
	MaintReason     string `json:"maint_reason"`
	UIPort          int    `json:"ui_port"`
	SyncLocked      bool   `json:"sync_locked,omitempty"`
	PrivacyMode     bool   `json:"privacy_mode"`
	TotalAccounts   int    `json:"total_accounts"`
	RunningTabs     int    `json:"running_tabs"`
	SwarmActive     int    `json:"swarm_active,omitempty"`
	SwarmRamKB      int    `json:"swarm_ram_kb,omitempty"`
	MaxTabs         int    `json:"max_tabs"`
	DoneAccounts    int    `json:"done_accounts"`
	WarningAccounts int    `json:"warning_accounts"`
	Moc1Count       int    `json:"moc1_count"`
	Moc2Count       int    `json:"moc2_count"`
	Moc3Count       int    `json:"moc3_count"`
	AvgProgressPct  int    `json:"avg_progress_pct"`
	TotalPowerRate  int64  `json:"total_power_rate"`
	TotalSKHItems   int    `json:"total_skh_items"`
	TotalStarItems  int    `json:"total_star_items"`
	CompleteSets    int    `json:"complete_sets"`
	LiveProxies     int    `json:"live_proxies"`
	TotalProxies    int    `json:"total_proxies"`
	ServerTimestamp int64  `json:"server_timestamp"`
}

// NowUnixMs trả Unix millisecond hiện tại.
func NowUnixMs() int64 {
	return time.Now().UnixMilli()
}
