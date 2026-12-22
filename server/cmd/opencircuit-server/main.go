package main

import (
	"encoding/json"
	"flag"
	"log"
	"net/http"
	"os"
	"time"

	"github.com/opencircuit/opencircuit/server/gen/opencircuit/v1/opencircuitv1connect"
	"github.com/opencircuit/opencircuit/server/internal/api"
	"golang.org/x/net/http2"
	"golang.org/x/net/http2/h2c"
)

func main() {
	listenAddr := flag.String("addr", envOr("OPENCIRCUIT_ADDR", "127.0.0.1:8080"), "Connect-Go HTTP/2 listen address")
	engineURL := flag.String("engine", envOr("OPENCIRCUIT_ENGINE_URL", "http://127.0.0.1:50051"), "Rust opencircuit-engine gRPC address")
	storageDriver := flag.String("storage-driver", envOr("OPENCIRCUIT_STORAGE_DRIVER", "sqlite"), "Project storage backend driver: sqlite | disk | cloud")
	dataDir := flag.String("data-dir", envOr("OPENCIRCUIT_DATA_DIR", ".opencircuit/workspace"), "Directory for SQLite/disk project persistence (or hybrid cache in cloud mode)")
	cloudURL := flag.String("cloud-url", envOr("OPENCIRCUIT_CLOUD_URL", ""), "Remote cloud storage sync endpoint base URL (for -storage-driver=cloud)")
	cloudToken := flag.String("cloud-token", envOr("OPENCIRCUIT_CLOUD_TOKEN", ""), "Optional Bearer token for cloud storage sync")
	cloudNamespace := flag.String("cloud-namespace", envOr("OPENCIRCUIT_CLOUD_NAMESPACE", ""), "Optional workspace / team namespace header for cloud storage")
	flag.Parse()

	bridge := api.NewEngineBridge(*engineURL)

	mux := http.NewServeMux()
	cPath, cHandler := opencircuitv1connect.NewCircuitServiceHandler(bridge)
	sPath, sHandler := opencircuitv1connect.NewSimulationServiceHandler(bridge)
	rPath, rHandler := opencircuitv1connect.NewRenderServiceHandler(bridge)

	mux.Handle(cPath, cHandler)
	mux.Handle(sPath, sHandler)
	mux.Handle(rPath, rHandler)

	collabHub := api.NewCollabHub()
	collabHub.RegisterRoutes(mux)

	storageCfg := api.StorageConfig{
		Driver:         *storageDriver,
		DataDir:        *dataDir,
		CloudURL:       *cloudURL,
		CloudToken:     *cloudToken,
		CloudNamespace: *cloudNamespace,
	}
	projectStore, err := api.NewProjectStoreWithConfig(storageCfg)
	if err != nil {
		log.Printf("warning: failed to initialize %s project store (%v); falling back to local disk", *storageDriver, err)
		projectStore, err = api.NewProjectStore(*dataDir)
	}
	if err != nil {
		log.Printf("warning: failed to initialize disk project store (%v); project persistence API disabled", err)
	} else {
		projectStore.RegisterRoutes(mux)
		caps := projectStore.Capabilities()
		log.Printf("OpenCircuit Studio storage mounted [mode=%s provider=%s location=%s] (/api/v1/projects, /api/v1/storage/status)", caps.Mode, caps.Provider, caps.Location)
	}

	gatewayAPI := api.NewGatewayAPI(bridge)
	gatewayAPI.AttachCollabHub(collabHub)
	gatewayAPI.RegisterRoutes(mux)

	mux.HandleFunc("/healthz", func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		var storageCaps any
		if projectStore != nil {
			storageCaps = projectStore.Capabilities()
		}
		_ = json.NewEncoder(w).Encode(map[string]any{
			"status":     "ok",
			"service":    "opencircuit-connect-gateway",
			"engine_url": *engineURL,
			"projects":   "/api/v1/projects",
			"storage":    storageCaps,
			"mcp":        "/mcp",
			"openapi":    "/openapi.json",
			"docs":       "/docs",
			"timestamp":  time.Now().UTC().Format(time.RFC3339),
		})
	})

	handler := withCORS(h2c.NewHandler(mux, &http2.Server{}))

	log.Printf("OpenCircuit Connect-Go API gateway listening on http://%s (bridging Rust engine at %s)", *listenAddr, *engineURL)
	srv := &http.Server{
		Addr:              *listenAddr,
		Handler:           handler,
		ReadHeaderTimeout: 10 * time.Second,
	}
	if err := srv.ListenAndServe(); err != nil {
		log.Fatalf("server exited: %v", err)
	}
}

func envOr(key, fallback string) string {
	if v := os.Getenv(key); v != "" {
		return v
	}
	return fallback
}

func withCORS(next http.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Access-Control-Allow-Origin", "*")
		w.Header().Set("Access-Control-Allow-Methods", "GET, POST, PUT, DELETE, OPTIONS")
		w.Header().Set("Access-Control-Allow-Headers", "Content-Type, Accept, Authorization, Connect-Protocol-Version, Connect-Timeout-Ms, Grpc-Timeout, X-Grpc-Web, X-User-Agent, Mcp-Session-Id, X-OpenCircuit-Source, X-OpenCircuit-Namespace")
		w.Header().Set("Access-Control-Expose-Headers", "Grpc-Status, Grpc-Message, Grpc-Status-Details-Bin, Mcp-Session-Id")
		if r.Method == http.MethodOptions {
			w.WriteHeader(http.StatusNoContent)
			return
		}
		next.ServeHTTP(w, r)
	})
}
