package manager

import (
	"context"
	"encoding/json"
	"fmt"
	"html"
	"io"
	"math/rand"
	"net"
	"os"
	"path/filepath"
	"sort"
	"strings"
	"sync"
	"time"

	"hteam/modx-autoskh/internal/launcher"
	"hteam/modx-autoskh/internal/loot"
	"hteam/modx-autoskh/internal/model"
	"hteam/modx-autoskh/internal/notify"
	"hteam/modx-autoskh/internal/protocol"
	"hteam/modx-autoskh/internal/proxy"
	"hteam/modx-autoskh/internal/store"
)

const maxLogEntries = 500

// Manager là bộ não điều phối đa tab, vòng đời tiến trình, Proxy, Watchdog & Telegram.
type Manager struct {
	store    *store.Store
	hub      *protocol.Hub
	telegram *notify.TelegramClient
	swarm    *launcher.SwarmDaemon

	mu                 sync.RWMutex
	runtimes           map[string]*model.AccountRuntime
	desiredRunning     map[string]bool        // Giữ 24/7: mọi tab đã bấm Chạy tự mở lại khi tắt/lag/crash cho tới khi bấm Dừng!
	explicitlyStopped  map[string]bool        // Acc đã bị chủ động Dừng — chặn telemetry/hello trễ hồi sinh Running=true
	restartTimes       map[string][]time.Time // Circuit breaker: đếm số lần restart trong 10 phút
	fatalErrors        map[string]string      // Chặn auto-reopen khi sai mật khẩu / bị khóa acc
	knownLootCounts    map[string]map[string]int
	ramHighSince       map[string]time.Time // Mốc bắt đầu vượt ngưỡng RAM liên tục (chốt chặn 3 phút chống tắt oan)
	loginStuckSince    map[string]time.Time // Mốc bắt đầu kẹt trạng thái LOGIN liên tục dù vẫn còn nhịp tim IPC
	ramLastTrimAt      map[string]time.Time // Mốc gần nhất đã xả RAM nhẹ cho tab
	headlessLastTrimAt map[string]time.Time // Mốc gần nhất trim nhẹ WorkingSet cho tab Headless (mỗi 90s)
	launchModeOverride  map[string]string    // Ghi đè tạm chế độ mở tab: "headless" | "visible" (giữ xuyên Watchdog tới khi bấm Dừng)
	peekReturnHeadless  map[string]bool      // Acc đang soi nhanh 1 tab từ Headless -> đóng cửa sổ X tự lặn lại về Rust ngầm
	blackScreenCmdAt    map[string]time.Time // Mốc Go vừa chủ động ẩn/hiện cửa sổ (chặn telemetry trễ ghi đè ngược)
	launching           map[string]bool      // Khóa chống mở trùng 2 tiến trình cho cùng 1 acc (double-click / chuyển chế độ / Watchdog)
	startBatchPending   map[string]bool      // Acc đã nhận slot mở ngay trong lượt bấm hàng loạt (tránh Watchdog mở trùng)
	startQueue          []string             // Hàng đợi FIFO khi số acc chọn chạy vượt quá MaxTabs
	startQueueSet       map[string]bool      // Tra cứu O(1) acc đang xếp hàng đợi luồng
	dataSyncSoftReopens map[string]int       // Đếm số lần mở lại tab mềm do lỗi đồng bộ data (tối đa 3 lần trước khi tính Circuit Breaker)
	ipLimitRetries      map[string]int       // Đếm số lần gặp lỗi tạo NV (6)/(9) trên IP/session hiện tại
	stickyMu            sync.Mutex           // Khóa riêng cho bản đồ Sticky Session proxy (không bao giờ lồng khóa với m.mu)
	stickySessions      map[string]string    // accountID -> mã session Sticky hiện tại (giữ nguyên khi cày, chỉ xoay ở pha tạo NV khi dính (6)/(9))
	lastLaunchByIP      map[string]time.Time // Giãn nhịp bắt tay login theo từng IP/Proxy (tránh 5 tab chung IP nhà bị Teamobi phạt Xin chờ 30s / lỗi đồng bộ data)
	zoneSpreadAt        map[string]time.Time // Mốc gần nhất điều phối giãn khu tự động khi > 3 clone chung 1 khu
	nextLaunchSeq       uint64               // Thứ tự mở tab tăng dần: tab cũ lên trước, tab mới ra sau
	arrangeMu          sync.Mutex
	arrangePending     bool
	arrangeFront       bool
	arrangeRunMu       sync.Mutex
	lastRamSampleAt    time.Time
	autoRunning        bool
	autoRunMode        string // "" (theo Profile) | "visible" (hiện tab) | "headless" (ẩn tab Rust IOCP)
	inMaintenance      bool
	outsideSchedule    bool
	maintReason        string
	dynamicMaintActive bool
	dynamicMaintUntil  time.Time
	lastMaintProbeAt   time.Time
	maintProbeInFlight bool
	lastMaintCheckAt    time.Time
	lastMaintWakeAt     time.Time
	lastSweepAt         time.Time
	nextLaunchAt        time.Time
	logs                []model.LogEntry
	onStateChanged      func()
	clanCoordMu         sync.Mutex
	clanReadyPool       map[string]int64
	leaderCloseGen      map[string]uint64
	leaderIDs           map[string]bool
	lastClanAssignAt    map[string]int64
	profileClanBadUntil map[string]int64
	activeAutoCreators  map[string]int64
	goldPumpSessions   map[string]*goldPumpSession
	pvpKillSessions    map[string]*pvpKillSession
	squadClans         map[string]*squadClanState
	squadActiveFounder map[string]string
	squadExtraFounders map[string][]string
	dailyExhaustedDay  map[string]string
	groupFarms         map[string]*groupFarmState
	groupFarmLastSig   map[string]string
	challengeSessions  map[string]*challengeSession
	challengeDummies   map[string]*ephemChallengeDummy

	ctx    context.Context
	cancel context.CancelFunc
}

func New(st *store.Store, onStateChanged func()) *Manager {
	ctx, cancel := context.WithCancel(context.Background())
	m := &Manager{
		store:          st,
		telegram:       notify.NewTelegramClient(),
		runtimes:          make(map[string]*model.AccountRuntime),
		desiredRunning:    make(map[string]bool),
		explicitlyStopped: make(map[string]bool),
		restartTimes:      make(map[string][]time.Time),
		fatalErrors:        make(map[string]string),
		knownLootCounts:    make(map[string]map[string]int),
		ramHighSince:       make(map[string]time.Time),
		loginStuckSince:    make(map[string]time.Time),
		ramLastTrimAt:      make(map[string]time.Time),
		headlessLastTrimAt: make(map[string]time.Time),
		launchModeOverride:  make(map[string]string),
		peekReturnHeadless:  make(map[string]bool),
		blackScreenCmdAt:    make(map[string]time.Time),
		launching:           make(map[string]bool),
		startBatchPending:   make(map[string]bool),
		startQueue:          make([]string, 0, 32),
		startQueueSet:       make(map[string]bool),
		dataSyncSoftReopens: make(map[string]int),
		ipLimitRetries:      make(map[string]int),
		stickySessions:      make(map[string]string),
		lastLaunchByIP:      make(map[string]time.Time),
		zoneSpreadAt:        make(map[string]time.Time),
		clanReadyPool:       make(map[string]int64),
		leaderCloseGen:      make(map[string]uint64),
		leaderIDs:           make(map[string]bool),
		lastClanAssignAt:    make(map[string]int64),
		profileClanBadUntil: make(map[string]int64),
		activeAutoCreators:  make(map[string]int64),
		goldPumpSessions:    make(map[string]*goldPumpSession),
		pvpKillSessions:     make(map[string]*pvpKillSession),
		groupFarms:          make(map[string]*groupFarmState),
		groupFarmLastSig:    make(map[string]string),
		challengeSessions:   make(map[string]*challengeSession),
		challengeDummies:    make(map[string]*ephemChallengeDummy),
		logs:                make([]model.LogEntry, 0, maxLogEntries),
		onStateChanged: onStateChanged,
		ctx:            ctx,
		cancel:         cancel,
	}

	cfg := st.GetSettings()
	m.swarm = launcher.NewSwarmDaemon(m.handleSwarmAccountExit)
	m.hub = protocol.NewHub(cfg.SocketPort, protocol.Handlers{
		ValidateHello: m.validateHello,
		OnHello:       m.handleHello,
		OnTelemetry:   m.handleTelemetry,
		OnEvent:       m.handleEvent,
		OnCaptcha:     m.handleCaptcha,
		OnDisconnect:  m.handleDisconnect,
	})
	return m
}

func (m *Manager) Start() error {
	if err := m.hub.Start(m.ctx); err != nil {
		m.addLog("ERROR", "SYSTEM", err.Error())
		return err
	}
	cfg := m.store.GetSettings()
	m.addLog("INFO", "SYSTEM", fmt.Sprintf("Socket NDJSON sẵn sàng tại 127.0.0.1:%d", cfg.SocketPort))
	go m.supervisorLoop()
	return nil
}

func (m *Manager) Stop() {
	m.SetAutoRunning(false)
	m.StopAllTabs()
	if m.swarm != nil {
		m.swarm.Shutdown()
	}
	m.cancel()
	m.hub.Close()
}

func normalizeRunMode(mode string) string {
	switch strings.ToLower(strings.TrimSpace(mode)) {
	case "headless":
		return "headless"
	case "visible":
		return "visible"
	default:
		return ""
	}
}

func (m *Manager) SetAutoRunning(on bool) {
	m.SetAutoRunningWithMode(on, "")
}

func (m *Manager) SetAutoRunningWithMode(on bool, mode string) {
	normMode := ""
	if on {
		normMode = normalizeRunMode(mode)
	}
	m.mu.Lock()
	m.autoRunning = on
	m.autoRunMode = normMode
	m.nextLaunchAt = time.Time{}
	m.mu.Unlock()
	if on {
		switch normMode {
		case "headless":
			m.addLog("INFO", "SYSTEM", "Bật chế độ tự động xoay vòng dàn acc (👻 Chạy ẩn tab · Rust IOCP)")
		case "visible":
			m.addLog("INFO", "SYSTEM", "Bật chế độ tự động xoay vòng dàn acc (👁 Chạy hiện tab)")
		default:
			m.addLog("INFO", "SYSTEM", "Bật chế độ tự động quản lý & xoay vòng dàn acc")
		}
	} else {
		m.addLog("INFO", "SYSTEM", "Tạm dừng tự động mở thêm tab")
	}
	m.notifyUI()
}

func (m *Manager) AutoRunMode() string {
	m.mu.RLock()
	defer m.mu.RUnlock()
	return m.autoRunMode
}

func (m *Manager) IsAutoRunning() bool {
	m.mu.RLock()
	defer m.mu.RUnlock()
	return m.autoRunning
}

// StartAccounts mở 1 hoặc nhiều tài khoản được chọn (giãn nhịp jitter trong goroutine, theo mặc định Profile).
func effectiveMaxTabs(cfg model.AppSettings) int {
	n := cfg.MaxTabs
	if n <= 0 {
		n = 5
	}
	capLimit := 100
	if launcher.IsSwarmAvailable(cfg.GameExePath) {
		capLimit = 2000
	}
	if n > capLimit {
		n = capLimit
	}
	return n
}

func (m *Manager) isSwarmPID(pid int) bool {
	if m.swarm == nil || pid <= 0 {
		return false
	}
	spid := m.swarm.PID()
	return spid > 0 && pid == spid
}

func (m *Manager) isAccountAliveLocked(accountID string, rt *model.AccountRuntime) bool {
	if rt == nil {
		return false
	}
	if m.swarm != nil && m.swarm.IsAccountActive(accountID) {
		return true
	}
	if m.isSwarmPID(rt.PID) {
		return false
	}
	return rt.PID > 0 && launcher.IsProcessAlive(rt.PID)
}

func (m *Manager) handleSwarmAccountExit(accountID, reason string) {
	m.hub.Disconnect(accountID)
	isFatal := strings.HasPrefix(reason, "FatalAuth(")
	fatalMsg := strings.TrimSuffix(strings.TrimPrefix(reason, "FatalAuth("), ")")
	m.mu.Lock()
	if isFatal {
		delete(m.desiredRunning, accountID)
		m.removeFromQueueLocked(accountID)
		if fatalMsg == "" {
			fatalMsg = reason
		}
		if !strings.HasPrefix(accountID, "ephem_pvp_") {
			m.fatalErrors[accountID] = fatalMsg
		}
	}
	if rt, ok := m.runtimes[accountID]; ok && rt != nil && (m.isSwarmPID(rt.PID) || rt.Headless || strings.Contains(reason, "daemon exited")) {
		rt.Running = false
		rt.Connected = false
		rt.PID = 0
		rt.HWND = 0
		rt.RamMB = 0
		rt.RamKB = 0
		rt.SwarmTotalKB = 0
		if isFatal {
			rt.FSMState = "ERROR"
			rt.LastError = fatalMsg
			rt.StatusText = fatalMsg
		} else if rt.FSMState != "DONE" && rt.FSMState != "ERROR" {
			rt.FSMState = "IDLE"
			if reason != "" {
				rt.StatusText = reason
			}
		}
	}
	m.mu.Unlock()
	m.onClanClientDisconnect(accountID)
	m.onChallengeClientDisconnect(accountID)
	m.notifyUI()
}

func (m *Manager) activeSlotsLocked() int {
	seen := make(map[string]bool, len(m.runtimes)+len(m.desiredRunning)+len(m.startBatchPending))
	for id, rt := range m.runtimes {
		if rt != nil && rt.Running && !m.leaderIDs[id] {
			seen[id] = true
		}
	}
	for id, on := range m.launching {
		if on && !m.leaderIDs[id] {
			seen[id] = true
		}
	}
	for id, on := range m.desiredRunning {
		if on && !m.leaderIDs[id] {
			seen[id] = true
		}
	}
	for id, on := range m.startBatchPending {
		if on && !m.leaderIDs[id] {
			seen[id] = true
		}
	}
	return len(seen)
}

func (m *Manager) removeFromQueueLocked(id string) {
	delete(m.startBatchPending, id)
	if !m.startQueueSet[id] {
		return
	}
	delete(m.startQueueSet, id)
	for i := 0; i < len(m.startQueue); i++ {
		if m.startQueue[i] == id {
			m.startQueue = append(m.startQueue[:i], m.startQueue[i+1:]...)
			i--
		}
	}
}

func (m *Manager) clearQueueLocked() {
	for id := range m.startQueueSet {
		if rt, ok := m.runtimes[id]; ok && rt != nil && !rt.Running && strings.HasPrefix(rt.StatusText, "⏳ Chờ luồng") {
			rt.StatusText = "Đã hủy hàng đợi"
		}
	}
	m.startQueue = m.startQueue[:0]
	m.startQueueSet = make(map[string]bool)
	m.startBatchPending = make(map[string]bool)
}

func (m *Manager) enqueueLocked(id string, maxTabs int) bool {
	if m.startQueueSet[id] {
		return false
	}
	m.startQueue = append(m.startQueue, id)
	m.startQueueSet[id] = true
	rt := m.getOrCreateRuntimeLocked(id)
	if !rt.Running && rt.FSMState != "DONE" {
		rt.FSMState = "IDLE"
		rt.StatusText = fmt.Sprintf("⏳ Chờ luồng (tối đa %d tab)...", maxTabs)
	}
	return true
}

func (m *Manager) planBatchStart(ids []string, mode string) (immediate []string, queued int) {
	cfg := m.store.GetSettings()
	maxTabs := effectiveMaxTabs(cfg)

	m.mu.Lock()
	avail := maxTabs - m.activeSlotsLocked()
	if avail < 0 {
		avail = 0
	}
	immediate = make([]string, 0, len(ids))
	seen := make(map[string]bool, len(ids))
	allocated := 0
	skippedDone := 0
	for _, id := range ids {
		if id == "" || seen[id] {
			continue
		}
		seen[id] = true
		acc, okAcc := m.store.GetAccountByID(id)
		if !okAcc {
			continue
		}
		if acc.Done {
			skippedDone++
			delete(m.desiredRunning, id)
			m.removeFromQueueLocked(id)
			if rtD, okD := m.runtimes[id]; okD && rtD != nil && !rtD.Running {
				rtD.FSMState = "DONE"
				if acc.DoneReason != "" {
					rtD.StatusText = acc.DoneReason
				}
			}
			continue
		}
		if mode == "" {
			delete(m.launchModeOverride, id)
		} else {
			m.launchModeOverride[id] = mode
		}
		rt, ok := m.runtimes[id]
		alreadySlotted := (ok && rt != nil && rt.Running) || m.launching[id] || m.desiredRunning[id] || m.startBatchPending[id]
		if alreadySlotted {
			if mode != "" {
				if !m.launching[id] && (!ok || rt == nil || !rt.Running) {
					m.startBatchPending[id] = true
				}
				immediate = append(immediate, id)
			} else if ok && rt != nil && !rt.Running {
				if !m.launching[id] {
					m.startBatchPending[id] = true
				}
				immediate = append(immediate, id)
			}
			continue
		}
		m.removeFromQueueLocked(id)
		if allocated < avail {
			m.startBatchPending[id] = true
			allocated++
			r := m.getOrCreateRuntimeLocked(id)
			if !r.Running {
				r.FSMState = "LOGIN"
				r.StatusText = "⏳ Chuẩn bị mở tab..."
			}
			immediate = append(immediate, id)
		} else {
			if m.enqueueLocked(id, maxTabs) {
				queued++
			}
		}
	}
	m.mu.Unlock()
	if skippedDone > 0 {
		m.addLog("INFO", "SYSTEM", fmt.Sprintf("⏭ Tự bỏ qua %d acc ĐÃ ĐẠT MỐC (bấm ↺ Cày lại nếu muốn chạy tiếp)", skippedDone))
		m.notifyUI()
	}
	if queued > 0 {
		m.addLog("INFO", "SYSTEM", fmt.Sprintf("🚦 Giới hạn %d luồng: mở ngay %d acc, xếp %d acc vào hàng chờ", maxTabs, allocated, queued))
		m.notifyUI()
	}
	return immediate, queued
}

// OnMaxTabsChanged cập nhật lại nhịp hàng đợi ngay khi người dùng tăng/giảm số luồng trên giao diện.
func (m *Manager) OnMaxTabsChanged() {
	cfg := m.store.GetSettings()
	maxTabs := effectiveMaxTabs(cfg)
	m.mu.Lock()
	m.nextLaunchAt = time.Time{}
	for id := range m.startQueueSet {
		if rt, ok := m.runtimes[id]; ok && rt != nil && !rt.Running {
			rt.StatusText = fmt.Sprintf("⏳ Chờ luồng (tối đa %d tab)...", maxTabs)
		}
	}
	qLen := len(m.startQueue)
	m.mu.Unlock()
	if qLen > 0 {
		m.addLog("INFO", "SYSTEM", fmt.Sprintf("🚀 Đổi giới hạn chạy → %d luồng (còn %d acc trong hàng chờ)", maxTabs, qLen))
	}
	m.notifyUI()
}

func (m *Manager) StartAccounts(ids []string) {
	immediate, _ := m.planBatchStart(ids, "")
	if len(immediate) == 0 {
		return
	}
	go func() {
		defer func() {
			m.mu.Lock()
			for _, id := range immediate {
				delete(m.startBatchPending, id)
			}
			m.mu.Unlock()
		}()
		cfg := m.store.GetSettings()
		const maxParallelLaunch = 8
		sem := make(chan struct{}, maxParallelLaunch)
		var wg sync.WaitGroup
		var visMu sync.Mutex
		anyVisible := false
		for _, id := range immediate {
			m.mu.Lock()
			stillPending := m.startBatchPending[id]
			delete(m.startBatchPending, id)
			if !stillPending || m.launching[id] {
				m.mu.Unlock()
				continue
			}
			m.launching[id] = true
			m.mu.Unlock()
			wg.Add(1)
			go func(accID string) {
				defer wg.Done()
				defer func() {
					m.mu.Lock()
					delete(m.launching, accID)
					m.mu.Unlock()
				}()
				select {
				case sem <- struct{}{}:
					defer func() { <-sem }()
				case <-m.ctx.Done():
					return
				}
				if err := m.startOneInternal(accID, true); err != nil {
					m.addLog("ERROR", accID, err.Error())
				} else {
					m.mu.RLock()
					isVis := false
					if rt, ok := m.runtimes[accID]; ok && rt != nil && !rt.Headless && !rt.BlackScreen {
						isVis = true
					}
					m.mu.RUnlock()
					if isVis {
						visMu.Lock()
						anyVisible = true
						visMu.Unlock()
					}
				}
			}(id)
		}
		wg.Wait()
		if anyVisible && cfg.AutoArrangeGrid {
			m.triggerAutoArrangeFront(1200 * time.Millisecond)
		}
	}()
}

