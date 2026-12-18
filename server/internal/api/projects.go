package api

import (
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"os"
	"path/filepath"
	"regexp"
	"sort"
	"strings"
	"sync"
	"time"
)

// RevisionSnapshot captures a named, restorable YAML checkpoint for a circuit.
type RevisionSnapshot struct {
	ID         string `json:"id"`
	Label      string `json:"label"`
	Note       string `json:"note,omitempty"`
	PartsCount int    `json:"partsCount"`
	NetsCount  int    `json:"netsCount"`
	DrcErrors  int    `json:"drcErrors"`
	Yaml       string `json:"yaml"`
	CreatedAt  int64  `json:"createdAt"`
}

// CircuitEntry represents one hardware board stored inside a Studio Project.
type CircuitEntry struct {
	ID            string             `json:"id"`
	Name          string             `json:"name"`
	PresetID      *string            `json:"presetId,omitempty"`
	Style         string             `json:"style"`
	Mask          string             `json:"mask"`
	PartsCount    int                `json:"partsCount"`
	NetsCount     int                `json:"netsCount"`
	WidthMm       int                `json:"widthMm"`
	HeightMm      int                `json:"heightMm"`
	Layers        int                `json:"layers"`
	Yaml          *string            `json:"yaml,omitempty"`
	StoryID       string             `json:"storyId,omitempty"`
	StoryDone     []string           `json:"storyDone,omitempty"`
	Snapshots     []RevisionSnapshot `json:"snapshots,omitempty"`
	UpdatedAt     int64              `json:"updatedAt"`
}

// WorkspaceProject represents a multi-circuit Studio project persisted to disk.
type WorkspaceProject struct {
	ID              string         `json:"id"`
	Name            string         `json:"name"`
	Description     string         `json:"description,omitempty"`
	StoryID         string         `json:"storyId,omitempty"`
	CreatedAt       int64          `json:"createdAt"`
	UpdatedAt       int64          `json:"updatedAt"`
	ActiveCircuitID *string        `json:"activeCircuitId,omitempty"`
	Circuits        []CircuitEntry `json:"circuits"`
}

// WorkspaceState is the serialized index stored on disk and synced with Browser Studio.
type WorkspaceState struct {
	Version         int                `json:"version"`
	ActiveProjectID string             `json:"activeProjectId,omitempty"`
	Projects        []WorkspaceProject `json:"projects"`
	UpdatedAt       int64              `json:"updatedAt"`
}

// ProjectStore manages atomic JSON-on-disk persistence for OpenCircuit Studio projects.
type ProjectStore struct {
	mu              sync.RWMutex
	dir             string
	activeProjectID string
	projects        map[string]WorkspaceProject
}

var safeProjectIDRe = regexp.MustCompile(`^[a-zA-Z0-9._-]{1,96}$`)

// NewProjectStore opens or creates a disk-backed project directory.
func NewProjectStore(dir string) (*ProjectStore, error) {
	if strings.TrimSpace(dir) == "" {
		dir = filepath.Join(".opencircuit", "workspace")
	}
	if err := os.MkdirAll(dir, 0o755); err != nil {
		return nil, fmt.Errorf("create workspace dir %q: %w", dir, err)
	}
	s := &ProjectStore{
		dir:      dir,
		projects: make(map[string]WorkspaceProject),
	}
	if err := s.loadFromDisk(); err != nil {
		return nil, err
	}
	return s, nil
}

func (s *ProjectStore) Dir() string {
	return s.dir
}

func (s *ProjectStore) indexPath() string {
	return filepath.Join(s.dir, "workspace.json")
}

func (s *ProjectStore) projectPath(id string) (string, error) {
	if !safeProjectIDRe.MatchString(id) {
		return "", fmt.Errorf("invalid project id %q", id)
	}
	return filepath.Join(s.dir, id+".ocproj.json"), nil
}

func writeFileAtomic(path string, data []byte) error {
	tmp := fmt.Sprintf("%s.tmp.%d", path, time.Now().UnixNano())
	if err := os.WriteFile(tmp, data, 0o644); err != nil {
		return err
	}
	return os.Rename(tmp, path)
}

func (s *ProjectStore) loadFromDisk() error {
	entries, err := os.ReadDir(s.dir)
	if err != nil {
		return err
	}
	for _, entry := range entries {
		if entry.IsDir() || !strings.HasSuffix(entry.Name(), ".ocproj.json") {
			continue
		}
		raw, err := os.ReadFile(filepath.Join(s.dir, entry.Name()))
		if err != nil {
			continue
		}
		var proj WorkspaceProject
		if err := json.Unmarshal(raw, &proj); err == nil && proj.ID != "" {
			s.projects[proj.ID] = proj
		}
	}
	if raw, err := os.ReadFile(s.indexPath()); err == nil {
		var meta struct {
			ActiveProjectID string `json:"activeProjectId"`
		}
		if json.Unmarshal(raw, &meta) == nil {
			s.activeProjectID = meta.ActiveProjectID
		}
	}
	return nil
}

