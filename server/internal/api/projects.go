package api

import (
	"context"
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
	ID         string             `json:"id"`
	Name       string             `json:"name"`
	PresetID   *string            `json:"presetId,omitempty"`
	Style      string             `json:"style"`
	Mask       string             `json:"mask"`
	PartsCount int                `json:"partsCount"`
	NetsCount  int                `json:"netsCount"`
	WidthMm    int                `json:"widthMm"`
	HeightMm   int                `json:"heightMm"`
	Layers     int                `json:"layers"`
	Yaml       *string            `json:"yaml,omitempty"`
	StoryID    string             `json:"storyId,omitempty"`
	StoryDone  []string           `json:"storyDone,omitempty"`
	Snapshots  []RevisionSnapshot `json:"snapshots,omitempty"`
	UpdatedAt  int64              `json:"updatedAt"`
}

// WorkspaceProject represents a multi-circuit Studio project persisted via Disk or Cloud storage.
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

// WorkspaceState is the serialized index stored on Disk/Cloud and synced with Browser Studio.
type WorkspaceState struct {
	Version         int                `json:"version"`
	ActiveProjectID string             `json:"activeProjectId,omitempty"`
	Projects        []WorkspaceProject `json:"projects"`
	UpdatedAt       int64              `json:"updatedAt"`
}

var safeProjectIDRe = regexp.MustCompile(`^[a-zA-Z0-9][a-zA-Z0-9._-]{0,95}$`)

func isSafeProjectID(id string) bool {
	return safeProjectIDRe.MatchString(id) && !strings.Contains(id, "..")
}

// DiskStorageBackend stores projects as atomic `.ocproj.json` files on local disk.
type DiskStorageBackend struct {
	mu              sync.RWMutex
	dir             string
	activeProjectID string
	projects        map[string]WorkspaceProject
}

// NewDiskStorageBackend opens or creates a local disk-backed project directory.
func NewDiskStorageBackend(dir string) (*DiskStorageBackend, error) {
	if strings.TrimSpace(dir) == "" {
		dir = filepath.Join(".opencircuit", "workspace")
	}
	if err := os.MkdirAll(dir, 0o755); err != nil {
		return nil, fmt.Errorf("create workspace dir %q: %w", dir, err)
	}
	s := &DiskStorageBackend{
		dir:      dir,
		projects: make(map[string]WorkspaceProject),
	}
	if err := s.loadFromDisk(); err != nil {
		return nil, err
	}
	return s, nil
}

func (s *DiskStorageBackend) Dir() string {
	return s.dir
}

func (s *DiskStorageBackend) Capabilities() StorageCapabilities {
	return StorageCapabilities{
		Provider:     "disk",
		Mode:         "disk",
		Location:     s.dir,
		MultiTenant:  false,
		Versioning:   true,
		RealtimeSync: false,
		Writable:     true,
		HybridCache:  false,
	}
}

func (s *DiskStorageBackend) Health(_ context.Context) error {
	_, err := os.Stat(s.dir)
	return err
}

func (s *DiskStorageBackend) indexPath() string {
	return filepath.Join(s.dir, "workspace.json")
}

