package api

import (
	"bytes"
	"context"
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"net/http/httptest"
	"strings"
	"sync"
	"testing"
	"time"
)

func setupHardeningTestMux(t *testing.T) (*http.ServeMux, *ProjectStore, *CollabHub, *GatewayAPI) {
	t.Helper()
	dir := t.TempDir()
	store, err := NewProjectStoreWithConfig(StorageConfig{
		Driver:  "sqlite",
		DataDir: dir,
	})
	if err != nil {
		t.Fatalf("NewProjectStoreWithConfig(sqlite): %v", err)
	}
	t.Cleanup(func() { _ = store.Close() })

	hub := NewCollabHub()
	gw := NewGatewayAPI(nil)
	gw.AttachCollabHub(hub)
	t.Cleanup(func() { _ = gw.Close() })

	mux := http.NewServeMux()
	store.RegisterRoutes(mux)
	hub.RegisterRoutes(mux)
	gw.RegisterRoutes(mux)
	return mux, store, hub, gw
}

func doMuxReq(mux http.Handler, method, target string, body []byte) *httptest.ResponseRecorder {
	var r io.Reader
	if body != nil {
		r = bytes.NewReader(body)
	}
	req := httptest.NewRequest(method, target, r)
	if body != nil {
		req.Header.Set("Content-Type", "application/json")
	}
	rec := httptest.NewRecorder()
	mux.ServeHTTP(rec, req)
	return rec
}