// StartHeadless mở (hoặc chuyển từ có hình sang) 1 hoặc nhiều tài khoản ở chế độ TREO NGẦM KHÔNG CỬA SỔ (Headless VPS).
func (m *Manager) StartHeadless(ids []string) {
	immediate, _ := m.planBatchStart(ids, "headless")
	if len(immediate) == 0 {
		return
	}
	go func() {
		defer func() {
			m.mu.Lock()
			for _, id := range immediate {
				delete(m.startBatchPending, id)
			}
			m.mu.Unlock()
		}()
		const maxParallelLaunch = 8
		sem := make(chan struct{}, maxParallelLaunch)
		var wg sync.WaitGroup
		for _, id := range immediate {
			m.mu.Lock()
			if m.launching[id] {
				delete(m.startBatchPending, id)
				m.mu.Unlock()
				continue
			}
			rt, ok := m.runtimes[id]
			wasVisibleRunning := ok && rt.Running && !rt.Headless
			pending := m.startBatchPending[id]
			delete(m.startBatchPending, id)
			if !pending && !wasVisibleRunning {
				m.mu.Unlock()
				continue
			}
			m.launching[id] = true
			m.launchModeOverride[id] = "headless"
			delete(m.peekReturnHeadless, id)
			m.desiredRunning[id] = true
			m.mu.Unlock()

			wg.Add(1)
			go func(accID string, wasVis bool) {
				defer wg.Done()
				defer func() {
					m.mu.Lock()
					delete(m.launching, accID)
					m.mu.Unlock()
				}()
				select {
				case sem <- struct{}{}:
					defer func() { <-sem }()
				case <-m.ctx.Done():
					return
				}
				if wasVis {
					m.stopOneInternal(accID, "Đang chuyển sang treo ngầm Headless...", true)
					select {
					case <-time.After(1800 * time.Millisecond):
					case <-m.ctx.Done():
						return
					}
					if !m.shouldContinueDelayedLaunch(accID) {
						return
					}
				}
				m.ResetCircuitBreaker([]string{accID})
				if err := m.startOneInternal(accID, true); err != nil {
					m.addLog("ERROR", accID, err.Error())
				}
			}(id, wasVisibleRunning)
		}
		wg.Wait()
	}()
}

// PeekAccount mở nhanh 1 acc đang chạy ngầm Headless lên cửa sổ 30FPS để soi/cầm tay;
// khi người dùng bấm X đóng cửa sổ game, Watchdog tự cho acc lặn lại về Rust IOCP ngầm.
func (m *Manager) PeekAccount(id string) {
	if strings.TrimSpace(id) == "" {
		return
	}
	m.startVisibleInternal([]string{id}, true)
}

// StartVisible mở (hoặc khôi phục/khởi động lại từ Headless) 1 hoặc nhiều tài khoản ở chế độ CÓ CỬA SỔ để người dùng cầm tay.
func (m *Manager) StartVisible(ids []string) {
	m.startVisibleInternal(ids, false)
}

func (m *Manager) startVisibleInternal(ids []string, isPeek bool) {
	immediate, _ := m.planBatchStart(ids, "visible")
	if len(immediate) == 0 {
		return
	}
	go func() {
		defer func() {
			m.mu.Lock()
			for _, id := range immediate {
				delete(m.startBatchPending, id)
			}
			m.mu.Unlock()
		}()
		cfg := m.store.GetSettings()
		const maxParallelLaunch = 8
		sem := make(chan struct{}, maxParallelLaunch)
		var wg sync.WaitGroup
		for _, id := range immediate {
			m.mu.Lock()
			if m.launching[id] {
				delete(m.startBatchPending, id)
				m.mu.Unlock()
				continue
			}
			rt, ok := m.runtimes[id]
			wasHeadlessRunning := ok && rt.Running && rt.Headless
			wasVisibleRunning := ok && rt.Running && !rt.Headless
			pending := m.startBatchPending[id]
			delete(m.startBatchPending, id)
			if !pending && !wasHeadlessRunning && !wasVisibleRunning {
				m.mu.Unlock()
				continue
			}
			m.launching[id] = true
			m.launchModeOverride[id] = "visible"
			armPeekReturn := isPeek && wasHeadlessRunning
			// Chưa gắn cờ peekReturnHeadless trước khi stopOneInternal tắt bản Headless,
			// tránh handleDisconnect của phiên Rust cũ kích hoạt nhầm returnToHeadless.
			delete(m.peekReturnHeadless, id)
			curPID := 0
			curHWND := uintptr(0)
			curStartedAt := int64(0)
			if wasVisibleRunning {
				curPID = rt.PID
				curHWND = rt.HWND
				curStartedAt = rt.StartedAt
			}
			m.desiredRunning[id] = true
			m.mu.Unlock()

			wg.Add(1)
			go func(accID string, wasHeadless, wasVisible, shouldArmPeek bool, pid int, hwnd uintptr, startedAt int64) {
				defer wg.Done()
				defer func() {
					m.mu.Lock()
					delete(m.launching, accID)
					m.mu.Unlock()
				}()
				select {
				case sem <- struct{}{}:
					defer func() { <-sem }()
				case <-m.ctx.Done():
					return
				}
				if wasVisible && pid > 0 && launcher.IsProcessAlive(pid) {
					h := hwnd
					if !launcher.IsWindowValid(h) {
						h = launcher.FindAnyMainWindowByPID(pid)
					}
					if h != 0 && launcher.IsWindowValid(h) {
						m.mu.Lock()
						if rt2, exists := m.runtimes[accID]; exists {
							rt2.HWND = h
							rt2.BlackScreen = false
						}
						m.blackScreenCmdAt[accID] = time.Now()
						m.mu.Unlock()
						_ = m.hub.SendTo(accID, protocol.ServerCmd{
							Cmd:  "set_black_screen",
							Data: map[string]bool{"enabled": false},
						})
						launcher.ShowAndRaiseWindow(h)
						m.notifyUI()
						return
					}
					if startedAt > 0 && model.NowUnixMs()-startedAt > 4000 {
						m.stopOneInternal(accID, "Mở lại cửa sổ game có hình...", true)
						select {
						case <-time.After(1500 * time.Millisecond):
						case <-m.ctx.Done():
							return
						}
						if !m.shouldContinueDelayedLaunch(accID) {
							return
						}
					} else {
						return
					}
				}
				if wasHeadless {
					m.stopOneInternal(accID, "Đang chuyển sang chế độ có hình...", true)
					select {
					case <-time.After(1800 * time.Millisecond):
					case <-m.ctx.Done():
						return
					}
					if !m.shouldContinueDelayedLaunch(accID) {
						return
					}
				}
				m.ResetCircuitBreaker([]string{accID})
				if err := m.startOneInternal(accID, true); err != nil {
					m.addLog("ERROR", accID, err.Error())
				} else if shouldArmPeek {
					m.mu.Lock()
					if m.desiredRunning[accID] {
						m.peekReturnHeadless[accID] = true
					}
					m.mu.Unlock()
				}
			}(id, wasHeadlessRunning, wasVisibleRunning, armPeekReturn, curPID, curHWND, curStartedAt)
		}
		wg.Wait()
		if cfg.AutoArrangeGrid {
			m.triggerAutoArrangeFront(1200 * time.Millisecond)
		}
	}()
}

// StartOne khởi chạy 1 tab tài khoản cụ thể.
func (m *Manager) StartOne(accountID string) error {
	return m.startOneInternal(accountID, false)
}

func (m *Manager) startOneInternal(accountID string, alreadyLockedLaunch bool) error {
	if !store.RuntimeIntegrityOK() {
		return fmt.Errorf("phát hiện bản cài đặt đã bị chỉnh sửa — dừng khởi chạy")
	}
	acc, ok := m.store.GetAccountByID(accountID)
	if !ok {
		return fmt.Errorf("không tìm thấy tài khoản %s", accountID)
	}
	if acc.Done {
		m.mu.Lock()
		delete(m.desiredRunning, accountID)
		m.removeFromQueueLocked(accountID)
		if !alreadyLockedLaunch {
			delete(m.launching, accountID)
		}
		if rt, okRt := m.runtimes[accountID]; okRt && rt != nil && !rt.Running {
			rt.FSMState = "DONE"
			if acc.DoneReason != "" {
				rt.StatusText = acc.DoneReason
			}
		}
		m.mu.Unlock()
		return nil
	}
	m.mu.Lock()
	if !alreadyLockedLaunch {
		if m.launching[accountID] {
			m.mu.Unlock()
			return nil
		}
		m.launching[accountID] = true
		defer func() {
			m.mu.Lock()
			delete(m.launching, accountID)
			m.mu.Unlock()
		}()
	}
	rt := m.getOrCreateRuntimeLocked(accountID)
	if rt.Running && m.isAccountAliveLocked(accountID, rt) {
		m.mu.Unlock()
		return nil
	}
	modeOverride := m.launchModeOverride[accountID]
	if modeOverride == "" && m.autoRunning {
		modeOverride = m.autoRunMode
	}
	nowPre := model.NowUnixMs()
	delete(m.fatalErrors, accountID)
	delete(m.explicitlyStopped, accountID)
	m.desiredRunning[accountID] = true
	if isAuxRole(acc.AccountRole) {
		m.leaderIDs[accountID] = true
	} else {
		delete(m.leaderIDs, accountID)
	}
	// Xóa sạch trạng thái phiên cũ TRƯỚC khi mở process (để nếu client kết nối Socket cực nhanh trước khi quét xong HWND cũng không bị ghi đè!)
	rt.Running = true
	rt.Connected = false
	rt.PID = 0
	rt.HWND = 0
	rt.StartedAt = nowPre
	m.nextLaunchSeq++
	mySeq := m.nextLaunchSeq
	rt.LaunchSeq = mySeq
	rt.LastHeartbeat = nowPre
	rt.CharName = ""
	rt.MapID = 0
	rt.MapName = ""
	rt.ZoneID = 0
	rt.ZonePlayers = 0
	rt.ZoneMax = 0
	rt.CX = 0
	rt.CY = 0
	rt.InPrivateMap = false
	rt.TicketRemain = ""
	rt.LastExpSec = -1
	rt.HitsPerMin = 0
	rt.TotalHits = 0
	rt.TargetMob = ""
	rt.ActiveSkill = ""
	rt.HP = 0
	rt.HPMax = 0
	rt.MP = 0
	rt.MPMax = 0
	rt.Power = 0
	rt.Potential = 0
	rt.HPGoc = 0
	rt.MPGoc = 0
	rt.SDGoc = 0
	rt.TaskID = 0
	rt.TaskIndex = 0
	rt.TaskTitle = ""
	rt.ProgressPct = 0
	rt.PowerPerMin = 0
	rt.BagUsed = 0
	rt.BagMax = 0
	rt.BoxUsed = 0
	rt.BoxMax = 0
	rt.RamMB = 0
	rt.FSMState = "LOGIN"
	rt.LastError = ""
	m.mu.Unlock()

	cfg := m.store.GetSettings()
	sv, _ := m.store.GetServerByID(acc.ServerID)
	prof, _ := m.store.GetProfileByID(acc.ProfileID)
	headless := prof.HeadlessMode
	if isAuxRole(acc.AccountRole) && modeOverride == "" {
		headless = m.store.GetClanConfig().LeaderHeadless
	}
	if modeOverride == "headless" {
		headless = true
	} else if modeOverride == "visible" {
		headless = false
	}
	hideWindow := prof.BlackScreenVPS && !headless && modeOverride != "visible"
	profForLaunch := prof
	if !headless {
		profForLaunch.HeadlessMode = false
		profForLaunch.BlackScreenVPS = hideWindow
	}

	proxyStr, proxyType, proxyLabel, prxErr := m.resolveProxyForAccount(acc, cfg)
	if prxErr != nil {
		m.mu.Lock()
		delete(m.desiredRunning, accountID)
		m.removeFromQueueLocked(accountID)
		m.fatalErrors[accountID] = prxErr.Error()
		rtErr := m.getOrCreateRuntimeLocked(accountID)
		if rtErr.LaunchSeq == mySeq {
			rtErr.Running = false
			rtErr.Connected = false
			rtErr.PID = 0
			rtErr.HWND = 0
			rtErr.LaunchSeq = 0
			rtErr.FSMState = "ERROR"
			rtErr.LastError = prxErr.Error()
			rtErr.StatusText = prxErr.Error()
		}
		m.mu.Unlock()
		m.addLog("ERROR", acc.Username, "Chặn mở tab (Proxy Fail-Closed): "+prxErr.Error())
		m.notifyUI()
		return prxErr
	}

	// Giãn nhịp mở tab trên cùng 1 IP/Proxy (>= 3.8s/tab) để tránh Teamobi phạt "Xin chờ 30s" & "Không thể đồng bộ dữ liệu"
	if ipWait := m.reserveSameIPSlot(proxyStr); ipWait > 0 {
		m.mu.Lock()
		if rtW, okW := m.runtimes[accountID]; okW && rtW.CharName == "" {
			rtW.StatusText = fmt.Sprintf("Chờ giãn nhịp IP (%ds) tránh lỗi đồng bộ data...", int((ipWait+500*time.Millisecond)/time.Second))
		}
		m.mu.Unlock()
		m.notifyUI()
		select {
		case <-time.After(ipWait):
		case <-m.ctx.Done():
			return nil
		}
		// Nếu người dùng đã bấm Dừng/Xóa trong lúc chờ giãn nhịp -> hủy mở tab sạch
		_, stillExists := m.store.GetAccountByID(accountID)
		m.mu.Lock()
		rtC, okC := m.runtimes[accountID]
		stillWanted := stillExists && m.desiredRunning[accountID] && !m.explicitlyStopped[accountID] && okC && rtC != nil && rtC.LaunchSeq == mySeq
		if !stillWanted && okC && rtC != nil && rtC.PID == 0 && rtC.LaunchSeq == mySeq {
			rtC.Running = false
			rtC.LaunchSeq = 0
			if rtC.FSMState != "DONE" && rtC.FSMState != "ERROR" {
				rtC.FSMState = "IDLE"
			}
		}
		m.mu.Unlock()
		if !stillWanted {
			return nil
		}
	}

	launchSpec := launcher.LaunchSpec{
		GameExePath:  cfg.GameExePath,
		RuntimeDir:   m.store.RuntimeDir(),
		Account:      acc,
		Server:       sv,
		Profile:      profForLaunch,
		ProxyStr:     proxyStr,
		ProxyType:    proxyType,
		SocketPort:   cfg.SocketPort,
		WindowWidth:  cfg.WindowWidth,
		WindowHeight: cfg.WindowHeight,
		Headless:     headless,
		HideWindow:   hideWindow,
		PrivacyMode:  cfg.PrivacyMode,
		DisplayAlias: m.accountDisplayAlias(acc.ID),
		TitlePrefix:  store.WindowTitlePrefix(),
		ClanJoinMode: m.resolveClanJoinMode(acc),
		LaunchSeq:    mySeq,
		OnWindowReady: func(readyPID int, readyHWND uintptr) {
			m.mu.Lock()
			if rtW, okW := m.runtimes[accountID]; okW && rtW != nil && rtW.PID == readyPID {
				rtW.HWND = readyHWND
			}
			m.mu.Unlock()
			if !headless && !hideWindow && m.store.GetSettings().AutoArrangeGrid {
				m.triggerAutoArrangeFront(250 * time.Millisecond)
			}
		},
	}

	var res launcher.LaunchResult
	var err error
	usedSwarm := false
	if headless && m.swarm != nil && launcher.IsSwarmAvailable(cfg.GameExePath) {
		m.mu.Lock()
		if rtPre, okPre := m.runtimes[accountID]; okPre && rtPre != nil && rtPre.LaunchSeq == mySeq {
			rtPre.Headless = true
		}
		m.mu.Unlock()
		var spid int
		spid, err = m.swarm.StartAccount(launchSpec)
		if err == nil {
			res = launcher.LaunchResult{PID: spid, HWND: 0, Title: "nro-swarm"}
			usedSwarm = true
		} else {
			m.addLog("WARN", acc.Username, fmt.Sprintf("Swarm IOCP fallback sang NroClient250: %v", err))
		}
	}
	if !usedSwarm {
		res, err = launcher.StartGame(launchSpec)
	}
	if err != nil {
		m.mu.Lock()
		if strings.Contains(err.Error(), "không tìm thấy file game") {
			delete(m.desiredRunning, accountID)
		}
		rt := m.getOrCreateRuntimeLocked(accountID)
		rt.Running = false
		rt.LaunchSeq = 0
		rt.LastError = err.Error()
		rt.FSMState = "ERROR"
		rt.StatusText = err.Error()
		m.mu.Unlock()
		m.notifyUI()
		return err
	}

	now := model.NowUnixMs()
	_, accStillExists := m.store.GetAccountByID(accountID)
	m.mu.Lock()
	rtCur := m.runtimes[accountID]
	launchCancelled := !accStillExists || !m.desiredRunning[accountID] || m.explicitlyStopped[accountID] || (rtCur != nil && rtCur.LaunchSeq != mySeq)
	if launchCancelled {
		if rtCur != nil && rtCur.LaunchSeq == mySeq {
			rtCur.Running = false
			rtCur.Connected = false
			rtCur.PID = 0
			rtCur.HWND = 0
			rtCur.LaunchSeq = 0
			if fatalMsg, hasF := m.fatalErrors[accountID]; hasF && fatalMsg != "" {
				rtCur.FSMState = "ERROR"
				rtCur.LastError = fatalMsg
				rtCur.StatusText = fatalMsg
			}
		}
		m.mu.Unlock()
		if usedSwarm && m.swarm != nil {
			m.swarm.StopAccountWithSeq(accountID, mySeq)
		} else if res.PID > 0 {
			_ = launcher.KillProcess(res.PID)
		}
		m.hub.Disconnect(accountID)
		m.notifyUI()
		return nil
	}
	rt = m.getOrCreateRuntimeLocked(accountID)
	rt.Running = true
	if m.hub.IsConnected(accountID) {
		rt.Connected = true
	}
	rt.Headless = headless
	rt.BlackScreen = hideWindow
	if !headless {
		m.blackScreenCmdAt[accountID] = time.Now()
	}
	rt.PID = res.PID
	if res.HWND != 0 {
		rt.HWND = res.HWND
	}
	rt.ActiveProxy = proxyLabel
	if rt.StartedAt == 0 {
		rt.StartedAt = now
	}
	rt.LastHeartbeat = now
	if rt.CharName == "" && rt.FSMState == "LOGIN" {
		if usedSwarm {
			rt.StatusText = "⚡ Đang chạy ngầm Rust IOCP (~45KB)..."
		} else if headless {
			rt.StatusText = "👻 Đang khởi động ngầm & đăng nhập..."
		} else if hideWindow {
			rt.StatusText = "🕶 Đang mở ẩn tab & đăng nhập..."
		} else {
			rt.StatusText = "Đang khởi động & đăng nhập..."
		}
	}
	if usedSwarm {
		appendAccHistoryLocked(rt, "[SYSTEM] Mở phiên ⚡ Rust IOCP Swarm ("+sv.Name+" · "+prof.Name+")")
	} else if headless {
		appendAccHistoryLocked(rt, "[SYSTEM] Mở tab 👻 Treo ngầm Headless ("+sv.Name+" · "+prof.Name+")")
	} else if hideWindow {
		appendAccHistoryLocked(rt, "[SYSTEM] Mở tab 🕶 Ẩn cửa sổ ("+sv.Name+" · "+prof.Name+")")
	} else {
		appendAccHistoryLocked(rt, "[SYSTEM] Mở tab 👁 Có cửa sổ ("+sv.Name+" · "+prof.Name+")")
	}
	delete(m.headlessLastTrimAt, accountID)
	m.mu.Unlock()

	modeTag := ""
	if usedSwarm {
		modeTag = " · ⚡ Rust IOCP"
	} else if headless {
		modeTag = " · 👻 Headless"
	} else if hideWindow {
		modeTag = " · 🕶 Ẩn tab"
	}
	m.addLog("INFO", acc.Username, fmt.Sprintf("Mở tab PID=%d (%s · %s%s · Proxy: %s)", res.PID, sv.Name, prof.Name, modeTag, proxyLabel))
	m.notifyUI()
	if !headless && !hideWindow {
		delay := 200 * time.Millisecond
		if res.HWND == 0 {
			delay = 1400 * time.Millisecond
		}
		m.triggerAutoArrangeFront(delay)
	}
	return nil
}

