package main

import (
	"context"
	"encoding/json"
	"errors"
	"flag"
	"fmt"
	"log"
	"net/http"
	"os"
	"os/signal"
	"runtime/debug"
	"syscall"
	"time"

	"github.com/opencircuit/opencircuit/server/gen/opencircuit/v1/opencircuitv1connect"
	"github.com/opencircuit/opencircuit/server/internal/api"
	"golang.org/x/net/http2"
	"golang.org/x/net/http2/h2c"
)

var serverVersion = "0.10.0"

func main() {
	showVersion := flag.Bool("version", false, "Print opencircuit-server version and exit")
	listenAddr := flag.String("addr", envOr("OPENCIRCUIT_ADDR", "127.0.0.1:8080"), "Connect-Go HTTP/2 listen address")
	engineURL := flag.String("engine", envOr("OPENCIRCUIT_ENGINE_URL", "http://127.0.0.1:50051"), "Rust opencircuit-engine gRPC address")
	storageDriver := flag.String("storage-driver", envOr("OPENCIRCUIT_STORAGE_DRIVER", "sqlite"), "Project storage backend driver: sqlite | disk | cloud")
	dataDir := flag.String("data-dir", envOr("OPENCIRCUIT_DATA_DIR", ".opencircuit/workspace"), "Directory for SQLite/disk project persistence (or hybrid cache in cloud mode)")
	cloudURL := flag.String("cloud-url", envOr("OPENCIRCUIT_CLOUD_URL", ""), "Remote cloud storage sync endpoint base URL (for -storage-driver=cloud)")
	cloudToken := flag.String("cloud-token", envOr("OPENCIRCUIT_CLOUD_TOKEN", ""), "Optional Bearer token for cloud storage sync")
	cloudNamespace := flag.String("cloud-namespace", envOr("OPENCIRCUIT_CLOUD_NAMESPACE", ""), "Optional workspace / team namespace header for cloud storage")
	flag.Parse()
	if *showVersion {
		fmt.Printf("opencircuit-server %s\n", serverVersion)
		return
	}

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
			"version":    serverVersion,
			"engine_url": *engineURL,
			"projects":   "/api/v1/projects",
			"storage":    storageCaps,
			"mcp":        "/mcp",
			"openapi":    "/openapi.json",
			"docs":       "/docs",
			"timestamp":  time.Now().UTC().Format(time.RFC3339),
		})
	})

	handler := withRecover(withCORS(h2c.NewHandler(mux, &http2.Server{})))

	log.Printf("OpenCircuit Connect-Go API gateway listening on http://%s (bridging Rust engine at %s)", *listenAddr, *engineURL)
	srv := &http.Server{
		Addr:              *listenAddr,
		Handler:           handler,
		ReadHeaderTimeout: 10 * time.Second,
		IdleTimeout:       120 * time.Second,
	}

	stopCh := make(chan os.Signal, 1)
	signal.Notify(stopCh, os.Interrupt, syscall.SIGTERM)
	go func() {
		<-stopCh
		log.Printf("Shutting down OpenCircuit gateway cleanly...")
		ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
		defer cancel()
		_ = srv.Shutdown(ctx)
		_ = gatewayAPI.Close()
		if projectStore != nil {
			_ = projectStore.Close()
		}
	}()

	if err := srv.ListenAndServe(); err != nil && !errors.Is(err, http.ErrServerClosed) {
		log.Fatalf("server exited: %v", err)
	}
}

func withRecover(next http.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		defer func() {
			if rec := recover(); rec != nil {
				log.Printf("panic recovered on %s %s: %v\n%s", r.Method, r.URL.Path, rec, string(debug.Stack()))
				w.Header().Set("Content-Type", "application/json")
				w.WriteHeader(http.StatusInternalServerError)
				_ = json.NewEncoder(w).Encode(map[string]any{"ok": false, "error": "internal server error"})
			}
		}()
		next.ServeHTTP(w, r)
	})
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