func (s *ProjectStore) writeIndexLocked() error {
	meta := map[string]any{
		"version":         3,
		"activeProjectId": s.activeProjectID,
		"updatedAt":       time.Now().UnixMilli(),
	}
	raw, err := json.MarshalIndent(meta, "", "  ")
	if err != nil {
		return err
	}
	return writeFileAtomic(s.indexPath(), raw)
}

func (s *ProjectStore) List() WorkspaceState {
	s.mu.RLock()
	defer s.mu.RUnlock()
	list := make([]WorkspaceProject, 0, len(s.projects))
	for _, p := range s.projects {
		list = append(list, p)
	}
	sort.Slice(list, func(i, j int) bool {
		return list[i].UpdatedAt > list[j].UpdatedAt
	})
	return WorkspaceState{
		Version:         3,
		ActiveProjectID: s.activeProjectID,
		Projects:        list,
		UpdatedAt:       time.Now().UnixMilli(),
	}
}

func (s *ProjectStore) Upsert(proj WorkspaceProject, makeActive bool) (WorkspaceProject, error) {
	if proj.ID == "" {
		return WorkspaceProject{}, fmt.Errorf("project id is required")
	}
	if strings.TrimSpace(proj.Name) == "" {
		proj.Name = "Untitled Project"
	}
	if proj.UpdatedAt == 0 {
		proj.UpdatedAt = time.Now().UnixMilli()
	}
	if proj.CreatedAt == 0 {
		proj.CreatedAt = proj.UpdatedAt
	}
	path, err := s.projectPath(proj.ID)
	if err != nil {
		return WorkspaceProject{}, err
	}
	raw, err := json.MarshalIndent(proj, "", "  ")
	if err != nil {
		return WorkspaceProject{}, err
	}

	s.mu.Lock()
	defer s.mu.Unlock()
	if err := writeFileAtomic(path, raw); err != nil {
		return WorkspaceProject{}, err
	}
	s.projects[proj.ID] = proj
	if makeActive || s.activeProjectID == "" {
		s.activeProjectID = proj.ID
	}
	_ = s.writeIndexLocked()
	return proj, nil
}

func (s *ProjectStore) Delete(id string) error {
	path, err := s.projectPath(id)
	if err != nil {
		return err
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	delete(s.projects, id)
	_ = os.Remove(path)
	if s.activeProjectID == id {
		s.activeProjectID = ""
		for k := range s.projects {
			s.activeProjectID = k
			break
		}
	}
	_ = s.writeIndexLocked()
	return nil
}

// Sync merges incoming projects with disk state using newest UpdatedAt per project ID.
func (s *ProjectStore) Sync(incoming WorkspaceState) (WorkspaceState, error) {
	s.mu.Lock()
	defer s.mu.Unlock()

	for _, inc := range incoming.Projects {
		if inc.ID == "" || !safeProjectIDRe.MatchString(inc.ID) {
			continue
		}
		existing, ok := s.projects[inc.ID]
		if !ok || inc.UpdatedAt >= existing.UpdatedAt {
			path, err := s.projectPath(inc.ID)
			if err != nil {
				continue
			}
			if raw, err := json.MarshalIndent(inc, "", "  "); err == nil {
				if writeFileAtomic(path, raw) == nil {
					s.projects[inc.ID] = inc
				}
			}
		}
	}
	if incoming.ActiveProjectID != "" {
		if _, ok := s.projects[incoming.ActiveProjectID]; ok {
			s.activeProjectID = incoming.ActiveProjectID
		}
	}
	_ = s.writeIndexLocked()

	list := make([]WorkspaceProject, 0, len(s.projects))
	for _, p := range s.projects {
		list = append(list, p)
	}
	sort.Slice(list, func(i, j int) bool {
		return list[i].UpdatedAt > list[j].UpdatedAt
	})
	return WorkspaceState{
		Version:         3,
		ActiveProjectID: s.activeProjectID,
		Projects:        list,
		UpdatedAt:       time.Now().UnixMilli(),
	}, nil
}

// RegisterRoutes exposes /api/v1/projects and /api/v1/workspace/sync on the Connect-Go mux.
func (s *ProjectStore) RegisterRoutes(mux *http.ServeMux) {
	mux.HandleFunc("/api/v1/projects", s.handleProjectsCollection)
	mux.HandleFunc("/api/v1/projects/", s.handleProjectItem)
	mux.HandleFunc("/api/v1/workspace/sync", s.handleWorkspaceSync)
}

func (s *ProjectStore) handleProjectsCollection(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "application/json")
	switch r.Method {
	case http.MethodGet:
		ws := s.List()
		_ = json.NewEncoder(w).Encode(map[string]any{
			"ok":              true,
			"storage":         "disk",
			"storageDir":      s.dir,
			"version":         ws.Version,
			"activeProjectId": ws.ActiveProjectID,
			"projects":        ws.Projects,
			"updatedAt":       ws.UpdatedAt,
		})
	case http.MethodPost:
		body, err := io.ReadAll(io.LimitReader(r.Body, 16<<20))
		if err != nil {
			http.Error(w, `{"error":"failed to read body"}`, http.StatusBadRequest)
			return
		}
		var proj WorkspaceProject
		if err := json.Unmarshal(body, &proj); err != nil {
			http.Error(w, `{"error":"invalid project json"}`, http.StatusBadRequest)
			return
		}
		saved, err := s.Upsert(proj, true)
		if err != nil {
			w.WriteHeader(http.StatusBadRequest)
			_ = json.NewEncoder(w).Encode(map[string]any{"error": err.Error()})
			return
		}
		_ = json.NewEncoder(w).Encode(map[string]any{"ok": true, "storage": "disk", "project": saved})
	default:
		http.Error(w, `{"error":"method not allowed"}`, http.StatusMethodNotAllowed)
	}
}

