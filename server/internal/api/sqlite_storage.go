package api

import (
	"context"
	"database/sql"
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"sort"
	"strings"
	"sync"
	"sync/atomic"
	"time"

	_ "modernc.org/sqlite"
)

var sqliteIDSeq atomic.Uint64

func nextSQLiteID(prefix string, nowMs int64) string {
	return fmt.Sprintf("%s_%d_%d", prefix, nowMs, sqliteIDSeq.Add(1))
}

// SimRunRecord tracks a timestamped MNA / Thermal / EMC / Hardware TDD verification run in SQLite.
type SimRunRecord struct {
	ID                string         `json:"id"`
	ProjectID         string         `json:"projectId"`
	CircuitID         string         `json:"circuitId"`
	CircuitName       string         `json:"circuitName,omitempty"`
	Kind              string         `json:"kind"` // "mna_verify" | "drc_check" | "thermal_fem" | "emc_noise" | "variant_verify"
	SourceSHA256      string         `json:"sourceSha256,omitempty"`
	SimSemanticSHA256 string         `json:"simSemanticSha256,omitempty"`
	ActiveVariant     string         `json:"activeVariant,omitempty"`
	PeakTempC         float64        `json:"peakTempC"`
	TotalPowerW       float64        `json:"totalPowerW"`
	DrcErrors         int            `json:"drcErrors"`
	DrcWarnings       int            `json:"drcWarnings"`
	AssertionsPassed  int            `json:"assertionsPassed"`
	AssertionsTotal   int            `json:"assertionsTotal"`
	NoiseEmitters     int            `json:"noiseEmitters"`
	Label             string         `json:"label,omitempty"`
	Notes             string         `json:"notes,omitempty"`
	Metrics           map[string]any `json:"metrics,omitempty"`
	CreatedAt         int64          `json:"createdAt"`
}

// ProvenanceRevision records a content-addressed checkpoint linked to source & simulation SHA-256 receipts.
type ProvenanceRevision struct {
	ID                string `json:"id"`
	ProjectID         string `json:"projectId"`
	CircuitID         string `json:"circuitId"`
	Label             string `json:"label"`
	Note              string `json:"note,omitempty"`
	SourceSHA256      string `json:"sourceSha256,omitempty"`
	SimSemanticSHA256 string `json:"simSemanticSha256,omitempty"`
	PartsCount        int    `json:"partsCount"`
	NetsCount         int    `json:"netsCount"`
	DrcErrors         int    `json:"drcErrors"`
	Yaml              string `json:"yaml,omitempty"`
	Author            string `json:"author,omitempty"`
	CreatedAt         int64  `json:"createdAt"`
}

// AuditEvent records an immutable studio/MCP/CLI workspace mutation for the engineering lab timeline.
type AuditEvent struct {
	ID        int64          `json:"id"`
	ProjectID string         `json:"projectId,omitempty"`
	CircuitID string         `json:"circuitId,omitempty"`
	Actor     string         `json:"actor"` // "studio" | "mcp" | "cli" | "system"
	Action    string         `json:"action"`
	Summary   string         `json:"summary"`
	Metadata  map[string]any `json:"metadata,omitempty"`
	CreatedAt int64          `json:"createdAt"`
}

// EngineeringAnnotation is a persistent review note pinned to a board, component, or net.
type EngineeringAnnotation struct {
	ID         string `json:"id"`
	ProjectID  string `json:"projectId"`
	CircuitID  string `json:"circuitId"`
	TargetType string `json:"targetType"` // "board" | "component" | "net"
	TargetID   string `json:"targetId,omitempty"`
	Body       string `json:"body"`
	Status     string `json:"status"` // "open" | "resolved"
	Author     string `json:"author"`
	CreatedAt  int64  `json:"createdAt"`
	UpdatedAt  int64  `json:"updatedAt"`
}

// StateSearchResult represents one match from cross-table SQLite workspace search.
type StateSearchResult struct {
	Kind      string `json:"kind"` // "project" | "revision" | "sim_run" | "annotation" | "event"
	ID        string `json:"id"`
	ProjectID string `json:"projectId,omitempty"`
	CircuitID string `json:"circuitId,omitempty"`
	Title     string `json:"title"`
	Snippet   string `json:"snippet"`
	Timestamp int64  `json:"timestamp"`
}

// SQLiteStats reports live embedded database health and row counts for Studio UI.
type SQLiteStats struct {
	Engine           string `json:"engine"`
	DBPath           string `json:"dbPath"`
	JournalMode      string `json:"journalMode"`
	SizeBytes        int64  `json:"sizeBytes"`
	ProjectsCount    int    `json:"projectsCount"`
	RevisionsCount   int    `json:"revisionsCount"`
	SimRunsCount     int    `json:"simRunsCount"`
	AuditEventsCount int    `json:"auditEventsCount"`
	AnnotationsCount int    `json:"annotationsCount"`
}

// EngineeringStateStore is an optional rich interface implemented by SQLiteStorageBackend.
type EngineeringStateStore interface {
	RecordSimRun(ctx context.Context, run SimRunRecord) (SimRunRecord, error)
	ListSimRuns(ctx context.Context, projectID, circuitID string, limit int) ([]SimRunRecord, error)
	SaveRevision(ctx context.Context, rev ProvenanceRevision) (ProvenanceRevision, error)
	ListRevisions(ctx context.Context, projectID, circuitID string, limit int) ([]ProvenanceRevision, error)
	LogEvent(ctx context.Context, ev AuditEvent) (AuditEvent, error)
	ListEvents(ctx context.Context, projectID, circuitID string, limit int) ([]AuditEvent, error)
	UpsertAnnotation(ctx context.Context, ann EngineeringAnnotation) (EngineeringAnnotation, error)
	ListAnnotations(ctx context.Context, projectID, circuitID string) ([]EngineeringAnnotation, error)
	DeleteAnnotation(ctx context.Context, id string) error
	SearchState(ctx context.Context, query string, limit int) ([]StateSearchResult, error)
	Stats(ctx context.Context) (SQLiteStats, error)
	ExportSnapshotBytes(ctx context.Context) ([]byte, error)
	Close() error
}

