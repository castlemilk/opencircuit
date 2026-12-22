package api

import (
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"sync"
	"time"
)

// CollabEvent is broadcast across all engineers connected to the same hardware design room.
type CollabEvent struct {
	Room      string `json:"room"`
	ClientID  string `json:"client_id"`
	UserName  string `json:"user_name"`
	EventType string `json:"event_type"` // "sync" | "mcp_sync" | "select" | "join" | "leave"
	ToolName  string `json:"tool_name,omitempty"`
	Selected  string `json:"selected,omitempty"`
	YamlSrc   string `json:"yaml_src,omitempty"`
	Timestamp string `json:"timestamp"`
}

// CollabHub manages lightweight real-time SSE collaborative rooms with zero external dependencies.
type CollabHub struct {
	mu       sync.RWMutex
	rooms    map[string]map[chan []byte]string
	lastYaml map[string]string
}

func NewCollabHub() *CollabHub {
	return &CollabHub{
		rooms:    make(map[string]map[chan []byte]string),
		lastYaml: make(map[string]string),
	}
}

func (h *CollabHub) RegisterRoutes(mux *http.ServeMux) {
	mux.HandleFunc("/collab/stream", h.handleStream)
	mux.HandleFunc("/collab/broadcast", h.handleBroadcast)
	mux.HandleFunc("/collab/rooms", h.handleRooms)
}

const maxCachedCollabRooms = 64

// Publish broadcasts a live hardware sync event to all SSE subscribers in `room`
// and caches the latest circuit YAML for late-joining browser Studio clients.
func (h *CollabHub) Publish(room string, ev CollabEvent) int {
	if len(room) > 128 {
		room = room[:128]
	}
	ev.Room = room
	if ev.Timestamp == "" {
		ev.Timestamp = time.Now().UTC().Format(time.RFC3339)
	}
	payload, err := json.Marshal(ev)
	if err != nil {
		return 0
	}

	h.mu.Lock()
	if ev.YamlSrc != "" {
		if _, exists := h.lastYaml[room]; !exists && len(h.lastYaml) >= maxCachedCollabRooms {
			// Evict an inactive room to bound cache memory under arbitrary room spam
			for k := range h.lastYaml {
				if len(h.rooms[k]) == 0 {
					delete(h.lastYaml, k)
					break
				}
			}
		}
		if _, exists := h.lastYaml[room]; exists || len(h.lastYaml) < maxCachedCollabRooms {
			h.lastYaml[room] = ev.YamlSrc
		}
	}
	subs := h.rooms[room]
	delivered := 0
	for ch := range subs {
		select {
		case ch <- payload:
			delivered++
		default:
		}
	}
	h.mu.Unlock()
	return delivered
}

// LastYAML returns the most recently cached circuit YAML for a room.
func (h *CollabHub) LastYAML(room string) string {
	h.mu.RLock()
	defer h.mu.RUnlock()
	return h.lastYaml[room]
}

func (h *CollabHub) handleStream(w http.ResponseWriter, r *http.Request) {
	room := r.URL.Query().Get("room")
	if room == "" {
		room = "default-lab"
	} else if len(room) > 128 {
		room = room[:128]
	}
	clientID := r.URL.Query().Get("client_id")
	if clientID == "" {
		clientID = fmt.Sprintf("eng-%d", time.Now().UnixNano()%10000)
	}

	flusher, ok := w.(http.Flusher)
	if !ok {
		http.Error(w, "streaming unsupported", http.StatusInternalServerError)
		return
	}

	w.Header().Set("Content-Type", "text/event-stream")
	w.Header().Set("Cache-Control", "no-cache")
	w.Header().Set("Connection", "keep-alive")

	ch := make(chan []byte, 16)
	h.mu.Lock()
	if h.rooms[room] == nil {
		h.rooms[room] = make(map[chan []byte]string)
	}
	h.rooms[room][ch] = clientID
	peerCount := len(h.rooms[room])
	cachedYaml := h.lastYaml[room]
	h.mu.Unlock()

	defer func() {
		h.mu.Lock()
		delete(h.rooms[room], ch)
		if len(h.rooms[room]) == 0 {
			delete(h.rooms, room)
		}
		h.mu.Unlock()
		close(ch)
	}()

	// Send initial room hello + latest cached circuit YAML if present
	hello, _ := json.Marshal(map[string]any{
		"room":       room,
		"event_type": "connected",
		"peers":      peerCount,
		"yaml_src":   cachedYaml,
	})
	_, _ = fmt.Fprintf(w, "data: %s\n\n", hello)
	flusher.Flush()

	ctx := r.Context()
	ticker := time.NewTicker(20 * time.Second)
	defer ticker.Stop()

	for {
		select {
		case <-ctx.Done():
			return
		case msg := <-ch:
			_, _ = fmt.Fprintf(w, "data: %s\n\n", msg)
			flusher.Flush()
		case <-ticker.C:
			_, _ = fmt.Fprintf(w, ": heartbeat\n\n")
			flusher.Flush()
		}
	}
}

func (h *CollabHub) handleBroadcast(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		http.Error(w, "POST required", http.StatusMethodNotAllowed)
		return
	}
	body, err := io.ReadAll(io.LimitReader(r.Body, 1<<20))
	if err != nil {
		http.Error(w, "read error", http.StatusBadRequest)
		return
	}
	var ev CollabEvent
	if err := json.Unmarshal(body, &ev); err != nil {
		http.Error(w, "invalid JSON", http.StatusBadRequest)
		return
	}
	if ev.Room == "" {
		ev.Room = "default-lab"
	}
	delivered := h.Publish(ev.Room, ev)
	w.Header().Set("Content-Type", "application/json")
	_ = json.NewEncoder(w).Encode(map[string]any{
		"ok":        true,
		"room":      ev.Room,
		"delivered": delivered,
	})
}

func (h *CollabHub) handleRooms(w http.ResponseWriter, _ *http.Request) {
	h.mu.RLock()
	summary := make(map[string]int, len(h.rooms))
	for room, subs := range h.rooms {
		summary[room] = len(subs)
	}
	h.mu.RUnlock()
	w.Header().Set("Content-Type", "application/json")
	_ = json.NewEncoder(w).Encode(map[string]any{"rooms": summary})
}
