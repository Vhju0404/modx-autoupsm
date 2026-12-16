package model

import (
	"encoding/json"
	"testing"
)

func TestFarmProfileJSONContractFields(t *testing.T) {
	prof := FarmProfile{
		ID:                 "p1",
		Name:               "Test",
		KeepAllSKH:         false,
		KeepSKHSets:        []string{"Songoku", "Kirin"},
		MinKeepStars:       4,
		AutoStoreHouse:     true,
		OnBoxFull:          "mark_done_rotate",
		AutoSellTrash:      true,
		PickAll:            false,
		PickItemIDs:        []int{73, 74, 190},
		SellItemIDs:        []int{12, 13},
		GroupFarmEnabled:   true,
		ChallengeQuestMode: "self_spar",
		PotentialMode:      "custom",
		TargetHP:           10000,
		TargetKI:           1000,
		TargetSD:           300,
	}
	raw, err := json.Marshal(prof)
	if err != nil {
		t.Fatalf("Marshal FarmProfile: %v", err)
	}
	var m map[string]interface{}
	if err := json.Unmarshal(raw, &m); err != nil {
		t.Fatalf("Unmarshal map: %v", err)
	}
	required := []string{
		"on_box_full", "keep_all_skh", "keep_skh_sets", "min_keep_stars",
		"pick_all", "pick_item_ids", "sell_item_ids",
		"target_hp", "target_ki", "target_sd",
		"challenge_quest_mode", "group_farm_enabled",
	}
	for _, k := range required {
		if _, ok := m[k]; !ok {
			t.Fatalf("missing contract key %q in FarmProfile JSON", k)
		}
	}
	var decoded FarmProfile
	if err := json.Unmarshal(raw, &decoded); err != nil {
		t.Fatalf("Unmarshal FarmProfile: %v", err)
	}
	if decoded.OnBoxFull != "mark_done_rotate" || decoded.MinKeepStars != 4 || len(decoded.SellItemIDs) != 2 {
		t.Fatalf("roundtrip mismatch: %+v", decoded)
	}
}

func TestNowUnixMsPositive(t *testing.T) {
	if NowUnixMs() <= 0 {
		t.Fatal("NowUnixMs must be positive")
	}
}