// SQLiteStorageBackend embeds a zero-CGO SQLite WAL database (`opencircuit.db`) for crash-safe
// project persistence, simulation run ledgers, provenance revisions, audit timelines & annotations.
type SQLiteStorageBackend struct {
	mu     sync.Mutex
	dir    string
	dbPath string
	db     *sql.DB
}

func init() {
	RegisterStorageDriver("sqlite", func(cfg StorageConfig) (ProjectStorageBackend, error) {
		return NewSQLiteStorageBackend(cfg.DataDir)
	})
}

// NewSQLiteStorageBackend opens or creates `<dir>/opencircuit.db` in WAL mode and runs schema migrations.
func NewSQLiteStorageBackend(dir string) (*SQLiteStorageBackend, error) {
	if strings.TrimSpace(dir) == "" {
		dir = filepath.Join(".opencircuit", "workspace")
	}
	if err := os.MkdirAll(dir, 0o755); err != nil {
		return nil, fmt.Errorf("create sqlite workspace dir %q: %w", dir, err)
	}
	dbPath := filepath.Join(dir, "opencircuit.db")
	db, err := sql.Open("sqlite", dbPath)
	if err != nil {
		return nil, fmt.Errorf("open sqlite db %q: %w", dbPath, err)
	}
	// Single-writer connection pool eliminates SQLITE_BUSY contention under concurrent HTTP/SSE requests.
	db.SetMaxOpenConns(1)
	db.SetMaxIdleConns(1)

	s := &SQLiteStorageBackend{
		dir:    dir,
		dbPath: dbPath,
		db:     db,
	}
	if err := s.initSchema(); err != nil {
		_ = db.Close()
		return nil, err
	}
	_ = s.migrateLegacyDiskProjectsIfEmpty()
	return s, nil
}

func (s *SQLiteStorageBackend) Close() error {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.db != nil {
		return s.db.Close()
	}
	return nil
}

func (s *SQLiteStorageBackend) initSchema() error {
	pragmas := []string{
		`PRAGMA journal_mode = WAL;`,
		`PRAGMA synchronous = NORMAL;`,
		`PRAGMA foreign_keys = ON;`,
		`PRAGMA busy_timeout = 5000;`,
	}
	for _, p := range pragmas {
		if _, err := s.db.Exec(p); err != nil {
			return fmt.Errorf("sqlite pragma %q: %w", p, err)
		}
	}

	ddl := `
CREATE TABLE IF NOT EXISTS workspace_meta (
	key TEXT PRIMARY KEY,
	value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS projects (
	id TEXT PRIMARY KEY,
	name TEXT NOT NULL,
	description TEXT NOT NULL DEFAULT '',
	story_id TEXT NOT NULL DEFAULT '',
	active_circuit_id TEXT NOT NULL DEFAULT '',
	created_at INTEGER NOT NULL,
	updated_at INTEGER NOT NULL,
	payload_json TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS revisions (
	id TEXT PRIMARY KEY,
	project_id TEXT NOT NULL,
	circuit_id TEXT NOT NULL,
	label TEXT NOT NULL,
	note TEXT NOT NULL DEFAULT '',
	source_sha256 TEXT NOT NULL DEFAULT '',
	sim_semantic_sha256 TEXT NOT NULL DEFAULT '',
	parts_count INTEGER NOT NULL DEFAULT 0,
	nets_count INTEGER NOT NULL DEFAULT 0,
	drc_errors INTEGER NOT NULL DEFAULT 0,
	yaml TEXT NOT NULL DEFAULT '',
	author TEXT NOT NULL DEFAULT 'studio',
	created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_revisions_proj_circ ON revisions(project_id, circuit_id, created_at DESC);

CREATE TABLE IF NOT EXISTS sim_runs (
	id TEXT PRIMARY KEY,
	project_id TEXT NOT NULL,
	circuit_id TEXT NOT NULL,
	circuit_name TEXT NOT NULL DEFAULT '',
	kind TEXT NOT NULL DEFAULT 'mna_verify',
	source_sha256 TEXT NOT NULL DEFAULT '',
	sim_semantic_sha256 TEXT NOT NULL DEFAULT '',
	active_variant TEXT NOT NULL DEFAULT '',
	peak_temp_c REAL NOT NULL DEFAULT 0,
	total_power_w REAL NOT NULL DEFAULT 0,
	drc_errors INTEGER NOT NULL DEFAULT 0,
	drc_warnings INTEGER NOT NULL DEFAULT 0,
	assertions_passed INTEGER NOT NULL DEFAULT 0,
	assertions_total INTEGER NOT NULL DEFAULT 0,
	noise_emitters INTEGER NOT NULL DEFAULT 0,
	label TEXT NOT NULL DEFAULT '',
	notes TEXT NOT NULL DEFAULT '',
	metrics_json TEXT NOT NULL DEFAULT '{}',
	created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_sim_runs_proj_circ ON sim_runs(project_id, circuit_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_sim_runs_sim_sha ON sim_runs(sim_semantic_sha256);

CREATE TABLE IF NOT EXISTS audit_events (
	id INTEGER PRIMARY KEY AUTOINCREMENT,
	project_id TEXT NOT NULL DEFAULT '',
	circuit_id TEXT NOT NULL DEFAULT '',
	actor TEXT NOT NULL DEFAULT 'studio',
	action TEXT NOT NULL,
	summary TEXT NOT NULL DEFAULT '',
	metadata_json TEXT NOT NULL DEFAULT '{}',
	created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_audit_events_created ON audit_events(created_at DESC);

CREATE TABLE IF NOT EXISTS annotations (
	id TEXT PRIMARY KEY,
	project_id TEXT NOT NULL,
	circuit_id TEXT NOT NULL,
	target_type TEXT NOT NULL DEFAULT 'board',
	target_id TEXT NOT NULL DEFAULT '',
	body TEXT NOT NULL,
	status TEXT NOT NULL DEFAULT 'open',
	author TEXT NOT NULL DEFAULT 'engineer',
	created_at INTEGER NOT NULL,
	updated_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_annotations_proj_circ ON annotations(project_id, circuit_id, updated_at DESC);
`
	if _, err := s.db.Exec(ddl); err != nil {
		return fmt.Errorf("sqlite schema init: %w", err)
	}
	return nil
}