// StopAccounts tắt 1 danh sách tài khoản theo yêu cầu người dùng (hủy tự mở lại 24/7, chạy song song siêu nhanh).
func (m *Manager) StopAccounts(ids []string) {
	if len(ids) == 0 {
		return
	}
	if len(ids) == 1 {
		m.stopOneInternal(ids[0], "Người dùng dừng", false)
		return
	}
	sem := make(chan struct{}, 32)
	var wg sync.WaitGroup
	for _, id := range ids {
		accID := id
		wg.Add(1)
		go func() {
			defer wg.Done()
			sem <- struct{}{}
			defer func() { <-sem }()
			m.stopOneNoNotify(accID, "Người dùng dừng", false)
		}()
	}
	wg.Wait()
	m.notifyUI()
}

// RestartAccounts khởi động lại 1 hoặc nhiều tài khoản nhưng GIỮ NGUYÊN chế độ hiện tại (👻 Headless hoặc 👁 Có cửa sổ).
func (m *Manager) RestartAccounts(ids []string) {
	filtered := make([]string, 0, len(ids))
	for _, id := range ids {
		if acc, ok := m.store.GetAccountByID(id); ok && !acc.Done {
			filtered = append(filtered, id)
		}
	}
	if len(filtered) == 0 {
		return
	}
	ids = filtered
	go func() {
		cfg := m.store.GetSettings()
		const maxParallelLaunch = 8
		sem := make(chan struct{}, maxParallelLaunch)
		var wg sync.WaitGroup
		var visMu sync.Mutex
		anyVisible := false
		for _, id := range ids {
			m.mu.Lock()
			if m.launching[id] {
				m.mu.Unlock()
				continue
			}
			m.launching[id] = true
			savedMode := m.launchModeOverride[id]
			if savedMode == "" {
				if rt, ok := m.runtimes[id]; ok && rt.Running {
					if rt.Headless {
						savedMode = "headless"
					} else {
						savedMode = "visible"
					}
				}
			}
			wasRunning := false
			if rt, ok := m.runtimes[id]; ok && (rt.Running || rt.PID > 0) {
				wasRunning = true
			}
			m.desiredRunning[id] = true
			m.mu.Unlock()

			wg.Add(1)
			go func(accID, mode string, running bool) {
				defer wg.Done()
				defer func() {
					m.mu.Lock()
					delete(m.launching, accID)
					m.mu.Unlock()
				}()
				select {
				case sem <- struct{}{}:
					defer func() { <-sem }()
				case <-m.ctx.Done():
					return
				}
				if running {
					m.stopOneNoNotify(accID, "Đang khởi động lại tab...", true)
					select {
					case <-time.After(1200 * time.Millisecond):
					case <-m.ctx.Done():
						return
					}
					if !m.shouldContinueDelayedLaunch(accID) {
						return
					}
				}
				m.mu.Lock()
				if mode != "" {
					m.launchModeOverride[accID] = mode
				}
				m.mu.Unlock()
				m.ResetCircuitBreaker([]string{accID})
				if err := m.startOneInternal(accID, true); err != nil {
					m.addLog("ERROR", accID, err.Error())
				} else if mode != "headless" {
					visMu.Lock()
					anyVisible = true
					visMu.Unlock()
				}
			}(id, savedMode, wasRunning)
		}
		wg.Wait()
		if anyVisible && cfg.AutoArrangeGrid {
			m.triggerAutoArrangeFront(1200 * time.Millisecond)
		}
	}()
}

// reserveSameIPSlot đặt chỗ mốc khởi chạy cho từng IP/Proxy nhằm đảm bảo các tab chung 1 IP
// giãn nhẹ 1.2s/tab chống va chạm handshake (các tab dùng Proxy khác IP mở song song 100% không chờ nhau).
func (m *Manager) reserveSameIPSlot(proxyStr string) time.Duration {
	ipKey := strings.ToLower(strings.TrimSpace(proxyStr))
	if ipKey == "" {
		ipKey = "home"
	}
	const minGap = 1200 * time.Millisecond
	m.mu.Lock()
	defer m.mu.Unlock()
	if m.lastLaunchByIP == nil {
		m.lastLaunchByIP = make(map[string]time.Time)
	}
	now := time.Now()
	slot := now
	if prev, ok := m.lastLaunchByIP[ipKey]; ok && prev.Add(minGap).After(now) {
		slot = prev.Add(minGap)
	}
	m.lastLaunchByIP[ipKey] = slot
	if slot.After(now) {
		return slot.Sub(now)
	}
	return 0
}

// restartSingleWithCooldown tắt hẳn tab hiện tại, đợi cooldown đủ để server xả phiên cũ, rồi mở lại tab sạch.
func (m *Manager) restartSingleWithCooldown(accountID string, cooldown time.Duration, statusMsg string, countCircuit bool) {
	if acc, ok := m.store.GetAccountByID(accountID); !ok || acc.Done {
		return
	}
	go func() {
		m.mu.Lock()
		if m.launching[accountID] || (m.explicitlyStopped[accountID] && !m.desiredRunning[accountID]) {
			m.mu.Unlock()
			return
		}
		m.launching[accountID] = true
		savedMode := m.launchModeOverride[accountID]
		if savedMode == "" {
			if rt, ok := m.runtimes[accountID]; ok && rt.Running {
				if rt.Headless {
					savedMode = "headless"
				} else {
					savedMode = "visible"
				}
			}
		}
		m.desiredRunning[accountID] = true
		m.mu.Unlock()

		defer func() {
			m.mu.Lock()
			delete(m.launching, accountID)
			m.mu.Unlock()
		}()

		m.stopOneNoNotify(accountID, statusMsg, true)
		m.notifyUI()

		if countCircuit {
			m.recordRestart(accountID)
			cfg := m.store.GetSettings()
			if m.isCircuitOpen(accountID, cfg.MaxRestarts10Min) {
				m.mu.Lock()
				delete(m.desiredRunning, accountID)
				r := m.getOrCreateRuntimeLocked(accountID)
				r.FSMState = "ERROR"
				r.LastError = fmt.Sprintf("Tạm ngưng (lỗi đồng bộ/restart quá %d lần/10p)", cfg.MaxRestarts10Min)
				r.StatusText = r.LastError
				m.mu.Unlock()
				if acc, ok := m.store.GetAccountByID(accountID); ok {
					m.addLog("ERROR", acc.Username, "Circuit breaker kích hoạt sau nhiều lần lỗi đồng bộ data — tạm dừng mở lại")
				}
				m.notifyUI()
				return
			}
		}

		if cooldown > 0 {
			select {
			case <-time.After(cooldown):
			case <-m.ctx.Done():
				return
			}
		}
		if !m.shouldContinueDelayedLaunch(accountID) {
			return
		}

		m.mu.Lock()
		if savedMode != "" {
			m.launchModeOverride[accountID] = savedMode
		}
		m.mu.Unlock()
		if !countCircuit {
			// Chỉ xóa lỗi crash/restart tạm thời cho lần mở lại mềm — TUYỆT ĐỐI giữ nguyên dataSyncSoftReopens
			// để bộ đếm (lần 1 -> 2 -> 3 -> Circuit Breaker) không bị xóa về 0 sau mỗi chu kỳ reopen.
			m.resetTransientRestartState(accountID)
		}
		if err := m.startOneInternal(accountID, true); err != nil {
			m.addLog("ERROR", accountID, err.Error())
		} else if savedMode != "headless" {
			cfg := m.store.GetSettings()
			if cfg.AutoArrangeGrid {
				m.triggerAutoArrangeFront(450 * time.Millisecond)
			}
		}
	}()
}

// PurgeAccounts dừng tab, ngắt socket và xóa sạch mọi state RAM + file runtime của acc bị xóa.
func (m *Manager) PurgeAccounts(ids []string) {
	for _, id := range ids {
		m.stopOneInternal(id, "Đã xóa tài khoản", false)
		m.hub.Disconnect(id)
		_ = os.Remove(filepath.Join(m.store.RuntimeDir(), fmt.Sprintf("profile_%s.json", id)))
	}
	m.mu.Lock()
	for _, id := range ids {
		m.removeFromQueueLocked(id)
		delete(m.runtimes, id)
		delete(m.desiredRunning, id)
		delete(m.explicitlyStopped, id)
		delete(m.restartTimes, id)
		delete(m.fatalErrors, id)
		delete(m.dataSyncSoftReopens, id)
		delete(m.ipLimitRetries, id)
		delete(m.knownLootCounts, id)
		delete(m.ramHighSince, id)
		delete(m.loginStuckSince, id)
		delete(m.ramLastTrimAt, id)
		delete(m.headlessLastTrimAt, id)
		delete(m.launchModeOverride, id)
		delete(m.peekReturnHeadless, id)
		delete(m.blackScreenCmdAt, id)
		delete(m.launching, id)
		delete(m.startBatchPending, id)
		delete(m.zoneSpreadAt, id)
		delete(m.clanReadyPool, id)
		delete(m.leaderCloseGen, id)
		delete(m.leaderIDs, id)
		delete(m.lastClanAssignAt, id)
		delete(m.activeAutoCreators, id)
		delete(m.groupFarmLastSig, id)
		delete(m.dailyExhaustedDay, id)
		for sv := range m.squadActiveFounder {
			m.removeSquadFounderLocked(sv, id)
		}
		for sv := range m.squadExtraFounders {
			m.removeSquadFounderLocked(sv, id)
		}
	}
	m.mu.Unlock()
	m.stickyMu.Lock()
	for _, id := range ids {
		delete(m.stickySessions, id)
	}
	m.stickyMu.Unlock()
	for _, id := range ids {
		clearCaptchaGateAccount(id)
	}
	m.notifyUI()
}

// SyncAccountUpdated đồng bộ sạch state runtime / profile / socket khi người dùng sửa tài khoản.
func (m *Manager) SyncAccountUpdated(oldAcc, newAcc model.Account) {
	identityChanged := !strings.EqualFold(oldAcc.Username, newAcc.Username) || oldAcc.ServerID != newAcc.ServerID
	if identityChanged {
		// Đổi sang tài khoản hoặc server khác -> dừng tab cũ & xóa sạch runtime/loot cũ để không lẫn data
		m.stopOneInternal(newAcc.ID, "Đã cập nhật tài khoản mới", false)
		m.hub.Disconnect(newAcc.ID)
		m.mu.Lock()
		delete(m.runtimes, newAcc.ID)
		delete(m.desiredRunning, newAcc.ID)
		delete(m.restartTimes, newAcc.ID)
		delete(m.fatalErrors, newAcc.ID)
		delete(m.knownLootCounts, newAcc.ID)
		delete(m.blackScreenCmdAt, newAcc.ID)
		m.mu.Unlock()
		_ = m.store.DeleteLootHistoryByAccounts([]string{newAcc.ID})
	} else {
		// Giữ nguyên acc -> xóa lỗi cũ (nếu vừa đổi pass/proxy) & đẩy profile mới xuống tab đang chạy
		m.ResetCircuitBreaker([]string{newAcc.ID})
	}

	if prof, ok := m.store.GetProfileByID(newAcc.ProfileID); ok {
		m.mu.RLock()
		override := m.launchModeOverride[newAcc.ID]
		rt, okRt := m.runtimes[newAcc.ID]
		isVisibleMode := override == "visible" || (okRt && rt != nil && rt.Running && !rt.Headless && !rt.BlackScreen)
		isHeadless := okRt && rt != nil && rt.Headless
		m.mu.RUnlock()

		profToSync := prof
		if !isHeadless {
			profToSync.HeadlessMode = false
			if isVisibleMode {
				profToSync.BlackScreenVPS = false
			}
		}
		pFile := filepath.Join(m.store.RuntimeDir(), fmt.Sprintf("profile_%s.json", newAcc.ID))
		if b, err := json.Marshal(profToSync); err == nil {
			_ = os.WriteFile(pFile, b, 0o600)
		}
		if !identityChanged && m.hub.IsConnected(newAcc.ID) {
			_ = m.hub.SendTo(newAcc.ID, protocol.ServerCmd{Cmd: "profile_update", Data: profToSync})
			m.pushAccountConfigToClient(newAcc)
		}
	}
	m.notifyUI()
}

func (m *Manager) StopOne(accountID string, reason string) {
	m.stopOneInternal(accountID, reason, false)
}

func (m *Manager) stopOneInternal(accountID string, reason string, keepDesired bool) {
	m.stopOneNoNotify(accountID, reason, keepDesired)
	m.notifyUI()
}

func (m *Manager) stopOneNoNotify(accountID string, reason string, keepDesired bool) {
	m.mu.Lock()
	if !keepDesired {
		delete(m.desiredRunning, accountID)
		m.explicitlyStopped[accountID] = true
		delete(m.launchModeOverride, accountID)
		delete(m.peekReturnHeadless, accountID)
		m.removeFromQueueLocked(accountID)
	}
	delete(m.headlessLastTrimAt, accountID)
	rt, ok := m.runtimes[accountID]
	var pid int
	wasVisible := false
	if ok {
		pid = rt.PID
		wasVisible = !rt.Headless && !rt.BlackScreen && (rt.PID > 0 || rt.HWND != 0)
		rt.Running = false
		rt.Connected = false
		rt.Headless = false
		rt.BlackScreen = false
		rt.PID = 0
		rt.HWND = 0
		rt.LaunchSeq = 0
		if rt.FSMState != "DONE" && rt.FSMState != "ERROR" {
			rt.FSMState = "IDLE"
			rt.StatusText = reason
		}
	}
	m.mu.Unlock()

	isSwarm := (m.swarm != nil && m.swarm.IsAccountActive(accountID)) || m.isSwarmPID(pid)
	if isSwarm {
		if m.swarm != nil {
			m.swarm.StopAccount(accountID)
		}
		if m.hub.IsConnected(accountID) {
			_ = m.hub.SendTo(accountID, protocol.ServerCmd{Cmd: "exit"})
			m.hub.Disconnect(accountID)
		}
	} else {
		if m.hub.IsConnected(accountID) {
			_ = m.hub.SendTo(accountID, protocol.ServerCmd{Cmd: "exit"})
			// Chờ tối đa 700ms để client kịp đóng TCP sạch với server Teamobi trước khi ép KillProcess
			for waited := 0; waited < 700 && pid > 0 && launcher.IsProcessAlive(pid); waited += 50 {
				time.Sleep(50 * time.Millisecond)
			}
		}
		if pid > 0 && launcher.IsProcessAlive(pid) {
			_ = launcher.KillProcess(pid)
		}
	}
	m.finalizeStoppedRuntime(accountID, pid, reason)
	if acc, ok := m.store.GetAccountByID(accountID); ok && pid > 0 {
		m.addLog("INFO", acc.Username, fmt.Sprintf("Đã đóng tab (%s)", reason))
	}
	if wasVisible {
		m.triggerAutoArrange(250 * time.Millisecond)
	}
}

func (m *Manager) StopAllTabs() {
	m.stopAllTabsInternal("Đóng toàn bộ tab", false)
}

func (m *Manager) stopAllTabsInternal(reason string, keepDesired bool) {
	m.stopAllChallengeDummies()
	m.mu.RLock()
	ids := make([]string, 0, len(m.runtimes))
	for id, rt := range m.runtimes {
		if rt.Running || rt.PID > 0 {
			ids = append(ids, id)
		}
	}
	m.mu.RUnlock()
	if !keepDesired {
		m.mu.Lock()
		for id := range m.runtimes {
			m.explicitlyStopped[id] = true
		}
		for id := range m.desiredRunning {
			m.explicitlyStopped[id] = true
		}
		for id := range m.launching {
			m.explicitlyStopped[id] = true
		}
		m.desiredRunning = make(map[string]bool)
		m.launchModeOverride = make(map[string]string)
		m.peekReturnHeadless = make(map[string]bool)
		m.clearQueueLocked()
		m.mu.Unlock()
	}
	if len(ids) == 0 {
		m.notifyUI()
		return
	}
	// Đóng song song toàn bộ tab (30 tab hoàn tất trong <= 700ms thay vì nối đuôi 21 giây!)
	sem := make(chan struct{}, 32)
	var wg sync.WaitGroup
	for _, id := range ids {
		accID := id
		wg.Add(1)
		go func() {
			defer wg.Done()
			sem <- struct{}{}
			defer func() { <-sem }()
			m.stopOneNoNotify(accID, reason, keepDesired)
		}()
	}
	wg.Wait()
	m.notifyUI()
}

// SendHotCommand gửi lệnh nóng trực tiếp qua Socket không cần tắt game.
func (m *Manager) SendHotCommand(ids []string, cmd string, data interface{}) int {
	if cmd == "toggle_black_screen" {
		sent := 0
		changedArrange := false
		for _, id := range ids {
			m.mu.Lock()
			rt, ok := m.runtimes[id]
			if !ok || rt == nil || !rt.Running || rt.Headless {
				m.mu.Unlock()
				continue
			}
			newHide := !rt.BlackScreen
			rt.BlackScreen = newHide
			m.blackScreenCmdAt[id] = time.Now()
			if !newHide {
				m.launchModeOverride[id] = "visible"
			} else if m.launchModeOverride[id] == "visible" {
				delete(m.launchModeOverride, id)
			}
			hwnd := rt.HWND
			pid := rt.PID
			m.mu.Unlock()

			if (hwnd == 0 || !launcher.IsWindowValid(hwnd)) && pid > 0 {
				hwnd = launcher.FindAnyMainWindowByPID(pid)
				if hwnd != 0 {
					m.mu.Lock()
					if rt2, ok2 := m.runtimes[id]; ok2 && rt2 != nil {
						rt2.HWND = hwnd
					}
					m.mu.Unlock()
				}
			}
			if hwnd != 0 {
				if newHide {
					launcher.HideWindow(hwnd)
				} else {
					launcher.ShowAndRaiseWindow(hwnd)
				}
				changedArrange = true
			}
			_ = m.hub.SendTo(id, protocol.ServerCmd{
				Cmd:  "set_black_screen",
				Data: map[string]bool{"enabled": newHide},
			})
			sent++
			if acc, okAcc := m.store.GetAccountByID(id); okAcc {
				if newHide {
					m.addLog("INFO", acc.Username, "🕶 Đã ẨN tab game (ẩn khỏi màn hình & Taskbar)")
				} else {
					m.addLog("INFO", acc.Username, "👁 Đã HIỆN lại tab game")
				}
			}
		}
		if sent > 0 {
			m.notifyUI()
			if changedArrange {
				m.triggerAutoArrange(250 * time.Millisecond)
			}
		}
		return sent
	}

	sent := 0
	for _, id := range ids {
		if err := m.hub.SendTo(id, protocol.ServerCmd{Cmd: cmd, Data: data}); err == nil {
			sent++
			if acc, ok := m.store.GetAccountByID(id); ok {
				m.addLog("INFO", acc.Username, fmt.Sprintf("Gửi lệnh nóng: %s", cmd))
			}
		}
	}
	return sent
}

