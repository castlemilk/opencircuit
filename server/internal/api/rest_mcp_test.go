package api

import (
	"bytes"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"testing"
)

func TestOpenAPIAndImpedanceAndHTTPMCP(t *testing.T) {
	gw := NewGatewayAPI(nil)
	mux := http.NewServeMux()
	gw.RegisterRoutes(mux)

	// 1. OpenAPI 3.1 spec
	rec := httptest.NewRecorder()
	mux.ServeHTTP(rec, httptest.NewRequest(http.MethodGet, "/openapi.json", nil))
	if rec.Code != http.StatusOK {
		t.Fatalf("expected 200 on /openapi.json, got %d", rec.Code)
	}
	var spec map[string]any
	if err := json.Unmarshal(rec.Body.Bytes(), &spec); err != nil {
		t.Fatalf("invalid openapi json: %v", err)
	}
	if spec["openapi"] != "3.1.0" {
		t.Fatalf("expected openapi 3.1.0, got %v", spec["openapi"])
	}

	// 2. REST IPC-2141 Impedance Calculator
	impBody := []byte(`{"topology":"microstrip","width_mm":0.35,"spacing_mm":0.20,"dielectric_h_mm":0.20,"copper_oz":1.0,"epsilon_r":4.2}`)
	recImp := httptest.NewRecorder()
	mux.ServeHTTP(recImp, httptest.NewRequest(http.MethodPost, "/api/v1/impedance", bytes.NewReader(impBody)))
	if recImp.Code != http.StatusOK {
		t.Fatalf("expected 200 on /api/v1/impedance, got %d", recImp.Code)
	}
	var impRes map[string]any
	_ = json.Unmarshal(recImp.Body.Bytes(), &impRes)
	if z0, ok := impRes["z0_ohms"].(float64); !ok || z0 < 35 || z0 > 75 {
		t.Fatalf("unexpected z0_ohms: %v", impRes)
	}

	// 3. Streamable HTTP MCP initialize + tools/list + tools/call
	initPayload := []byte(`{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}`)
	recInit := httptest.NewRecorder()
	mux.ServeHTTP(recInit, httptest.NewRequest(http.MethodPost, "/mcp", bytes.NewReader(initPayload)))
	if recInit.Code != http.StatusOK {
		t.Fatalf("expected 200 on POST /mcp initialize, got %d", recInit.Code)
	}

	callPayload := []byte(`{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"calculate_trace_impedance","arguments":{"topology":"stripline","width_mm":0.2,"dielectric_h_mm":0.2}}}`)
	recCall := httptest.NewRecorder()
	mux.ServeHTTP(recCall, httptest.NewRequest(http.MethodPost, "/mcp", bytes.NewReader(callPayload)))
	if recCall.Code != http.StatusOK {
		t.Fatalf("expected 200 on POST /mcp tools/call, got %d", recCall.Code)
	}
	var rpcResp map[string]any
	_ = json.Unmarshal(recCall.Body.Bytes(), &rpcResp)
	result := rpcResp["result"].(map[string]any)
	if result["isError"] != false {
		t.Fatalf("expected isError=false, got %v", result)
	}
	sc := result["structuredContent"].(map[string]any)
	if sc["topology"] != "stripline" {
		t.Fatalf("expected stripline topology, got %v", sc)
	}

	// 4. REST convenience route POST /api/v1/mcp/tools/{tool}
	recTool := httptest.NewRecorder()
	mux.ServeHTTP(recTool, httptest.NewRequest(http.MethodPost, "/api/v1/mcp/tools/calculate_trace_impedance", bytes.NewReader([]byte(`{"width_mm":0.35}`))))
	if recTool.Code != http.StatusOK {
		t.Fatalf("expected 200 on /api/v1/mcp/tools/calculate_trace_impedance, got %d", recTool.Code)
	}

	// 5. REST Hardware ECO Diff POST /api/v1/diff (JSON + Markdown) when release engine binary is present
	if discoverEngineBinary() != "" {
		recDiff := httptest.NewRecorder()
		mux.ServeHTTP(recDiff, httptest.NewRequest(http.MethodPost, "/api/v1/diff", bytes.NewReader([]byte(`{"base_preset":"mosfet_led_driver","head_preset":"mixed_signal_pvt_dft"}`))))
		if recDiff.Code != http.StatusOK {
			t.Fatalf("expected 200 on POST /api/v1/diff, got %d: %s", recDiff.Code, recDiff.Body.String())
		}
		var diffRes map[string]any
		if err := json.Unmarshal(recDiff.Body.Bytes(), &diffRes); err != nil {
			t.Fatalf("invalid diff json: %v", err)
		}
		if diffRes["impact_class"] != "ELECTRICAL_CHANGE" {
			t.Fatalf("expected ELECTRICAL_CHANGE impact_class, got %v", diffRes["impact_class"])
		}
	}
}

func TestMCPMutatingToolBroadcastsToCollabHub(t *testing.T) {
	hub := NewCollabHub()
	gw := NewGatewayAPI(nil)
	gw.AttachCollabHub(hub)

	sampleYAML := "opencircuit: v1\nname: Live Sync Bench\ncomponents:\n  R1:\n    type: resistor\n    value: 1k\n"
	gw.broadcastMCPSync(t.Context(), "compile_yaml_circuit", map[string]any{"yaml_source": sampleYAML}, "mcp-agent")
	got := hub.LastYAML("studio-live")
	if got == "" {
		t.Fatalf("expected CollabHub studio-live room to cache synced YAML after mutating MCP call")
	}

	// Non-mutating tools must not overwrite the cached room YAML
	hub2 := NewCollabHub()
	gw.AttachCollabHub(hub2)
	gw.broadcastMCPSync(t.Context(), "calculate_trace_impedance", map[string]any{"width_mm": 0.35}, "mcp-agent")
	if hub2.LastYAML("studio-live") != "" {
		t.Fatalf("expected read-only MCP tool not to broadcast studio-live sync")
	}
}