// migrateLegacyDiskProjectsIfEmpty seamlessly imports existing `.ocproj.json` files on first SQLite mount.
func (s *SQLiteStorageBackend) migrateLegacyDiskProjectsIfEmpty() error {
	var count int
	if err := s.db.QueryRow(`SELECT COUNT(*) FROM projects`).Scan(&count); err != nil || count > 0 {
		return err
	}
	disk, err := NewDiskStorageBackend(s.dir)
	if err != nil {
		return nil
	}
	ws, err := disk.List(context.Background())
	if err != nil || len(ws.Projects) == 0 {
		return nil
	}
	_, err = s.Sync(context.Background(), ws)
	if err == nil {
		_, _ = s.LogEvent(context.Background(), AuditEvent{
			Actor:   "system",
			Action:  "sqlite_migrated_disk",
			Summary: fmt.Sprintf("Migrated %d legacy .ocproj.json project(s) into SQLite WAL database", len(ws.Projects)),
		})
	}
	return err
}

func (s *SQLiteStorageBackend) Capabilities() StorageCapabilities {
	return StorageCapabilities{
		Provider:     "sqlite",
		Mode:         "sqlite",
		Location:     s.dbPath,
		MultiTenant:  false,
		Versioning:   true,
		RealtimeSync: false,
		Writable:     true,
		HybridCache:  false,
	}
}

func (s *SQLiteStorageBackend) Health(ctx context.Context) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.db.PingContext(ctx)
}

func (s *SQLiteStorageBackend) List(ctx context.Context) (WorkspaceState, error) {
	s.mu.Lock()
	defer s.mu.Unlock()

	rows, err := s.db.QueryContext(ctx, `SELECT payload_json FROM projects ORDER BY updated_at DESC, id ASC`)
	if err != nil {
		return WorkspaceState{}, err
	}
	defer rows.Close()

	projects := make([]WorkspaceProject, 0)
	for rows.Next() {
		var raw string
		if err := rows.Scan(&raw); err != nil {
			continue
		}
		var proj WorkspaceProject
		if err := json.Unmarshal([]byte(raw), &proj); err == nil && proj.ID != "" {
			projects = append(projects, proj)
		}
	}

	var activeID string
	_ = s.db.QueryRowContext(ctx, `SELECT value FROM workspace_meta WHERE key = 'active_project_id'`).Scan(&activeID)
	if activeID == "" && len(projects) > 0 {
		activeID = projects[0].ID
	}

	return WorkspaceState{
		Version:         3,
		ActiveProjectID: activeID,
		Projects:        projects,
		UpdatedAt:       time.Now().UnixMilli(),
	}, nil
}

func (s *SQLiteStorageBackend) Get(ctx context.Context, id string) (WorkspaceProject, bool, error) {
	if !isSafeProjectID(id) {
		return WorkspaceProject{}, false, fmt.Errorf("invalid project id %q", id)
	}
	s.mu.Lock()
	defer s.mu.Unlock()

	var raw string
	err := s.db.QueryRowContext(ctx, `SELECT payload_json FROM projects WHERE id = ?`, id).Scan(&raw)
	if err == sql.ErrNoRows {
		return WorkspaceProject{}, false, nil
	}
	if err != nil {
		return WorkspaceProject{}, false, err
	}
	var proj WorkspaceProject
	if err := json.Unmarshal([]byte(raw), &proj); err != nil {
		return WorkspaceProject{}, false, err
	}
	return proj, true, nil
}