// PushProfileUpdate đẩy cấu hình FarmProfile mới xuống mọi tab đang dùng Profile đó ngay lập tức.
func (m *Manager) PushProfileUpdate(prof model.FarmProfile) {
	accs := m.store.GetAccounts()
	changedWin := false
	for _, acc := range accs {
		if acc.ProfileID == prof.ID {
			m.mu.Lock()
			rt, ok := m.runtimes[acc.ID]
			override := m.launchModeOverride[acc.ID]
			var hwnd uintptr
			var pid int
			isHeadless := ok && rt != nil && rt.Headless
			wantHide := prof.BlackScreenVPS && override != "visible"
			needToggleWin := ok && rt != nil && rt.Running && !isHeadless && rt.BlackScreen != wantHide
			if needToggleWin {
				rt.BlackScreen = wantHide
				m.blackScreenCmdAt[acc.ID] = time.Now()
				hwnd = rt.HWND
				pid = rt.PID
			}
			m.mu.Unlock()

			profToPush := prof
			if !isHeadless {
				profToPush.HeadlessMode = false
				profToPush.BlackScreenVPS = wantHide
			}
			// Cập nhật luôn file runtime để lần restart sau ăn ngay
			pFile := filepath.Join(m.store.RuntimeDir(), fmt.Sprintf("profile_%s.json", acc.ID))
			if b, err := json.Marshal(profToPush); err == nil {
				_ = os.WriteFile(pFile, b, 0o600)
			}
			if m.hub.IsConnected(acc.ID) {
				_ = m.hub.SendTo(acc.ID, protocol.ServerCmd{
					Cmd:  "profile_update",
					Data: profToPush,
				})
				if !isHeadless && (needToggleWin || override == "visible") {
					_ = m.hub.SendTo(acc.ID, protocol.ServerCmd{
						Cmd:  "set_black_screen",
						Data: map[string]bool{"enabled": wantHide},
					})
				}
			}
			if needToggleWin {
				if (hwnd == 0 || !launcher.IsWindowValid(hwnd)) && pid > 0 {
					hwnd = launcher.FindAnyMainWindowByPID(pid)
				}
				if hwnd != 0 {
					if wantHide {
						launcher.HideWindow(hwnd)
					} else {
						launcher.ShowAndRaiseWindow(hwnd)
					}
					changedWin = true
				}
			}
		}
	}
	if changedWin {
		m.notifyUI()
		m.triggerAutoArrange(250 * time.Millisecond)
	}
	m.mu.Lock()
	m.resetAllGroupFarmSyncLocked()
	m.mu.Unlock()
	m.tickGroupFarm()
	m.addLog("INFO", "SYSTEM", fmt.Sprintf("Đã đồng bộ live Profile '%s' xuống các tab đang chạy", prof.Name))
}

func (m *Manager) FocusAccountWindow(accountID string) {
	m.mu.Lock()
	rt, ok := m.runtimes[accountID]
	var hwnd uintptr
	var pid int
	wasHidden := false
	if ok && rt != nil {
		hwnd = rt.HWND
		pid = rt.PID
		if rt.BlackScreen {
			rt.BlackScreen = false
			m.launchModeOverride[accountID] = "visible"
			m.blackScreenCmdAt[accountID] = time.Now()
			wasHidden = true
		}
	}
	m.mu.Unlock()

	if !launcher.IsWindowValid(hwnd) && pid > 0 {
		hwnd = launcher.FindAnyMainWindowByPID(pid)
		if hwnd != 0 {
			m.mu.Lock()
			if rt2, ok2 := m.runtimes[accountID]; ok2 {
				rt2.HWND = hwnd
			}
			m.mu.Unlock()
		}
	}
	if wasHidden {
		_ = m.hub.SendTo(accountID, protocol.ServerCmd{
			Cmd:  "set_black_screen",
			Data: map[string]bool{"enabled": false},
		})
		m.notifyUI()
	}
	if hwnd != 0 {
		launcher.FocusWindow(hwnd)
	}
}

type winEntry struct {
	id        string
	pid       int
	hwnd      uintptr
	launchSeq uint64
	startedAt int64
}

func (m *Manager) sortedVisibleWindowEntries() []winEntry {
	m.mu.RLock()
	entries := make([]winEntry, 0, len(m.runtimes))
	for id, rt := range m.runtimes {
		if rt.Running && !rt.Headless && !rt.BlackScreen && rt.PID > 0 {
			entries = append(entries, winEntry{
				id:        id,
				pid:       rt.PID,
				hwnd:      rt.HWND,
				launchSeq: rt.LaunchSeq,
				startedAt: rt.StartedAt,
			})
		}
	}
	m.mu.RUnlock()

	sort.SliceStable(entries, func(i, j int) bool {
		if entries[i].launchSeq != entries[j].launchSeq {
			if entries[i].launchSeq == 0 {
				return false
			}
			if entries[j].launchSeq == 0 {
				return true
			}
			return entries[i].launchSeq < entries[j].launchSeq
		}
		if entries[i].startedAt != entries[j].startedAt {
			return entries[i].startedAt < entries[j].startedAt
		}
		return entries[i].id < entries[j].id
	})
	return entries
}

func (m *Manager) triggerAutoArrange(delay time.Duration) {
	m.triggerAutoArrangeWithFront(delay, false)
}

func (m *Manager) triggerAutoArrangeFront(delay time.Duration) {
	m.triggerAutoArrangeWithFront(delay, true)
}

func (m *Manager) triggerAutoArrangeWithFront(delay time.Duration, front bool) {
	cfg := m.store.GetSettings()
	if !cfg.AutoArrangeGrid {
		return
	}
	m.arrangeMu.Lock()
	if front {
		m.arrangeFront = true
	}
	if m.arrangePending {
		m.arrangeMu.Unlock()
		return
	}
	m.arrangePending = true
	m.arrangeMu.Unlock()

	go func() {
		if delay > 0 {
			select {
			case <-time.After(delay):
			case <-m.ctx.Done():
				m.arrangeMu.Lock()
				m.arrangePending = false
				m.arrangeFront = false
				m.arrangeMu.Unlock()
				return
			}
		}
		m.arrangeMu.Lock()
		bringToFront := m.arrangeFront
		m.arrangeFront = false
		m.arrangePending = false
		m.arrangeMu.Unlock()

		m.arrangeAllWindows(bringToFront)
	}()
}

func (m *Manager) ArrangeAllWindows() {
	m.arrangeAllWindows(true)
}

// ResizeAllVisibleWindows đổi độ phân giải trực tiếp mọi tab game có hình đang mở và tự xếp lại lưới sạch đẹp.
func (m *Manager) ResizeAllVisibleWindows(w, h int) {
	if w < 160 {
		w = 160
	} else if w > 1280 {
		w = 1280
	}
	if h < 120 {
		h = 120
	} else if h > 768 {
		h = 768
	}
	m.mu.RLock()
	targets := make([]string, 0, len(m.runtimes))
	for id, rt := range m.runtimes {
		if rt != nil && rt.Running && !rt.Headless {
			targets = append(targets, id)
		}
	}
	m.mu.RUnlock()

	cmd := protocol.ServerCmd{
		Cmd: "resize_window",
		Data: map[string]any{
			"width":  w,
			"height": h,
		},
	}
	for _, id := range targets {
		_ = m.hub.SendTo(id, cmd)
	}
	if len(targets) > 0 {
		m.triggerAutoArrangeFront(420 * time.Millisecond)
	}
	m.addLog("INFO", "SYSTEM", fmt.Sprintf("📐 Đã đổi kích thước cửa sổ game → %dx%d px (%d tab đang mở)", w, h, len(targets)))
}

func (m *Manager) arrangeAllWindows(bringToFront bool) {
	m.arrangeRunMu.Lock()
	defer m.arrangeRunMu.Unlock()

	cfg := m.store.GetSettings()
	entries := m.sortedVisibleWindowEntries()

	hwnds := make([]uintptr, 0, len(entries))
	resolved := make(map[string]uintptr)
	for _, e := range entries {
		h := e.hwnd
		if !launcher.IsWindowValid(h) {
			h = launcher.FindAnyMainWindowByPID(e.pid)
			if h != 0 {
				resolved[e.id] = h
			}
		}
		if h != 0 {
			hwnds = append(hwnds, h)
		}
	}
	if len(resolved) > 0 {
		m.mu.Lock()
		for id, h := range resolved {
			if rt, ok := m.runtimes[id]; ok {
				rt.HWND = h
			}
		}
		m.mu.Unlock()
	}
	launcher.ArrangeGridWithOptions(hwnds, cfg.WindowWidth, cfg.WindowHeight, bringToFront)
}

// GetAccountRows trả danh sách đầy đủ Account + Runtime + Server/Profile/Proxy label cho bảng QLTK.
func (m *Manager) GetAccountRows() []model.AccountRow {
	accs := m.store.GetAccounts()
	servers := m.store.GetServers()
	profiles := m.store.GetProfiles()
	proxies := m.store.GetProxies()
	cfg := m.store.GetSettings()

	svMap := make(map[string]string, len(servers))
	for _, s := range servers {
		svMap[s.ID] = s.Name
	}
	profMap := make(map[string]string, len(profiles))
	for _, p := range profiles {
		profMap[p.ID] = p.Name
	}
	prxMap := make(map[string]model.ProxyItem, len(proxies))
	for _, prx := range proxies {
		prxMap[prx.ID] = prx
	}

	m.mu.RLock()
	defer m.mu.RUnlock()

	rows := make([]model.AccountRow, 0, len(accs))
	for _, a := range accs {
		var rt model.AccountRuntime
		if existing, ok := m.runtimes[a.ID]; ok {
			rt = *existing
			if len(existing.RecentEvents) > 0 {
				rt.RecentEvents = append([]string(nil), existing.RecentEvents...)
			}
		} else {
			rt = model.AccountRuntime{
				AccountID: a.ID,
				FSMState:  "IDLE",
				Power:     a.ReachedPower,
				TaskID:    a.ReachedTask,
			}
			if a.Done {
				rt.FSMState = "DONE"
				rt.StatusText = a.DoneReason
				rt.ProgressPct = 100
			}
		}

		// Ẩn mật khẩu khỏi payload trả định kỳ về bảng
		safeAcc := a
		safeAcc.Password = ""
		safeAcc.PasswordEnc = ""

		prxLabel := "Home"
		prxStatus := "live"
		if strings.TrimSpace(a.CustomProxy) != "" {
			if cp, err := proxy.ParseLine(a.CustomProxy, "http"); err == nil {
				prxLabel = fmt.Sprintf("%s:%d (riêng)", cp.Host, cp.Port)
			} else {
				prxLabel = "Proxy riêng (lỗi)"
				prxStatus = "die"
			}
		} else if a.ProxyID == "home" {
			prxLabel = "Home (IP gốc)"
		} else if a.ProxyID == "" || a.ProxyID == "auto" {
			if rt.ActiveProxy != "" {
				prxLabel = rt.ActiveProxy
			} else if len(proxies) > 0 && cfg.MaxAccPerProxy > 0 {
				prxLabel = "Tự động"
			} else {
				prxLabel = "Home"
			}
		} else if p, ok := prxMap[a.ProxyID]; ok {
			prxLabel = fmt.Sprintf("%s:%d", p.Host, p.Port)
			prxStatus = p.Status
		}

		rows = append(rows, model.AccountRow{
			Account:     safeAcc,
			Runtime:     rt,
			ServerName:  svMap[a.ServerID],
			ProfileName: profMap[a.ProfileID],
			ProxyLabel:  prxLabel,
			ProxyStatus: prxStatus,
		})
	}
	return rows
}

func (m *Manager) GetSummary() model.DashboardSummary {
	_, sum, _ := m.GetSnapshotParts()
	return sum
}

// GetSnapshotParts gom 1 lần đọc GetAccountRows + BuildReport + DashboardSummary
// để tránh lặp 3 lần copy >1.000 acc mỗi nhịp SSE.
func (m *Manager) GetSnapshotParts() ([]model.AccountRow, model.DashboardSummary, loot.LootReport) {
	rows := m.GetAccountRows()
	report := loot.BuildReport(rows)
	proxies := m.store.GetProxies()
	cfg := m.store.GetSettings()

	livePrx := 0
	for _, p := range proxies {
		if p.Status == "live" {
			livePrx++
		}
	}

	cloneTotal := 0
	running := 0
	swarmActive := 0
	swarmRamKB := 0
	done := 0
	warn := 0
	moc1 := 0
	moc2 := 0
	moc3 := 0
	var totalRate int64
	pctSum := 0
	for _, r := range rows {
		if isAuxRole(r.Account.AccountRole) {
			continue
		}
		cloneTotal++
		if r.Runtime.Running {
			running++
			totalRate += r.Runtime.PowerPerMin
			if r.Runtime.SwarmTotalKB > 0 {
				swarmActive++
				if r.Runtime.SwarmTotalKB > swarmRamKB {
					swarmRamKB = r.Runtime.SwarmTotalKB
				}
			}
		}
		if r.Account.Done {
			done++
			pctSum += 100
		} else {
			pctSum += r.Runtime.ProgressPct
		}
		pow := r.Runtime.Power
		if r.Account.ReachedPower > pow {
			pow = r.Account.ReachedPower
		}
		tid := r.Runtime.TaskID
		if r.Account.ReachedTask > tid {
			tid = r.Account.ReachedTask
		}
		titleLow := strings.ToLower(r.Runtime.TaskTitle)
		doneLow := strings.ToLower(r.Account.DoneReason)
		isClanTask := tid >= 12 || r.Runtime.HasClan ||
			strings.Contains(titleLow, "bang hội") || strings.Contains(titleLow, "bang hoi") || strings.Contains(titleLow, "vào 1 bang") ||
			strings.Contains(titleLow, "clan") || strings.Contains(titleLow, "klan") || strings.Contains(titleLow, "guild") ||
			(r.Account.Done && (strings.Contains(doneLow, "moc_2_clan") || strings.Contains(doneLow, "nv#12") ||
				strings.Contains(doneLow, "bang hội") || strings.Contains(doneLow, "bang hoi") || strings.Contains(doneLow, "vào 1 bang") ||
				strings.Contains(doneLow, "clan") || strings.Contains(doneLow, "klan") || strings.Contains(doneLow, "guild")))
		if tid >= 17 || pow >= 1500000 {
			moc3++
		} else if isClanTask {
			moc2++
		} else if tid >= 10 {
			moc1++
		}
		if r.Runtime.FSMState == "ERROR" || r.Runtime.LastError != "" || (r.ProxyStatus == "die") {
			warn++
		}
	}
	avgPct := 0
	if cloneTotal > 0 {
		avgPct = pctSum / cloneTotal
	}

	m.mu.RLock()
	autoRun := m.autoRunning
	autoRunMode := m.autoRunMode
	inMaint := m.inMaintenance
	outSched := m.outsideSchedule
	mReason := m.maintReason
	m.mu.RUnlock()

	sum := model.DashboardSummary{
		AutoRunning:     autoRun,
		AutoRunMode:     autoRunMode,
		InMaintenance:   inMaint,
		OutsideSchedule: outSched,
		MaintReason:     mReason,
		UIPort:          cfg.UIPort,
		SyncLocked:      !store.RuntimeIntegrityOK(),
		PrivacyMode:     cfg.PrivacyMode,
		TotalAccounts:   cloneTotal,
		RunningTabs:     running,
		SwarmActive:     swarmActive,
		SwarmRamKB:      swarmRamKB,
		MaxTabs:         cfg.MaxTabs,
		DoneAccounts:    done,
		WarningAccounts: warn,
		Moc1Count:       moc1,
		Moc2Count:       moc2,
		Moc3Count:       moc3,
		AvgProgressPct:  avgPct,
		TotalPowerRate:  totalRate,
		TotalSKHItems:   report.TotalSKH,
		TotalStarItems:  report.TotalStars,
		CompleteSets:    report.TotalCompleteSets,
		LiveProxies:     livePrx,
		TotalProxies:    len(proxies),
		ServerTimestamp: model.NowUnixMs(),
	}
	return rows, sum, report
}

func (m *Manager) GetLootReport() loot.LootReport {
	return loot.BuildReport(m.GetAccountRows())
}

func (m *Manager) GetLogs() []model.LogEntry {
	m.mu.RLock()
	defer m.mu.RUnlock()
	out := make([]model.LogEntry, len(m.logs))
	copy(out, m.logs)
	return out
}

func (m *Manager) ClearLogs() {
	m.mu.Lock()
	m.logs = m.logs[:0]
	m.mu.Unlock()
	m.notifyUI()
}

func (m *Manager) TestTelegram() error {
	cfg := m.store.GetSettings()
	msg := fmt.Sprintf("<b>[%s]</b>\nKết nối Telegram thành công lúc %s!", store.NotifyHeaderText(), time.Now().Format("15:04:05 02/01/2006"))
	return m.telegram.Send(cfg.TelegramBotToken, cfg.TelegramChatID, "", 0, msg)
}

// --- Socket Handlers ---

func (m *Manager) handleHello(accountID, username string, pid int, sig string) {
	if m.handleChallengeDummyHello(accountID, username, pid, sig) {
		return
	}
	acc, exists := m.store.GetAccountByID(accountID)
	if exists && m.tryCommitPendingRegOnHello(accountID, username) {
		acc, exists = m.store.GetAccountByID(accountID)
	}
	if !exists || (username != "" && !strings.EqualFold(acc.Username, username)) {
		_ = m.hub.SendTo(accountID, protocol.ServerCmd{Cmd: "exit"})
		m.hub.Disconnect(accountID)
		return
	}

	// Xác thực chữ ký đồng bộ chéo Go EXE <-> C# DLL (chống gắn DLL bị chỉnh sửa / rebrand)
	if !store.RuntimeIntegrityOK() || !strings.EqualFold(strings.TrimSpace(sig), store.ComputeSessionSig(accountID)) {
		reason := "Phát hiện file client bị chỉnh sửa chữ ký — dừng auto"
		m.mu.Lock()
		delete(m.desiredRunning, accountID)
		m.removeFromQueueLocked(accountID)
		m.fatalErrors[accountID] = reason
		rt := m.getOrCreateRuntimeLocked(accountID)
		rt.FSMState = "ERROR"
		rt.LastError = reason
		rt.StatusText = reason
		m.mu.Unlock()
		_ = m.hub.SendTo(accountID, protocol.ServerCmd{Cmd: "pause"})
		_ = m.hub.SendTo(accountID, protocol.ServerCmd{Cmd: "exit"})
		m.hub.Disconnect(accountID)
		m.addLog("ERROR", acc.Username, reason)
		m.notifyUI()
		return
	}

	m.mu.Lock()
	if m.explicitlyStopped[accountID] && !m.desiredRunning[accountID] {
		isStoppedSwarm := m.isSwarmPID(pid)
		m.mu.Unlock()
		_ = m.hub.SendTo(accountID, protocol.ServerCmd{Cmd: "exit"})
		m.hub.Disconnect(accountID)
		if isStoppedSwarm && m.swarm != nil {
			m.swarm.StopAccount(accountID)
		} else if pid > 0 {
			go launcher.KillProcess(pid)
		}
		return
	}
	rt := m.getOrCreateRuntimeLocked(accountID)
	// Chống tiến trình trùng (orphan/zombie) giành socket của tab chính đang sống
	if rt.Running && rt.PID > 0 && pid > 0 && rt.PID != pid && m.isAccountAliveLocked(accountID, rt) {
		keepPID := rt.PID
		isNewSwarm := m.isSwarmPID(pid)
		m.mu.Unlock()
		m.hub.Disconnect(accountID)
		if isNewSwarm {
			m.swarm.StopAccount(accountID)
		} else {
			go launcher.KillProcess(pid)
		}
		m.addLog("WARN", acc.Username, fmt.Sprintf("Đã dọn tiến trình trùng PID=%d (giữ tab chính PID=%d)", pid, keepPID))
		return
	}
	wasConnected := rt.Connected
	rt.Connected = true
	rt.Running = true
	if pid > 0 {
		rt.PID = pid
		if !rt.Headless && rt.HWND == 0 {
			rt.HWND = launcher.FindAnyMainWindowByPID(pid)
		}
	}
	rt.LastHeartbeat = model.NowUnixMs()
	isHeadless := rt.Headless
	wantHide := !isHeadless && rt.BlackScreen
	if !isHeadless {
		m.blackScreenCmdAt[accountID] = time.Now()
	}
	if !wasConnected {
		appendAccHistoryLocked(rt, fmt.Sprintf("[SOCKET] Client PID=%d đã kết nối", pid))
	}
	m.mu.Unlock()

	// Đẩy mã xác nhận phiên + Profile & trạng thái Che TK mới nhất xuống client
	_ = m.hub.SendTo(accountID, protocol.ServerCmd{
		Cmd: "session_sync",
		Data: map[string]string{
			"ack": store.ComputeServerAck(accountID),
			"tag": store.HudHeaderLabel(),
		},
	})
	cfg := m.store.GetSettings()
	if prof, ok2 := m.store.GetProfileByID(acc.ProfileID); ok2 {
		if !isHeadless {
			prof.HeadlessMode = false
			prof.BlackScreenVPS = wantHide
		}
		_ = m.hub.SendTo(accountID, protocol.ServerCmd{Cmd: "profile_update", Data: prof})
	}
	if !isHeadless {
		_ = m.hub.SendTo(accountID, protocol.ServerCmd{
			Cmd:  "set_black_screen",
			Data: map[string]bool{"enabled": wantHide},
		})
	}
	_ = m.hub.SendTo(accountID, protocol.ServerCmd{
		Cmd:  "set_privacy",
		Data: map[string]bool{"enabled": cfg.PrivacyMode},
	})
	sv, _ := m.store.GetServerByID(acc.ServerID)
	m.mu.RLock()
	var hwnd uintptr
	if rt, ok3 := m.runtimes[accountID]; ok3 {
		hwnd = rt.HWND
	}
	m.mu.RUnlock()
	if hwnd != 0 {
		launcher.SetWindowTitle(hwnd, m.windowTitleForAccount(acc, sv, cfg.PrivacyMode))
		if wantHide {
			launcher.HideWindow(hwnd)
		}
	}
	m.onClanClientHello(acc)
	m.sendCharmSyncOnHello(acc)
	m.sendSkillLearnSyncOnHello(acc)
	m.mu.Lock()
	m.resetGroupFarmSyncForAccountLocked(accountID)
	m.mu.Unlock()
	m.tickGroupFarm()
	m.addLog("INFO", acc.Username, "Client đã kết nối Socket NDJSON")
	m.notifyUI()
}