func (s *ProjectStore) handleProjectItem(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "application/json")
	id := strings.TrimPrefix(r.URL.Path, "/api/v1/projects/")
	id = strings.Trim(id, "/")
	if !safeProjectIDRe.MatchString(id) {
		w.WriteHeader(http.StatusBadRequest)
		_ = json.NewEncoder(w).Encode(map[string]any{"error": "invalid project id"})
		return
	}

	switch r.Method {
	case http.MethodGet:
		s.mu.RLock()
		proj, ok := s.projects[id]
		s.mu.RUnlock()
		if !ok {
			w.WriteHeader(http.StatusNotFound)
			_ = json.NewEncoder(w).Encode(map[string]any{"error": "project not found"})
			return
		}
		_ = json.NewEncoder(w).Encode(map[string]any{"ok": true, "project": proj})

	case http.MethodPut:
		body, err := io.ReadAll(io.LimitReader(r.Body, 16<<20))
		if err != nil {
			http.Error(w, `{"error":"failed to read body"}`, http.StatusBadRequest)
			return
		}
		var proj WorkspaceProject
		if err := json.Unmarshal(body, &proj); err != nil {
			http.Error(w, `{"error":"invalid project json"}`, http.StatusBadRequest)
			return
		}
		proj.ID = id
		makeActive := r.URL.Query().Get("active") == "1" || r.URL.Query().Get("active") == "true"
		saved, err := s.Upsert(proj, makeActive)
		if err != nil {
			w.WriteHeader(http.StatusBadRequest)
			_ = json.NewEncoder(w).Encode(map[string]any{"error": err.Error()})
			return
		}
		_ = json.NewEncoder(w).Encode(map[string]any{"ok": true, "storage": "disk", "project": saved})

	case http.MethodDelete:
		if err := s.Delete(id); err != nil {
			w.WriteHeader(http.StatusBadRequest)
			_ = json.NewEncoder(w).Encode(map[string]any{"error": err.Error()})
			return
		}
		_ = json.NewEncoder(w).Encode(map[string]any{"ok": true, "deleted": id})

	default:
		http.Error(w, `{"error":"method not allowed"}`, http.StatusMethodNotAllowed)
	}
}

func (s *ProjectStore) handleWorkspaceSync(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "application/json")
	if r.Method != http.MethodPut && r.Method != http.MethodPost {
		http.Error(w, `{"error":"method not allowed"}`, http.StatusMethodNotAllowed)
		return
	}
	body, err := io.ReadAll(io.LimitReader(r.Body, 32<<20))
	if err != nil {
		http.Error(w, `{"error":"failed to read body"}`, http.StatusBadRequest)
		return
	}
	var incoming WorkspaceState
	if err := json.Unmarshal(body, &incoming); err != nil {
		http.Error(w, `{"error":"invalid workspace json"}`, http.StatusBadRequest)
		return
	}
	merged, err := s.Sync(incoming)
	if err != nil {
		w.WriteHeader(http.StatusInternalServerError)
		_ = json.NewEncoder(w).Encode(map[string]any{"error": err.Error()})
		return
	}
	_ = json.NewEncoder(w).Encode(map[string]any{
		"ok":              true,
		"storage":         "disk",
		"storageDir":      s.dir,
		"version":         merged.Version,
		"activeProjectId": merged.ActiveProjectID,
		"projects":        merged.Projects,
		"updatedAt":       merged.UpdatedAt,
	})
}