func (s *SQLiteStorageBackend) Upsert(ctx context.Context, proj WorkspaceProject, makeActive bool) (WorkspaceProject, error) {
	if !isSafeProjectID(proj.ID) {
		return WorkspaceProject{}, fmt.Errorf("invalid project id %q", proj.ID)
	}
	now := time.Now().UnixMilli()
	if proj.CreatedAt == 0 {
		proj.CreatedAt = now
	}
	proj.UpdatedAt = now
	if proj.Circuits == nil {
		proj.Circuits = []CircuitEntry{}
	}
	payload, err := json.Marshal(proj)
	if err != nil {
		return WorkspaceProject{}, err
	}
	activeCircuit := ""
	if proj.ActiveCircuitID != nil {
		activeCircuit = *proj.ActiveCircuitID
	}

	s.mu.Lock()
	defer s.mu.Unlock()

	tx, err := s.db.BeginTx(ctx, nil)
	if err != nil {
		return WorkspaceProject{}, err
	}
	defer func() { _ = tx.Rollback() }()

	_, err = tx.ExecContext(ctx, `
INSERT INTO projects (id, name, description, story_id, active_circuit_id, created_at, updated_at, payload_json)
VALUES (?, ?, ?, ?, ?, ?, ?, ?)
ON CONFLICT(id) DO UPDATE SET
	name = excluded.name,
	description = excluded.description,
	story_id = excluded.story_id,
	active_circuit_id = excluded.active_circuit_id,
	updated_at = excluded.updated_at,
	payload_json = excluded.payload_json
`, proj.ID, proj.Name, proj.Description, proj.StoryID, activeCircuit, proj.CreatedAt, proj.UpdatedAt, string(payload))
	if err != nil {
		return WorkspaceProject{}, err
	}

	if makeActive {
		_, err = tx.ExecContext(ctx, `
INSERT INTO workspace_meta (key, value) VALUES ('active_project_id', ?)
ON CONFLICT(key) DO UPDATE SET value = excluded.value
`, proj.ID)
		if err != nil {
			return WorkspaceProject{}, err
		}
	}

	// Sync any embedded revision snapshots from circuits into the indexed `revisions` table.
	for _, circ := range proj.Circuits {
		for _, snap := range circ.Snapshots {
			if snap.ID == "" {
				continue
			}
			_, _ = tx.ExecContext(ctx, `
INSERT OR IGNORE INTO revisions (id, project_id, circuit_id, label, note, parts_count, nets_count, drc_errors, yaml, author, created_at)
VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 'studio', ?)
`, snap.ID, proj.ID, circ.ID, snap.Label, snap.Note, snap.PartsCount, snap.NetsCount, snap.DrcErrors, snap.Yaml, snap.CreatedAt)
		}
	}

	_, _ = tx.ExecContext(ctx, `
INSERT INTO audit_events (project_id, circuit_id, actor, action, summary, metadata_json, created_at)
VALUES (?, ?, 'studio', 'project_saved', ?, '{}', ?)
`, proj.ID, activeCircuit, fmt.Sprintf("Saved project %q (%d circuit(s))", proj.Name, len(proj.Circuits)), now)

	if err := tx.Commit(); err != nil {
		return WorkspaceProject{}, err
	}
	return proj, nil
}

func (s *SQLiteStorageBackend) Delete(ctx context.Context, id string) error {
	if !isSafeProjectID(id) {
		return fmt.Errorf("invalid project id %q", id)
	}
	s.mu.Lock()
	defer s.mu.Unlock()

	now := time.Now().UnixMilli()
	tx, err := s.db.BeginTx(ctx, nil)
	if err != nil {
		return err
	}
	defer func() { _ = tx.Rollback() }()

	if _, err := tx.ExecContext(ctx, `DELETE FROM projects WHERE id = ?`, id); err != nil {
		return err
	}

	// Keep workspace_meta.active_project_id valid if the active project was deleted
	var curActive string
	_ = tx.QueryRowContext(ctx, `SELECT value FROM workspace_meta WHERE key = 'active_project_id'`).Scan(&curActive)
	if curActive == id {
		var nextID string
		if err := tx.QueryRowContext(ctx, `SELECT id FROM projects ORDER BY updated_at DESC, id ASC LIMIT 1`).Scan(&nextID); err == nil && nextID != "" {
			_, _ = tx.ExecContext(ctx, `
INSERT INTO workspace_meta (key, value) VALUES ('active_project_id', ?)
ON CONFLICT(key) DO UPDATE SET value = excluded.value
`, nextID)
		} else {
			_, _ = tx.ExecContext(ctx, `DELETE FROM workspace_meta WHERE key = 'active_project_id'`)
		}
	}

	_, _ = tx.ExecContext(ctx, `
INSERT INTO audit_events (project_id, actor, action, summary, metadata_json, created_at)
VALUES (?, 'studio', 'project_deleted', ?, '{}', ?)
`, id, fmt.Sprintf("Deleted project %q", id), now)

	return tx.Commit()
}

func (s *SQLiteStorageBackend) Sync(ctx context.Context, incoming WorkspaceState) (WorkspaceState, error) {
	s.mu.Lock()
	tx, err := s.db.BeginTx(ctx, nil)
	if err != nil {
		s.mu.Unlock()
		return WorkspaceState{}, err
	}
	defer func() {
		if tx != nil {
			_ = tx.Rollback()
		}
	}()

	existingRows, err := tx.QueryContext(ctx, `SELECT id, updated_at FROM projects`)
	if err != nil {
		s.mu.Unlock()
		return WorkspaceState{}, err
	}
	existingUpdated := map[string]int64{}
	for existingRows.Next() {
		var id string
		var upd int64
		if err := existingRows.Scan(&id, &upd); err == nil {
			existingUpdated[id] = upd
		}
	}
	_ = existingRows.Close()

	now := time.Now().UnixMilli()
	for _, p := range incoming.Projects {
		if !isSafeProjectID(p.ID) {
			continue
		}
		if p.UpdatedAt == 0 {
			p.UpdatedAt = now
		}
		if p.CreatedAt == 0 {
			p.CreatedAt = p.UpdatedAt
		}
		if p.Circuits == nil {
			p.Circuits = []CircuitEntry{}
		}
		if prevUpd, ok := existingUpdated[p.ID]; !ok || p.UpdatedAt > prevUpd {
			payload, mErr := json.Marshal(p)
			if mErr != nil {
				s.mu.Unlock()
				return WorkspaceState{}, mErr
			}
			activeCircuit := ""
			if p.ActiveCircuitID != nil {
				activeCircuit = *p.ActiveCircuitID
			}
			_, err = tx.ExecContext(ctx, `
INSERT INTO projects (id, name, description, story_id, active_circuit_id, created_at, updated_at, payload_json)
VALUES (?, ?, ?, ?, ?, ?, ?, ?)
ON CONFLICT(id) DO UPDATE SET
	name = excluded.name,
	description = excluded.description,
	story_id = excluded.story_id,
	active_circuit_id = excluded.active_circuit_id,
	updated_at = excluded.updated_at,
	payload_json = excluded.payload_json
`, p.ID, p.Name, p.Description, p.StoryID, activeCircuit, p.CreatedAt, p.UpdatedAt, string(payload))
			if err != nil {
				s.mu.Unlock()
				return WorkspaceState{}, err
			}
			existingUpdated[p.ID] = p.UpdatedAt
		}
	}

	if incoming.ActiveProjectID != "" && isSafeProjectID(incoming.ActiveProjectID) {
		if _, exists := existingUpdated[incoming.ActiveProjectID]; exists {
			_, _ = tx.ExecContext(ctx, `
INSERT INTO workspace_meta (key, value) VALUES ('active_project_id', ?)
ON CONFLICT(key) DO UPDATE SET value = excluded.value
`, incoming.ActiveProjectID)
		}
	}

	if err := tx.Commit(); err != nil {
		s.mu.Unlock()
		return WorkspaceState{}, err
	}
	tx = nil
	s.mu.Unlock()
	return s.List(ctx)
}