func (m *Manager) accountDisplayAlias(accountID string) string {
	accs := m.store.GetAccounts()
	for i, a := range accs {
		if a.ID == accountID {
			return fmt.Sprintf("Acc #%d", i+1)
		}
	}
	return "Acc ***"
}

func (m *Manager) windowTitleForAccount(acc model.Account, sv model.ServerConfig, privacy bool) string {
	name := acc.Username
	if privacy {
		name = m.accountDisplayAlias(acc.ID)
	}
	return fmt.Sprintf("%s | %s | %s", store.WindowTitlePrefix(), name, sv.Name)
}

// SetPrivacyMode bật/tắt chế độ Che TK ngay lập tức trên tiêu đề mọi cửa sổ game và HUD trong game.
func (m *Manager) SetPrivacyMode(on bool) {
	accs := m.store.GetAccounts()
	accMap := make(map[string]model.Account, len(accs))
	aliasMap := make(map[string]string, len(accs))
	for i, a := range accs {
		accMap[a.ID] = a
		aliasMap[a.ID] = fmt.Sprintf("Acc #%d", i+1)
	}

	type targetWin struct {
		id   string
		hwnd uintptr
		pid  int
	}
	m.mu.RLock()
	targets := make([]targetWin, 0, len(m.runtimes))
	for id, rt := range m.runtimes {
		if (rt.Running || rt.PID > 0 || m.hub.IsConnected(id)) {
			h := rt.HWND
			p := rt.PID
			if rt.Headless {
				h = 0
				p = 0
			}
			targets = append(targets, targetWin{id: id, hwnd: h, pid: p})
		}
	}
	m.mu.RUnlock()

	for _, t := range targets {
		hwnd := t.hwnd
		if hwnd == 0 && t.pid > 0 {
			hwnd = launcher.FindMainWindowByPID(t.pid)
			if hwnd != 0 {
				m.mu.Lock()
				if rt, ok := m.runtimes[t.id]; ok {
					rt.HWND = hwnd
				}
				m.mu.Unlock()
			}
		}
		if acc, ok := accMap[t.id]; ok && hwnd != 0 {
			sv, _ := m.store.GetServerByID(acc.ServerID)
			name := acc.Username
			if on {
				name = aliasMap[t.id]
			}
			launcher.SetWindowTitle(hwnd, fmt.Sprintf("%s | %s | %s", store.WindowTitlePrefix(), name, sv.Name))
		}
		if m.hub.IsConnected(t.id) {
			_ = m.hub.SendTo(t.id, protocol.ServerCmd{
				Cmd:  "set_privacy",
				Data: map[string]bool{"enabled": on},
			})
		}
	}
	m.notifyUI()
}

func (m *Manager) handleTelemetry(accountID string, t protocol.TelemetryPayload) {
	if m.handleChallengeDummyTelemetry(accountID, t) {
		return
	}
	if _, exists := m.store.GetAccountByID(accountID); !exists {
		_ = m.hub.SendTo(accountID, protocol.ServerCmd{Cmd: "exit"})
		m.hub.Disconnect(accountID)
		return
	}
	normLoot := loot.NormalizeItems(t.Loot)
	skhCount := 0
	starCount := 0
	for _, it := range normLoot {
		if it.IsSKH {
			skhCount++
		} else if it.Stars > 0 {
			starCount++
		}
	}

	planet := "TĐ"
	switch t.Gender {
	case 1:
		planet = "NM"
	case 2:
		planet = "XD"
	}

	var newSKH []model.LootItem
	m.mu.Lock()
	if m.explicitlyStopped[accountID] && !m.desiredRunning[accountID] {
		m.mu.Unlock()
		m.hub.Disconnect(accountID)
		return
	}
	rt := m.getOrCreateRuntimeLocked(accountID)
	prevState := rt.FSMState
	prevStatus := rt.StatusText
	prevMap := rt.MapName
	prevPriv := rt.InPrivateMap
	rt.Connected = true
	rt.Running = true
	rt.CharName = t.CharName
	if t.CharName != "" {
		delete(m.dataSyncSoftReopens, accountID)
		delete(m.ipLimitRetries, accountID)
	}
	rt.Gender = t.Gender
	rt.Planet = planet
	rt.MapID = t.MapID
	rt.MapName = t.MapName
	rt.ZoneID = t.ZoneID
	rt.ZonePlayers = t.ZonePlayers
	rt.ZoneMax = t.ZoneMax
	rt.CX = t.CX
	rt.CY = t.CY
	rt.InPrivateMap = t.InPrivateMap
	rt.TicketRemain = t.TicketRemain
	rt.LastExpSec = t.LastExpSec
	rt.HitsPerMin = t.HitsPerMin
	rt.TotalHits = t.TotalHits
	rt.PickTx = t.PickTx
	rt.PickOk = t.PickOk
	rt.ResetPointCount = t.ResetPointCount
	rt.MobBlacklistCount = t.MobBlacklistCount
	rt.TargetMob = t.TargetMob
	rt.ActiveSkill = t.ActiveSkill
	rt.HP = t.HP
	rt.HPMax = t.HPMax
	rt.MP = t.MP
	rt.MPMax = t.MPMax
	rt.Power = t.Power
	rt.Potential = t.Potential
	rt.HPGoc = t.HPGoc
	rt.MPGoc = t.MPGoc
	rt.SDGoc = t.SDGoc
	rt.TaskID = t.TaskID
	rt.TaskIndex = t.TaskIndex
	rt.TaskTitle = t.TaskTitle
	rt.MilestoneMode = t.MilestoneMode
	rt.TargetPower = t.TargetPower
	rt.ProgressPct = t.ProgressPct
	rt.PowerPerMin = t.PowerPerMin
	rt.HasClan = t.HasClan
	rt.ClanID = t.ClanID
	rt.ClanName = t.ClanName
	rt.ClanCurr = t.ClanCurr
	rt.ClanMax = t.ClanMax
	rt.ClanRole = t.ClanRole
	rt.Gold = t.Gold
	rt.Gem = t.Gem
	rt.GemLock = t.GemLock
	rt.TDLTMinutes = t.TDLTMinutes
	rt.HasTDLTActive = t.HasTDLTActive
	if t.CharmSummary != "" || len(t.CharmExpiries) > 0 {
		rt.CharmSummary = t.CharmSummary
		rt.CharmExpiries = t.CharmExpiries
	} else {
		rt.CharmSummary = ""
	}
	rt.SkillLearnReadyAt = t.SkillLearnReadyAt
	rt.SkillLearnLabel = t.SkillLearnLabel
	rt.SkillLearnMasterMap = t.SkillLearnMasterMap
	rt.SkillLearnMasterNpc = t.SkillLearnMasterNpc
	rt.CFlag = t.CFlag
	rt.HasLuckyGrass = t.HasLuckyGrass
	rt.IsNewMember = t.IsNewMember
	rt.MamRemain = t.MamRemain
	rt.LuckPercent = t.LuckPercent
	rt.LuckDetail = t.LuckDetail
	rt.TitleName = t.TitleName
	rt.TitleRemain = t.TitleRemain
	rt.TitleExpiryMs = t.TitleExpiryMs
	rt.BagUsed = t.BagUsed
	rt.BagMax = t.BagMax
	rt.BoxUsed = t.BoxUsed
	rt.BoxMax = t.BoxMax
	rt.SatBagCount = t.SatBagCount
	rt.SatMapCount = t.SatMapCount
	rt.FSMState = t.FSMState
	rt.StatusText = t.StatusText
	rt.Paused = t.Paused
	if !rt.Headless {
		if cmdAt, hasCmd := m.blackScreenCmdAt[accountID]; !hasCmd || time.Since(cmdAt) >= 4*time.Second {
			rt.BlackScreen = t.BlackScreen
		}
	} else {
		rt.BlackScreen = false
	}
	if t.ActiveProxy != "" {
		rt.ActiveProxy = t.ActiveProxy
	}
	rt.Loot = normLoot
	rt.SKHCount = skhCount
	rt.StarCount = starCount
	rt.LastHeartbeat = model.NowUnixMs()
	if len(t.CharmExpiries) > 0 {
		go m.persistCharmExpiriesIfChanged(accountID, t.CharmExpiries)
	}
	if t.FSMState != "LOGIN" && t.FSMState != "IDLE" && t.CharName != "" {
		go m.persistSkillLearnIfChanged(accountID, t.SkillLearnReadyAt, t.SkillLearnLabel, t.SkillLearnMasterMap, t.SkillLearnMasterNpc)
	}
	if prevState != t.FSMState || prevStatus != t.StatusText || prevMap != t.MapName || prevPriv != t.InPrivateMap {
		locTag := t.MapName
		if t.InPrivateMap {
			locTag += " (Map Riêng)"
		} else if t.MapName != "" {
			locTag += fmt.Sprintf(" K%d", t.ZoneID)
		}
		appendAccHistoryLocked(rt, fmt.Sprintf("[%s] %s · %s", t.FSMState, t.StatusText, locTag))
	}

	// Phát hiện món SKH mới bằng mốc đếm cao nhất (gộp chung hành trang + rương nhà):
	// - Cất đồ từ túi vào rương (kể cả khi server gửi tách 2 gói BAG/BOX) không bao giờ báo nổ giả lần 2.
	// - Nhặt thêm món SKH thứ 2 trùng hệt tên/sao vẫn tăng tổng và báo nổ chuẩn 100%.
	if t.LootReady {
		maxSeen, initialized := m.knownLootCounts[accountID]
		if !initialized {
			m.knownLootCounts[accountID] = countSKHBySig(normLoot)
		} else {
			newSKH = collectNewlyDroppedSKH(maxSeen, normLoot)
		}
	}
	m.mu.Unlock()

	if t.FSMState == "DONE" {
		if accD, okAcc := m.store.GetAccountByID(accountID); okAcc && !accD.Done {
			if profD, okProf := m.store.GetProfileByID(accD.ProfileID); !okProf || profD.OnMilestoneDone != "keep_farming" {
				m.mu.Lock()
				delete(m.desiredRunning, accountID)
				m.removeFromQueueLocked(accountID)
				m.mu.Unlock()
				_ = m.store.MarkAccountMilestoneDone(accountID, true, t.StatusText, t.Power, t.TaskID)
			}
		}
	}
	if t.CharName != "" {
		_ = m.store.UpdateAccountCharMeta(accountID, t.CharName, planet)
	}
	if t.TitleExpiryMs > 0 {
		_ = m.store.UpdateAccountTitleInfo(accountID, t.TitleName, t.TitleExpiryMs)
	}
	if len(newSKH) > 0 {
		m.onNewSKHDropped(accountID, newSKH)
	}
	m.notifyUI()
}

