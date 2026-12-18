package api

import (
	"bytes"
	"context"
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"strings"
	"sync"
	"time"
)

// StorageCapabilities advertises active backend properties to Studio, CLI, and MCP clients.
type StorageCapabilities struct {
	Provider     string `json:"provider"`     // "disk" | "cloud_http" | custom driver id
	Mode         string `json:"mode"`         // "disk" | "cloud"
	Location     string `json:"location"`     // local directory path or cloud base URL
	Namespace    string `json:"namespace,omitempty"`
	MultiTenant  bool   `json:"multiTenant"`
	Versioning   bool   `json:"versioning"`
	RealtimeSync bool   `json:"realtimeSync"`
	Writable     bool   `json:"writable"`
	HybridCache  bool   `json:"hybridCache"`
}

// StorageConfig configures how the Connect-Go gateway persists Studio projects.
type StorageConfig struct {
	Driver         string       `json:"driver"`                   // "disk" | "cloud" | custom registered driver
	DataDir        string       `json:"dataDir,omitempty"`        // disk path (also used as hybrid cache in cloud mode)
	CloudURL       string       `json:"cloudUrl,omitempty"`       // base URL for cloud sync API (e.g. https://api.example.com/opencircuit)
	CloudToken     string       `json:"cloudToken,omitempty"`     // optional Bearer token (redacted in status responses)
	CloudNamespace string       `json:"cloudNamespace,omitempty"` // optional org / workspace namespace header
	HTTPClient     *http.Client `json:"-"`                        // optional custom HTTP client (e.g. custom transport / tests)
}

// ProjectStorageHook lets callers observe or transform project lifecycle mutations
// (e.g. audit logging, S3/R2 mirroring, webhook notifications, schema validation).
type ProjectStorageHook interface {
	BeforeSave(ctx context.Context, proj *WorkspaceProject) error
	AfterSave(ctx context.Context, proj WorkspaceProject)
	BeforeDelete(ctx context.Context, id string) error
	AfterDelete(ctx context.Context, id string)
}

// StorageHookFuncs is a convenience adapter for registering selective lifecycle hooks.
type StorageHookFuncs struct {
	OnBeforeSave   func(ctx context.Context, proj *WorkspaceProject) error
	OnAfterSave    func(ctx context.Context, proj WorkspaceProject)
	OnBeforeDelete func(ctx context.Context, id string) error
	OnAfterDelete  func(ctx context.Context, id string)
}

func (h StorageHookFuncs) BeforeSave(ctx context.Context, proj *WorkspaceProject) error {
	if h.OnBeforeSave != nil {
		return h.OnBeforeSave(ctx, proj)
	}
	return nil
}
func (h StorageHookFuncs) AfterSave(ctx context.Context, proj WorkspaceProject) {
	if h.OnAfterSave != nil {
		h.OnAfterSave(ctx, proj)
	}
}
func (h StorageHookFuncs) BeforeDelete(ctx context.Context, id string) error {
	if h.OnBeforeDelete != nil {
		return h.OnBeforeDelete(ctx, id)
	}
	return nil
}
func (h StorageHookFuncs) AfterDelete(ctx context.Context, id string) {
	if h.OnAfterDelete != nil {
		h.OnAfterDelete(ctx, id)
	}
}

// ProjectStorageBackend is the pluggable persistence contract for Disk, Cloud, or custom stores.
type ProjectStorageBackend interface {
	Capabilities() StorageCapabilities
	List(ctx context.Context) (WorkspaceState, error)
	Get(ctx context.Context, id string) (WorkspaceProject, bool, error)
	Upsert(ctx context.Context, proj WorkspaceProject, makeActive bool) (WorkspaceProject, error)
	Delete(ctx context.Context, id string) error
	Sync(ctx context.Context, incoming WorkspaceState) (WorkspaceState, error)
	Health(ctx context.Context) error
}

// StorageDriverFactory constructs a ProjectStorageBackend from StorageConfig.
type StorageDriverFactory func(cfg StorageConfig) (ProjectStorageBackend, error)

var (
	storageDriversMu sync.RWMutex
	storageDrivers   = map[string]StorageDriverFactory{}
)

// RegisterStorageDriver registers a named storage provider (e.g. "disk", "cloud", "s3", "r2", "postgres").
func RegisterStorageDriver(name string, factory StorageDriverFactory) {
	key := strings.ToLower(strings.TrimSpace(name))
	if key == "" || factory == nil {
		return
	}
	storageDriversMu.Lock()
	storageDrivers[key] = factory
	storageDriversMu.Unlock()
}

// RegisteredStorageDrivers returns sorted names of all registered backend drivers.
func RegisteredStorageDrivers() []string {
	storageDriversMu.RLock()
	defer storageDriversMu.RUnlock()
	out := make([]string, 0, len(storageDrivers))
	for k := range storageDrivers {
		out = append(out, k)
	}
	return out
}