// --- EngineeringStateStore Implementation ---

func (s *SQLiteStorageBackend) RecordSimRun(ctx context.Context, run SimRunRecord) (SimRunRecord, error) {
	now := time.Now().UnixMilli()
	if strings.TrimSpace(run.ID) == "" {
		run.ID = nextSQLiteID("run", now)
	}
	if strings.TrimSpace(run.Kind) == "" {
		run.Kind = "mna_verify"
	}
	if run.CreatedAt == 0 {
		run.CreatedAt = now
	}
	metricsBytes, _ := json.Marshal(run.Metrics)
	if len(metricsBytes) == 0 || string(metricsBytes) == "null" {
		metricsBytes = []byte("{}")
	}

	s.mu.Lock()
	defer s.mu.Unlock()

	_, err := s.db.ExecContext(ctx, `
INSERT INTO sim_runs (
	id, project_id, circuit_id, circuit_name, kind, source_sha256, sim_semantic_sha256,
	active_variant, peak_temp_c, total_power_w, drc_errors, drc_warnings,
	assertions_passed, assertions_total, noise_emitters, label, notes, metrics_json, created_at
) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
ON CONFLICT(id) DO UPDATE SET
	label = excluded.label,
	notes = excluded.notes,
	metrics_json = excluded.metrics_json
`, run.ID, run.ProjectID, run.CircuitID, run.CircuitName, run.Kind, run.SourceSHA256, run.SimSemanticSHA256,
		run.ActiveVariant, run.PeakTempC, run.TotalPowerW, run.DrcErrors, run.DrcWarnings,
		run.AssertionsPassed, run.AssertionsTotal, run.NoiseEmitters, run.Label, run.Notes, string(metricsBytes), run.CreatedAt)
	if err != nil {
		return SimRunRecord{}, err
	}

	summary := fmt.Sprintf("Recorded %s run (%.1f°C · %.3fW · %d DRC · %d/%d assertions)",
		run.Kind, run.PeakTempC, run.TotalPowerW, run.DrcErrors, run.AssertionsPassed, run.AssertionsTotal)
	_, _ = s.db.ExecContext(ctx, `
INSERT INTO audit_events (project_id, circuit_id, actor, action, summary, metadata_json, created_at)
VALUES (?, ?, 'studio', 'sim_run_recorded', ?, '{}', ?)
`, run.ProjectID, run.CircuitID, summary, now)

	return run, nil
}

func (s *SQLiteStorageBackend) ListSimRuns(ctx context.Context, projectID, circuitID string, limit int) ([]SimRunRecord, error) {
	if limit <= 0 || limit > 200 {
		limit = 50
	}
	s.mu.Lock()
	defer s.mu.Unlock()

	var (
		rows *sql.Rows
		err  error
	)
	switch {
	case projectID != "" && circuitID != "":
		rows, err = s.db.QueryContext(ctx, `
SELECT id, project_id, circuit_id, circuit_name, kind, source_sha256, sim_semantic_sha256,
	active_variant, peak_temp_c, total_power_w, drc_errors, drc_warnings,
	assertions_passed, assertions_total, noise_emitters, label, notes, metrics_json, created_at
FROM sim_runs WHERE project_id = ? AND circuit_id = ? ORDER BY created_at DESC LIMIT ?`, projectID, circuitID, limit)
	case circuitID != "":
		rows, err = s.db.QueryContext(ctx, `
SELECT id, project_id, circuit_id, circuit_name, kind, source_sha256, sim_semantic_sha256,
	active_variant, peak_temp_c, total_power_w, drc_errors, drc_warnings,
	assertions_passed, assertions_total, noise_emitters, label, notes, metrics_json, created_at
FROM sim_runs WHERE circuit_id = ? ORDER BY created_at DESC LIMIT ?`, circuitID, limit)
	case projectID != "":
		rows, err = s.db.QueryContext(ctx, `
SELECT id, project_id, circuit_id, circuit_name, kind, source_sha256, sim_semantic_sha256,
	active_variant, peak_temp_c, total_power_w, drc_errors, drc_warnings,
	assertions_passed, assertions_total, noise_emitters, label, notes, metrics_json, created_at
FROM sim_runs WHERE project_id = ? ORDER BY created_at DESC LIMIT ?`, projectID, limit)
	default:
		rows, err = s.db.QueryContext(ctx, `
SELECT id, project_id, circuit_id, circuit_name, kind, source_sha256, sim_semantic_sha256,
	active_variant, peak_temp_c, total_power_w, drc_errors, drc_warnings,
	assertions_passed, assertions_total, noise_emitters, label, notes, metrics_json, created_at
FROM sim_runs ORDER BY created_at DESC LIMIT ?`, limit)
	}
	if err != nil {
		return nil, err
	}
	defer rows.Close()

	out := make([]SimRunRecord, 0)
	for rows.Next() {
		var r SimRunRecord
		var metricsRaw string
		if err := rows.Scan(
			&r.ID, &r.ProjectID, &r.CircuitID, &r.CircuitName, &r.Kind, &r.SourceSHA256, &r.SimSemanticSHA256,
			&r.ActiveVariant, &r.PeakTempC, &r.TotalPowerW, &r.DrcErrors, &r.DrcWarnings,
			&r.AssertionsPassed, &r.AssertionsTotal, &r.NoiseEmitters, &r.Label, &r.Notes, &metricsRaw, &r.CreatedAt,
		); err != nil {
			continue
		}
		if metricsRaw != "" && metricsRaw != "{}" {
			_ = json.Unmarshal([]byte(metricsRaw), &r.Metrics)
		}
		out = append(out, r)
	}
	return out, nil
}