func (m *Manager) handleEvent(accountID string, e protocol.EventPayload) {
	if m.handleChallengeDummyEvent(accountID, e) {
		return
	}
	acc, hasAcc := m.store.GetAccountByID(accountID)
	if !hasAcc {
		_ = m.hub.SendTo(accountID, protocol.ServerCmd{Cmd: "exit"})
		m.hub.Disconnect(accountID)
		return
	}
	uname := acc.Username
	cfg := m.store.GetSettings()

	switch e.Kind {
	case "milestone_done":
		prof, _ := m.store.GetProfileByID(acc.ProfileID)
		sv, _ := m.store.GetServerByID(acc.ServerID)
		m.mu.Lock()
		rt := m.getOrCreateRuntimeLocked(accountID)
		curPow := rt.Power
		curTask := rt.TaskID
		lowDoneMsg := strings.ToLower(e.Message)
		if curTask < 12 && (strings.Contains(lowDoneMsg, "nv#12") || strings.Contains(lowDoneMsg, "moc_2_clan") || strings.Contains(lowDoneMsg, "vào 1 bang") || strings.Contains(lowDoneMsg, "join a clan") || strings.Contains(lowDoneMsg, "klan")) {
			curTask = 12
		}
		if prof.OnMilestoneDone != "keep_farming" {
			delete(m.desiredRunning, accountID)
			m.removeFromQueueLocked(accountID)
			rt.FSMState = "DONE"
			rt.ProgressPct = 100
		}
		rt.StatusText = e.Message
		appendAccHistoryLocked(rt, "[DONE] "+e.Message)
		m.mu.Unlock()
		if prof.OnMilestoneDone != "keep_farming" {
			_ = m.store.MarkAccountMilestoneDone(accountID, true, e.Message, curPow, curTask)
			if prof.OnMilestoneDone == "" || prof.OnMilestoneDone == "stop_rotate" {
				m.scheduleStopAfterDone(accountID, e.Message)
			}
		}
		m.addLog("LOOT", uname, "🏆 HOÀN THÀNH MỐC: "+e.Message)
		if cfg.TelegramEnabled && cfg.NotifyOnMilestone {
			go m.telegram.Send(cfg.TelegramBotToken, cfg.TelegramChatID, "milestone_"+accountID, 5*time.Minute,
				fmt.Sprintf("<b>[%s]</b>\n🏆 <b>HOÀN THÀNH MỐC CÀY CLONE!</b>\nAcc: <code>%s</code> (%s)\n%s",
					html.EscapeString(store.NotifyHeaderText()),
					html.EscapeString(uname),
					html.EscapeString(sv.Name),
					html.EscapeString(e.Message)))
		}
	case "kyc_reopen":
		cooldown := 6500*time.Millisecond + randomDelayMs(0, 2000)
		m.mu.Lock()
		rt := m.getOrCreateRuntimeLocked(accountID)
		rt.StatusText = fmt.Sprintf("Đã cập nhật TT 18+ — chờ %.1fs mở lại tab sạch...", cooldown.Seconds())
		appendAccHistoryLocked(rt, "[KYC] "+e.Message+" -> tự tắt tab chờ mở lại")
		m.mu.Unlock()
		m.addLog("INFO", uname, fmt.Sprintf("🔄 %s → tắt tab & chờ %.1fs mở lại bằng TK/MK!", e.Message, cooldown.Seconds()))
		m.restartSingleWithCooldown(accountID, cooldown, fmt.Sprintf("Đã cập nhật TT 18+ — chờ %.1fs mở lại...", cooldown.Seconds()), false)
	case "create_char_ip_limit":
		m.mu.Lock()
		m.ipLimitRetries[accountID]++
		ipCnt := m.ipLimitRetries[accountID]
		rt := m.getOrCreateRuntimeLocked(accountID)
		rt.FSMState = "LOGIN"
		m.mu.Unlock()

		rotatedSess := m.rotateStickySessionIfSupported(acc, cfg)
		if rotatedSess != "" && ipCnt <= 6 {
			shortSid := rotatedSess
			if len(shortSid) > 4 {
				shortSid = shortSid[:4]
			}
			cooldown := 8*time.Second + randomDelayMs(0, 2000)
			m.mu.Lock()
			rt := m.getOrCreateRuntimeLocked(accountID)
			rt.StatusText = fmt.Sprintf("Chặn tạo NV (6/9) — đã xoay IP [s:%s], mở lại sau %.0fs...", shortSid, cooldown.Seconds())
			appendAccHistoryLocked(rt, fmt.Sprintf("[IP-LIMIT #%d] %s -> xoay Sticky session mới [s:%s]", ipCnt, e.Message, shortSid))
			m.mu.Unlock()
			m.addLog("WARN", uname, fmt.Sprintf("🔁 %s → đã tự xoay Sticky IP [s:%s], mở lại sau %.1fs (lần %d)", e.Message, shortSid, cooldown.Seconds(), ipCnt))
			m.restartSingleWithCooldown(accountID, cooldown, fmt.Sprintf("Chặn tạo NV (6/9) — chờ %.0fs mở lại trên IP mới...", cooldown.Seconds()), false)
			return
		}
		reason := "Chặn tạo NV (6/9) — quá giới hạn IP, cần Proxy xoay hoặc đổi SV"
		m.mu.Lock()
		delete(m.desiredRunning, accountID)
		m.removeFromQueueLocked(accountID)
		m.fatalErrors[accountID] = reason
		rt = m.getOrCreateRuntimeLocked(accountID)
		curSeq := rt.LaunchSeq
		rt.FSMState = "ERROR"
		rt.LastError = reason
		rt.StatusText = reason
		appendAccHistoryLocked(rt, fmt.Sprintf("[IP-LIMIT #%d] %s -> dừng vòng lặp (chưa có Proxy Sticky xoay hoặc quá 6 lần)", ipCnt, e.Message))
		m.mu.Unlock()
		m.addLog("ERROR", uname, fmt.Sprintf("⛔ %s — IP hiện tại bị chặn tạo NV (cần gắn Proxy Sticky xoay hoặc đổi SV)", e.Message))
		m.scheduleStopIfSeq(accountID, curSeq, 1200*time.Millisecond, reason)
	case "data_sync_reopen":
		m.mu.Lock()
		m.dataSyncSoftReopens[accountID]++
		softCnt := m.dataSyncSoftReopens[accountID]
		rt := m.getOrCreateRuntimeLocked(accountID)
		rt.FSMState = "LOGIN"
		rt.StatusText = "Lỗi đồng bộ data — tự đóng & mở lại tab sạch..."
		appendAccHistoryLocked(rt, fmt.Sprintf("[SYNC #%d] %s -> đóng mở lại tab sạch", softCnt, e.Message))
		m.mu.Unlock()
		cooldown := dataSyncReopenCooldown(softCnt) + randomDelayMs(0, 2500)
		m.addLog("WARN", uname, fmt.Sprintf("♻️ %s → tự đóng tab & mở lại sạch sau %.1fs (lần %d)", e.Message, cooldown.Seconds(), softCnt))
		if softCnt >= 2 {
			m.triggerServerMaintenanceProbeAsync(uname + ": lỗi đồng bộ / kết nối lặp lại")
		}
		// 3 lần đầu mở lại mềm không bật Circuit Breaker; quá 3 lần bắt đầu tính vào Circuit Breaker an toàn
		m.restartSingleWithCooldown(accountID, cooldown, fmt.Sprintf("Lỗi đồng bộ data — chờ %.0fs mở lại sạch...", cooldown.Seconds()), softCnt > 3)
	case "server_unreachable":
		m.mu.Lock()
		rt := m.getOrCreateRuntimeLocked(accountID)
		if rt.FSMState != "DONE" && rt.FSMState != "ERROR" {
			rt.FSMState = "LOGIN"
			rt.StatusText = "Server không phản hồi — đang kiểm tra bảo trì..."
		}
		rt.LastHeartbeat = model.NowUnixMs()
		if e.Message != "" {
			appendAccHistoryLocked(rt, "[MAINT_PROBE] "+e.Message)
		}
		m.mu.Unlock()
		m.triggerServerMaintenanceProbeAsync(uname + ": " + e.Message)
	case "create_char", "quest_info":
		m.mu.Lock()
		appendAccHistoryLocked(m.getOrCreateRuntimeLocked(accountID), "[QUEST] "+e.Message)
		m.mu.Unlock()
		m.addLog("INFO", uname, "🧭 "+e.Message)
	case "box_full":
		prof, _ := m.store.GetProfileByID(acc.ProfileID)
		stopOnFull := prof.OnBoxFull == "mark_done_rotate" || prof.OnBoxFull == "stop_at_home"
		m.mu.Lock()
		rt := m.getOrCreateRuntimeLocked(accountID)
		curPow, curTask := rt.Power, rt.TaskID
		if stopOnFull {
			delete(m.desiredRunning, accountID)
			m.removeFromQueueLocked(accountID)
			rt.FSMState = "DONE"
			rt.StatusText = "Full rương nhà"
			appendAccHistoryLocked(rt, "[DONE] Rương nhà đã đầy — đánh dấu hoàn thành")
		} else {
			appendAccHistoryLocked(rt, "[WARN] Rương nhà đã đầy — tiếp tục cày")
		}
		m.mu.Unlock()
		if stopOnFull {
			_ = m.store.MarkAccountMilestoneDone(accountID, true, "Full rương nhà", curPow, curTask)
			if prof.OnBoxFull == "mark_done_rotate" {
				m.scheduleStopAfterDone(accountID, "Full rương nhà")
			}
			m.addLog("LOOT", uname, "Rương nhà đã đầy — đánh dấu hoàn thành!")
		} else {
			m.addLog("WARN", uname, "Rương nhà đã đầy — tạm nghỉ cất đồ 3p, tiếp tục cày")
		}
		if cfg.TelegramEnabled && cfg.NotifyOnBoxFull {
			go m.telegram.Send(cfg.TelegramBotToken, cfg.TelegramChatID, "boxfull_"+accountID, 10*time.Minute,
				fmt.Sprintf("<b>[%s]</b>\n📦 <b>Full Rương Nhà!</b>\nAcc: <code>%s</code>\n%s",
					html.EscapeString(store.NotifyHeaderText()), html.EscapeString(uname), html.EscapeString(e.Message)))
		}
	case "low_gem":
		m.mu.Lock()
		appendAccHistoryLocked(m.getOrCreateRuntimeLocked(accountID), "[WARN] "+e.Message)
		m.mu.Unlock()
		m.addLog("WARN", uname, e.Message)
		if cfg.TelegramEnabled && cfg.NotifyOnLowGem {
			go m.telegram.Send(cfg.TelegramBotToken, cfg.TelegramChatID, "lowgem_"+accountID, 30*time.Minute,
				fmt.Sprintf("<b>[%s]</b>\n💎 <b>Sắp hết Ngọc!</b>\nAcc: <code>%s</code>\n%s",
					html.EscapeString(store.NotifyHeaderText()), html.EscapeString(uname), html.EscapeString(e.Message)))
		}
	case "skh_drop":
		if e.Item != nil {
			norm := loot.NormalizeItems([]model.LootItem{*e.Item})
			m.mu.Lock()
			if seen, ok := m.knownLootCounts[accountID]; ok {
				for _, it := range norm {
					if it.IsSKH {
						seen[lootItemSig(it)]++
					}
				}
			}
			m.mu.Unlock()
			m.onNewSKHDropped(accountID, norm)
		}
	case "stuck":
		m.mu.Lock()
		appendAccHistoryLocked(m.getOrCreateRuntimeLocked(accountID), "[STUCK] "+e.Message)
		m.mu.Unlock()
		m.addLog("WARN", uname, "Chống kẹt: "+e.Message)
	case "boss_zone":
		m.handleGroupBossZoneEvent(accountID, e.Message)
	case "login_status":
		m.mu.Lock()
		rt := m.getOrCreateRuntimeLocked(accountID)
		if rt.FSMState != "DONE" && rt.FSMState != "ERROR" {
			rt.FSMState = "LOGIN"
			rt.StatusText = e.Message
		}
		rt.LastHeartbeat = model.NowUnixMs()
		if e.Message != "" {
			appendAccHistoryLocked(rt, "[LOGIN] "+e.Message)
		}
		m.mu.Unlock()
		if e.Message != "" {
			m.addLog("WARN", uname, e.Message)
		}
	case "login_heartbeat":
		m.mu.Lock()
		rt := m.getOrCreateRuntimeLocked(accountID)
		rt.LastHeartbeat = model.NowUnixMs()
		if e.Message != "" && rt.FSMState == "LOGIN" {
			rt.StatusText = e.Message
		}
		m.mu.Unlock()
	case "title_acquired":
		m.mu.Lock()
		appendAccHistoryLocked(m.getOrCreateRuntimeLocked(accountID), "[TITLE] "+e.Message)
		m.mu.Unlock()
		m.addLog("LOOT", uname, "🏅 "+e.Message)
	case "maint_notice":
		if e.Message != "" {
			m.mu.Lock()
			appendAccHistoryLocked(m.getOrCreateRuntimeLocked(accountID), "[MAINT] "+e.Message)
			m.mu.Unlock()
			m.addLog("WARN", uname, "📢 Server thông báo bảo trì: "+e.Message+" → tiếp tục farm tới mốc ≤ 1 phút!")
		}
	case "server_maintenance":
		// Server báo còn <= 1 phút bảo trì HOẶC đang bảo trì -> đóng hết tab ngay (không cộng Circuit Breaker), tự dò bắt tay NRO mỗi 60s!
		rawMsg := strings.TrimSpace(e.Message)
		isImminent := strings.HasPrefix(rawMsg, "imminent|")
		dispMsg := strings.TrimPrefix(rawMsg, "imminent|")
		waitBeforeProbe := 60 * time.Second
		reasonText := "Server đang bảo trì — tự dò bắt tay NRO mỗi 60s"
		if isImminent {
			// Server vừa báo còn <= 1 phút nữa mới tắt -> chờ 2 phút cho server sập hẳn rồi mới bắt đầu dò mỗi 60s
			waitBeforeProbe = 2 * time.Minute
			reasonText = "Server bảo trì (≤ 1p) — đã đóng tab, bắt đầu dò mỗi 60s sau 2p"
		}
		m.mu.Lock()
		appendAccHistoryLocked(m.getOrCreateRuntimeLocked(accountID), "[MAINT] "+dispMsg)
		alreadyDyn := m.dynamicMaintActive
		justWoke := !m.lastMaintWakeAt.IsZero() && time.Since(m.lastMaintWakeAt) < 5*time.Minute
		if justWoke && !isImminent {
			waitBeforeProbe = 3 * time.Minute
			reasonText = "Server bảo trì (đóng cổng login) — thử dò lại sau 3 phút"
		}
		m.dynamicMaintActive = true
		m.inMaintenance = true
		m.dynamicMaintUntil = time.Now().Add(waitBeforeProbe)
		m.lastMaintProbeAt = time.Time{}
		m.maintReason = reasonText
		m.mu.Unlock()
		if !alreadyDyn {
			if isImminent {
				m.addLog("WARN", uname, "⏰ Server báo bảo trì còn ≤ 1 phút ("+dispMsg+") → tự đóng toàn bộ tab nghỉ, bắt đầu dò bắt tay NRO mỗi 60s sau 2 phút!")
			} else {
				m.addLog("WARN", uname, "🌙 Server đang bảo trì ("+dispMsg+") → tự đóng toàn bộ tab cho VPS nghỉ, dò bắt tay NRO mỗi 60s!")
			}
			go m.stopAllTabsInternal("Server bảo trì (tự dò mở lại mỗi 60s)", true)
		}
	case "fatal_error":
		reason := strings.TrimSpace(e.Message)
		if reason == "" {
			reason = "Lỗi đăng nhập nghiêm trọng (sai mật khẩu / khóa acc)"
		}
		m.mu.Lock()
		delete(m.desiredRunning, accountID)
		m.removeFromQueueLocked(accountID)
		m.fatalErrors[accountID] = reason
		rt := m.getOrCreateRuntimeLocked(accountID)
		curSeq := rt.LaunchSeq
		rt.FSMState = "ERROR"
		rt.LastError = reason
		rt.StatusText = reason
		appendAccHistoryLocked(rt, "[ERROR] "+reason)
		m.mu.Unlock()
		m.addLog("ERROR", uname, "Dừng auto-relog: "+reason)
		if cfg.TelegramEnabled {
			go m.telegram.Send(cfg.TelegramBotToken, cfg.TelegramChatID, "fatal_"+accountID, 30*time.Minute,
				fmt.Sprintf("<b>[%s]</b>\n⛔ <b>Lỗi Đăng Nhập (Đã dừng tự relog)</b>\nAcc: <code>%s</code>\nLý do: %s",
					html.EscapeString(store.NotifyHeaderText()), html.EscapeString(uname), html.EscapeString(reason)))
		}
		m.scheduleStopIfSeq(accountID, curSeq, 1500*time.Millisecond, reason)
	case "toggle_hide_window":
		wantHide := strings.TrimSpace(e.Message) == "1" || strings.EqualFold(strings.TrimSpace(e.Message), "true")
		m.mu.Lock()
		rt := m.getOrCreateRuntimeLocked(accountID)
		if !rt.Headless {
			rt.BlackScreen = wantHide
			m.blackScreenCmdAt[accountID] = time.Now()
			if !wantHide {
				m.launchModeOverride[accountID] = "visible"
			} else if m.launchModeOverride[accountID] == "visible" {
				delete(m.launchModeOverride, accountID)
			}
		}
		hwnd := rt.HWND
		pid := rt.PID
		isHeadless := rt.Headless
		m.mu.Unlock()
		if !isHeadless {
			if (hwnd == 0 || !launcher.IsWindowValid(hwnd)) && pid > 0 {
				hwnd = launcher.FindAnyMainWindowByPID(pid)
				if hwnd != 0 {
					m.mu.Lock()
					if rt2, ok2 := m.runtimes[accountID]; ok2 {
						rt2.HWND = hwnd
					}
					m.mu.Unlock()
				}
			}
			if hwnd != 0 {
				if wantHide {
					launcher.HideWindow(hwnd)
				} else {
					launcher.ShowAndRaiseWindow(hwnd)
				}
				m.triggerAutoArrange(250 * time.Millisecond)
			}
			if wantHide {
				m.addLog("INFO", uname, "🕶 Bật Ẩn tab game (B)")
			} else {
				m.addLog("INFO", uname, "👁 Hiện lại tab game (B)")
			}
		}
	case "user_registered":
		m.handleUserRegisteredEvent(accountID, e.Message)
	default:
		if m.handleChallengeEvent(acc, e) {
			m.notifyUI()
			return
		}
		if m.handleClanEvent(acc, e) {
			m.notifyUI()
			return
		}
		if e.Message != "" {
			m.addLog("INFO", uname, e.Message)
		}
	}
	m.notifyUI()
}

func (m *Manager) handleDisconnect(accountID string) {
	_, exists := m.store.GetAccountByID(accountID)
	stoppedVisible := false
	returnToHeadless := false
	m.mu.Lock()
	if !exists {
		if rt, ok := m.runtimes[accountID]; ok && !rt.Headless && (rt.PID > 0 || rt.HWND != 0) {
			stoppedVisible = true
		}
		delete(m.runtimes, accountID)
		delete(m.desiredRunning, accountID)
		delete(m.explicitlyStopped, accountID)
		delete(m.peekReturnHeadless, accountID)
		delete(m.restartTimes, accountID)
		delete(m.fatalErrors, accountID)
		delete(m.knownLootCounts, accountID)
	} else if rt, ok := m.runtimes[accountID]; ok {
		rt.Connected = false
		if !m.isAccountAliveLocked(accountID, rt) {
			wasVisibleRunning := rt.Running && !rt.Headless
			if !rt.Headless && (rt.PID > 0 || rt.HWND != 0) {
				stoppedVisible = true
			}
			rt.Running = false
			rt.PID = 0
			rt.HWND = 0
			rt.LaunchSeq = 0
			if wasVisibleRunning && !m.launching[accountID] && m.peekReturnHeadless[accountID] && m.desiredRunning[accountID] {
				delete(m.peekReturnHeadless, accountID)
				m.launchModeOverride[accountID] = "headless"
				returnToHeadless = true
				if rt.FSMState != "DONE" {
					rt.FSMState = "IDLE"
					rt.StatusText = "Đóng cửa sổ soi → tự lặn lại Rust ngầm..."
				}
			} else if rt.FSMState != "DONE" {
				rt.FSMState = "IDLE"
				rt.StatusText = "Đã ngắt kết nối"
			}
		}
	}
	m.mu.Unlock()
	m.onClanClientDisconnect(accountID)
	m.onChallengeClientDisconnect(accountID)
	m.notifyUI()
	if stoppedVisible {
		m.triggerAutoArrange(250 * time.Millisecond)
	}
	if returnToHeadless {
		go func(id string) {
			select {
			case <-time.After(350 * time.Millisecond):
			case <-m.ctx.Done():
				return
			}
			if !m.shouldContinueDelayedLaunch(id) {
				return
			}
			if err := m.StartOne(id); err != nil {
				m.addLog("ERROR", id, "Không thể tự lặn lại Rust ngầm sau khi soi: "+err.Error())
			}
		}(accountID)
	}
}

func (m *Manager) onNewSKHDropped(accountID string, items []model.LootItem) {
	acc, _ := m.store.GetAccountByID(accountID)
	sv, _ := m.store.GetServerByID(acc.ServerID)
	cfg := m.store.GetSettings()

	for _, it := range items {
		_ = m.store.AppendLootHistory(model.LootHistoryEntry{
			ID:         fmt.Sprintf("%d_%s", model.NowUnixMs(), accountID),
			AccountID:  accountID,
			Username:   acc.Username,
			ServerName: sv.Name,
			Item:       it,
			FoundAt:    model.NowUnixMs(),
		})
		starTxt := ""
		if it.Stars > 0 {
			starTxt = fmt.Sprintf(" (%d sao)", it.Stars)
		}
		m.addLog("LOOT", acc.Username, fmt.Sprintf("NỔ SKH: %s — Set %s%s", it.Name, it.SetName, starTxt))
		if cfg.TelegramEnabled && cfg.NotifyOnSKH {
			msg := fmt.Sprintf("<b>[%s]</b>\n🔥 <b>NỔ ĐỒ SET KÍCH HOẠT!</b>\nAcc: <code>%s</code> (%s)\nMón: <b>%s</b>\nBộ: <b>Set %s</b>%s",
				html.EscapeString(store.NotifyHeaderText()),
				html.EscapeString(acc.Username),
				html.EscapeString(sv.Name),
				html.EscapeString(it.Name),
				html.EscapeString(it.SetName),
				html.EscapeString(starTxt))
			go m.telegram.Send(cfg.TelegramBotToken, cfg.TelegramChatID, "", 0, msg)
		}
	}

	if cfg.TelegramEnabled && cfg.NotifyOnFullSet {
		rep := m.GetLootReport()
		for _, gs := range rep.GlobalSets {
			if gs.CompleteSets > 0 {
				go m.telegram.Send(cfg.TelegramBotToken, cfg.TelegramChatID,
					fmt.Sprintf("fullset_%s_%d", gs.SetName, gs.CompleteSets), 1*time.Hour,
					fmt.Sprintf("<b>[%s]</b>\n🏆 <b>ĐỦ 5/5 SET %s (%s)!</b>\nTổng bộ hoàn chỉnh hiện có: <b>%d bộ</b>",
						html.EscapeString(store.NotifyHeaderText()),
						html.EscapeString(gs.SetName),
						html.EscapeString(gs.Planet),
						gs.CompleteSets))
			}
		}
	}
}

// --- Supervisor Loop (Watchdog + Auto Rotation + Maintenance Window) ---

func (m *Manager) supervisorLoop() {
	ticker := time.NewTicker(2 * time.Second)
	defer ticker.Stop()

	for {
		select {
		case <-m.ctx.Done():
			return
		case <-ticker.C:
			m.tickSupervisor()
		}
	}
}

func isExemptZoneSpreadMap(mapID int) bool {
	if mapID < 0 {
		return true
	}
	if mapID == 0 || mapID == 7 || mapID == 14 || (mapID >= 21 && mapID <= 26) || (mapID >= 39 && mapID <= 47) || mapID == 84 {
		return true
	}
	return false
}