// OpenStorageBackend instantiates a backend from the registered driver registry.
func OpenStorageBackend(cfg StorageConfig) (ProjectStorageBackend, error) {
	driver := strings.ToLower(strings.TrimSpace(cfg.Driver))
	if driver == "" {
		if strings.TrimSpace(cfg.CloudURL) != "" {
			driver = "cloud"
		} else {
			driver = "disk"
		}
	}
	storageDriversMu.RLock()
	factory, ok := storageDrivers[driver]
	storageDriversMu.RUnlock()
	if !ok {
		return nil, fmt.Errorf("unknown storage driver %q", driver)
	}
	return factory(cfg)
}

func init() {
	RegisterStorageDriver("disk", func(cfg StorageConfig) (ProjectStorageBackend, error) {
		return NewDiskStorageBackend(cfg.DataDir)
	})
	RegisterStorageDriver("cloud", func(cfg StorageConfig) (ProjectStorageBackend, error) {
		return NewCloudHTTPStorageBackend(cfg)
	})
	RegisterStorageDriver("cloud_http", func(cfg StorageConfig) (ProjectStorageBackend, error) {
		return NewCloudHTTPStorageBackend(cfg)
	})
}

// CloudHTTPStorageBackend syncs projects with a remote HTTPS/HTTP cloud workspace API
// (e.g. Cloudflare Workers + R2/D1, S3-backed API, or self-hosted team server),
// with an optional local DiskStorageBackend write-through cache for resilience.
type CloudHTTPStorageBackend struct {
	baseURL   string
	token     string
	namespace string
	client    *http.Client
	cache     *DiskStorageBackend
}

func NewCloudHTTPStorageBackend(cfg StorageConfig) (*CloudHTTPStorageBackend, error) {
	base := strings.TrimRight(strings.TrimSpace(cfg.CloudURL), "/")
	if base == "" {
		return nil, fmt.Errorf("cloud storage requires cloudUrl (or OPENCIRCUIT_CLOUD_URL)")
	}
	var cache *DiskStorageBackend
	if strings.TrimSpace(cfg.DataDir) != "" {
		if c, err := NewDiskStorageBackend(cfg.DataDir); err == nil {
			cache = c
		}
	}
	httpClient := cfg.HTTPClient
	if httpClient == nil {
		httpClient = &http.Client{Timeout: 12 * time.Second}
	}
	return &CloudHTTPStorageBackend{
		baseURL:   base,
		token:     strings.TrimSpace(cfg.CloudToken),
		namespace: strings.TrimSpace(cfg.CloudNamespace),
		client:    httpClient,
		cache:     cache,
	}, nil
}

func (c *CloudHTTPStorageBackend) Capabilities() StorageCapabilities {
	return StorageCapabilities{
		Provider:     "cloud_http",
		Mode:         "cloud",
		Location:     c.baseURL,
		Namespace:    c.namespace,
		MultiTenant:  true,
		Versioning:   true,
		RealtimeSync: true,
		Writable:     true,
		HybridCache:  c.cache != nil,
	}
}

func (c *CloudHTTPStorageBackend) newReq(ctx context.Context, method, suffix string, body any) (*http.Request, error) {
	var r io.Reader
	if body != nil {
		raw, err := json.Marshal(body)
		if err != nil {
			return nil, err
		}
		r = bytes.NewReader(raw)
	}
	req, err := http.NewRequestWithContext(ctx, method, c.baseURL+suffix, r)
	if err != nil {
		return nil, err
	}
	req.Header.Set("Accept", "application/json")
	if body != nil {
		req.Header.Set("Content-Type", "application/json")
	}
	if c.token != "" {
		req.Header.Set("Authorization", "Bearer "+c.token)
	}
	if c.namespace != "" {
		req.Header.Set("X-OpenCircuit-Namespace", c.namespace)
	}
	return req, nil
}

func (c *CloudHTTPStorageBackend) Health(ctx context.Context) error {
	req, err := c.newReq(ctx, http.MethodGet, "/healthz", nil)
	if err != nil {
		return err
	}
	resp, err := c.client.Do(req)
	if err != nil {
		return err
	}
	defer resp.Body.Close()
	if resp.StatusCode >= 400 {
		return fmt.Errorf("cloud health returned HTTP %d", resp.StatusCode)
	}
	return nil
}

