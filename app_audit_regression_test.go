package main

import (
	"fmt"
	"strings"
	"sync"
	"testing"

	"hteam/modx-autoskh/internal/model"
)

func TestAuditMutateAccountsNoLostRegisteredUserUnderRace(t *testing.T) {
	app, _, _ := newTestAppIsolated(t)

	res, err := app.CreateAutoUserSlots(CreateAutoUserRequest{
		Count:     8,
		ServerID:  "sv7",
		ProfileID: "prof_moc2_clan",
		StartMode: "none",
	})
	if err != nil {
		t.Fatalf("CreateAutoUserSlots failed: %v", err)
	}

	var wg sync.WaitGroup
	// Goroutine 1: commit all 8 pending slots to real User... accounts
	wg.Add(1)
	go func() {
		defer wg.Done()
		for i, id := range res.AccountIDs {
			_, _, _ = app.store.CommitRegisteredUser(id, fmt.Sprintf("User9900%02d", i))
		}
	}()
	// Goroutine 2: concurrent CreateAutoUserSlots
	wg.Add(1)
	go func() {
		defer wg.Done()
		for i := 0; i < 4; i++ {
			_, _ = app.CreateAutoUserSlots(CreateAutoUserRequest{
				Count:     2,
				ServerID:  "sv7",
				ProfileID: "prof_moc2_clan",
				StartMode: "none",
			})
		}
	}()
	// Goroutine 3: concurrent BulkAssignAccounts on those same IDs
	wg.Add(1)
	go func() {
		defer wg.Done()
		for i := 0; i < 4; i++ {
			_ = app.BulkAssignAccounts(BulkAssignRequest{
				IDs:    res.AccountIDs,
				SetTag: true,
				Tag:    fmt.Sprintf("RaceTag-%d", i),
			})
		}
	}()
	// Goroutine 4: concurrent ImportGoldMules
	wg.Add(1)
	go func() {
		defer wg.Done()
		_, _ = app.ImportGoldMules(ImportGoldMulesRequest{
			RawText:  "mule_r1|pass1|sv7\nmule_r2|pass2|sv7",
			ServerID: "sv7",
		})
	}()
	wg.Wait()

	for i, id := range res.AccountIDs {
		acc, ok := app.store.GetAccountByID(id)
		if !ok {
			t.Fatalf("registered account %s disappeared under concurrent mutations", id)
		}
		want := fmt.Sprintf("User9900%02d", i)
		if acc.Username != want || acc.PendingReg || !acc.IsGuestUser {
			t.Fatalf("account %s clobbered: got user=%q pending=%v guest=%v, want %q", id, acc.Username, acc.PendingReg, acc.IsGuestUser, want)
		}
	}
}

func TestAuditUpdateAccountPreservesRegisteredGuestAndClearsFlagsOnPassword(t *testing.T) {
	app, _, _ := newTestAppIsolated(t)

	res, err := app.CreateAutoUserSlots(CreateAutoUserRequest{
		Count:     2,
		ServerID:  "sv7",
		ProfileID: "prof_moc2_clan",
		StartMode: "none",
	})
	if err != nil {
		t.Fatalf("CreateAutoUserSlots failed: %v", err)
	}
	staleSlot0, _ := app.store.GetAccountByID(res.AccountIDs[0])

	// Slot 0 registers while Edit modal is still holding stale AUTO_REG_ snapshot
	if _, changed, err := app.store.CommitRegisteredUser(staleSlot0.ID, "User887766"); err != nil || !changed {
		t.Fatalf("CommitRegisteredUser failed: changed=%v err=%v", changed, err)
	}
	_ = app.store.MarkAccountMilestoneDone(staleSlot0.ID, true, "Đạt Mốc 1", 250_000, 9)

	// Stale modal submits Tag change with old AUTO_REG_ username + PendingReg=true
	staleSlot0.Tag = "UpdatedTag"
	if err := app.UpdateAccount(staleSlot0); err != nil {
		t.Fatalf("UpdateAccount stale modal failed: %v", err)
	}
	got0, _ := app.store.GetAccountByID(staleSlot0.ID)
	if got0.Username != "User887766" || got0.PendingReg || !got0.IsGuestUser || got0.Tag != "UpdatedTag" {
		t.Fatalf("stale Edit modal clobbered registered guest user: %+v", got0)
	}
	if got0.ReachedPower != 250_000 {
		t.Fatalf("stale Edit modal falsely triggered rename reset of ReachedPower: %d", got0.ReachedPower)
	}

	// Slot 1 converted manually by user to a real email/password account -> clears PendingReg & IsGuestUser!
	slot1, _ := app.store.GetAccountByID(res.AccountIDs[1])
	slot1.Username = "realuser@example.com"
	slot1.Password = "secret123"
	if err := app.UpdateAccount(slot1); err != nil {
		t.Fatalf("UpdateAccount password conversion failed: %v", err)
	}
	got1, _ := app.store.GetAccountByID(slot1.ID)
	if got1.PendingReg || got1.IsGuestUser || got1.Password != "secret123" {
		t.Fatalf("expected PendingReg=false IsGuestUser=false after password entry, got %+v", got1)
	}
}