// spreadCrowdedOwnZones tự động tách khu từng acc một nếu có quá 3 clone của chính mình dồn vào chung 1 khu cày quái.
func (m *Manager) tickSupervisor() {
	if !store.RuntimeIntegrityOK() {
		m.stopAllTabsInternal("Phát hiện bản cài đặt bị chỉnh sửa", false)
		return
	}
	cfg := m.store.GetSettings()
	launcher.CloseCrashDialogs()
	nowTime := time.Now()

	// 0. Kiểm tra Lịch Khung Giờ Chạy Tự Chọn (nhiều ca trong ngày)
	outsideSched := cfg.ScheduleEnabled && len(cfg.ScheduleWindows) > 0 && !IsInAnyTimeWindow(nowTime, cfg.ScheduleWindows)
	m.mu.Lock()
	prevOutSched := m.outsideSchedule
	m.outsideSchedule = outsideSched
	if outsideSched {
		m.maintReason = "Nghỉ ngoài khung giờ ca chạy"
	} else if prevOutSched && !m.inMaintenance {
		m.maintReason = ""
	}
	m.mu.Unlock()

	if outsideSched {
		if !prevOutSched {
			m.addLog("INFO", "SYSTEM", "Hết ca chạy theo khung giờ → tự đóng toàn bộ tab nghỉ & xả RAM (chờ ca kế tiếp)!")
			m.stopAllTabsInternal("Nghỉ ngoài khung giờ chơi", true)
			m.notifyUI()
		}
		return
	} else if prevOutSched {
		m.addLog("INFO", "SYSTEM", "⏰ Đến khung giờ ca chạy → tự động mở lại dàn acc!")
		m.notifyUI()
	}

	// 1. Bảo trì thông minh (khung định kỳ + bảo trì đột xuất + tự dò cổng TCP mỗi 60s trước khi mở lại)
	inSchedMaint := cfg.MaintenanceEnabled && isInTimeWindow(nowTime, cfg.MaintenanceStart, cfg.MaintenanceEnd)
	m.mu.Lock()
	prevMaint := m.inMaintenance
	dynActive := m.dynamicMaintActive
	dynUntil := m.dynamicMaintUntil
	lastProbe := m.lastMaintProbeAt
	m.mu.Unlock()

	if inSchedMaint {
		m.mu.Lock()
		m.inMaintenance = true
		m.maintReason = fmt.Sprintf("Nghỉ bảo trì định kỳ (%s–%s)", cfg.MaintenanceStart, cfg.MaintenanceEnd)
		m.mu.Unlock()
		if !prevMaint {
			m.addLog("WARN", "SYSTEM", fmt.Sprintf("Vào khung giờ nghỉ bảo trì (%s–%s) → tạm đóng tab xả RAM (hết giờ tự dò cổng mở lại)!", cfg.MaintenanceStart, cfg.MaintenanceEnd))
			m.stopAllTabsInternal("Nghỉ khung giờ bảo trì", true)
			m.notifyUI()
		}
		return
	}

	// Vừa hết khung bảo trì định kỳ hoặc đang trong trạng thái bảo trì đột xuất -> dò cổng TCP server NRO không chặn tick mỗi 60s trước khi bung tab!
	if dynActive || prevMaint {
		if dynActive && nowTime.Before(dynUntil) {
			return
		}
		if prevMaint && !dynActive {
			// Vừa kết thúc khung giờ bảo trì định kỳ -> dò cổng ngay lập tức
			lastProbe = time.Time{}
		}
		if nowTime.Sub(lastProbe) < 60*time.Second {
			return
		}
		m.mu.Lock()
		if m.maintProbeInFlight {
			m.mu.Unlock()
			return
		}
		m.maintProbeInFlight = true
		m.lastMaintProbeAt = nowTime
		m.mu.Unlock()

		go func() {
			ok := m.probeAnyServerPort()
			m.mu.Lock()
			m.maintProbeInFlight = false
			if !ok {
				m.inMaintenance = true
				m.dynamicMaintActive = true
				m.maintReason = "Server NRO chưa mở (đã dò bắt tay) — thử lại sau 60s"
				m.mu.Unlock()
				m.addLog("WARN", "SYSTEM", "Dò bắt tay server NRO chưa mở → đợi tiếp 60s...")
				m.notifyUI()
				return
			}
			m.inMaintenance = false
			m.dynamicMaintActive = false
			m.maintReason = ""
			m.lastMaintWakeAt = time.Now()
			m.mu.Unlock()
			m.addLog("INFO", "SYSTEM", "✅ Server NRO đã mở lại & bắt tay thành công → tự động bung lại dàn acc!")
			m.notifyUI()
		}()
		return
	}

	// 2. Watchdog kiểm tra PID sống/chết, treo cửa sổ, timeout kết nối Socket & giám sát RAM 3 chốt chặn
	now := model.NowUnixMs()
	startupTimeoutMs := int64(cfg.StartupTimeoutSec) * 1000
	if startupTimeoutMs < 20000 {
		startupTimeoutMs = 45000
	}

	m.mu.Lock()
	shouldSampleRam := nowTime.Sub(m.lastRamSampleAt) >= 3*time.Second
	if shouldSampleRam {
		m.lastRamSampleAt = nowTime
	}
	m.mu.Unlock()

	swarmPrivKB := 0
	swarmCount := 0
	if shouldSampleRam && m.swarm != nil {
		if spid := m.swarm.PID(); spid > 0 {
			swarmPrivKB, _ = launcher.GetProcessMemoryKB(spid)
			swarmCount = m.swarm.ActiveCount()
		}
	}
	ramChanged := false

	var deadOrHung []string
	var exitedUnexpectedly []string
	var ramTrimTargets []struct {
		id  string
		pid int
		mb  int
	}
	var ramSoftRestartTargets []struct {
		id string
		mb int
	}
	var headlessTrimPIDs []int
	var hideHWNDTargets []uintptr
	exitedVisible := false
	validAccs := make(map[string]bool)
	for _, a := range m.store.GetAccounts() {
		validAccs[a.ID] = true
	}
	m.mu.Lock()
	for id, rt := range m.runtimes {
		if !validAccs[id] {
			m.removeFromQueueLocked(id)
			delete(m.runtimes, id)
			delete(m.desiredRunning, id)
			delete(m.peekReturnHeadless, id)
			delete(m.restartTimes, id)
			delete(m.fatalErrors, id)
			delete(m.dataSyncSoftReopens, id)
			delete(m.ipLimitRetries, id)
			delete(m.knownLootCounts, id)
			delete(m.ramHighSince, id)
			delete(m.loginStuckSince, id)
			delete(m.ramLastTrimAt, id)
			delete(m.headlessLastTrimAt, id)
			delete(m.launchModeOverride, id)
			delete(m.blackScreenCmdAt, id)
			delete(m.launching, id)
			continue
		}
		if !rt.Running {
			rt.RamMB = 0
			rt.RamKB = 0
			rt.SwarmTotalKB = 0
			delete(m.ramHighSince, id)
			delete(m.loginStuckSince, id)
			continue
		}
		if rt.PID > 0 && !m.isAccountAliveLocked(id, rt) {
			if !rt.Headless {
				exitedVisible = true
			}
			rt.Running = false
			rt.Connected = false
			rt.PID = 0
			rt.HWND = 0
			rt.LaunchSeq = 0
			rt.RamMB = 0
			rt.RamKB = 0
			rt.SwarmTotalKB = 0
			delete(m.ramHighSince, id)
			if rt.FSMState != "DONE" && rt.FSMState != "ERROR" {
				rt.FSMState = "IDLE"
				if !rt.Headless && !m.launching[id] && m.peekReturnHeadless[id] && m.desiredRunning[id] {
					delete(m.peekReturnHeadless, id)
					m.launchModeOverride[id] = "headless"
					rt.StatusText = "Đóng cửa sổ soi → tự lặn lại Rust ngầm..."
					exitedUnexpectedly = append(exitedUnexpectedly, id)
				} else if m.desiredRunning[id] {
					rt.StatusText = "Tab vừa thoát — Watchdog chuẩn bị mở lại..."
					exitedUnexpectedly = append(exitedUnexpectedly, id)
				} else {
					rt.StatusText = "Tiến trình đã thoát"
				}
			}
			continue
		}
		// Kẹt lúc mới mở quá lâu không nối được socket
		if !rt.Connected && now-rt.StartedAt > startupTimeoutMs {
			deadOrHung = append(deadOrHung, id)
			continue
		}
		// Treo cửa sổ Win32 (bỏ qua với tab Headless không có cửa sổ)
		if !rt.Headless && rt.HWND != 0 && launcher.IsWindowHung(rt.HWND) && now-rt.LastHeartbeat > 25000 {
			deadOrHung = append(deadOrHung, id)
			continue
		}
		// Mất nhịp tim quá 75s
		if rt.Connected && now-rt.LastHeartbeat > 75000 {
			delete(m.loginStuckSince, id)
			deadOrHung = append(deadOrHung, id)
			continue
		}
		// Chống treo kẹt màn LOGIN vĩnh viễn dù IPC heartbeat vẫn đều (bỏ qua bảo trì / tạo NV / khai báo 18+ / cooldown server)
		if rt.Connected && isStuckLoginCandidate(rt.FSMState, rt.StatusText) {
			since, ok := m.loginStuckSince[id]
			if !ok {
				m.loginStuckSince[id] = nowTime
			} else if nowTime.Sub(since) >= 150*time.Second {
				delete(m.loginStuckSince, id)
				deadOrHung = append(deadOrHung, id)
				continue
			}
		} else {
			delete(m.loginStuckSince, id)
		}

		// Trim nhẹ WorkingSet mỗi 90s cho tab Headless C# (bỏ qua daemon Rust IOCP dùng ~45KB/acc)
		if rt.Headless && !m.isSwarmPID(rt.PID) && rt.Connected && rt.PID > 0 && now-rt.StartedAt > 15000 {
			if lastT := m.headlessLastTrimAt[id]; lastT.IsZero() || nowTime.Sub(lastT) >= 90*time.Second {
				m.headlessLastTrimAt[id] = nowTime
				headlessTrimPIDs = append(headlessTrimPIDs, rt.PID)
			}
		}
		if !rt.Headless && rt.BlackScreen && rt.PID > 0 {
			if rt.HWND == 0 {
				rt.HWND = launcher.FindAnyMainWindowByPID(rt.PID)
			}
			if rt.HWND != 0 && launcher.IsWindowVisible(rt.HWND) {
				hideHWNDTargets = append(hideHWNDTargets, rt.HWND)
			}
		}

		// Giám sát RAM thật (psapi.dll) + 3 chốt chặn chống tắt oan
		if shouldSampleRam && rt.PID > 0 {
			if m.isSwarmPID(rt.PID) {
				if swarmPrivKB > 0 {
					denom := swarmCount
					if denom < 1 {
						denom = 1
					}
					perKB := swarmPrivKB / denom
					if perKB < 1 {
						perKB = 1
					}
					if rt.RamKB != perKB || rt.SwarmTotalKB != swarmPrivKB || rt.RamMB != 0 {
						rt.RamKB = perKB
						rt.SwarmTotalKB = swarmPrivKB
						rt.RamMB = 0
						ramChanged = true
					}
				}
				delete(m.ramHighSince, id)
				continue
			}
			_, wsKB := launcher.GetProcessMemoryKB(rt.PID)
			mb := wsKB / 1024
			if mb > 0 && (rt.RamMB != mb || rt.RamKB != wsKB) {
				rt.RamMB = mb
				rt.RamKB = wsKB
				rt.SwarmTotalKB = 0
				ramChanged = true
			}
			if cfg.MaxTabRamMB > 0 && rt.Connected {
				if rt.RamMB >= cfg.MaxTabRamMB {
					since, tracking := m.ramHighSince[id]
					if !tracking {
						m.ramHighSince[id] = nowTime
						since = nowTime
					}
					lastTrim := m.ramLastTrimAt[id]
					if nowTime.Sub(since) >= 3*time.Minute && !lastTrim.IsZero() && nowTime.Sub(lastTrim) >= 60*time.Second {
						// Chốt 2 (vượt ngưỡng liên tục >= 3p) + Chốt 3 (CHỈ restart khi đang FARM yên ổn, cấm cắt STORE/SELL/BUFF/TRAVEL!)
						if rt.FSMState == "FARM" {
							delete(m.ramHighSince, id)
							ramSoftRestartTargets = append(ramSoftRestartTargets, struct {
								id string
								mb int
							}{id: id, mb: rt.RamMB})
						}
					} else if nowTime.Sub(lastTrim) >= 90*time.Second {
						// Chốt 1: Thử xả RAM nhẹ trước (.NET GC + Win32 EmptyWorkingSet)
						m.ramLastTrimAt[id] = nowTime
						ramTrimTargets = append(ramTrimTargets, struct {
							id  string
							pid int
							mb  int
						}{id: id, pid: rt.PID, mb: rt.RamMB})
					}
				} else if rt.RamMB < cfg.MaxTabRamMB-20 {
					delete(m.ramHighSince, id)
				}
			}
		}
	}
	m.mu.Unlock()

	if ramChanged {
		m.notifyUI()
	}

	if exitedVisible {
		m.triggerAutoArrange(250 * time.Millisecond)
	}

	for _, pid := range headlessTrimPIDs {
		launcher.TrimProcessWorkingSet(pid)
	}
	for _, hwnd := range hideHWNDTargets {
		launcher.HideWindow(hwnd)
	}

	for _, t := range ramTrimTargets {
		_ = m.hub.SendTo(t.id, protocol.ServerCmd{Cmd: "trim_memory"})
		launcher.TrimProcessWorkingSet(t.pid)
		if acc, ok := m.store.GetAccountByID(t.id); ok {
			m.addLog("INFO", acc.Username, fmt.Sprintf("🧹 RAM đạt %dMB (>= %dMB) → đã xả rác nhẹ (chờ 60–90s đo lại)", t.mb, cfg.MaxTabRamMB))
		}
	}

	for _, t := range ramSoftRestartTargets {
		if acc, ok := m.store.GetAccountByID(t.id); ok {
			m.addLog("WARN", acc.Username, fmt.Sprintf("♻️ RAM %dMB vượt ngưỡng liên tục > 3 phút lúc FARM → restart mềm xả sạch 100%% RAM!", t.mb))
		}
		// Không gọi recordRestart -> không bao giờ làm bật Circuit Breaker!
		m.stopOneInternal(t.id, fmt.Sprintf("Restart mềm xả RAM (%dMB)", t.mb), true)
	}

	for _, id := range exitedUnexpectedly {
		m.recordRestart(id)
		if acc, ok := m.store.GetAccountByID(id); ok {
			m.addLog("WARN", acc.Username, "Phát hiện tab tự thoát / crash → Watchdog 24/7 sẽ mở lại!")
		}
		m.notifyUI()
	}

	for _, id := range deadOrHung {
		m.recordRestart(id)
		m.stopOneInternal(id, "Watchdog diệt tab treo / mất nhịp tim (sẽ mở lại)", true)
	}
	if len(deadOrHung) > 0 {
		m.triggerServerMaintenanceProbeAsync("Tab mất kết nối / quá hạn khởi động")
	}

	// Điều phối Up cùng nhau (gom 1 khu + luân phiên cắm Vệ tinh theo danh sách) & giãn khu solo
	m.tickGroupFarm()
	m.spreadCrowdedOwnZones(nowTime, now)
	m.tickClanCoordinator()
	m.sweepStaleMaps(nowTime, now)

	// 2.5. Watchdog 24/7 Auto-Reopen: mọi tab người dùng đã bấm Chạy mà bị tắt/lag/crash sẽ TỰ ĐỘNG MỞ LẠI!
	m.mu.RLock()
	canLaunchNow := !time.Now().Before(m.nextLaunchAt)
	m.mu.RUnlock()
	desiredIDs := m.orderedDesiredAccountIDs()

	if canLaunchNow && len(desiredIDs) > 0 {
		maxTabsCap := effectiveMaxTabs(cfg)
		for _, id := range desiredIDs {
			m.mu.RLock()
			runningNow := m.runningCountLocked()
			m.mu.RUnlock()
			if runningNow >= maxTabsCap {
				break
			}
			acc, exists := m.store.GetAccountByID(id)
			if !exists || acc.Done {
				m.mu.Lock()
				delete(m.desiredRunning, id)
				m.mu.Unlock()
				continue
			}
			m.mu.RLock()
			rt, ok := m.runtimes[id]
			isRunning := (ok && rt.Running) || m.launching[id] || m.startBatchPending[id]
			fatalReason, isFatal := m.fatalErrors[id]
			m.mu.RUnlock()
			if isRunning {
				continue
			}
			if isFatal {
				m.mu.Lock()
				delete(m.desiredRunning, id)
				r := m.getOrCreateRuntimeLocked(id)
				r.FSMState = "ERROR"
				r.LastError = fatalReason
				r.StatusText = fatalReason
				m.mu.Unlock()
				continue
			}
			if m.isCircuitOpen(id, cfg.MaxRestarts10Min) {
				m.mu.Lock()
				delete(m.desiredRunning, id)
				r := m.getOrCreateRuntimeLocked(id)
				r.FSMState = "ERROR"
				r.LastError = fmt.Sprintf("Tạm ngưng (tự mở lại quá %d lần/10p)", cfg.MaxRestarts10Min)
				r.StatusText = r.LastError
				m.mu.Unlock()
				m.addLog("ERROR", acc.Username, "Circuit breaker kích hoạt — dừng mở lại để tránh spam")
				m.notifyUI()
				continue
			}

			m.mu.Lock()
			if m.launching[id] || m.startBatchPending[id] || !m.desiredRunning[id] || m.explicitlyStopped[id] {
				m.mu.Unlock()
				continue
			}
			if rtNow, okNow := m.runtimes[id]; okNow && rtNow != nil && rtNow.Running {
				m.mu.Unlock()
				continue
			}
			m.launching[id] = true
			delay := randomDelayMs(cfg.LoginDelayMinMs, cfg.LoginDelayMaxMs)
			m.nextLaunchAt = time.Now().Add(delay)
			m.mu.Unlock()

			m.addLog("INFO", acc.Username, "🔄 Watchdog 24/7 tự mở lại tab...")
			go func(targetID, uname string, autoArrange bool) {
				defer func() {
					m.mu.Lock()
					delete(m.launching, targetID)
					m.mu.Unlock()
				}()
				if err := m.startOneInternal(targetID, true); err == nil {
					if autoArrange {
						m.triggerAutoArrange(500 * time.Millisecond)
					}
				} else {
					m.recordRestart(targetID)
					m.addLog("ERROR", uname, err.Error())
				}
			}(id, acc.Username, cfg.AutoArrangeGrid)
			return
		}
	}

	// 2.6. Hàng đợi chạy song song theo giới hạn MaxTabs — mở song song nhiều slot trống ngay lập tức (tối đa 8 luồng/nhịp)
	if canLaunchNow {
		m.mu.Lock()
		maxTabs := effectiveMaxTabs(cfg)
		var batchQueue []string
		for len(m.startQueue) > 0 && len(batchQueue) < 8 {
			if m.activeSlotsLocked() >= maxTabs {
				break
			}
			cand := m.startQueue[0]
			m.startQueue = m.startQueue[1:]
			delete(m.startQueueSet, cand)
			acc, exists := m.store.GetAccountByID(cand)
			if !exists || acc.Done {
				continue
			}
			rt, ok := m.runtimes[cand]
			if (ok && rt != nil && rt.Running) || m.launching[cand] || m.desiredRunning[cand] || m.startBatchPending[cand] {
				continue
			}
			m.launching[cand] = true
			batchQueue = append(batchQueue, cand)
		}
		m.mu.Unlock()
		if len(batchQueue) > 0 {
			m.ResetCircuitBreaker(batchQueue)
			for _, qid := range batchQueue {
				if acc, ok := m.store.GetAccountByID(qid); ok {
					m.addLog("INFO", acc.Username, "🚀 Có luồng trống — mở tiếp acc trong hàng đợi")
				}
				go func(targetID string) {
					defer func() {
						m.mu.Lock()
						delete(m.launching, targetID)
						m.mu.Unlock()
					}()
					if err := m.startOneInternal(targetID, true); err != nil {
						m.recordRestart(targetID)
						m.addLog("ERROR", targetID, err.Error())
					}
				}(qid)
			}
			m.mu.Lock()
			m.nextLaunchAt = time.Now().Add(900 * time.Millisecond)
			m.mu.Unlock()
			return
		}
	}

	// 3. Nếu đang bật AutoRunning -> tự xoay vòng giữ đủ MaxTabs (mở song song các slot trống cho dàn luồng cao!)
	if !m.IsAutoRunning() {
		return
	}
	m.mu.RLock()
	if time.Now().Before(m.nextLaunchAt) {
		m.mu.RUnlock()
		return
	}
	autoMode := m.autoRunMode
	runningCount := m.activeSlotsLocked()
	m.mu.RUnlock()

	maxTabs := effectiveMaxTabs(cfg)
	if runningCount >= maxTabs {
		return
	}

	freeSlots := maxTabs - runningCount
	if freeSlots > 8 {
		freeSlots = 8
	}
	accs := m.store.GetAccounts()
	var toLaunch []string
	for _, acc := range accs {
		if len(toLaunch) >= freeSlots {
			break
		}
		if acc.Done || isAuxRole(acc.AccountRole) {
			continue
		}
		m.mu.RLock()
		rt, exists := m.runtimes[acc.ID]
		isRunning := (exists && rt.Running) || m.launching[acc.ID] || m.startBatchPending[acc.ID] || m.startQueueSet[acc.ID]
		m.mu.RUnlock()
		if isRunning {
			continue
		}
		m.mu.RLock()
		fatalReason, isFatal := m.fatalErrors[acc.ID]
		m.mu.RUnlock()
		if isFatal {
			m.mu.Lock()
			r := m.getOrCreateRuntimeLocked(acc.ID)
			r.FSMState = "ERROR"
			r.LastError = fatalReason
			r.StatusText = fatalReason
			m.mu.Unlock()
			continue
		}
		if m.isCircuitOpen(acc.ID, cfg.MaxRestarts10Min) {
			m.mu.Lock()
			r := m.getOrCreateRuntimeLocked(acc.ID)
			r.FSMState = "ERROR"
			r.LastError = "Tạm ngưng (restart liên tiếp quá ngưỡng)"
			r.StatusText = r.LastError
			m.mu.Unlock()
			continue
		}
		m.mu.Lock()
		rtNow, existsNow := m.runtimes[acc.ID]
		alreadyBusy := (existsNow && rtNow != nil && rtNow.Running) || m.launching[acc.ID] || m.startBatchPending[acc.ID] || m.startQueueSet[acc.ID]
		overCap := m.activeSlotsLocked() >= maxTabs
		if alreadyBusy || overCap {
			m.mu.Unlock()
			if overCap {
				break
			}
			continue
		}
		if autoMode == "headless" || autoMode == "visible" {
			m.launchModeOverride[acc.ID] = autoMode
		}
		m.launching[acc.ID] = true
		m.mu.Unlock()
		toLaunch = append(toLaunch, acc.ID)
	}
	if len(toLaunch) > 0 {
		for _, id := range toLaunch {
			go func(targetID string) {
				defer func() {
					m.mu.Lock()
					delete(m.launching, targetID)
					m.mu.Unlock()
				}()
				if err := m.startOneInternal(targetID, true); err != nil {
					m.recordRestart(targetID)
					m.addLog("ERROR", targetID, err.Error())
				}
			}(id)
		}
		m.mu.Lock()
		m.nextLaunchAt = time.Now().Add(900 * time.Millisecond)
		m.mu.Unlock()
	}
}

func (m *Manager) applyStickySession(accID string, item model.ProxyItem, suffix string) (model.ProxyItem, string) {
	if !proxy.IsStickyTemplate(item.Username) {
		if suffix != "" {
			return item, fmt.Sprintf("%s:%d %s", item.Host, item.Port, suffix)
		}
		return item, fmt.Sprintf("%s:%d", item.Host, item.Port)
	}
	m.stickyMu.Lock()
	sid := m.stickySessions[accID]
	if sid == "" {
		sid = proxy.NewSessionID()
		m.stickySessions[accID] = sid
	}
	m.stickyMu.Unlock()
	out := proxy.WithStickySession(item, sid)
	lbl := proxy.StickyLabel(out)
	if suffix != "" {
		lbl += " " + suffix
	}
	return out, lbl
}

