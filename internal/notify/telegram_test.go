package notify

import (
	"encoding/json"
	"io"
	"net/http"
	"net/http/httptest"
	"strings"
	"sync/atomic"
	"testing"
	"time"
)

type rewriteHostTransport struct {
	base   http.RoundTripper
	target string
}

func (r rewriteHostTransport) RoundTrip(req *http.Request) (*http.Response, error) {
	clone := req.Clone(req.Context())
	clone.URL.Scheme = "http"
	clone.URL.Host = r.target
	return r.base.RoundTrip(clone)
}

func TestTelegramClientValidationDedupAndHTTP(t *testing.T) {
	cli := NewTelegramClient()
	if err := cli.Send("", "123", "k", time.Minute, "hi"); err == nil {
		t.Fatal("expected error for empty token")
	}
	if err := cli.Send("tok", "", "k", time.Minute, "hi"); err == nil {
		t.Fatal("expected error for empty chatID")
	}

	var hits atomic.Int32
	var lastText string
	var statusCode atomic.Int32
	statusCode.Store(http.StatusOK)

	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		hits.Add(1)
		body, _ := io.ReadAll(r.Body)
		var payload map[string]interface{}
		_ = json.Unmarshal(body, &payload)
		if s, ok := payload["text"].(string); ok {
			lastText = s
		}
		if payload["parse_mode"] != "HTML" {
			t.Errorf("expected parse_mode=HTML, got %v", payload["parse_mode"])
		}
		w.WriteHeader(int(statusCode.Load()))
	}))
	defer srv.Close()

	cli.httpCli = &http.Client{
		Transport: rewriteHostTransport{
			base:   srv.Client().Transport,
			target: strings.TrimPrefix(srv.URL, "http://"),
		},
	}

	if err := cli.Send("tok", "chat1", "dedup1", time.Minute, "<b>hello</b>"); err != nil {
		t.Fatalf("first send failed: %v", err)
	}
	if hits.Load() != 1 || lastText != "<b>hello</b>" {
		t.Fatalf("unexpected hit count=%d text=%q", hits.Load(), lastText)
	}
	if err := cli.Send("tok", "chat1", "dedup1", time.Minute, "<b>dup</b>"); err != nil {
		t.Fatalf("dedup send failed: %v", err)
	}
	if hits.Load() != 1 {
		t.Fatalf("expected cooldown dedup to suppress second request, got hits=%d", hits.Load())
	}

	statusCode.Store(http.StatusBadGateway)
	if err := cli.Send("tok", "chat1", "dedup2", time.Minute, "err"); err == nil {
		t.Fatal("expected non-2xx HTTP status to return error")
	}
}