func TestAuditExportAndAutoReplenishExcludeGoldMuleAndEnableFirst(t *testing.T) {
	app, _, _ := newTestAppIsolated(t)

	if _, err := app.ImportGoldMules(ImportGoldMulesRequest{
		RawText:  "UserGold1||sv7\nUserGold2||sv7",
		ServerID: "sv7",
	}); err != nil {
		t.Fatalf("ImportGoldMules failed: %v", err)
	}
	if _, err := app.ImportManualClans(ImportManualClansRequest{
		RawText:  "ClanAudit|sv7|2",
		ServerID: "sv7",
		Quota:    2,
	}); err != nil {
		t.Fatalf("ImportManualClans failed: %v", err)
	}
	// Ensure clan pipeline starts disabled
	cfg := app.store.GetClanConfig()
	cfg.Enabled = false
	_ = app.store.SaveClanConfig(cfg)

	rep, err := app.AutoReplenishClanClones(AutoReplenishClanRequest{
		ProfileID: "prof_moc2_clan",
		StartMode: "none",
	})
	if err != nil {
		t.Fatalf("AutoReplenishClanClones failed: %v", err)
	}
	if rep.CreatedTotal != 2 {
		t.Fatalf("gold_mule must NOT reduce missing clone count; want 2 created, got %d", rep.CreatedTotal)
	}
	if !app.store.GetClanConfig().Enabled {
		t.Fatalf("AutoReplenishClanClones must enable clan pipeline config")
	}

	// ExportGuestUsers must NEVER export gold_mule accounts!
	exp, err := app.ExportGuestUsers(ExportGuestUsersRequest{
		Format:    "std_pipe",
		OnlyGuest: true,
	})
	if err != nil {
		t.Fatalf("ExportGuestUsers failed: %v", err)
	}
	if strings.Contains(exp.Content, "UserGold1") || strings.Contains(exp.Content, "UserGold2") {
		t.Fatalf("ExportGuestUsers leaked gold_mule into export:\n%s", exp.Content)
	}

	// Add one real registered clone and confirm only clone exports
	_ = app.store.MutateAccounts(func(cur []model.Account) ([]model.Account, bool) {
		return append(cur, model.Account{
			ID:          "acc_real_guest",
			Username:    "UserCloneOk",
			ServerID:    "sv7",
			ProfileID:   "prof_moc2_clan",
			IsGuestUser: true,
			AccountRole: "clone",
		}), true
	})
	exp2, err := app.ExportGuestUsers(ExportGuestUsersRequest{Format: "user_only", OnlyGuest: true})
	if err != nil {
		t.Fatalf("ExportGuestUsers #2 failed: %v", err)
	}
	if exp2.Count != 1 || strings.TrimSpace(exp2.Content) != "UserCloneOk" {
		t.Fatalf("expected only clone UserCloneOk exported, got count=%d content=%q", exp2.Count, exp2.Content)
	}
}