func (s *SQLiteStorageBackend) SaveRevision(ctx context.Context, rev ProvenanceRevision) (ProvenanceRevision, error) {
	now := time.Now().UnixMilli()
	if strings.TrimSpace(rev.ID) == "" {
		rev.ID = nextSQLiteID("rev", now)
	}
	if strings.TrimSpace(rev.Author) == "" {
		rev.Author = "studio"
	}
	if rev.CreatedAt == 0 {
		rev.CreatedAt = now
	}

	s.mu.Lock()
	defer s.mu.Unlock()

	_, err := s.db.ExecContext(ctx, `
INSERT INTO revisions (id, project_id, circuit_id, label, note, source_sha256, sim_semantic_sha256, parts_count, nets_count, drc_errors, yaml, author, created_at)
VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
ON CONFLICT(id) DO UPDATE SET label = excluded.label, note = excluded.note
`, rev.ID, rev.ProjectID, rev.CircuitID, rev.Label, rev.Note, rev.SourceSHA256, rev.SimSemanticSHA256,
		rev.PartsCount, rev.NetsCount, rev.DrcErrors, rev.Yaml, rev.Author, rev.CreatedAt)
	if err != nil {
		return ProvenanceRevision{}, err
	}
	_, _ = s.db.ExecContext(ctx, `
INSERT INTO audit_events (project_id, circuit_id, actor, action, summary, metadata_json, created_at)
VALUES (?, ?, ?, 'revision_saved', ?, '{}', ?)
`, rev.ProjectID, rev.CircuitID, rev.Author, fmt.Sprintf("Checkpoint %q (%d parts · %d DRC)", rev.Label, rev.PartsCount, rev.DrcErrors), now)
	return rev, nil
}

func (s *SQLiteStorageBackend) ListRevisions(ctx context.Context, projectID, circuitID string, limit int) ([]ProvenanceRevision, error) {
	if limit <= 0 || limit > 200 {
		limit = 40
	}
	s.mu.Lock()
	defer s.mu.Unlock()

	var (
		rows *sql.Rows
		err  error
	)
	switch {
	case projectID != "" && circuitID != "":
		rows, err = s.db.QueryContext(ctx, `
SELECT id, project_id, circuit_id, label, note, source_sha256, sim_semantic_sha256, parts_count, nets_count, drc_errors, yaml, author, created_at
FROM revisions WHERE project_id = ? AND circuit_id = ? ORDER BY created_at DESC LIMIT ?`, projectID, circuitID, limit)
	case circuitID != "":
		rows, err = s.db.QueryContext(ctx, `
SELECT id, project_id, circuit_id, label, note, source_sha256, sim_semantic_sha256, parts_count, nets_count, drc_errors, yaml, author, created_at
FROM revisions WHERE circuit_id = ? ORDER BY created_at DESC LIMIT ?`, circuitID, limit)
	default:
		rows, err = s.db.QueryContext(ctx, `
SELECT id, project_id, circuit_id, label, note, source_sha256, sim_semantic_sha256, parts_count, nets_count, drc_errors, yaml, author, created_at
FROM revisions ORDER BY created_at DESC LIMIT ?`, limit)
	}
	if err != nil {
		return nil, err
	}
	defer rows.Close()

	out := make([]ProvenanceRevision, 0)
	for rows.Next() {
		var r ProvenanceRevision
		if err := rows.Scan(&r.ID, &r.ProjectID, &r.CircuitID, &r.Label, &r.Note, &r.SourceSHA256, &r.SimSemanticSHA256,
			&r.PartsCount, &r.NetsCount, &r.DrcErrors, &r.Yaml, &r.Author, &r.CreatedAt); err == nil {
			out = append(out, r)
		}
	}
	return out, nil
}

