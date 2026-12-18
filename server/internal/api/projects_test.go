package api

import (
	"bytes"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"testing"
)

func TestProjectStorePersistenceAndHTTP(t *testing.T) {
	dir := t.TempDir()
	store, err := NewProjectStore(dir)
	if err != nil {
		t.Fatalf("NewProjectStore failed: %v", err)
	}

	mux := http.NewServeMux()
	store.RegisterRoutes(mux)

	sampleYaml := "opencircuit: v1\nname: Robotics Rev A\n"
	proj := WorkspaceProject{
		ID:        "proj_robotics",
		Name:      "ESP32 Robotics Hub",
		StoryID:   "blank_to_fab",
		UpdatedAt: 1700000100000,
		Circuits: []CircuitEntry{
			{
				ID:         "cir_main",
				Name:       "Main Driver",
				Style:      "pcb",
				Mask:       "matte_obsidian",
				PartsCount: 6,
				NetsCount:  4,
				WidthMm:    96,
				HeightMm:   64,
				Layers:     4,
				Yaml:       &sampleYaml,
				StoryID:    "blank_to_fab",
				StoryDone:  []string{"board", "parts", "wire"},
				Snapshots: []RevisionSnapshot{
					{
						ID:         "snap_1",
						Label:      "Rev 1.0 Clean",
						PartsCount: 6,
						NetsCount:  4,
						DrcErrors:  0,
						Yaml:       sampleYaml,
						CreatedAt:  1700000090000,
					},
				},
				UpdatedAt: 1700000100000,
			},
		},
	}

	raw, _ := json.Marshal(proj)
	recPut := httptest.NewRecorder()
	mux.ServeHTTP(recPut, httptest.NewRequest(http.MethodPut, "/api/v1/projects/proj_robotics?active=1", bytes.NewReader(raw)))
	if recPut.Code != http.StatusOK {
		t.Fatalf("PUT project expected 200, got %d: %s", recPut.Code, recPut.Body.String())
	}

	// Re-open store from same temp directory to verify atomic disk persistence across restarts
	reloaded, err := NewProjectStore(dir)
	if err != nil {
		t.Fatalf("reload NewProjectStore failed: %v", err)
	}
	ws := reloaded.List()
	if len(ws.Projects) != 1 || ws.Projects[0].ID != "proj_robotics" {
		t.Fatalf("expected persisted project after restart, got %+v", ws.Projects)
	}
	if ws.ActiveProjectID != "proj_robotics" {
		t.Fatalf("expected activeProjectId proj_robotics, got %q", ws.ActiveProjectID)
	}
	if len(ws.Projects[0].Circuits[0].Snapshots) != 1 || ws.Projects[0].Circuits[0].Snapshots[0].Label != "Rev 1.0 Clean" {
		t.Fatalf("expected revision snapshot to survive disk reload")
	}

	// Test bidirectional workspace sync merge (newer updatedAt wins)
	mux2 := http.NewServeMux()
	reloaded.RegisterRoutes(mux2)
	projUpdated := proj
	projUpdated.Name = "ESP32 Robotics Hub Rev B"
	projUpdated.UpdatedAt = 1700000200000
	syncBody, _ := json.Marshal(WorkspaceState{
		Version:         3,
		ActiveProjectID: "proj_robotics",
		Projects:        []WorkspaceProject{projUpdated},
	})
	recSync := httptest.NewRecorder()
	mux2.ServeHTTP(recSync, httptest.NewRequest(http.MethodPut, "/api/v1/workspace/sync", bytes.NewReader(syncBody)))
	if recSync.Code != http.StatusOK {
		t.Fatalf("PUT workspace/sync expected 200, got %d", recSync.Code)
	}
	var syncResp struct {
		OK       bool               `json:"ok"`
		Projects []WorkspaceProject `json:"projects"`
	}
	if err := json.Unmarshal(recSync.Body.Bytes(), &syncResp); err != nil || !syncResp.OK || len(syncResp.Projects) != 1 || syncResp.Projects[0].Name != "ESP32 Robotics Hub Rev B" {
		t.Fatalf("unexpected sync response: %s", recSync.Body.String())
	}

	// Test DELETE
	recDel := httptest.NewRecorder()
	mux2.ServeHTTP(recDel, httptest.NewRequest(http.MethodDelete, "/api/v1/projects/proj_robotics", nil))
	if recDel.Code != http.StatusOK {
		t.Fatalf("DELETE project expected 200, got %d", recDel.Code)
	}
	if len(reloaded.List().Projects) != 0 {
		t.Fatalf("expected 0 projects after delete")
	}
}