func (c *CloudHTTPStorageBackend) List(ctx context.Context) (WorkspaceState, error) {
	req, err := c.newReq(ctx, http.MethodGet, "/api/v1/projects", nil)
	if err != nil {
		return WorkspaceState{}, err
	}
	resp, err := c.client.Do(req)
	if err != nil {
		if c.cache != nil {
			return c.cache.List(ctx)
		}
		return WorkspaceState{}, err
	}
	defer resp.Body.Close()
	if resp.StatusCode >= 400 {
		return WorkspaceState{}, fmt.Errorf("cloud list failed: HTTP %d", resp.StatusCode)
	}
	var ws WorkspaceState
	if err := json.NewDecoder(resp.Body).Decode(&ws); err != nil {
		return WorkspaceState{}, err
	}
	if c.cache != nil {
		_, _ = c.cache.Sync(ctx, ws)
	}
	return ws, nil
}

func (c *CloudHTTPStorageBackend) Get(ctx context.Context, id string) (WorkspaceProject, bool, error) {
	if !safeProjectIDRe.MatchString(id) {
		return WorkspaceProject{}, false, fmt.Errorf("invalid project id %q", id)
	}
	req, err := c.newReq(ctx, http.MethodGet, "/api/v1/projects/"+id, nil)
	if err != nil {
		return WorkspaceProject{}, false, err
	}
	resp, err := c.client.Do(req)
	if err != nil {
		if c.cache != nil {
			return c.cache.Get(ctx, id)
		}
		return WorkspaceProject{}, false, err
	}
	defer resp.Body.Close()
	if resp.StatusCode == http.StatusNotFound {
		return WorkspaceProject{}, false, nil
	}
	if resp.StatusCode >= 400 {
		return WorkspaceProject{}, false, fmt.Errorf("cloud get failed: HTTP %d", resp.StatusCode)
	}
	var wrap struct {
		Project WorkspaceProject `json:"project"`
	}
	if err := json.NewDecoder(resp.Body).Decode(&wrap); err != nil {
		return WorkspaceProject{}, false, err
	}
	return wrap.Project, wrap.Project.ID != "", nil
}

func (c *CloudHTTPStorageBackend) Upsert(ctx context.Context, proj WorkspaceProject, makeActive bool) (WorkspaceProject, error) {
	if !safeProjectIDRe.MatchString(proj.ID) {
		return WorkspaceProject{}, fmt.Errorf("invalid project id %q", proj.ID)
	}
	if c.cache != nil {
		_, _ = c.cache.Upsert(ctx, proj, makeActive)
	}
	suffix := "/api/v1/projects/" + proj.ID
	if makeActive {
		suffix += "?active=1"
	}
	req, err := c.newReq(ctx, http.MethodPut, suffix, proj)
	if err != nil {
		return WorkspaceProject{}, err
	}
	resp, err := c.client.Do(req)
	if err != nil {
		return WorkspaceProject{}, err
	}
	defer resp.Body.Close()
	if resp.StatusCode >= 400 {
		return WorkspaceProject{}, fmt.Errorf("cloud upsert failed: HTTP %d", resp.StatusCode)
	}
	var wrap struct {
		Project WorkspaceProject `json:"project"`
	}
	if err := json.NewDecoder(resp.Body).Decode(&wrap); err == nil && wrap.Project.ID != "" {
		return wrap.Project, nil
	}
	return proj, nil
}

func (c *CloudHTTPStorageBackend) Delete(ctx context.Context, id string) error {
	if !safeProjectIDRe.MatchString(id) {
		return fmt.Errorf("invalid project id %q", id)
	}
	if c.cache != nil {
		_ = c.cache.Delete(ctx, id)
	}
	req, err := c.newReq(ctx, http.MethodDelete, "/api/v1/projects/"+id, nil)
	if err != nil {
		return err
	}
	resp, err := c.client.Do(req)
	if err != nil {
		return err
	}
	defer resp.Body.Close()
	if resp.StatusCode >= 400 && resp.StatusCode != http.StatusNotFound {
		return fmt.Errorf("cloud delete failed: HTTP %d", resp.StatusCode)
	}
	return nil
}

func (c *CloudHTTPStorageBackend) Sync(ctx context.Context, incoming WorkspaceState) (WorkspaceState, error) {
	if c.cache != nil {
		_, _ = c.cache.Sync(ctx, incoming)
	}
	req, err := c.newReq(ctx, http.MethodPut, "/api/v1/workspace/sync", incoming)
	if err != nil {
		return WorkspaceState{}, err
	}
	resp, err := c.client.Do(req)
	if err != nil {
		if c.cache != nil {
			return c.cache.List(ctx)
		}
		return WorkspaceState{}, err
	}
	defer resp.Body.Close()
	if resp.StatusCode >= 400 {
		return WorkspaceState{}, fmt.Errorf("cloud sync failed: HTTP %d", resp.StatusCode)
	}
	var ws WorkspaceState
	if err := json.NewDecoder(resp.Body).Decode(&ws); err != nil {
		return WorkspaceState{}, err
	}
	if c.cache != nil {
		_, _ = c.cache.Sync(ctx, ws)
	}
	return ws, nil
}