func (s *SQLiteStorageBackend) LogEvent(ctx context.Context, ev AuditEvent) (AuditEvent, error) {
	now := time.Now().UnixMilli()
	if strings.TrimSpace(ev.Actor) == "" {
		ev.Actor = "studio"
	}
	if ev.CreatedAt == 0 {
		ev.CreatedAt = now
	}
	metaBytes, _ := json.Marshal(ev.Metadata)
	if len(metaBytes) == 0 || string(metaBytes) == "null" {
		metaBytes = []byte("{}")
	}

	s.mu.Lock()
	defer s.mu.Unlock()

	res, err := s.db.ExecContext(ctx, `
INSERT INTO audit_events (project_id, circuit_id, actor, action, summary, metadata_json, created_at)
VALUES (?, ?, ?, ?, ?, ?, ?)
`, ev.ProjectID, ev.CircuitID, ev.Actor, ev.Action, ev.Summary, string(metaBytes), ev.CreatedAt)
	if err != nil {
		return AuditEvent{}, err
	}
	if id, err := res.LastInsertId(); err == nil {
		ev.ID = id
	}
	return ev, nil
}

func (s *SQLiteStorageBackend) ListEvents(ctx context.Context, projectID, circuitID string, limit int) ([]AuditEvent, error) {
	if limit <= 0 || limit > 200 {
		limit = 50
	}
	s.mu.Lock()
	defer s.mu.Unlock()

	var (
		rows *sql.Rows
		err  error
	)
	switch {
	case projectID != "" && circuitID != "":
		rows, err = s.db.QueryContext(ctx, `
SELECT id, project_id, circuit_id, actor, action, summary, metadata_json, created_at
FROM audit_events WHERE project_id = ? AND circuit_id = ? ORDER BY created_at DESC, id DESC LIMIT ?`, projectID, circuitID, limit)
	case projectID != "":
		rows, err = s.db.QueryContext(ctx, `
SELECT id, project_id, circuit_id, actor, action, summary, metadata_json, created_at
FROM audit_events WHERE project_id = ? ORDER BY created_at DESC, id DESC LIMIT ?`, projectID, limit)
	default:
		rows, err = s.db.QueryContext(ctx, `
SELECT id, project_id, circuit_id, actor, action, summary, metadata_json, created_at
FROM audit_events ORDER BY created_at DESC, id DESC LIMIT ?`, limit)
	}
	if err != nil {
		return nil, err
	}
	defer rows.Close()

	out := make([]AuditEvent, 0)
	for rows.Next() {
		var e AuditEvent
		var metaRaw string
		if err := rows.Scan(&e.ID, &e.ProjectID, &e.CircuitID, &e.Actor, &e.Action, &e.Summary, &metaRaw, &e.CreatedAt); err == nil {
			if metaRaw != "" && metaRaw != "{}" {
				_ = json.Unmarshal([]byte(metaRaw), &e.Metadata)
			}
			out = append(out, e)
		}
	}
	return out, nil
}

func (s *SQLiteStorageBackend) UpsertAnnotation(ctx context.Context, ann EngineeringAnnotation) (EngineeringAnnotation, error) {
	now := time.Now().UnixMilli()
	if strings.TrimSpace(ann.ID) == "" {
		ann.ID = nextSQLiteID("note", now)
	}
	if strings.TrimSpace(ann.TargetType) == "" {
		ann.TargetType = "board"
	}
	if strings.TrimSpace(ann.Status) == "" {
		ann.Status = "open"
	}
	if strings.TrimSpace(ann.Author) == "" {
		ann.Author = "engineer"
	}
	if ann.CreatedAt == 0 {
		ann.CreatedAt = now
	}
	ann.UpdatedAt = now

	s.mu.Lock()
	defer s.mu.Unlock()

	_, err := s.db.ExecContext(ctx, `
INSERT INTO annotations (id, project_id, circuit_id, target_type, target_id, body, status, author, created_at, updated_at)
VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
ON CONFLICT(id) DO UPDATE SET
	body = excluded.body,
	status = excluded.status,
	target_type = excluded.target_type,
	target_id = excluded.target_id,
	updated_at = excluded.updated_at
`, ann.ID, ann.ProjectID, ann.CircuitID, ann.TargetType, ann.TargetID, ann.Body, ann.Status, ann.Author, ann.CreatedAt, ann.UpdatedAt)
	if err != nil {
		return EngineeringAnnotation{}, err
	}
	return ann, nil
}

func (s *SQLiteStorageBackend) ListAnnotations(ctx context.Context, projectID, circuitID string) ([]EngineeringAnnotation, error) {
	s.mu.Lock()
	defer s.mu.Unlock()

	var (
		rows *sql.Rows
		err  error
	)
	if circuitID != "" {
		rows, err = s.db.QueryContext(ctx, `
SELECT id, project_id, circuit_id, target_type, target_id, body, status, author, created_at, updated_at
FROM annotations WHERE circuit_id = ? ORDER BY updated_at DESC`, circuitID)
	} else if projectID != "" {
		rows, err = s.db.QueryContext(ctx, `
SELECT id, project_id, circuit_id, target_type, target_id, body, status, author, created_at, updated_at
FROM annotations WHERE project_id = ? ORDER BY updated_at DESC`, projectID)
	} else {
		rows, err = s.db.QueryContext(ctx, `
SELECT id, project_id, circuit_id, target_type, target_id, body, status, author, created_at, updated_at
FROM annotations ORDER BY updated_at DESC LIMIT 100`)
	}
	if err != nil {
		return nil, err
	}
	defer rows.Close()

	out := make([]EngineeringAnnotation, 0)
	for rows.Next() {
		var a EngineeringAnnotation
		if err := rows.Scan(&a.ID, &a.ProjectID, &a.CircuitID, &a.TargetType, &a.TargetID, &a.Body, &a.Status, &a.Author, &a.CreatedAt, &a.UpdatedAt); err == nil {
			out = append(out, a)
		}
	}
	return out, nil
}