func (s *DiskStorageBackend) projectPath(id string) (string, error) {
	if !isSafeProjectID(id) {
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

func (s *DiskStorageBackend) loadFromDisk() error {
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

func (s *DiskStorageBackend) writeIndexLocked() error {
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

func (s *DiskStorageBackend) List(_ context.Context) (WorkspaceState, error) {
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
	}, nil
}

func (s *DiskStorageBackend) Get(_ context.Context, id string) (WorkspaceProject, bool, error) {
	if !isSafeProjectID(id) {
		return WorkspaceProject{}, false, fmt.Errorf("invalid project id %q", id)
	}
	s.mu.RLock()
	defer s.mu.RUnlock()
	p, ok := s.projects[id]
	return p, ok, nil
}

func (s *DiskStorageBackend) Upsert(_ context.Context, proj WorkspaceProject, makeActive bool) (WorkspaceProject, error) {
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

func (s *DiskStorageBackend) Delete(_ context.Context, id string) error {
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

func (s *DiskStorageBackend) Sync(_ context.Context, incoming WorkspaceState) (WorkspaceState, error) {
	s.mu.Lock()
	defer s.mu.Unlock()

	for _, inc := range incoming.Projects {
		if inc.ID == "" || !isSafeProjectID(inc.ID) {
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

// ProjectStore wraps a swappable ProjectStorageBackend (Disk, Cloud, or custom)
// with ordered ProjectStorageHook lifecycle interceptors and HTTP handlers.
type ProjectStore struct {
	mu          sync.RWMutex
	backend     ProjectStorageBackend
	config      StorageConfig
	baseDataDir string
	hooks       []ProjectStorageHook
}

// NewProjectStore initializes a disk-backed ProjectStore (backwards-compatible constructor).
func NewProjectStore(dir string) (*ProjectStore, error) {
	return NewProjectStoreWithConfig(StorageConfig{
		Driver:  "disk",
		DataDir: dir,
	})
}

// NewProjectStoreWithConfig initializes a ProjectStore using any registered Disk or Cloud driver.
func NewProjectStoreWithConfig(cfg StorageConfig) (*ProjectStore, error) {
	if strings.TrimSpace(cfg.DataDir) == "" {
		cfg.DataDir = filepath.Join(".opencircuit", "workspace")
	}
	backend, err := OpenStorageBackend(cfg)
	if err != nil {
		return nil, err
	}
	baseAbs, _ := filepath.Abs(cfg.DataDir)
	return &ProjectStore{
		backend:     backend,
		config:      cfg,
		baseDataDir: baseAbs,
	}, nil
}

// Close gracefully closes the active storage backend (checkpointing SQLite WAL if active).
func (s *ProjectStore) Close() error {
	s.mu.Lock()
	defer s.mu.Unlock()
	if closer, ok := s.backend.(interface{ Close() error }); ok {
		return closer.Close()
	}
	return nil
}

// AddHook registers a lifecycle hook invoked around project saves and deletes.
func (s *ProjectStore) AddHook(hook ProjectStorageHook) {
	if hook == nil {
		return
	}
	s.mu.Lock()
	s.hooks = append(s.hooks, hook)
	s.mu.Unlock()
}

// SwitchBackend atomically swaps the active storage backend (e.g. SQLite <-> Disk <-> Cloud).
func (s *ProjectStore) SwitchBackend(cfg StorageConfig) (StorageCapabilities, error) {
	s.mu.RLock()
	defaultDir := s.config.DataDir
	baseAbs := s.baseDataDir
	s.mu.RUnlock()

	if strings.TrimSpace(cfg.DataDir) == "" {
		cfg.DataDir = defaultDir
	} else if baseAbs != "" {
		cleaned := filepath.Clean(cfg.DataDir)
		candAbs, err := filepath.Abs(cleaned)
		if err != nil || (candAbs != baseAbs && !strings.HasPrefix(candAbs, baseAbs+string(filepath.Separator))) {
			return StorageCapabilities{}, fmt.Errorf("dataDir %q is outside configured workspace root", cfg.DataDir)
		}
	}
	next, err := OpenStorageBackend(cfg)
	if err != nil {
		return StorageCapabilities{}, err
	}
	s.mu.Lock()
	prev := s.backend
	s.backend = next
	s.config = cfg
	s.mu.Unlock()
	if closer, ok := prev.(interface{ Close() error }); ok {
		_ = closer.Close()
	}
	return next.Capabilities(), nil
}

func (s *ProjectStore) activeBackend() (ProjectStorageBackend, []ProjectStorageHook) {
	s.mu.RLock()
	defer s.mu.RUnlock()
	hooks := make([]ProjectStorageHook, len(s.hooks))
	copy(hooks, s.hooks)
	return s.backend, hooks
}

func (s *ProjectStore) Capabilities() StorageCapabilities {
	b, _ := s.activeBackend()
	return b.Capabilities()
}

func (s *ProjectStore) Dir() string {
	return s.Capabilities().Location
}

func (s *ProjectStore) List() WorkspaceState {
	b, _ := s.activeBackend()
	ws, _ := b.List(context.Background())
	return ws
}

func (s *ProjectStore) Upsert(proj WorkspaceProject, makeActive bool) (WorkspaceProject, error) {
	return s.UpsertContext(context.Background(), proj, makeActive)
}

func (s *ProjectStore) UpsertContext(ctx context.Context, proj WorkspaceProject, makeActive bool) (WorkspaceProject, error) {
	b, hooks := s.activeBackend()
	for _, h := range hooks {
		if err := h.BeforeSave(ctx, &proj); err != nil {
			return WorkspaceProject{}, err
		}
	}
	saved, err := b.Upsert(ctx, proj, makeActive)
	if err != nil {
		return WorkspaceProject{}, err
	}
	for _, h := range hooks {
		h.AfterSave(ctx, saved)
	}
	return saved, nil
}

func (s *ProjectStore) Delete(id string) error {
	return s.DeleteContext(context.Background(), id)
}

func (s *ProjectStore) DeleteContext(ctx context.Context, id string) error {
	b, hooks := s.activeBackend()
	for _, h := range hooks {
		if err := h.BeforeDelete(ctx, id); err != nil {
			return err
		}
	}
	if err := b.Delete(ctx, id); err != nil {
		return err
	}
	for _, h := range hooks {
		h.AfterDelete(ctx, id)
	}
	return nil
}

func (s *ProjectStore) Sync(incoming WorkspaceState) (WorkspaceState, error) {
	return s.SyncContext(context.Background(), incoming)
}

func (s *ProjectStore) SyncContext(ctx context.Context, incoming WorkspaceState) (WorkspaceState, error) {
	b, hooks := s.activeBackend()
	for i := range incoming.Projects {
		for _, h := range hooks {
			if err := h.BeforeSave(ctx, &incoming.Projects[i]); err != nil {
				return WorkspaceState{}, err
			}
		}
	}
	return b.Sync(ctx, incoming)
}

// RegisterRoutes exposes /api/v1/projects, /api/v1/workspace/sync, /api/v1/storage/*, and embedded SQLite /api/v1/state/*.
func (s *ProjectStore) RegisterRoutes(mux *http.ServeMux) {
	mux.HandleFunc("/api/v1/projects", s.handleProjectsCollection)
	mux.HandleFunc("/api/v1/projects/", s.handleProjectItem)
	mux.HandleFunc("/api/v1/workspace/sync", s.handleWorkspaceSync)
	mux.HandleFunc("/api/v1/storage/status", s.handleStorageStatus)
	mux.HandleFunc("/api/v1/storage/config", s.handleStorageConfig)
	mux.HandleFunc("/api/v1/storage/export.sqlite", s.handleExportSQLite)
	mux.HandleFunc("/api/v1/state/runs", s.handleStateRuns)
	mux.HandleFunc("/api/v1/state/revisions", s.handleStateRevisions)
	mux.HandleFunc("/api/v1/state/events", s.handleStateEvents)
	mux.HandleFunc("/api/v1/state/annotations", s.handleStateAnnotations)
	mux.HandleFunc("/api/v1/state/search", s.handleStateSearch)
	mux.HandleFunc("/api/v1/state/stats", s.handleStateStats)
}

func (s *ProjectStore) stateStore() (EngineeringStateStore, bool) {
	b, _ := s.activeBackend()
	st, ok := b.(EngineeringStateStore)
	return st, ok
}

func (s *ProjectStore) handleStorageStatus(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "application/json")
	if r.Method != http.MethodGet {
		http.Error(w, `{"error":"method not allowed"}`, http.StatusMethodNotAllowed)
		return
	}
	b, hooks := s.activeBackend()
	caps := b.Capabilities()
	healthErr := b.Health(r.Context())
	resp := map[string]any{
		"ok":           healthErr == nil,
		"capabilities": caps,
		"drivers":      RegisteredStorageDrivers(),
		"hookCount":    len(hooks),
	}
	if st, ok := b.(EngineeringStateStore); ok {
		if stats, err := st.Stats(r.Context()); err == nil {
			resp["stateStats"] = stats
		}
	}
	if healthErr != nil {
		resp["healthError"] = healthErr.Error()
	}
	_ = json.NewEncoder(w).Encode(resp)
}

func (s *ProjectStore) handleExportSQLite(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodGet {
		http.Error(w, `{"error":"method not allowed"}`, http.StatusMethodNotAllowed)
		return
	}
	st, ok := s.stateStore()
	if !ok {
		w.Header().Set("Content-Type", "application/json")
		w.WriteHeader(http.StatusNotImplemented)
		_ = json.NewEncoder(w).Encode(map[string]any{"ok": false, "error": "active storage driver is not sqlite"})
		return
	}
	raw, err := st.ExportSnapshotBytes(r.Context())
	if err != nil {
		w.Header().Set("Content-Type", "application/json")
		w.WriteHeader(http.StatusInternalServerError)
		_ = json.NewEncoder(w).Encode(map[string]any{"ok": false, "error": err.Error()})
		return
	}
	w.Header().Set("Content-Type", "application/vnd.sqlite3")
	w.Header().Set("Content-Disposition", `attachment; filename="opencircuit-workspace.sqlite"`)
	_, _ = w.Write(raw)
}

func (s *ProjectStore) handleStateRuns(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "application/json")
	st, ok := s.stateStore()
	if !ok {
		_ = json.NewEncoder(w).Encode(map[string]any{"ok": true, "sqlite": false, "runs": []SimRunRecord{}})
		return
	}
	switch r.Method {
	case http.MethodGet:
		q := r.URL.Query()
		runs, err := st.ListSimRuns(r.Context(), q.Get("projectId"), q.Get("circuitId"), 60)
		if err != nil {
			w.WriteHeader(http.StatusInternalServerError)
			_ = json.NewEncoder(w).Encode(map[string]any{"ok": false, "error": err.Error()})
			return
		}
		_ = json.NewEncoder(w).Encode(map[string]any{"ok": true, "sqlite": true, "runs": runs})
	case http.MethodPost:
		body, err := io.ReadAll(io.LimitReader(r.Body, 4<<20))
		if err != nil {
			http.Error(w, `{"error":"failed to read body"}`, http.StatusBadRequest)
			return
		}
		var run SimRunRecord
		if err := json.Unmarshal(body, &run); err != nil {
			http.Error(w, `{"error":"invalid run json"}`, http.StatusBadRequest)
			return
		}
		saved, err := st.RecordSimRun(r.Context(), run)
		if err != nil {
			w.WriteHeader(http.StatusInternalServerError)
			_ = json.NewEncoder(w).Encode(map[string]any{"ok": false, "error": err.Error()})
			return
		}
		_ = json.NewEncoder(w).Encode(map[string]any{"ok": true, "run": saved})
	default:
		http.Error(w, `{"error":"method not allowed"}`, http.StatusMethodNotAllowed)
	}
}

func (s *ProjectStore) handleStateRevisions(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "application/json")
	st, ok := s.stateStore()
	if !ok {
		_ = json.NewEncoder(w).Encode(map[string]any{"ok": true, "sqlite": false, "revisions": []ProvenanceRevision{}})
		return
	}
	switch r.Method {
	case http.MethodGet:
		q := r.URL.Query()
		revs, err := st.ListRevisions(r.Context(), q.Get("projectId"), q.Get("circuitId"), 50)
		if err != nil {
			w.WriteHeader(http.StatusInternalServerError)
			_ = json.NewEncoder(w).Encode(map[string]any{"ok": false, "error": err.Error()})
			return
		}
		_ = json.NewEncoder(w).Encode(map[string]any{"ok": true, "sqlite": true, "revisions": revs})
	case http.MethodPost:
		body, err := io.ReadAll(io.LimitReader(r.Body, 8<<20))
		if err != nil {
			http.Error(w, `{"error":"failed to read body"}`, http.StatusBadRequest)
			return
		}
		var rev ProvenanceRevision
		if err := json.Unmarshal(body, &rev); err != nil {
			http.Error(w, `{"error":"invalid revision json"}`, http.StatusBadRequest)
			return
		}
		saved, err := st.SaveRevision(r.Context(), rev)
		if err != nil {
			w.WriteHeader(http.StatusInternalServerError)
			_ = json.NewEncoder(w).Encode(map[string]any{"ok": false, "error": err.Error()})
			return
		}
		_ = json.NewEncoder(w).Encode(map[string]any{"ok": true, "revision": saved})
	default:
		http.Error(w, `{"error":"method not allowed"}`, http.StatusMethodNotAllowed)
	}
}

func (s *ProjectStore) handleStateEvents(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "application/json")
	st, ok := s.stateStore()
	if !ok {
		_ = json.NewEncoder(w).Encode(map[string]any{"ok": true, "sqlite": false, "events": []AuditEvent{}})
		return
	}
	switch r.Method {
	case http.MethodGet:
		q := r.URL.Query()
		events, err := st.ListEvents(r.Context(), q.Get("projectId"), q.Get("circuitId"), 60)
		if err != nil {
			w.WriteHeader(http.StatusInternalServerError)
			_ = json.NewEncoder(w).Encode(map[string]any{"ok": false, "error": err.Error()})
			return
		}
		_ = json.NewEncoder(w).Encode(map[string]any{"ok": true, "sqlite": true, "events": events})
	case http.MethodPost:
		body, err := io.ReadAll(io.LimitReader(r.Body, 1<<20))
		if err != nil {
			http.Error(w, `{"error":"failed to read body"}`, http.StatusBadRequest)
			return
		}
		var ev AuditEvent
		if err := json.Unmarshal(body, &ev); err != nil {
			http.Error(w, `{"error":"invalid event json"}`, http.StatusBadRequest)
			return
		}
		saved, err := st.LogEvent(r.Context(), ev)
		if err != nil {
			w.WriteHeader(http.StatusInternalServerError)
			_ = json.NewEncoder(w).Encode(map[string]any{"ok": false, "error": err.Error()})
			return
		}
		_ = json.NewEncoder(w).Encode(map[string]any{"ok": true, "event": saved})
	default:
		http.Error(w, `{"error":"method not allowed"}`, http.StatusMethodNotAllowed)
	}
}

func (s *ProjectStore) handleStateAnnotations(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "application/json")
	st, ok := s.stateStore()
	if !ok {
		_ = json.NewEncoder(w).Encode(map[string]any{"ok": true, "sqlite": false, "annotations": []EngineeringAnnotation{}})
		return
	}
	switch r.Method {
	case http.MethodGet:
		q := r.URL.Query()
		anns, err := st.ListAnnotations(r.Context(), q.Get("projectId"), q.Get("circuitId"))
		if err != nil {
			w.WriteHeader(http.StatusInternalServerError)
			_ = json.NewEncoder(w).Encode(map[string]any{"ok": false, "error": err.Error()})
			return
		}
		_ = json.NewEncoder(w).Encode(map[string]any{"ok": true, "sqlite": true, "annotations": anns})
	case http.MethodPost, http.MethodPut:
		body, err := io.ReadAll(io.LimitReader(r.Body, 1<<20))
		if err != nil {
			http.Error(w, `{"error":"failed to read body"}`, http.StatusBadRequest)
			return
		}
		var ann EngineeringAnnotation
		if err := json.Unmarshal(body, &ann); err != nil {
			http.Error(w, `{"error":"invalid annotation json"}`, http.StatusBadRequest)
			return
		}
		saved, err := st.UpsertAnnotation(r.Context(), ann)
		if err != nil {
			w.WriteHeader(http.StatusInternalServerError)
			_ = json.NewEncoder(w).Encode(map[string]any{"ok": false, "error": err.Error()})
			return
		}
		_ = json.NewEncoder(w).Encode(map[string]any{"ok": true, "annotation": saved})
	case http.MethodDelete:
		id := strings.TrimSpace(r.URL.Query().Get("id"))
		if id == "" {
			http.Error(w, `{"error":"missing id"}`, http.StatusBadRequest)
			return
		}
		if err := st.DeleteAnnotation(r.Context(), id); err != nil {
			w.WriteHeader(http.StatusInternalServerError)
			_ = json.NewEncoder(w).Encode(map[string]any{"ok": false, "error": err.Error()})
			return
		}
		_ = json.NewEncoder(w).Encode(map[string]any{"ok": true, "deleted": id})
	default:
		http.Error(w, `{"error":"method not allowed"}`, http.StatusMethodNotAllowed)
	}
}

func (s *ProjectStore) handleStateSearch(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "application/json")
	if r.Method != http.MethodGet {
		http.Error(w, `{"error":"method not allowed"}`, http.StatusMethodNotAllowed)
		return
	}
	st, ok := s.stateStore()
	if !ok {
		_ = json.NewEncoder(w).Encode(map[string]any{"ok": true, "sqlite": false, "results": []StateSearchResult{}})
		return
	}
	res, err := st.SearchState(r.Context(), r.URL.Query().Get("q"), 30)
	if err != nil {
		w.WriteHeader(http.StatusInternalServerError)
		_ = json.NewEncoder(w).Encode(map[string]any{"ok": false, "error": err.Error()})
		return
	}
	_ = json.NewEncoder(w).Encode(map[string]any{"ok": true, "sqlite": true, "results": res})
}

func (s *ProjectStore) handleStateStats(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "application/json")
	if r.Method != http.MethodGet {
		http.Error(w, `{"error":"method not allowed"}`, http.StatusMethodNotAllowed)
		return
	}
	st, ok := s.stateStore()
	if !ok {
		_ = json.NewEncoder(w).Encode(map[string]any{"ok": false, "sqlite": false})
		return
	}
	stats, err := st.Stats(r.Context())
	if err != nil {
		w.WriteHeader(http.StatusInternalServerError)
		_ = json.NewEncoder(w).Encode(map[string]any{"ok": false, "error": err.Error()})
		return
	}
	_ = json.NewEncoder(w).Encode(map[string]any{"ok": true, "sqlite": true, "stats": stats})
}

func (s *ProjectStore) handleStorageConfig(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "application/json")
	if r.Method != http.MethodPut && r.Method != http.MethodPost {
		http.Error(w, `{"error":"method not allowed"}`, http.StatusMethodNotAllowed)
		return
	}
	body, err := io.ReadAll(io.LimitReader(r.Body, 1<<20))
	if err != nil {
		http.Error(w, `{"error":"failed to read body"}`, http.StatusBadRequest)
		return
	}
	var cfg StorageConfig
	if err := json.Unmarshal(body, &cfg); err != nil {
		http.Error(w, `{"error":"invalid storage config json"}`, http.StatusBadRequest)
		return
	}
	caps, err := s.SwitchBackend(cfg)
	if err != nil {
		w.WriteHeader(http.StatusBadRequest)
		_ = json.NewEncoder(w).Encode(map[string]any{"ok": false, "error": err.Error()})
		return
	}
	_ = json.NewEncoder(w).Encode(map[string]any{
		"ok":           true,
		"capabilities": caps,
		"drivers":      RegisteredStorageDrivers(),
	})
}

