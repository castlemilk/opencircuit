package api

import (
	"bytes"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"testing"
)

func TestCollabHubBroadcastAndRooms(t *testing.T) {
	hub := NewCollabHub()
	mux := http.NewServeMux()
	hub.RegisterRoutes(mux)

	payload, _ := json.Marshal(CollabEvent{
		Room:      "bench-alpha",
		ClientID:  "alice",
		EventType: "sync",
		YamlSrc:   "opencircuit: v1\nname: Shared Board\n",
	})
	req := httptest.NewRequest(http.MethodPost, "/collab/broadcast", bytes.NewReader(payload))
	rec := httptest.NewRecorder()
	mux.ServeHTTP(rec, req)

	if rec.Code != http.StatusOK {
		t.Fatalf("expected 200, got %d", rec.Code)
	}

	reqRooms := httptest.NewRequest(http.MethodGet, "/collab/rooms", nil)
	recRooms := httptest.NewRecorder()
	mux.ServeHTTP(recRooms, reqRooms)
	if recRooms.Code != http.StatusOK {
		t.Fatalf("expected 200 on /collab/rooms, got %d", recRooms.Code)
	}
}