func TestE2ESQLiteConcurrencyAndUniqueIDs(t *testing.T) {
	mux, _, _, _ := setupHardeningTestMux(t)

	const workers = 32
	var wg sync.WaitGroup
	errCh := make(chan error, workers*4)

	for i := 0; i < workers; i++ {
		i := i
		wg.Add(1)
		go func() {
			defer wg.Done()
			// 1. Concurrent simulation run write (no ID supplied -> server must generate collision-free IDs!)
			runBody, _ := json.Marshal(map[string]any{
				"projectId":         "proj-load",
				"circuitId":         "board-main",
				"circuitName":       "Stress Board",
				"kind":              "mna_verify",
				"simSemanticSha256": fmt.Sprintf("sha_%02d", i),
				"peakTempC":         35.0 + float64(i)*0.2,
				"totalPowerW":       0.25,
				"label":             fmt.Sprintf("Concurrent Run #%d", i),
			})
			rec := doMuxReq(mux, http.MethodPost, "/api/v1/state/runs", runBody)
			if rec.Code != http.StatusOK {
				errCh <- fmt.Errorf("run %d status=%d body=%s", i, rec.Code, rec.Body.String())
				return
			}

			// 2. Concurrent engineering annotation write
			noteBody, _ := json.Marshal(map[string]any{
				"projectId":  "proj-load",
				"circuitId":  "board-main",
				"targetType": "component",
				"targetId":   fmt.Sprintf("R%d", i),
				"body":       fmt.Sprintf("Thermal margin check #%d", i),
			})
			rec2 := doMuxReq(mux, http.MethodPost, "/api/v1/state/annotations", noteBody)
			if rec2.Code != http.StatusOK {
				errCh <- fmt.Errorf("note %d status=%d body=%s", i, rec2.Code, rec2.Body.String())
				return
			}

			// 3. Concurrent revision checkpoint write
			revBody, _ := json.Marshal(map[string]any{
				"projectId": "proj-load",
				"circuitId": "board-main",
				"label":     fmt.Sprintf("Rev #%d", i),
				"yaml":      "opencircuit: v1\nname: Stress\n",
			})
			rec3 := doMuxReq(mux, http.MethodPost, "/api/v1/state/revisions", revBody)
			if rec3.Code != http.StatusOK {
				errCh <- fmt.Errorf("rev %d status=%d body=%s", i, rec3.Code, rec3.Body.String())
				return
			}
		}()
	}
	wg.Wait()
	close(errCh)
	for err := range errCh {
		t.Fatalf("concurrent SQLite write failed: %v", err)
	}

	// Verify ZERO lost records from millisecond ID collisions!
	rec := doMuxReq(mux, http.MethodGet, "/api/v1/state/stats", nil)
	if rec.Code != http.StatusOK {
		t.Fatalf("GET /api/v1/state/stats status=%d", rec.Code)
	}
	var statsResp struct {
		OK    bool        `json:"ok"`
		Stats SQLiteStats `json:"stats"`
	}
	if err := json.Unmarshal(rec.Body.Bytes(), &statsResp); err != nil {
		t.Fatalf("decode stats: %v", err)
	}
	if !statsResp.OK {
		t.Fatalf("expected stats ok=true")
	}
	if statsResp.Stats.SimRunsCount != workers {
		t.Fatalf("expected %d sim runs (no ID collisions), got %d", workers, statsResp.Stats.SimRunsCount)
	}
	if statsResp.Stats.AnnotationsCount != workers {
		t.Fatalf("expected %d annotations (no ID collisions), got %d", workers, statsResp.Stats.AnnotationsCount)
	}
	if statsResp.Stats.RevisionsCount != workers {
		t.Fatalf("expected %d revisions (no ID collisions), got %d", workers, statsResp.Stats.RevisionsCount)
	}

	// Verify SQLite binary export has valid SQLite3 file header
	expRec := doMuxReq(mux, http.MethodGet, "/api/v1/storage/export.sqlite", nil)
	if expRec.Code != http.StatusOK {
		t.Fatalf("GET export.sqlite status=%d", expRec.Code)
	}
	rawDB := expRec.Body.Bytes()
	if len(rawDB) < 100 || !bytes.HasPrefix(rawDB, []byte("SQLite format 3\x00")) {
		t.Fatalf("expected valid SQLite3 binary snapshot, got %d bytes", len(rawDB))
	}

	// Verify cross-table search finds our run/note/revision entries
	searchRec := doMuxReq(mux, http.MethodGet, "/api/v1/state/search?q=Thermal", nil)
	if searchRec.Code != http.StatusOK {
		t.Fatalf("GET search status=%d", searchRec.Code)
	}
	var searchOut struct {
		OK      bool                `json:"ok"`
		Results []StateSearchResult `json:"results"`
	}
	if err := json.Unmarshal(searchRec.Body.Bytes(), &searchOut); err != nil {
		t.Fatalf("decode search: %v", err)
	}
	if len(searchOut.Results) == 0 {
		t.Fatalf("expected cross-table SQLite search to match pinned annotations")
	}
}

