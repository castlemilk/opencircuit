package api

import (
	"bytes"
	"context"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
)

func TestStorageHooksAndCloudBackend(t *testing.T) {
	// 1. Verify lifecycle hooks fire on DiskStorageBackend
	diskStore, err := NewProjectStore(t.TempDir())
	if err != nil {
		t.Fatalf("NewProjectStore: %v", err)
	}
	var beforeCount, afterCount, deletedCount int
	diskStore.AddHook(StorageHookFuncs{
		OnBeforeSave: func(_ context.Context, proj *WorkspaceProject) error {
			beforeCount++
			if !strings.HasSuffix(proj.Name, " [checked]") {
				proj.Name += " [checked]"
			}
			return nil
		},
		OnAfterSave: func(_ context.Context, _ WorkspaceProject) {
			afterCount++
		},
		OnAfterDelete: func(_ context.Context, _ string) {
			deletedCount++
		},
	})

	saved, err := diskStore.Upsert(WorkspaceProject{ID: "proj_hook", Name: "Hook Board"}, true)
	if err != nil {
		t.Fatalf("Upsert with hook failed: %v", err)
	}
	if saved.Name != "Hook Board [checked]" || beforeCount != 1 || afterCount != 1 {
		t.Fatalf("unexpected hook results: name=%q before=%d after=%d", saved.Name, beforeCount, afterCount)
	}
	if err := diskStore.Delete("proj_hook"); err != nil || deletedCount != 1 {
		t.Fatalf("expected delete hook to fire once, err=%v count=%d", err, deletedCount)
	}

	// 2. Spin up a real mock Cloud Sync HTTP API backed by an isolated store
	cloudBacking, err := NewProjectStore(t.TempDir())
	if err != nil {
		t.Fatalf("cloudBacking store: %v", err)
	}
	cloudMux := http.NewServeMux()
	cloudBacking.RegisterRoutes(cloudMux)
	cloudMux.HandleFunc("/healthz", func(w http.ResponseWriter, _ *http.Request) {
		w.WriteHeader(http.StatusOK)
		_, _ = w.Write([]byte(`{"ok":true}`))
	})

	var sawAuth, sawNS string
	cloudHandler := http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		sawAuth = r.Header.Get("Authorization")
		sawNS = r.Header.Get("X-OpenCircuit-Namespace")
		if sawAuth != "Bearer oc_secret_token" {
			http.Error(w, `{"error":"unauthorized"}`, http.StatusUnauthorized)
			return
		}
		cloudMux.ServeHTTP(w, r)
	})
	inMemClient := &http.Client{Transport: handlerRoundTripper{handler: cloudHandler}}

	// 3. Switch gateway store from Disk -> Cloud using in-process RoundTripper (no socket required)
	gwMux := http.NewServeMux()
	diskStore.RegisterRoutes(gwMux)

	if _, err := diskStore.SwitchBackend(StorageConfig{
		Driver:         "cloud",
		CloudURL:       "https://cloud.opencircuit.test",
		CloudToken:     "oc_secret_token",
		CloudNamespace: "team-hardware",
		HTTPClient:     inMemClient,
	}); err != nil {
		t.Fatalf("SwitchBackend(cloud) failed: %v", err)
	}

	// Also verify PUT /api/v1/storage/config validates missing cloudUrl cleanly
	badCfg, _ := json.Marshal(StorageConfig{Driver: "cloud"})
	recBad := httptest.NewRecorder()
	gwMux.ServeHTTP(recBad, httptest.NewRequest(http.MethodPut, "/api/v1/storage/config", bytes.NewReader(badCfg)))
	if recBad.Code != http.StatusBadRequest {
		t.Fatalf("expected 400 on missing cloudUrl, got %d", recBad.Code)
	}

	// 4. Verify GET /api/v1/storage/status reports Cloud mode + healthy + hybrid cache
	recStatus := httptest.NewRecorder()
	gwMux.ServeHTTP(recStatus, httptest.NewRequest(http.MethodGet, "/api/v1/storage/status", nil))
	if recStatus.Code != http.StatusOK {
		t.Fatalf("storage/status expected 200, got %d", recStatus.Code)
	}
	var st struct {
		OK           bool                `json:"ok"`
		Capabilities StorageCapabilities `json:"capabilities"`
		HookCount    int                 `json:"hookCount"`
	}
	if err := json.Unmarshal(recStatus.Body.Bytes(), &st); err != nil {
		t.Fatalf("decode status: %v", err)
	}
	if !st.OK || st.Capabilities.Mode != "cloud" || st.Capabilities.Namespace != "team-hardware" || !st.Capabilities.HybridCache {
		t.Fatalf("unexpected cloud capabilities: %+v", st)
	}
	if st.HookCount != 1 {
		t.Fatalf("expected hookCount=1, got %d", st.HookCount)
	}

	// 5. Upsert a project through the gateway and confirm it landed in the Cloud server with headers intact
	cloudProj, _ := json.Marshal(WorkspaceProject{ID: "proj_cloud_1", Name: "Satellite Payload"})
	recPut := httptest.NewRecorder()
	gwMux.ServeHTTP(recPut, httptest.NewRequest(http.MethodPut, "/api/v1/projects/proj_cloud_1?active=1", bytes.NewReader(cloudProj)))
	if recPut.Code != http.StatusOK {
		t.Fatalf("cloud PUT expected 200, got %d: %s", recPut.Code, recPut.Body.String())
	}
	if sawAuth != "Bearer oc_secret_token" || sawNS != "team-hardware" {
		t.Fatalf("expected cloud auth & namespace headers, got auth=%q ns=%q", sawAuth, sawNS)
	}
	cloudList := cloudBacking.List()
	if len(cloudList.Projects) != 1 || cloudList.Projects[0].ID != "proj_cloud_1" {
		t.Fatalf("expected project persisted to cloud server, got %+v", cloudList.Projects)
	}
}

type handlerRoundTripper struct {
	handler http.Handler
}

func (rt handlerRoundTripper) RoundTrip(req *http.Request) (*http.Response, error) {
	rec := httptest.NewRecorder()
	rt.handler.ServeHTTP(rec, req)
	return rec.Result(), nil
}
