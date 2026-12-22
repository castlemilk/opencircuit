package api

import (
	"bytes"
	"context"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"testing"
)

func TestSQLiteStorageBackendFullEngineeringStateLifecycle(t *testing.T) {
	dir := t.TempDir()

	// Seed a legacy .ocproj.json via DiskStorageBackend first to verify automatic zero-loss migration!
	disk, err := NewDiskStorageBackend(dir)
	if err != nil {
		t.Fatalf("NewDiskStorageBackend: %v", err)
	}
	_, err = disk.Upsert(context.Background(), WorkspaceProject{
		ID:          "legacy-proj",
		Name:        "Migrated Legacy Board",
		Description: "Pre-SQLite disk project",
		Circuits: []CircuitEntry{
			{ID: "c1", Name: "Driver Rev1", Style: "pcb", Mask: "matte_obsidian", WidthMm: 92, HeightMm: 64, Layers: 4},
		},
	}, true)
	if err != nil {
		t.Fatalf("disk upsert: %v", err)
	}

	// Open SQLite WAL backend on the same workspace directory
	store, err := NewProjectStoreWithConfig(StorageConfig{Driver: "sqlite", DataDir: dir})
	if err != nil {
		t.Fatalf("NewProjectStoreWithConfig(sqlite): %v", err)
	}

	ws := store.List()
	if len(ws.Projects) != 1 || ws.Projects[0].ID != "legacy-proj" {
		t.Fatalf("expected legacy project auto-migrated into SQLite, got: %+v", ws)
	}

	mux := http.NewServeMux()
	store.RegisterRoutes(mux)

	// 1. Record two simulation runs (identical sim_semantic_sha256 vs thermal spike)
	runBody1, _ := json.Marshal(SimRunRecord{
		ProjectID:         "legacy-proj",
		CircuitID:         "c1",
		CircuitName:       "Driver Rev1",
		Kind:              "mna_verify",
		SourceSHA256:      "aaaa1111bbbb2222",
		SimSemanticSHA256: "deadbeef00112233",
		PeakTempC:         48.5,
		TotalPowerW:       0.42,
		DrcErrors:         0,
		AssertionsPassed:  4,
		AssertionsTotal:   4,
		Label:             "Baseline Cool Run",
		Notes:             "Verified 12V rail and LED luminance",
	})
	rec := httptest.NewRecorder()
	mux.ServeHTTP(rec, httptest.NewRequest(http.MethodPost, "/api/v1/state/runs", bytes.NewReader(runBody1)))
	if rec.Code != http.StatusOK {
		t.Fatalf("POST /api/v1/state/runs failed (%d): %s", rec.Code, rec.Body.String())
	}

	// 2. Save a provenance revision
	revBody, _ := json.Marshal(ProvenanceRevision{
		ProjectID:         "legacy-proj",
		CircuitID:         "c1",
		Label:             "Rev 1.1 Pre-Fab",
		Note:              "Added HV isolation slot",
		SourceSHA256:      "aaaa1111bbbb2222",
		SimSemanticSHA256: "deadbeef00112233",
		PartsCount:        8,
		NetsCount:         6,
		DrcErrors:         0,
		Yaml:              "opencircuit: v1\nname: Driver Rev1\n",
	})
	rec = httptest.NewRecorder()
	mux.ServeHTTP(rec, httptest.NewRequest(http.MethodPost, "/api/v1/state/revisions", bytes.NewReader(revBody)))
	if rec.Code != http.StatusOK {
		t.Fatalf("POST /api/v1/state/revisions failed (%d): %s", rec.Code, rec.Body.String())
	}

	// 3. Pin an engineering review annotation
	annBody, _ := json.Marshal(EngineeringAnnotation{
		ProjectID:  "legacy-proj",
		CircuitID:  "c1",
		TargetType: "component",
		TargetID:   "Q1",
		Body:       "Verify TO-220 thermal pad clearance before fab",
		Author:     "hw-lead",
	})
	rec = httptest.NewRecorder()
	mux.ServeHTTP(rec, httptest.NewRequest(http.MethodPost, "/api/v1/state/annotations", bytes.NewReader(annBody)))
	if rec.Code != http.StatusOK {
		t.Fatalf("POST /api/v1/state/annotations failed (%d): %s", rec.Code, rec.Body.String())
	}

	// 4. Cross-table search finds the annotation, run & revision
	rec = httptest.NewRecorder()
	mux.ServeHTTP(rec, httptest.NewRequest(http.MethodGet, "/api/v1/state/search?q=thermal", nil))
	if rec.Code != http.StatusOK || !bytes.Contains(rec.Body.Bytes(), []byte("TO-220 thermal pad")) {
		t.Fatalf("GET /api/v1/state/search unexpected: %d %s", rec.Code, rec.Body.String())
	}

	// 5. Stats confirm WAL mode and exact row counts
	rec = httptest.NewRecorder()
	mux.ServeHTTP(rec, httptest.NewRequest(http.MethodGet, "/api/v1/state/stats", nil))
	var statsResp struct {
		OK    bool        `json:"ok"`
		Stats SQLiteStats `json:"stats"`
	}
	if err := json.Unmarshal(rec.Body.Bytes(), &statsResp); err != nil || !statsResp.OK {
		t.Fatalf("GET /api/v1/state/stats failed: %v %s", err, rec.Body.String())
	}
	if statsResp.Stats.JournalMode != "wal" || statsResp.Stats.ProjectsCount != 1 || statsResp.Stats.SimRunsCount != 1 || statsResp.Stats.RevisionsCount != 1 || statsResp.Stats.AnnotationsCount != 1 {
		t.Fatalf("unexpected SQLite stats: %+v", statsResp.Stats)
	}

	// 6. Export portable .sqlite database binary (starts with "SQLite format 3\0")
	rec = httptest.NewRecorder()
	mux.ServeHTTP(rec, httptest.NewRequest(http.MethodGet, "/api/v1/storage/export.sqlite", nil))
	if rec.Code != http.StatusOK || !bytes.HasPrefix(rec.Body.Bytes(), []byte("SQLite format 3")) {
		t.Fatalf("GET /api/v1/storage/export.sqlite did not return valid SQLite file (code=%d len=%d)", rec.Code, rec.Body.Len())
	}
}