func TestE2EProjectDeleteActiveFallbackAndSyncConflict(t *testing.T) {
	mux, _, _, _ := setupHardeningTestMux(t)

	putProj := func(id, name string, updatedAt int64) {
		body, _ := json.Marshal(WorkspaceProject{
			ID:        id,
			Name:      name,
			CreatedAt: 1000,
			UpdatedAt: updatedAt,
			Circuits:  []CircuitEntry{{ID: "c1", Name: "Board 1"}},
		})
		rec := doMuxReq(mux, http.MethodPut, "/api/v1/projects/"+id+"?active=true", body)
		if rec.Code != http.StatusOK {
			t.Fatalf("PUT project %s failed: status=%d body=%s", id, rec.Code, rec.Body.String())
		}
	}

	putProj("proj-alpha", "Alpha", 2000)
	putProj("proj-beta", "Beta", 3000)

	// Delete active project `proj-beta` -> activeProjectId must cleanly fall back to `proj-alpha`
	delRec := doMuxReq(mux, http.MethodDelete, "/api/v1/projects/proj-beta", nil)
	if delRec.Code != http.StatusOK {
		t.Fatalf("DELETE proj-beta failed: status=%d", delRec.Code)
	}

	listRec := doMuxReq(mux, http.MethodGet, "/api/v1/projects", nil)
	if listRec.Code != http.StatusOK {
		t.Fatalf("GET /api/v1/projects status=%d", listRec.Code)
	}
	var ws struct {
		Version         int                `json:"version"`
		ActiveProjectID string             `json:"activeProjectId"`
		Projects        []WorkspaceProject `json:"projects"`
	}
	if err := json.Unmarshal(listRec.Body.Bytes(), &ws); err != nil {
		t.Fatalf("decode list: %v", err)
	}
	if ws.Version != 3 {
		t.Fatalf("expected unified workspace schema version 3, got %d", ws.Version)
	}
	if ws.ActiveProjectID != "proj-alpha" {
		t.Fatalf("expected activeProjectId fallback to proj-alpha after deleting active proj-beta, got %q", ws.ActiveProjectID)
	}

	// Sync with stale timestamp (1500 < existing) and nonexistent ActiveProjectID -> must NOT clobber!
	syncPayload, _ := json.Marshal(WorkspaceState{
		Version:         3,
		ActiveProjectID: "ghost-project",
		Projects: []WorkspaceProject{{
			ID:        "proj-alpha",
			Name:      "STALE OVERWRITE ATTEMPT",
			UpdatedAt: 1500,
		}},
	})
	syncRec := doMuxReq(mux, http.MethodPost, "/api/v1/workspace/sync", syncPayload)
	if syncRec.Code != http.StatusOK {
		t.Fatalf("POST /api/v1/workspace/sync failed: status=%d", syncRec.Code)
	}
	var synced struct {
		ActiveProjectID string             `json:"activeProjectId"`
		Projects        []WorkspaceProject `json:"projects"`
	}
	_ = json.Unmarshal(syncRec.Body.Bytes(), &synced)
	if synced.ActiveProjectID != "proj-alpha" {
		t.Fatalf("sync accepted non-existent activeProjectId: %q", synced.ActiveProjectID)
	}
	if len(synced.Projects) != 1 || synced.Projects[0].Name != "Alpha" {
		t.Fatalf("stale sync clobbered newer project: %+v", synced.Projects)
	}
}

func TestE2ESecurityPathTraversalAndStorageEscape(t *testing.T) {
	mux, _, _, _ := setupHardeningTestMux(t)

	for _, badID := range []string{".", "..", "a..b", ".hidden"} {
		body, _ := json.Marshal(WorkspaceProject{ID: badID, Name: "Bad"})
		rec := doMuxReq(mux, http.MethodPost, "/api/v1/projects", body)
		if rec.Code != http.StatusBadRequest {
			t.Fatalf("expected 400 for invalid project id %q, got %d (%s)", badID, rec.Code, rec.Body.String())
		}
	}

	for _, escapeDir := range []string{"/tmp/opencircuit-escape", "../../etc"} {
		cfgBody, _ := json.Marshal(StorageConfig{
			Driver:  "sqlite",
			DataDir: escapeDir,
		})
		rec := doMuxReq(mux, http.MethodPut, "/api/v1/storage/config", cfgBody)
		if rec.Code != http.StatusBadRequest {
			t.Fatalf("expected 400 rejecting dataDir escape %q, got %d (%s)", escapeDir, rec.Code, rec.Body.String())
		}
	}
}

// sseCaptureWriter implements http.ResponseWriter + http.Flusher in-process for deterministic SSE E2E testing.
type sseCaptureWriter struct {
	mu      sync.Mutex
	headers http.Header
	code    int
	buf     bytes.Buffer
	notify  chan struct{}
}

func newSSECaptureWriter() *sseCaptureWriter {
	return &sseCaptureWriter{
		headers: make(http.Header),
		notify:  make(chan struct{}, 16),
	}
}