// rotateStickySessionIfSupported đổi mã phiên Sticky mới cho acc CHỈ ở pha tạo NV (khi gặp lỗi 6/9).
// Tuyệt đối không gọi trong lúc acc đang cày bình thường để tránh rớt TCP ăn khóa 30s Teamobi.
func (m *Manager) rotateStickySessionIfSupported(acc model.Account, cfg model.AppSettings) string {
	item, ok, _, err := m.resolveBaseProxyItem(acc, cfg)
	if err != nil || !ok || !proxy.IsStickyTemplate(item.Username) {
		return ""
	}
	nextSid := proxy.NewSessionID()
	m.stickyMu.Lock()
	m.stickySessions[acc.ID] = nextSid
	m.stickyMu.Unlock()
	return nextSid
}

func (m *Manager) resolveBaseProxyItem(acc model.Account, cfg model.AppSettings) (model.ProxyItem, bool, string, error) {
	if strings.TrimSpace(acc.CustomProxy) != "" {
		cp, err := proxy.ParseLine(acc.CustomProxy, "http")
		if err != nil {
			return model.ProxyItem{}, false, "Proxy riêng lỗi", fmt.Errorf("proxy riêng không hợp lệ: %v — chặn rơi về IP nhà", err)
		}
		return cp, true, "(riêng)", nil
	}
	if acc.ProxyID == "custom" {
		return model.ProxyItem{}, false, "Thiếu proxy riêng", fmt.Errorf("tài khoản chọn Proxy riêng nhưng chưa nhập proxy — chặn rơi về IP nhà")
	}
	if acc.ProxyID == "home" {
		return model.ProxyItem{}, false, "Home", nil
	}
	proxies := m.store.GetProxies()

	// Nếu chỉ định proxy cố định (không phải ""/"auto"/"home") -> fail-closed nếu không tồn tại hoặc DIE!
	fixedSpecific := acc.ProxyID != "" && acc.ProxyID != "auto"
	if fixedSpecific {
		found := false
		for _, p := range proxies {
			if p.ID == acc.ProxyID {
				found = true
				if p.Status != "die" {
					return p, true, "", nil
				}
				if !cfg.AutoRotateProxy {
					return model.ProxyItem{}, false, "Proxy DIE", fmt.Errorf("proxy chỉ định %s:%d đang DIE (tắt tự xoay) — chặn rơi về IP nhà", p.Host, p.Port)
				}
				break
			}
		}
		if !found && (!cfg.AutoRotateProxy || len(proxies) == 0) {
			return model.ProxyItem{}, false, "Proxy đã xóa", fmt.Errorf("proxy chỉ định (%s) không còn trong kho — chặn rơi về IP nhà", acc.ProxyID)
		}
	}

	if len(proxies) == 0 {
		return model.ProxyItem{}, false, "Home", nil
	}

	// Phân bổ tự động theo MaxAccPerProxy (ưu tiên proxy live hoặc unknown, bỏ qua proxy die; fail-closed nếu hết proxy live!)
	maxPer := cfg.MaxAccPerProxy
	if maxPer <= 0 && !fixedSpecific {
		return model.ProxyItem{}, false, "Home", nil
	}
	if maxPer <= 0 {
		maxPer = 1
	}
	candidates := make([]model.ProxyItem, 0, len(proxies))
	for _, p := range proxies {
		if p.Status != "die" {
			candidates = append(candidates, p)
		}
	}
	if len(candidates) == 0 {
		return model.ProxyItem{}, false, "Hết proxy live (chặn)", fmt.Errorf("toàn bộ %d proxy trong kho đang DIE — chặn rơi về IP nhà", len(proxies))
	}

	// Tìm vị trí acc trong nhóm thực sự dùng pool "auto" để phân đều ổn định, không bị acc Done/Home/Role phụ làm lệch tải.
	accs := m.store.GetAccounts()
	accIdx := -1
	poolIdx := 0
	for _, a := range accs {
		usesAutoPool := !a.Done && !isAuxRole(a.AccountRole) &&
			strings.TrimSpace(a.CustomProxy) == "" &&
			(a.ProxyID == "" || a.ProxyID == "auto")
		if a.ID == acc.ID {
			accIdx = poolIdx
			break
		}
		if usesAutoPool {
			poolIdx++
		}
	}
	if accIdx < 0 {
		accIdx = 0
	}
	chosen := candidates[(accIdx/maxPer)%len(candidates)]
	return chosen, true, "", nil
}

func (m *Manager) resolveProxyItemForAccount(acc model.Account, cfg model.AppSettings) (model.ProxyItem, bool, string) {
	item, ok, tag, err := m.resolveBaseProxyItem(acc, cfg)
	if err != nil || !ok {
		return model.ProxyItem{}, false, tag
	}
	out, lbl := m.applyStickySession(acc.ID, item, tag)
	return out, true, lbl
}

func (m *Manager) resolveProxyForAccount(acc model.Account, cfg model.AppSettings) (string, string, string, error) {
	item, ok, tag, err := m.resolveBaseProxyItem(acc, cfg)
	if err != nil {
		return "", "", tag, err
	}
	if !ok {
		return "home", "http", tag, nil
	}
	out, lbl := m.applyStickySession(acc.ID, item, tag)
	return proxy.FormatForClient(out), out.Type, lbl, nil
}

func (m *Manager) recordRestart(accountID string) {
	m.mu.Lock()
	defer m.mu.Unlock()
	now := time.Now()
	cutoff := now.Add(-10 * time.Minute)
	var recent []time.Time
	for _, ts := range m.restartTimes[accountID] {
		if ts.After(cutoff) {
			recent = append(recent, ts)
		}
	}
	recent = append(recent, now)
	m.restartTimes[accountID] = recent
	rt := m.getOrCreateRuntimeLocked(accountID)
	rt.RestartCount = len(recent)
}

func (m *Manager) isCircuitOpen(accountID string, limit int) bool {
	if limit <= 0 {
		limit = 5
	}
	m.mu.RLock()
	defer m.mu.RUnlock()
	cutoff := time.Now().Add(-10 * time.Minute)
	cnt := 0
	for _, ts := range m.restartTimes[accountID] {
		if ts.After(cutoff) {
			cnt++
		}
	}
	return cnt >= limit
}

// dataSyncReopenCooldown tính độ trễ mở lại tab sau data_sync_reopen để né khóa 30s "đang online" của Teamobi.
func dataSyncReopenCooldown(softCnt int) time.Duration {
	if softCnt <= 1 {
		return 18 * time.Second
	}
	return 32 * time.Second
}

// resetTransientRestartState xóa trạng thái lỗi crash cũ khi soft-reopen mà không xóa bộ đếm dataSyncSoftReopens.
func (m *Manager) resetTransientRestartState(accountID string) {
	m.mu.Lock()
	delete(m.restartTimes, accountID)
	delete(m.fatalErrors, accountID)
	if rt, ok := m.runtimes[accountID]; ok {
		rt.RestartCount = 0
		rt.LastError = ""
	}
	m.mu.Unlock()
}

// ResetCircuitBreaker xóa bộ đếm lỗi để cho phép acc chạy lại.
func (m *Manager) ResetCircuitBreaker(ids []string) {
	m.mu.Lock()
	for _, id := range ids {
		delete(m.restartTimes, id)
		delete(m.fatalErrors, id)
		delete(m.dataSyncSoftReopens, id)
		delete(m.ipLimitRetries, id)
		if rt, ok := m.runtimes[id]; ok {
			rt.RestartCount = 0
			rt.LastError = ""
			isDoneAcc := false
			if acc, okAcc := m.store.GetAccountByID(id); okAcc && acc.Done {
				isDoneAcc = true
			}
			if !isDoneAcc && (rt.FSMState == "ERROR" || rt.FSMState == "DONE") {
				rt.FSMState = "IDLE"
				rt.StatusText = ""
				if !rt.Running {
					rt.ProgressPct = 0
				}
			}
		}
	}
	m.mu.Unlock()
	for _, id := range ids {
		if m.hub.IsConnected(id) {
			_ = m.hub.SendTo(id, protocol.ServerCmd{Cmd: "reset_milestone"})
		}
	}
	m.notifyUI()
}

func (m *Manager) getOrCreateRuntimeLocked(accountID string) *model.AccountRuntime {
	rt, ok := m.runtimes[accountID]
	if !ok {
		rt = &model.AccountRuntime{AccountID: accountID, FSMState: "IDLE", LastExpSec: -1}
		m.runtimes[accountID] = rt
	}
	return rt
}

func appendAccHistoryLocked(rt *model.AccountRuntime, msg string) {
	if rt == nil || strings.TrimSpace(msg) == "" {
		return
	}
	if len(rt.RecentEvents) > 0 && strings.HasSuffix(rt.RecentEvents[0], " "+msg) {
		return
	}
	line := time.Now().Format("15:04:05") + " " + msg
	rt.RecentEvents = append([]string{line}, rt.RecentEvents...)
	if len(rt.RecentEvents) > 25 {
		rt.RecentEvents = rt.RecentEvents[:25]
	}
}

func (m *Manager) addLog(level, account, msg string) {
	entry := model.LogEntry{
		Time:      time.Now().Format("15:04:05"),
		Level:     level,
		Account:   account,
		Message:   msg,
		Timestamp: model.NowUnixMs(),
	}
	m.mu.Lock()
	m.logs = append([]model.LogEntry{entry}, m.logs...)
	if len(m.logs) > maxLogEntries {
		m.logs = m.logs[:maxLogEntries]
	}
	m.mu.Unlock()
}

func (m *Manager) notifyUI() {
	if m.onStateChanged != nil {
		m.onStateChanged()
	}
}

func lootItemSig(it model.LootItem) string {
	return fmt.Sprintf("%d|%s|%s|%d", it.TemplateID, it.SetName, it.Slot, it.Stars)
}

func countSKHBySig(items []model.LootItem) map[string]int {
	counts := make(map[string]int)
	for _, it := range items {
		if it.IsSKH {
			counts[lootItemSig(it)]++
		}
	}
	return counts
}

func collectNewlyDroppedSKH(maxSeen map[string]int, items []model.LootItem) []model.LootItem {
	curCounts := make(map[string]int)
	var newlyDropped []model.LootItem
	for _, it := range items {
		if !it.IsSKH {
			continue
		}
		sig := lootItemSig(it)
		curCounts[sig]++
		if curCounts[sig] > maxSeen[sig] {
			maxSeen[sig] = curCounts[sig]
			newlyDropped = append(newlyDropped, it)
		}
	}
	return newlyDropped
}

func randomDelayMs(minMs, maxMs int) time.Duration {
	if minMs < 500 {
		minMs = 1500
	}
	if maxMs < minMs {
		maxMs = minMs + 1000
	}
	delta := maxMs - minMs
	if delta == 0 {
		return time.Duration(minMs) * time.Millisecond
	}
	return time.Duration(minMs+rand.Intn(delta+1)) * time.Millisecond
}

// triggerServerMaintenanceProbeAsync kiểm tra nền xem máy chủ NRO có đang bảo trì/sập cổng hay không;
// nếu có -> lập tức bật chế độ Nghỉ Bảo Trì Thông Minh, xóa bộ đếm lỗi Circuit Breaker để không khóa acc oan và dò lại mỗi 60s.
func (m *Manager) countLiveInWorldLocked(nowMs int64) int {
	n := 0
	for _, rt := range m.runtimes {
		if rt != nil && rt.Running && rt.Connected && rt.CharName != "" && rt.MapID >= 0 && nowMs-rt.LastHeartbeat <= 20000 {
			n++
		}
	}
	return n
}

func (m *Manager) triggerServerMaintenanceProbeAsync(reason string) {
	nowMs := model.NowUnixMs()
	m.mu.Lock()
	if m.inMaintenance || m.dynamicMaintActive || m.maintProbeInFlight || time.Since(m.lastMaintCheckAt) < 12*time.Second {
		m.mu.Unlock()
		return
	}
	// Nếu đang có >= 3 acc sống trong map có telemetry mới <= 20s -> server chắc chắn đang online, cấm báo bảo trì giả!
	if m.countLiveInWorldLocked(nowMs) >= 3 {
		m.mu.Unlock()
		return
	}
	m.maintProbeInFlight = true
	m.lastMaintCheckAt = time.Now()
	m.mu.Unlock()

	go func() {
		defer func() {
			m.mu.Lock()
			m.maintProbeInFlight = false
			m.mu.Unlock()
		}()
		if m.probeAnyServerPort() {
			return
		}
		m.mu.Lock()
		if m.inMaintenance || m.dynamicMaintActive || m.countLiveInWorldLocked(model.NowUnixMs()) >= 3 {
			m.mu.Unlock()
			return
		}
		m.dynamicMaintActive = true
		m.inMaintenance = true
		m.dynamicMaintUntil = time.Now().Add(60 * time.Second)
		m.lastMaintProbeAt = time.Time{}
		m.maintReason = "Máy chủ NRO không phản hồi (đang bảo trì) — tự dò bắt tay mỗi 60s"
		m.restartTimes = make(map[string][]time.Time)
		m.dataSyncSoftReopens = make(map[string]int)
		m.ipLimitRetries = make(map[string]int)
		for _, rt := range m.runtimes {
			if rt != nil {
				rt.RestartCount = 0
			}
		}
		m.mu.Unlock()
		m.addLog("WARN", "SYSTEM", fmt.Sprintf("🌙 Dò thấy máy chủ NRO không phản hồi (%s) → chuyển sang Nghỉ Bảo Trì Thông Minh, đóng tab & dò lại mỗi 60s!", reason))
		m.stopAllTabsInternal("Server NRO đang bảo trì / mất kết nối (dò mỗi 60s)", true)
		m.notifyUI()
	}()
}

// probeAnyServerPort dò nhẹ song song cổng TCP của máy chủ NRO đang được dàn acc dùng (hỗ trợ xuyên qua Proxy nếu IP gốc VPS bị chặn).
func (m *Manager) probeAnyServerPort() bool {
	type probeTarget struct {
		host     string
		port     int
		prx      model.ProxyItem
		useProxy bool
	}
	cfg := m.store.GetSettings()
	seen := make(map[string]bool)
	targets := make([]probeTarget, 0, 6)

	allProxies := m.store.GetProxies()
	sawDirectAcc := false
	for _, acc := range m.store.GetAccounts() {
		sv, ok := m.store.GetServerByID(acc.ServerID)
		if !ok || sv.Host == "" {
			continue
		}
		port := sv.Port
		if port <= 0 {
			port = 14445
		}
		prxItem, hasPrx, _ := m.resolveProxyItemForAccount(acc, cfg)
		if hasPrx {
			key := fmt.Sprintf("%s:%d@%s:%d", sv.Host, port, prxItem.Host, prxItem.Port)
			if !seen[key] && len(targets) < 6 {
				seen[key] = true
				targets = append(targets, probeTarget{host: sv.Host, port: port, prx: prxItem, useProxy: true})
			}
		} else if acc.ProxyID == "home" || len(allProxies) == 0 {
			sawDirectAcc = true
			directKey := fmt.Sprintf("direct|%s:%d", sv.Host, port)
			if !seen[directKey] && len(targets) < 8 {
				seen[directKey] = true
				targets = append(targets, probeTarget{host: sv.Host, port: port})
			}
		}
	}
	if len(targets) == 0 {
		if len(allProxies) == 0 || sawDirectAcc {
			for _, sv := range m.store.GetServers() {
				if sv.Host != "" {
					port := sv.Port
					if port <= 0 {
						port = 14445
					}
					targets = append(targets, probeTarget{host: sv.Host, port: port})
					break
				}
			}
		} else {
			// Tuyệt đối không probe trực tiếp bằng IP nhà nếu người dùng đã nạp proxy và không có acc nào dùng Home.
			for _, p := range allProxies {
				if p.Status == "die" {
					continue
				}
				for _, sv := range m.store.GetServers() {
					if sv.Host == "" {
						continue
					}
					port := sv.Port
					if port <= 0 {
						port = 14445
					}
					targets = append(targets, probeTarget{host: sv.Host, port: port, prx: p, useProxy: true})
					break
				}
				if len(targets) >= 3 {
					break
				}
			}
		}
	}
	if len(targets) == 0 {
		return true
	}
	resCh := make(chan bool, len(targets))
	var wg sync.WaitGroup
	for _, tgt := range targets {
		t := tgt
		wg.Add(1)
		go func() {
			defer wg.Done()
			if t.useProxy {
				resCh <- ProbeNROHandshakeViaProxy(t.prx, t.host, t.port, 4500*time.Millisecond)
			} else {
				addr := fmt.Sprintf("%s:%d", t.host, t.port)
				resCh <- ProbeNROHandshake(addr, 3200*time.Millisecond)
			}
		}()
	}
	wg.Wait()
	close(resCh)
	for ok := range resCh {
		if ok {
			return true
		}
	}
	return false
}

// ProbeNROHandshakeViaProxy kiểm tra bắt tay cmd -27 của máy chủ NRO xuyên qua Proxy HTTP/SOCKS5.
func ProbeNROHandshakeViaProxy(p model.ProxyItem, host string, port int, timeout time.Duration) bool {
	if timeout <= 0 {
		timeout = 5 * time.Second
	}
	ctx, cancel := context.WithTimeout(context.Background(), timeout)
	defer cancel()
	conn, err := proxy.DialTarget(ctx, p, host, port, timeout)
	if err != nil {
		return false
	}
	defer conn.Close()
	return ProbeNROHandshakeOnConn(conn, timeout)
}

// ProbeNROHandshake kiểm tra TCP + bắt tay chuẩn giao thức NRO (cmd -27 = 0xE5 xin session key).
// Chỉ trả true khi máy chủ NRO thực sự đã khởi động xong và nhả khóa mã hóa (không bị đánh lừa khi cổng mở nhưng server chưa sẵn sàng).
func ProbeNROHandshake(addr string, timeout time.Duration) bool {
	conn, err := net.DialTimeout("tcp", addr, timeout)
	if err != nil {
		return false
	}
	defer conn.Close()
	return ProbeNROHandshakeOnConn(conn, timeout)
}

// ProbeNROHandshakeOnConn thực thi trao đổi gói cmd -27 trên 1 kết nối TCP/Tunnel đã mở sẵn.
func ProbeNROHandshakeOnConn(conn net.Conn, timeout time.Duration) bool {
	_ = conn.SetDeadline(time.Now().Add(timeout))

	// Gửi gói cmd -27 (GET_SESSION_ID): [0xE5, 0x00, 0x00]
	if _, err := conn.Write([]byte{0xE5, 0x00, 0x00}); err != nil {
		return false
	}

	var hdr [3]byte
	if _, err := io.ReadFull(conn, hdr[:]); err != nil {
		return false
	}
	if hdr[0] != 0xE5 {
		return false
	}
	bodyLen := int(hdr[1])<<8 | int(hdr[2])
	if bodyLen < 2 || bodyLen > 4096 {
		return false
	}
	body := make([]byte, bodyLen)
	if _, err := io.ReadFull(conn, body); err != nil {
		return false
	}
	keyLen := int(body[0])
	return keyLen >= 1 && keyLen <= bodyLen-1
}

// isStuckLoginCandidate trả true khi tab đang kẹt ở trạng thái LOGIN (không phải bảo trì / tạo nhân vật / khai báo 18+ / chờ cooldown server).
func isStuckLoginCandidate(fsmState, statusText string) bool {
	if !strings.EqualFold(strings.TrimSpace(fsmState), "LOGIN") {
		return false
	}
	low := strings.ToLower(statusText)
	if strings.Contains(low, "bảo trì") || strings.Contains(low, "bao tri") ||
		strings.Contains(low, "maintenance") || strings.Contains(low, "perbaikan") ||
		strings.Contains(low, "tạo nhân vật") || strings.Contains(low, "18+") ||
		strings.Contains(low, "khai báo") || strings.Contains(low, "cooldown") ||
		strings.Contains(low, "wait") || strings.Contains(low, "tunggu") ||
		strings.Contains(low, "tải dữ liệu") {
		return false
	}
	return true
}
