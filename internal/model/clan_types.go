package model

// ClanTarget đại diện cho 1 Bang hội đích trong Dây Chuyền Bang (CĐ 1: Acc Chủ Bang, CĐ 2: List Tên Bang, CĐ 3: Tự Tạo Bang SLL).
type ClanTarget struct {
	ID              string `json:"id"`
	Mode            string `json:"mode"` // "leader_acc" | "manual_name" | "auto_created"
	ServerID        string `json:"server_id"`
	ClanID          int    `json:"clan_id"`
	ClanName        string `json:"clan_name"`
	LeaderAccountID string `json:"leader_account_id,omitempty"`
	LeaderUsername  string `json:"leader_username,omitempty"`
	LeaderCharName  string `json:"leader_char_name,omitempty"`
	CurrMember      int    `json:"curr_member"`
	MaxMember       int    `json:"max_member"`
	Quota            int      `json:"quota"`                        // Số clone cần nhét vào bang này
	AssignedCount    int      `json:"assigned_count"`               // Số clone đã phân bổ xin vào
	JoinedCount      int      `json:"joined_count"`                 // Số clone đã vào thành công (hoặc đã gửi đơn ở send_only)
	JoinedAccountIDs []string `json:"joined_account_ids,omitempty"` // Chống đếm trùng khi relog / send_only
	Status           string   `json:"status"`                       // "pending_probe" | "ready" | "accepting" | "full" | "done" | "error"
	ErrorMsg        string `json:"error_msg,omitempty"`
	UpdatedAt       int64  `json:"updated_at"`
}

// ClanPipelineConfig lưu cấu hình toàn cục cho Dây Chuyền Bang.
type ClanPipelineConfig struct {
	Enabled                bool `json:"enabled"`
	ClonesPerClan          int  `json:"clones_per_clan"`           // Mặc định 3 clone / bang
	MaxInflightPerClan     int  `json:"max_inflight_per_clan"`     // Tối đa N đơn xin vào đang chờ duyệt cùng lúc / bang (chống nổ bang, mặc định 2)
	JoinStaggerSec         int  `json:"join_stagger_sec"`          // Giãn nhịp gửi đơn giữa các clone cùng bang (giây, mặc định 3s)
	LeaderHeadless         bool `json:"leader_headless"`           // Mặc định true: mở Chủ Bang bằng Rust IOCP (~50KB/acc)
	LeaderAcceptAll        bool `json:"leader_accept_all"`         // false = chỉ duyệt đúng tên clone của tool; true = duyệt mọi đơn
	ManualWaitAccept       bool   `json:"manual_wait_accept"`        // Chế độ 2: false = gửi đơn xong xoay acc (send_only); true = chờ duyệt
	LeaderAcceptTimeoutSec int    `json:"leader_accept_timeout_sec"` // Timeout chờ duyệt tối đa trước khi đóng chủ bang (mặc định 90s)
	// Tự Tạo Bang SLL (tách biệt hoàn toàn với Tạo Bang lúc cày theo chuỗi NV trong Profile)
	AutoCreateMode        string `json:"auto_create_mode"`         // "off" | "gold_mule" | "daily_quest"
	AutoCreateTargetCount int    `json:"auto_create_target_count"` // 0 = không giới hạn; >0 = tạo tối đa N bang tự tạo / server
	AutoCreateNamePrefix  string `json:"auto_create_name_prefix"`  // Tiền tố tên bang (rỗng = lấy tên nhân vật)
	AutoCreateGoldNeed    int64  `json:"auto_create_gold_need"`    // Vàng tối thiểu tạo bang (mặc định 10.000)
	GoldMuleSpotMap       int    `json:"gold_mule_spot_map"`       // -1 = tự chọn Vách núi (42/43/44) theo hành tinh acc nhận
	GoldMuleZoneID        int    `json:"gold_mule_zone_id"`        // -1 = tự chọn khu trống 0 người
	DailyLevel            int    `json:"daily_level"`              // 0=Dễ, 1=Khó, 2=Siêu khó
	DailyDoMob            bool   `json:"daily_do_mob"`             // Làm NV đánh quái (map chưa mở tự hủy)
	DailyDoGold           bool   `json:"daily_do_gold"`            // Làm NV nhặt vàng
	DailyDoKill           bool   `json:"daily_do_kill"`            // Làm NV đánh người (gom dàn acc cờ đen đứng im)
	DailyDoThief          bool   `json:"daily_do_thief"`           // Làm NV săn ăn trộm
}

// GoldMuleRow hiển thị trạng thái live của Acc Nhả Vàng (AccountRole="gold_mule") trong tab Dây Chuyền Bang.
type GoldMuleRow struct {
	AccountID  string `json:"account_id"`
	Username   string `json:"username"`
	ServerID   string `json:"server_id"`
	ServerName string `json:"server_name"`
	CharName   string `json:"char_name"`
	Gold       int64  `json:"gold"`
	Running    bool   `json:"running"`
	Connected  bool   `json:"connected"`
	FSMState   string `json:"fsm_state"`
	StatusText string `json:"status_text"`
}

// ClanTargetRow kết hợp ClanTarget + trạng thái live của acc Chủ Bang và danh sách clone đang gắn vào bang.
type ClanTargetRow struct {
	Clan            ClanTarget `json:"clan"`
	ServerName      string     `json:"server_name"`
	LeaderRunning   bool       `json:"leader_running"`
	LeaderConnected bool       `json:"leader_connected"`
	LeaderFSMState  string     `json:"leader_fsm_state"`
	LeaderStatus    string     `json:"leader_status"`
	AssignedClones  []string   `json:"assigned_clones"`
}

// ClanPipelineSummary thống kê KPI cho tab Dây Chuyền Bang.
type ClanPipelineSummary struct {
	Enabled         bool `json:"enabled"`
	TotalClans      int  `json:"total_clans"`
	ReadyClans      int  `json:"ready_clans"`
	AcceptingClans  int  `json:"accepting_clans"`
	DoneClans       int  `json:"done_clans"`
	ErrorClans      int  `json:"error_clans"`
	TotalQuota      int  `json:"total_quota"`
	TotalAssigned   int  `json:"total_assigned"`
	TotalJoined      int    `json:"total_joined"`
	ClonesReadyPool  int    `json:"clones_ready_pool"`
	AutoCreateMode   string `json:"auto_create_mode"`
	AutoCreatedClans int    `json:"auto_created_clans"`
	GoldMulesTotal   int    `json:"gold_mules_total"`
	GoldMulesRunning int    `json:"gold_mules_running"`
}