func (w *sseCaptureWriter) Header() http.Header         { return w.headers }
func (w *sseCaptureWriter) WriteHeader(statusCode int)  { w.mu.Lock(); w.code = statusCode; w.mu.Unlock() }
func (w *sseCaptureWriter) Write(p []byte) (int, error) { w.mu.Lock(); n, err := w.buf.Write(p); w.mu.Unlock(); return n, err }
func (w *sseCaptureWriter) Flush() {
	select {
	case w.notify <- struct{}{}:
	default:
	}
}
func (w *sseCaptureWriter) Snapshot() string {
	w.mu.Lock()
	defer w.mu.Unlock()
	return w.buf.String()
}

func TestE2EMCPStreamableHTTPNotificationNoDeadlockAndSSE(t *testing.T) {
	mux, _, _, gw := setupHardeningTestMux(t)
	if gw.nativeMCP == nil {
		t.Fatalf("expected discoverEngineBinary() to locate crates/target/release/opencircuit-engine")
	}

	// 1. Start in-process SSE listener on studio-live room BEFORE running a mutating MCP tool
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	sseW := newSSECaptureWriter()
	sseReq := httptest.NewRequest(http.MethodGet, "/collab/stream?room=studio-live&client_id=e2e-studio", nil).WithContext(ctx)
	sseDone := make(chan struct{})
	go func() {
		mux.ServeHTTP(sseW, sseReq)
		close(sseDone)
	}()

	// Wait for initial connected event
	select {
	case <-sseW.notify:
		if !strings.Contains(sseW.Snapshot(), `"event_type":"connected"`) {
			t.Fatalf("unexpected initial SSE frame: %s", sseW.Snapshot())
		}
	case <-time.After(2 * time.Second):
		t.Fatalf("timed out waiting for SSE connected frame")
	}

	// 2. Send JSON-RPC notification WITHOUT `id` and WITHOUT `notifications/` prefix -> MUST return 202 immediately (no deadlock!)
	notifDone := make(chan *httptest.ResponseRecorder, 1)
	go func() {
		notifDone <- doMuxReq(mux, http.MethodPost, "/mcp", []byte(`{"jsonrpc":"2.0","method":"initialized"}`))
	}()
	select {
	case rec := <-notifDone:
		if rec.Code != http.StatusAccepted {
			t.Fatalf("expected 202 Accepted for id-less JSON-RPC notification, got %d", rec.Code)
		}
	case <-time.After(2 * time.Second):
		t.Fatalf("DEADLOCK: POST /mcp hung on id-less JSON-RPC notification!")
	}

	// 3. Call `build_and_verify_circuit` over Streamable HTTP /mcp -> must succeed AND trigger SSE mcp_sync broadcast!
	mcpCall, _ := json.Marshal(map[string]any{
		"jsonrpc": "2.0",
		"id":      42,
		"method":  "tools/call",
		"params": map[string]any{
			"name": "build_and_verify_circuit",
			"arguments": map[string]any{
				"yaml_source": "opencircuit: v1\nname: E2E HTTP MCP Board\ncomponents:\n  V1: { type: voltage_source, value: 5V }\n  R1: { type: resistor, value: 1k }\n  R2: { type: resistor, value: 1k }\nnets:\n  VCC: [V1.+, R1.1]\n  MID: [R1.2, R2.1]\n  GND: [V1.-, R2.2]\n",
			},
		},
	})
	rec := doMuxReq(mux, http.MethodPost, "/mcp", mcpCall)
	if rec.Code != http.StatusOK || strings.Contains(rec.Body.String(), `"isError":true`) {
		t.Fatalf("MCP build_and_verify_circuit failed (%d): %s", rec.Code, rec.Body.String())
	}

	// Wait for SSE mcp_sync broadcast containing the live YAML
	deadline := time.After(3 * time.Second)
	for {
		if snap := sseW.Snapshot(); strings.Contains(snap, `"event_type":"mcp_sync"`) && strings.Contains(snap, "E2E HTTP MCP Board") {
			break
		}
		select {
		case <-sseW.notify:
		case <-deadline:
			t.Fatalf("timed out waiting for live SSE mcp_sync broadcast; got: %s", sseW.Snapshot())
		}
	}

	cancel()
	<-sseDone
}
