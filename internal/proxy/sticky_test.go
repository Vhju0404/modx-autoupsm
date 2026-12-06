package proxy

import (
	"testing"

	"hteam/modx-autoskh/internal/model"
)

func TestStickySessionTemplate(t *testing.T) {
	item := model.ProxyItem{
		Host:     "proxy.example.com",
		Port:     9696,
		Username: "demoacct-country-VN-time-60-session-xk1fadbn",
		Password: "secret",
		Type:     "socks5",
	}

	if !IsStickyTemplate(item.Username) {
		t.Fatalf("expected sticky proxy username to be recognized as sticky template")
	}
	if IsStickyTemplate("staticuser") {
		t.Fatalf("static username must not be treated as sticky template")
	}

	rotated := WithStickySession(item, "abc12345")
	if rotated.Username != "demoacct-country-VN-time-60-session-abc12345" {
		t.Fatalf("unexpected rotated username: %s", rotated.Username)
	}
	if rotated.Password != item.Password || rotated.Host != item.Host || rotated.Port != item.Port {
		t.Fatalf("rotation mutated non-username fields")
	}
	if got := ExtractStickySession(rotated.Username); got != "abc12345" {
		t.Fatalf("expected extracted session abc12345, got %q", got)
	}
	if lbl := StickyLabel(rotated); lbl != "proxy.example.com:9696 [s:abc1]" {
		t.Fatalf("unexpected masked label: %q", lbl)
	}

	s1, s2 := NewSessionID(), NewSessionID()
	if len(s1) != 8 || len(s2) != 8 || s1 == s2 {
		t.Fatalf("expected distinct 8-char random session IDs, got %q and %q", s1, s2)
	}
}