func (s *ProjectStore) handleProjectsCollection(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "application/json")
	b, _ := s.activeBackend()
	caps := b.Capabilities()

	switch r.Method {
	case http.MethodGet:
		ws, err := b.List(r.Context())
		if err != nil {
			w.WriteHeader(http.StatusBadGateway)
			_ = json.NewEncoder(w).Encode(map[string]any{"ok": false, "error": err.Error()})
			return
		}
		_ = json.NewEncoder(w).Encode(map[string]any{
			"ok":              true,
			"storage":         caps.Mode,
			"provider":        caps.Provider,
			"storageDir":      caps.Location,
			"capabilities":    caps,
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
		saved, err := s.UpsertContext(r.Context(), proj, true)
		if err != nil {
			w.WriteHeader(http.StatusBadRequest)
			_ = json.NewEncoder(w).Encode(map[string]any{"error": err.Error()})
			return
		}
		_ = json.NewEncoder(w).Encode(map[string]any{"ok": true, "storage": caps.Mode, "provider": caps.Provider, "project": saved})
	default:
		http.Error(w, `{"error":"method not allowed"}`, http.StatusMethodNotAllowed)
	}
}

func (s *ProjectStore) handleProjectItem(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "application/json")
	id := strings.TrimPrefix(r.URL.Path, "/api/v1/projects/")
	id = strings.Trim(id, "/")
	if !isSafeProjectID(id) {
		w.WriteHeader(http.StatusBadRequest)
		_ = json.NewEncoder(w).Encode(map[string]any{"error": "invalid project id"})
		return
	}
	b, _ := s.activeBackend()
	caps := b.Capabilities()

	switch r.Method {
	case http.MethodGet:
		proj, ok, err := b.Get(r.Context(), id)
		if err != nil {
			w.WriteHeader(http.StatusBadGateway)
			_ = json.NewEncoder(w).Encode(map[string]any{"error": err.Error()})
			return
		}
		if !ok {
			w.WriteHeader(http.StatusNotFound)
			_ = json.NewEncoder(w).Encode(map[string]any{"error": "project not found"})
			return
		}
		_ = json.NewEncoder(w).Encode(map[string]any{"ok": true, "storage": caps.Mode, "project": proj})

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
		saved, err := s.UpsertContext(r.Context(), proj, makeActive)
		if err != nil {
			w.WriteHeader(http.StatusBadRequest)
			_ = json.NewEncoder(w).Encode(map[string]any{"error": err.Error()})
			return
		}
		_ = json.NewEncoder(w).Encode(map[string]any{"ok": true, "storage": caps.Mode, "provider": caps.Provider, "project": saved})

	case http.MethodDelete:
		if err := s.DeleteContext(r.Context(), id); err != nil {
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
	merged, err := s.SyncContext(r.Context(), incoming)
	if err != nil {
		w.WriteHeader(http.StatusBadGateway)
		_ = json.NewEncoder(w).Encode(map[string]any{"error": err.Error()})
		return
	}
	caps := s.Capabilities()
	_ = json.NewEncoder(w).Encode(map[string]any{
		"ok":              true,
		"storage":         caps.Mode,
		"provider":        caps.Provider,
		"storageDir":      caps.Location,
		"capabilities":    caps,
		"version":         merged.Version,
		"activeProjectId": merged.ActiveProjectID,
		"projects":        merged.Projects,
		"updatedAt":       merged.UpdatedAt,
	})
}
