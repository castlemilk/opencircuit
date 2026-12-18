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
	dataDir := flag.String("data-dir", envOr("OPENCIRCUIT_DATA_DIR", ".opencircuit/workspace"), "Directory for persisted Studio workspace projects")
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

	projectStore, err := api.NewProjectStore(*dataDir)
	if err != nil {
		log.Printf("warning: failed to initialize disk project store (%v); project persistence API disabled", err)
	} else {
		projectStore.RegisterRoutes(mux)
		log.Printf("OpenCircuit Studio workspace persistence mounted at %s (/api/v1/projects)", projectStore.Dir())
	}

	gatewayAPI := api.NewGatewayAPI(bridge)
	gatewayAPI.AttachCollabHub(collabHub)
	gatewayAPI.RegisterRoutes(mux)

	mux.HandleFunc("/healthz", func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		_ = json.NewEncoder(w).Encode(map[string]any{
			"status":     "ok",
			"service":    "opencircuit-connect-gateway",
			"engine_url": *engineURL,
			"projects":   "/api/v1/projects",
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
		w.Header().Set("Access-Control-Allow-Headers", "Content-Type, Accept, Connect-Protocol-Version, Connect-Timeout-Ms, Grpc-Timeout, X-Grpc-Web, X-User-Agent, Mcp-Session-Id, X-OpenCircuit-Source")
		w.Header().Set("Access-Control-Expose-Headers", "Grpc-Status, Grpc-Message, Grpc-Status-Details-Bin, Mcp-Session-Id")
		if r.Method == http.MethodOptions {
			w.WriteHeader(http.StatusNoContent)
			return
		}
		next.ServeHTTP(w, r)
	})
}
