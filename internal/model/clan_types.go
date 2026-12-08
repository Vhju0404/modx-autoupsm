package model

// ClanTarget đại diện cho 1 Bang hội đích trong Dây Chuyền Bang (Chế độ 1: Acc Chủ Bang, Chế độ 2: List Tên Bang).
type ClanTarget struct {
	ID              string `json:"id"`
	Mode            string `json:"mode"` // "leader_acc" | "manual_name"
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
	ManualWaitAccept       bool `json:"manual_wait_accept"`        // Chế độ 2: false = gửi đơn xong xoay acc (send_only); true = chờ duyệt
	LeaderAcceptTimeoutSec int  `json:"leader_accept_timeout_sec"` // Timeout chờ duyệt tối đa trước khi đóng chủ bang (mặc định 90s)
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
	TotalJoined     int  `json:"total_joined"`
	ClonesReadyPool int  `json:"clones_ready_pool"`
}