func (s *SQLiteStorageBackend) DeleteAnnotation(ctx context.Context, id string) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	_, err := s.db.ExecContext(ctx, `DELETE FROM annotations WHERE id = ?`, id)
	return err
}

func (s *SQLiteStorageBackend) SearchState(ctx context.Context, query string, limit int) ([]StateSearchResult, error) {
	q := strings.TrimSpace(query)
	if q == "" {
		return []StateSearchResult{}, nil
	}
	if limit <= 0 || limit > 100 {
		limit = 25
	}
	like := "%" + strings.ToLower(q) + "%"

	s.mu.Lock()
	defer s.mu.Unlock()

	results := make([]StateSearchResult, 0, limit)

	// 1. Projects
	if rows, err := s.db.QueryContext(ctx, `
SELECT id, name, description, updated_at FROM projects
WHERE lower(name) LIKE ? OR lower(description) LIKE ? OR lower(payload_json) LIKE ?
ORDER BY updated_at DESC LIMIT ?`, like, like, like, limit); err == nil {
		for rows.Next() {
			var id, name, desc string
			var ts int64
			if err := rows.Scan(&id, &name, &desc, &ts); err == nil {
				results = append(results, StateSearchResult{Kind: "project", ID: id, ProjectID: id, Title: name, Snippet: desc, Timestamp: ts})
			}
		}
		_ = rows.Close()
	}

	// 2. Simulation runs
	if rows, err := s.db.QueryContext(ctx, `
SELECT id, project_id, circuit_id, circuit_name, label, notes, sim_semantic_sha256, created_at FROM sim_runs
WHERE lower(circuit_name) LIKE ? OR lower(label) LIKE ? OR lower(notes) LIKE ? OR lower(sim_semantic_sha256) LIKE ?
ORDER BY created_at DESC LIMIT ?`, like, like, like, like, limit); err == nil {
		for rows.Next() {
			var id, pid, cid, cname, lbl, notes, sha string
			var ts int64
			if err := rows.Scan(&id, &pid, &cid, &cname, &lbl, &notes, &sha, &ts); err == nil {
				title := lbl
				if title == "" {
					title = cname
				}
				results = append(results, StateSearchResult{Kind: "sim_run", ID: id, ProjectID: pid, CircuitID: cid, Title: title, Snippet: notes, Timestamp: ts})
			}
		}
		_ = rows.Close()
	}

	// 3. Annotations
	if rows, err := s.db.QueryContext(ctx, `
SELECT id, project_id, circuit_id, target_type, target_id, body, updated_at FROM annotations
WHERE lower(body) LIKE ? OR lower(target_id) LIKE ?
ORDER BY updated_at DESC LIMIT ?`, like, like, limit); err == nil {
		for rows.Next() {
			var id, pid, cid, tt, tid, body string
			var ts int64
			if err := rows.Scan(&id, &pid, &cid, &tt, &tid, &body, &ts); err == nil {
				results = append(results, StateSearchResult{Kind: "annotation", ID: id, ProjectID: pid, CircuitID: cid, Title: fmt.Sprintf("%s %s", tt, tid), Snippet: body, Timestamp: ts})
			}
		}
		_ = rows.Close()
	}

	// 4. Revisions
	if rows, err := s.db.QueryContext(ctx, `
SELECT id, project_id, circuit_id, label, note, created_at FROM revisions
WHERE lower(label) LIKE ? OR lower(note) LIKE ? OR lower(source_sha256) LIKE ?
ORDER BY created_at DESC LIMIT ?`, like, like, like, limit); err == nil {
		for rows.Next() {
			var id, pid, cid, lbl, note string
			var ts int64
			if err := rows.Scan(&id, &pid, &cid, &lbl, &note, &ts); err == nil {
				results = append(results, StateSearchResult{Kind: "revision", ID: id, ProjectID: pid, CircuitID: cid, Title: lbl, Snippet: note, Timestamp: ts})
			}
		}
		_ = rows.Close()
	}

	sort.Slice(results, func(i, j int) bool { return results[i].Timestamp > results[j].Timestamp })
	if len(results) > limit {
		results = results[:limit]
	}
	return results, nil
}

func (s *SQLiteStorageBackend) Stats(ctx context.Context) (SQLiteStats, error) {
	s.mu.Lock()
	defer s.mu.Unlock()

	st := SQLiteStats{
		Engine: "sqlite-wal",
		DBPath: s.dbPath,
	}
	_ = s.db.QueryRowContext(ctx, `PRAGMA journal_mode;`).Scan(&st.JournalMode)
	_ = s.db.QueryRowContext(ctx, `SELECT COUNT(*) FROM projects`).Scan(&st.ProjectsCount)
	_ = s.db.QueryRowContext(ctx, `SELECT COUNT(*) FROM revisions`).Scan(&st.RevisionsCount)
	_ = s.db.QueryRowContext(ctx, `SELECT COUNT(*) FROM sim_runs`).Scan(&st.SimRunsCount)
	_ = s.db.QueryRowContext(ctx, `SELECT COUNT(*) FROM audit_events`).Scan(&st.AuditEventsCount)
	_ = s.db.QueryRowContext(ctx, `SELECT COUNT(*) FROM annotations`).Scan(&st.AnnotationsCount)
	if info, err := os.Stat(s.dbPath); err == nil {
		st.SizeBytes = info.Size()
	}
	return st, nil
}

func (s *SQLiteStorageBackend) ExportSnapshotBytes(ctx context.Context) ([]byte, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	_, _ = s.db.ExecContext(ctx, `PRAGMA wal_checkpoint(TRUNCATE);`)
	return os.ReadFile(s.dbPath)
}
