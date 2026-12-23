package api

import (
	"bufio"
	"context"
	"crypto/sha256"
	"encoding/base64"
	"encoding/hex"
	"encoding/json"
	"fmt"
	"io"
	"math"
	"net/http"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"sync"

	"connectrpc.com/connect"
	v1 "github.com/opencircuit/opencircuit/server/gen/opencircuit/v1"
	"google.golang.org/protobuf/encoding/protojson"
)

// NativeMCPBridge lazily manages a persistent `opencircuit-engine mcp` stdio subprocess
// so Streamable HTTP MCP (POST /mcp) exposes 100% parity with all 18 native Rust EDA tools.
type NativeMCPBridge struct {
	mu     sync.Mutex
	bin    string
	cmd    *exec.Cmd
	stdin  io.WriteCloser
	stdout *bufio.Scanner
}

func discoverEngineBinary() string {
	if env := strings.TrimSpace(os.Getenv("OPENCIRCUIT_ENGINE_BIN")); env != "" {
		if _, err := os.Stat(env); err == nil {
			return env
		}
	}
	candidates := []string{
		"crates/target/release/opencircuit-engine",
		"crates/target/debug/opencircuit-engine",
		"../crates/target/release/opencircuit-engine",
		"../crates/target/debug/opencircuit-engine",
		"../../crates/target/release/opencircuit-engine",
		"../../crates/target/debug/opencircuit-engine",
		"../../../crates/target/release/opencircuit-engine",
		"../../../crates/target/debug/opencircuit-engine",
	}
	if exe, err := os.Executable(); err == nil {
		exeDir := filepath.Dir(exe)
		candidates = append(candidates,
			filepath.Join(exeDir, "opencircuit-engine"),
			filepath.Join(exeDir, "..", "..", "crates", "target", "release", "opencircuit-engine"),
		)
	}
	for _, p := range candidates {
		if st, err := os.Stat(p); err == nil && !st.IsDir() {
			return p
		}
	}
	if p, err := exec.LookPath("opencircuit-engine"); err == nil {
		return p
	}
	return ""
}

func (nb *NativeMCPBridge) ensureStarted() error {
	if nb.cmd != nil && nb.cmd.Process != nil && nb.cmd.ProcessState == nil {
		return nil
	}
	if nb.bin == "" {
		return fmt.Errorf("native opencircuit-engine binary not configured")
	}
	cmd := exec.Command(nb.bin, "mcp")
	inPipe, err := cmd.StdinPipe()
	if err != nil {
		return err
	}
	outPipe, err := cmd.StdoutPipe()
	if err != nil {
		return err
	}
	if err := cmd.Start(); err != nil {
		return err
	}
	sc := bufio.NewScanner(outPipe)
	sc.Buffer(make([]byte, 0, 128*1024), 16*1024*1024)
	nb.cmd = cmd
	nb.stdin = inPipe
	nb.stdout = sc
	return nil
}

func (nb *NativeMCPBridge) resetLocked() {
	if nb.stdin != nil {
		_ = nb.stdin.Close()
		nb.stdin = nil
	}
	if nb.cmd != nil {
		if nb.cmd.Process != nil {
			_ = nb.cmd.Process.Kill()
		}
		_ = nb.cmd.Wait()
		nb.cmd = nil
	}
	nb.stdout = nil
}

// Close terminates and reaps the managed `opencircuit-engine mcp` child process cleanly.
func (nb *NativeMCPBridge) Close() error {
	nb.mu.Lock()
	defer nb.mu.Unlock()
	nb.resetLocked()
	return nil
}

func (nb *NativeMCPBridge) ForwardRaw(rawJSON []byte) ([]byte, error) {
	nb.mu.Lock()
	defer nb.mu.Unlock()
	if err := nb.ensureStarted(); err != nil {
		return nil, err
	}
	line := strings.ReplaceAll(string(rawJSON), "\n", " ") + "\n"
	if _, err := nb.stdin.Write([]byte(line)); err != nil {
		nb.resetLocked()
		return nil, err
	}
	if !nb.stdout.Scan() {
		err := nb.stdout.Err()
		nb.resetLocked()
		if err == nil {
			err = io.EOF
		}
		return nil, err
	}
	cp := make([]byte, len(nb.stdout.Bytes()))
	copy(cp, nb.stdout.Bytes())
	return cp, nil
}

// GatewayAPI exposes clean REST JSON (/api/v1/*), OpenAPI 3.1 (/openapi.json),
// interactive API docs (/docs), and a Streamable HTTP MCP endpoint (POST /mcp)
// on top of the Connect-Go EngineBridge + optional NativeMCPBridge (all 20 Rust EDA tools)
// with live SSE CollabHub bidirectional broadcast into the 3D WebGPU Studio.
type GatewayAPI struct {
	bridge    *EngineBridge
	nativeMCP *NativeMCPBridge
	collab    *CollabHub
}

func NewGatewayAPI(bridge *EngineBridge) *GatewayAPI {
	var nb *NativeMCPBridge
	if bin := discoverEngineBinary(); bin != "" && os.Getenv("OPENCIRCUIT_DISABLE_NATIVE_MCP") != "1" {
		nb = &NativeMCPBridge{bin: bin}
	}
	return &GatewayAPI{bridge: bridge, nativeMCP: nb}
}

// Close releases managed native subprocesses cleanly on server shutdown.
func (g *GatewayAPI) Close() error {
	if g.nativeMCP != nil {
		return g.nativeMCP.Close()
	}
	return nil
}

// AttachCollabHub connects GatewayAPI to the live SSE CollabHub so mutating MCP tool calls
// immediately stream updated circuit YAML to connected 3D WebGPU Browser Studios.
func (g *GatewayAPI) AttachCollabHub(hub *CollabHub) {
	g.collab = hub
}

var mutatingMCPTools = map[string]bool{
	"load_preset":              true,
	"compile_yaml_circuit":     true,
	"build_and_verify_circuit": true,
	"add_or_move_component":    true,
	"add_noise_emitter":        true,
	"ingest_datasheet_to_spec": true,
	"optimize_layout_and_drc":  true,
	"auto_fix_drc":             true,
	"inject_component_fault":   true,
	"add_keepout_zone":         true,
	"add_mounting_holes":       true,
	"autoroute_board":          true,
}

func (g *GatewayAPI) broadcastMCPSync(ctx context.Context, toolName string, args map[string]any, sourceClient string) {
	if g.collab == nil || !mutatingMCPTools[toolName] {
		return
	}
	var yamlSrc string
	if g.nativeMCP != nil {
		expArgs := map[string]any{}
		if cid, ok := args["circuit_id"].(string); ok && cid != "" {
			expArgs["circuit_id"] = cid
		}
		reqBytes, _ := json.Marshal(map[string]any{
			"jsonrpc": "2.0",
			"id":      "live-sync-export",
			"method":  "tools/call",
			"params": map[string]any{
				"name":      "export_circuit_yaml",
				"arguments": expArgs,
			},
		})
		if respBytes, err := g.nativeMCP.ForwardRaw(reqBytes); err == nil {
			var parsed struct {
				Result struct {
					StructuredContent struct {
						Yaml string `json:"yaml"`
					} `json:"structuredContent"`
				} `json:"result"`
			}
			if json.Unmarshal(respBytes, &parsed) == nil && parsed.Result.StructuredContent.Yaml != "" {
				yamlSrc = parsed.Result.StructuredContent.Yaml
			}
		}
	}
	if yamlSrc == "" && (toolName == "compile_yaml_circuit" || toolName == "build_and_verify_circuit") {
		if ys, ok := args["yaml_source"].(string); ok {
			yamlSrc = ys
		}
	}
	if yamlSrc == "" && g.bridge != nil {
		if cid, ok := args["circuit_id"].(string); ok && cid != "" {
			if resp, err := g.bridge.ExportYaml(ctx, connect.NewRequest(&v1.ExportYamlRequest{CircuitId: cid})); err == nil {
				yamlSrc = resp.Msg.YamlSource
			}
		}
	}
	if yamlSrc == "" {
		return
	}
	clientID := sourceClient
	userName := "MCP Agent"
	if clientID == "" {
		clientID = "mcp-agent"
	} else if strings.HasPrefix(clientID, "studio-") {
		userName = "Browser Studio"
	}
	g.collab.Publish("studio-live", CollabEvent{
		ClientID:  clientID,
		UserName:  userName,
		EventType: "mcp_sync",
		ToolName:  toolName,
		YamlSrc:   yamlSrc,
	})
}

func (g *GatewayAPI) RegisterRoutes(mux *http.ServeMux) {
	mux.HandleFunc("/openapi.json", g.handleOpenAPI)
	mux.HandleFunc("/docs", g.handleDocs)
	mux.HandleFunc("/mcp", g.handleMCP)

	mux.HandleFunc("/api/v1/presets", g.handlePresets)
	mux.HandleFunc("/api/v1/presets/", g.handlePresetAction)
	mux.HandleFunc("/api/v1/circuits", g.handleCircuits)
	mux.HandleFunc("/api/v1/circuits/", g.handleCircuitByID)
	mux.HandleFunc("/api/v1/simulate", g.handleSimulate)
	mux.HandleFunc("/api/v1/render", g.handleRender)
	mux.HandleFunc("/api/v1/impedance", g.handleImpedance)
	mux.HandleFunc("/api/v1/diff", g.handleDiff)
	mux.HandleFunc("/api/v1/export", g.handleExport)
	mux.HandleFunc("/api/v1/mcp/tools/", g.handleRESTToolCall)
}

func writeJSON(w http.ResponseWriter, status int, v any) {
	w.Header().Set("Content-Type", "application/json")
	w.WriteHeader(status)
	_ = json.NewEncoder(w).Encode(v)
}

var protoMarshaler = protojson.MarshalOptions{
	EmitUnpopulated: false,
	UseProtoNames:   true,
}

func writeProtoMsg(w http.ResponseWriter, status int, b []byte, err error) {
	if err != nil {
		writeJSON(w, http.StatusInternalServerError, map[string]string{"error": err.Error()})
		return
	}
	w.Header().Set("Content-Type", "application/json")
	w.WriteHeader(status)
	_, _ = w.Write(b)
}

// --- REST JSON API (/api/v1/*) ---

func (g *GatewayAPI) handlePresets(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodGet {
		http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
		return
	}
	resp, err := g.bridge.ListPresets(r.Context(), connect.NewRequest(&v1.ListPresetsRequest{}))
	if err != nil {
		writeJSON(w, http.StatusBadGateway, map[string]string{"error": err.Error()})
		return
	}
	b, mErr := protoMarshaler.Marshal(resp.Msg)
	writeProtoMsg(w, http.StatusOK, b, mErr)
}

func (g *GatewayAPI) handlePresetAction(w http.ResponseWriter, r *http.Request) {
	path := strings.TrimPrefix(r.URL.Path, "/api/v1/presets/")
	parts := strings.Split(strings.Trim(path, "/"), "/")
	if len(parts) < 1 || parts[0] == "" {
		writeJSON(w, http.StatusBadRequest, map[string]string{"error": "missing preset id"})
		return
	}
	presetID := parts[0]
	if r.Method != http.MethodPost && r.Method != http.MethodGet {
		http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
		return
	}
	resp, err := g.bridge.LoadPreset(r.Context(), connect.NewRequest(&v1.LoadPresetRequest{PresetId: presetID}))
	if err != nil {
		writeJSON(w, http.StatusBadGateway, map[string]string{"error": err.Error()})
		return
	}
	b, mErr := protoMarshaler.Marshal(resp.Msg)
	writeProtoMsg(w, http.StatusOK, b, mErr)
}

func (g *GatewayAPI) handleCircuits(w http.ResponseWriter, r *http.Request) {
	switch r.Method {
	case http.MethodGet:
		resp, err := g.bridge.ListCircuits(r.Context(), connect.NewRequest(&v1.ListCircuitsRequest{}))
		if err != nil {
			writeJSON(w, http.StatusBadGateway, map[string]string{"error": err.Error()})
			return
		}
		b, mErr := protoMarshaler.Marshal(resp.Msg)
		writeProtoMsg(w, http.StatusOK, b, mErr)
	case http.MethodPost:
		var body struct {
			YamlSource string `json:"yaml_source"`
			Persist    bool   `json:"persist"`
		}
		if err := json.NewDecoder(r.Body).Decode(&body); err != nil {
			writeJSON(w, http.StatusBadRequest, map[string]string{"error": "invalid JSON body: " + err.Error()})
			return
		}
		resp, err := g.bridge.CompileYaml(r.Context(), connect.NewRequest(&v1.CompileYamlRequest{
			YamlSource: body.YamlSource,
			Persist:    body.Persist,
		}))
		if err != nil {
			writeJSON(w, http.StatusBadRequest, map[string]string{"error": err.Error()})
			return
		}
		b, mErr := protoMarshaler.Marshal(resp.Msg)
		writeProtoMsg(w, http.StatusOK, b, mErr)
	default:
		http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
	}
}

func (g *GatewayAPI) handleCircuitByID(w http.ResponseWriter, r *http.Request) {
	rest := strings.Trim(strings.TrimPrefix(r.URL.Path, "/api/v1/circuits/"), "/")
	parts := strings.Split(rest, "/")
	if len(parts) == 0 || parts[0] == "" {
		writeJSON(w, http.StatusBadRequest, map[string]string{"error": "missing circuit id"})
		return
	}
	if parts[0] == "compile" && r.Method == http.MethodPost {
		g.handleCircuits(w, r)
		return
	}
	cid := parts[0]
	sub := ""
	if len(parts) > 1 {
		sub = parts[1]
	}

	switch sub {
	case "yaml":
		resp, err := g.bridge.ExportYaml(r.Context(), connect.NewRequest(&v1.ExportYamlRequest{CircuitId: cid}))
		if err != nil {
			writeJSON(w, http.StatusNotFound, map[string]string{"error": err.Error()})
			return
		}
		if strings.Contains(r.Header.Get("Accept"), "text/yaml") {
			w.Header().Set("Content-Type", "text/yaml; charset=utf-8")
			w.WriteHeader(http.StatusOK)
			_, _ = w.Write([]byte(resp.Msg.YamlSource))
			return
		}
		writeJSON(w, http.StatusOK, map[string]string{"circuit_id": cid, "yaml_source": resp.Msg.YamlSource})
	case "autoroute":
		resp, err := g.bridge.AutoRouteBoard(r.Context(), connect.NewRequest(&v1.AutoRouteBoardRequest{CircuitId: cid}))
		if err != nil {
			writeJSON(w, http.StatusBadGateway, map[string]string{"error": err.Error()})
			return
		}
		b, mErr := protoMarshaler.Marshal(resp.Msg)
		writeProtoMsg(w, http.StatusOK, b, mErr)
	default:
		if r.Method == http.MethodDelete {
			resp, err := g.bridge.DeleteCircuit(r.Context(), connect.NewRequest(&v1.DeleteCircuitRequest{CircuitId: cid}))
			if err != nil {
				writeJSON(w, http.StatusBadGateway, map[string]string{"error": err.Error()})
				return
			}
			writeJSON(w, http.StatusOK, map[string]any{"deleted": resp.Msg.Deleted, "circuit_id": cid})
			return
		}
		resp, err := g.bridge.GetCircuit(r.Context(), connect.NewRequest(&v1.GetCircuitRequest{CircuitId: cid}))
		if err != nil {
			writeJSON(w, http.StatusNotFound, map[string]string{"error": err.Error()})
			return
		}
		b, mErr := protoMarshaler.Marshal(resp.Msg)
		writeProtoMsg(w, http.StatusOK, b, mErr)
	}
}

func (g *GatewayAPI) handleSimulate(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
		return
	}
	var body struct {
		CircuitID string  `json:"circuit_id"`
		Mode      string  `json:"mode"` // "dc" | "transient" | "ac"
		DurationS float64 `json:"duration_s"`
		StepS     float64 `json:"step_s"`
	}
	if err := json.NewDecoder(r.Body).Decode(&body); err != nil {
		writeJSON(w, http.StatusBadRequest, map[string]string{"error": err.Error()})
		return
	}
	mode := v1.AnalysisMode_ANALYSIS_MODE_TRANSIENT
	switch strings.ToLower(body.Mode) {
	case "dc", "operating_point":
		mode = v1.AnalysisMode_ANALYSIS_MODE_DC_OPERATING_POINT
	case "ac", "bode":
		mode = v1.AnalysisMode_ANALYSIS_MODE_AC_SWEEP
	}
	if math.IsNaN(body.DurationS) || math.IsInf(body.DurationS, 0) || body.DurationS <= 0 {
		body.DurationS = 0.2
	} else if body.DurationS > 30.0 {
		body.DurationS = 30.0
	}
	if math.IsNaN(body.StepS) || math.IsInf(body.StepS, 0) || body.StepS <= 0 {
		body.StepS = 0.004
	} else if body.StepS < 1e-6 {
		body.StepS = 1e-6
	} else if body.StepS > 0.1 {
		body.StepS = 0.1
	}
	resp, err := g.bridge.RunSimulation(r.Context(), connect.NewRequest(&v1.RunSimulationRequest{
		CircuitId: body.CircuitID,
		Config: &v1.SimulationConfig{
			Mode:              mode,
			DurationS:         body.DurationS,
			TimeStepS:         body.StepS,
			AmbientTempC:      25.0,
			IncludeParasitics: true,
			IncludeThermal:    true,
		},
	}))
	if err != nil {
		writeJSON(w, http.StatusBadGateway, map[string]string{"error": err.Error()})
		return
	}
	b, mErr := protoMarshaler.Marshal(resp.Msg)
	writeProtoMsg(w, http.StatusOK, b, mErr)
}

func (g *GatewayAPI) handleRender(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
		return
	}
	var body struct {
		CircuitID string `json:"circuit_id"`
		Mode      string `json:"mode"`
		Width     uint32 `json:"width"`
		Height    uint32 `json:"height"`
	}
	if err := json.NewDecoder(r.Body).Decode(&body); err != nil {
		writeJSON(w, http.StatusBadRequest, map[string]string{"error": err.Error()})
		return
	}
	if body.Width == 0 {
		body.Width = 1280
	} else if body.Width < 64 {
		body.Width = 64
	} else if body.Width > 3840 {
		body.Width = 3840
	}
	if body.Height == 0 {
		body.Height = 720
	} else if body.Height < 64 {
		body.Height = 64
	} else if body.Height > 2160 {
		body.Height = 2160
	}
	rmode := v1.RenderMode_RENDER_MODE_STUDIO_PBR
	switch strings.ToLower(body.Mode) {
	case "thermal":
		rmode = v1.RenderMode_RENDER_MODE_THERMAL_VISION
	case "xray":
		rmode = v1.RenderMode_RENDER_MODE_XRAY_COPPER
	case "blueprint":
		rmode = v1.RenderMode_RENDER_MODE_TECHNICAL_BLUEPRINT
	}
	resp, err := g.bridge.RenderSnapshot(r.Context(), connect.NewRequest(&v1.RenderSnapshotRequest{
		CircuitId: body.CircuitID,
		Settings: &v1.RenderSettings{
			Mode:     rmode,
			WidthPx:  body.Width,
			HeightPx: body.Height,
		},
	}))
	if err != nil {
		writeJSON(w, http.StatusBadGateway, map[string]string{"error": err.Error()})
		return
	}
	writeJSON(w, http.StatusOK, map[string]any{
		"circuit_id": body.CircuitID,
		"width":      resp.Msg.WidthPx,
		"height":     resp.Msg.HeightPx,
		"png_base64": base64.StdEncoding.EncodeToString(resp.Msg.PngBytes),
	})
}

// --- Altium-grade IPC-2141 / IPC-2221 Controlled Impedance Endpoint ---

type impedanceInput struct {
	Topology      string  `json:"topology"` // "microstrip" | "stripline"
	WidthMM       float64 `json:"width_mm"`
	SpacingMM     float64 `json:"spacing_mm"`
	DielectricHMM float64 `json:"dielectric_h_mm"`
	CopperOz      float64 `json:"copper_oz"`
	EpsilonR      float64 `json:"epsilon_r"`
}

func computeIPC2141(in impedanceInput) map[string]any {
	w := math.Max(0.05, math.Min(10.0, in.WidthMM))
	if in.WidthMM == 0 {
		w = 0.35
	}
	s := math.Max(0.05, math.Min(10.0, in.SpacingMM))
	if in.SpacingMM == 0 {
		s = 0.20
	}
	h := math.Max(0.04, math.Min(5.0, in.DielectricHMM))
	if in.DielectricHMM == 0 {
		h = 0.20
	}
	oz := math.Max(0.25, math.Min(6.0, in.CopperOz))
	if in.CopperOz == 0 {
		oz = 1.0
	}
	t := oz * 0.035
	er := math.Max(1.2, math.Min(12.0, in.EpsilonR))
	if in.EpsilonR == 0 {
		er = 4.2
	}
	isStripline := strings.EqualFold(in.Topology, "stripline")

	var z0, eEff float64
	if isStripline {
		b := math.Max(0.1, 2.0*h+t)
		denom := math.Max(1e-4, 0.67*math.Pi*(0.8*w+t))
		z0 = (60.0 / math.Sqrt(er)) * math.Log(math.Max(1.05, 4.0*b/denom))
		eEff = er
	} else {
		eEff = 0.5*(er+1.0) + 0.5*(er-1.0)/math.Sqrt(1.0+12.0*h/w)
		denom := math.Max(1e-4, 0.8*w+t)
		z0 = (87.0 / math.Sqrt(er+1.41)) * math.Log(math.Max(1.05, 5.98*h/denom))
	}
	z0 = math.Max(12.0, math.Min(180.0, z0))
	coupling := 0.48 * math.Exp(-0.96*math.Max(0.05, s/h))
	if isStripline {
		coupling = 0.347 * math.Exp(-2.9*math.Max(0.05, s/(2.0*h)))
	}
	zDiff := math.Max(20.0, math.Min(260.0, 2.0*z0*(1.0-coupling)))
	delay := math.Sqrt(eEff) / 0.299792458

	// IPC-2221 external/internal ampacity for 10C rise
	areaMil2 := (w / 0.0254) * (t / 0.0254)
	k := 0.048
	if isStripline {
		k = 0.024
	}
	amp10 := k * math.Pow(10.0, 0.44) * math.Pow(math.Max(0.1, areaMil2), 0.725)

	topo := "microstrip"
	if isStripline {
		topo = "stripline"
	}
	return map[string]any{
		"topology":             topo,
		"width_mm":             w,
		"spacing_mm":           s,
		"dielectric_h_mm":      h,
		"copper_t_mm":          t,
		"epsilon_r":            er,
		"z0_ohms":              math.Round(z0*10) / 10,
		"z_diff_ohms":          math.Round(zDiff*10) / 10,
		"epsilon_eff":          math.Round(eEff*100) / 100,
		"prop_delay_ps_per_mm": math.Round(delay*100) / 100,
		"ampacity_10c_a":       math.Round(amp10*100) / 100,
	}
}

func (g *GatewayAPI) handleImpedance(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost && r.Method != http.MethodGet {
		http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
		return
	}
	var inp impedanceInput
	if r.Method == http.MethodPost {
		_ = json.NewDecoder(r.Body).Decode(&inp)
	}
	writeJSON(w, http.StatusOK, computeIPC2141(inp))
}

// --- Streamable HTTP MCP Endpoint (POST /mcp) ---

type mcpRequest struct {
	JSONRPC string          `json:"jsonrpc"`
	ID      any             `json:"id"`
	Method  string          `json:"method"`
	Params  json.RawMessage `json:"params"`
}

func (g *GatewayAPI) handleMCP(w http.ResponseWriter, r *http.Request) {
	if r.Method == http.MethodGet {
		writeJSON(w, http.StatusOK, map[string]any{
			"name":               "opencircuit-http-mcp",
			"protocolVersion":    "2025-03-26",
			"transport":          "streamable-http",
			"native_rust_bridge": g.nativeMCP != nil,
			"live_sync_sse":      "/collab/stream?room=studio-live",
			"stdio_alternative":  "opencircuit-engine mcp",
			"openapi":            "/openapi.json",
		})
		return
	}
	if r.Method != http.MethodPost {
		http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
		return
	}

	rawBody, err := io.ReadAll(io.LimitReader(r.Body, 4<<20))
	if err != nil {
		writeJSON(w, http.StatusBadRequest, map[string]any{
			"jsonrpc": "2.0",
			"id":      nil,
			"error":   map[string]any{"code": -32700, "message": "Read error: " + err.Error()},
		})
		return
	}

	var req mcpRequest
	if err := json.Unmarshal(rawBody, &req); err != nil {
		writeJSON(w, http.StatusBadRequest, map[string]any{
			"jsonrpc": "2.0",
			"id":      nil,
			"error":   map[string]any{"code": -32700, "message": "Parse error: " + err.Error()},
		})
		return
	}

	if req.ID == nil || strings.HasPrefix(req.Method, "notifications/") {
		w.WriteHeader(http.StatusAccepted)
		return
	}

	sourceClient := strings.TrimSpace(r.Header.Get("X-OpenCircuit-Source"))

	// Prefer native 20-tool Rust MCP bridge when local opencircuit-engine binary is present
	if g.nativeMCP != nil {
		if respBytes, bErr := g.nativeMCP.ForwardRaw(rawBody); bErr == nil {
			if req.Method == "tools/call" && !strings.Contains(string(respBytes), `"isError":true`) {
				var p struct {
					Name      string         `json:"name"`
					Arguments map[string]any `json:"arguments"`
				}
				if json.Unmarshal(req.Params, &p) == nil {
					g.broadcastMCPSync(r.Context(), p.Name, p.Arguments, sourceClient)
				}
			}
			w.Header().Set("Content-Type", "application/json")
			w.WriteHeader(http.StatusOK)
			_, _ = w.Write(respBytes)
			return
		}
	}

	res, rpcErr := g.dispatchMCP(r.Context(), req.Method, req.Params)
	if rpcErr != nil {
		writeJSON(w, http.StatusOK, map[string]any{
			"jsonrpc": "2.0",
			"id":      req.ID,
			"error":   rpcErr,
		})
		return
	}
	if req.Method == "tools/call" {
		if rm, ok := res.(map[string]any); ok && rm["isError"] == false {
			var p struct {
				Name      string         `json:"name"`
				Arguments map[string]any `json:"arguments"`
			}
			if json.Unmarshal(req.Params, &p) == nil {
				g.broadcastMCPSync(r.Context(), p.Name, p.Arguments, sourceClient)
			}
		}
	}
	writeJSON(w, http.StatusOK, map[string]any{
		"jsonrpc": "2.0",
		"id":      req.ID,
		"result":  res,
	})
}

// handleRESTToolCall lets plain REST clients invoke any MCP tool via POST /api/v1/mcp/tools/{tool_name}
func (g *GatewayAPI) handleRESTToolCall(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
		return
	}
	toolName := strings.Trim(strings.TrimPrefix(r.URL.Path, "/api/v1/mcp/tools/"), "/")
	if toolName == "" {
		writeJSON(w, http.StatusBadRequest, map[string]string{"error": "missing tool name"})
		return
	}
	var args map[string]any
	_ = json.NewDecoder(r.Body).Decode(&args)
	if args == nil {
		args = map[string]any{}
	}
	sourceClient := strings.TrimSpace(r.Header.Get("X-OpenCircuit-Source"))
	rpcReq, _ := json.Marshal(map[string]any{
		"jsonrpc": "2.0",
		"id":      1,
		"method":  "tools/call",
		"params": map[string]any{
			"name":      toolName,
			"arguments": args,
		},
	})
	if g.nativeMCP != nil {
		if respBytes, err := g.nativeMCP.ForwardRaw(rpcReq); err == nil {
			if !strings.Contains(string(respBytes), `"isError":true`) {
				g.broadcastMCPSync(r.Context(), toolName, args, sourceClient)
			}
			w.Header().Set("Content-Type", "application/json")
			w.WriteHeader(http.StatusOK)
			_, _ = w.Write(respBytes)
			return
		}
	}
	out, err := g.execMCPTool(r.Context(), toolName, args)
	if err != nil {
		writeJSON(w, http.StatusBadRequest, map[string]string{"error": err.Error()})
		return
	}
	g.broadcastMCPSync(r.Context(), toolName, args, sourceClient)
	writeJSON(w, http.StatusOK, map[string]any{"tool": toolName, "result": out})
}

func (g *GatewayAPI) dispatchMCP(ctx context.Context, method string, rawParams json.RawMessage) (any, map[string]any) {
	switch method {
	case "initialize":
		return map[string]any{
			"protocolVersion": "2025-03-26",
			"capabilities": map[string]any{
				"tools":     map[string]any{"listChanged": false},
				"resources": map[string]any{"listChanged": false},
				"prompts":   map[string]any{"listChanged": false},
			},
			"serverInfo": map[string]any{
				"name":    "opencircuit-http-mcp",
				"version": "0.1.0",
			},
		}, nil
	case "ping":
		return map[string]any{}, nil
	case "tools/list":
		return map[string]any{"tools": httpMCPTools()}, nil
	case "resources/list":
		return map[string]any{
			"resources": []map[string]any{
				{
					"uri":         "opencircuit://gateway/openapi",
					"name":        "OpenCircuit OpenAPI 3.1 Specification",
					"description": "Full REST, Connect-RPC, Collaboration & MCP API schema.",
					"mimeType":    "application/json",
				},
			},
		}, nil
	case "resources/read":
		var p struct {
			URI string `json:"uri"`
		}
		_ = json.Unmarshal(rawParams, &p)
		if p.URI == "opencircuit://gateway/openapi" {
			b, _ := json.MarshalIndent(buildOpenAPISpec(), "", "  ")
			return map[string]any{
				"contents": []map[string]any{{
					"uri":      p.URI,
					"mimeType": "application/json",
					"text":     string(b),
				}},
			}, nil
		}
		return nil, map[string]any{"code": -32002, "message": "Resource not found: " + p.URI}
	case "prompts/list":
		return map[string]any{
			"prompts": []map[string]any{
				{
					"name":        "simulate-and-review",
					"description": "Load a preset, simulate transient electrical & thermal telemetry, and report hotspots.",
				},
				{
					"name":        "impedance-stackup-check",
					"description": "Compute IPC-2141 single-ended & differential microstrip/stripline impedance.",
				},
			},
		}, nil
	case "tools/call":
		var p struct {
			Name      string         `json:"name"`
			Arguments map[string]any `json:"arguments"`
		}
		if err := json.Unmarshal(rawParams, &p); err != nil {
			return nil, map[string]any{"code": -32602, "message": "Invalid params: " + err.Error()}
		}
		out, err := g.execMCPTool(ctx, p.Name, p.Arguments)
		if err != nil {
			return map[string]any{
				"content": []map[string]any{{"type": "text", "text": err.Error()}},
				"isError": true,
			}, nil
		}
		pretty, _ := json.MarshalIndent(out, "", "  ")
		return map[string]any{
			"content":           []map[string]any{{"type": "text", "text": string(pretty)}},
			"structuredContent": out,
			"isError":           false,
		}, nil
	default:
		return nil, map[string]any{"code": -32601, "message": "Method not found: " + method}
	}
}

func (g *GatewayAPI) execMCPTool(ctx context.Context, name string, args map[string]any) (any, error) {
	strArg := func(k string) string {
		if v, ok := args[k].(string); ok {
			return v
		}
		return ""
	}
	numArg := func(k string, def float64) float64 {
		if v, ok := args[k].(float64); ok {
			return v
		}
		return def
	}

	switch name {
	case "calculate_trace_impedance":
		return computeIPC2141(impedanceInput{
			Topology:      strArg("topology"),
			WidthMM:       numArg("width_mm", 0.35),
			SpacingMM:     numArg("spacing_mm", 0.20),
			DielectricHMM: numArg("dielectric_h_mm", 0.20),
			CopperOz:      numArg("copper_oz", 1.0),
			EpsilonR:      numArg("epsilon_r", 4.2),
		}), nil
	case "list_presets":
		if g.bridge == nil {
			return nil, fmt.Errorf("engine bridge unavailable")
		}
		resp, err := g.bridge.ListPresets(ctx, connect.NewRequest(&v1.ListPresetsRequest{}))
		if err != nil {
			return nil, err
		}
		b, _ := protoMarshaler.Marshal(resp.Msg)
		var out any
		_ = json.Unmarshal(b, &out)
		return out, nil
	case "load_preset":
		if g.bridge == nil {
			return nil, fmt.Errorf("engine bridge unavailable")
		}
		resp, err := g.bridge.LoadPreset(ctx, connect.NewRequest(&v1.LoadPresetRequest{PresetId: strArg("preset_id")}))
		if err != nil {
			return nil, err
		}
		b, _ := protoMarshaler.Marshal(resp.Msg)
		var out any
		_ = json.Unmarshal(b, &out)
		return out, nil
	case "list_circuits":
		if g.bridge == nil {
			return nil, fmt.Errorf("engine bridge unavailable")
		}
		resp, err := g.bridge.ListCircuits(ctx, connect.NewRequest(&v1.ListCircuitsRequest{}))
		if err != nil {
			return nil, err
		}
		b, _ := protoMarshaler.Marshal(resp.Msg)
		var out any
		_ = json.Unmarshal(b, &out)
		return out, nil
	case "compile_yaml_circuit":
		if g.bridge == nil {
			return nil, fmt.Errorf("engine bridge unavailable")
		}
		resp, err := g.bridge.CompileYaml(ctx, connect.NewRequest(&v1.CompileYamlRequest{
			YamlSource: strArg("yaml_source"),
			Persist:    true,
		}))
		if err != nil {
			return nil, err
		}
		b, _ := protoMarshaler.Marshal(resp.Msg)
		var out any
		_ = json.Unmarshal(b, &out)
		return out, nil
	case "export_circuit_yaml":
		if g.bridge == nil {
			return nil, fmt.Errorf("engine bridge unavailable")
		}
		resp, err := g.bridge.ExportYaml(ctx, connect.NewRequest(&v1.ExportYamlRequest{CircuitId: strArg("circuit_id")}))
		if err != nil {
			return nil, err
		}
		return map[string]string{"circuit_id": strArg("circuit_id"), "yaml_source": resp.Msg.YamlSource}, nil
	case "autoroute_board":
		if g.bridge == nil {
			return nil, fmt.Errorf("engine bridge unavailable")
		}
		resp, err := g.bridge.AutoRouteBoard(ctx, connect.NewRequest(&v1.AutoRouteBoardRequest{CircuitId: strArg("circuit_id")}))
		if err != nil {
			return nil, err
		}
		b, _ := protoMarshaler.Marshal(resp.Msg)
		var out any
		_ = json.Unmarshal(b, &out)
		return out, nil
	case "run_simulation":
		if g.bridge == nil {
			return nil, fmt.Errorf("engine bridge unavailable")
		}
		resp, err := g.bridge.RunSimulation(ctx, connect.NewRequest(&v1.RunSimulationRequest{
			CircuitId: strArg("circuit_id"),
			Config: &v1.SimulationConfig{
				Mode:              v1.AnalysisMode_ANALYSIS_MODE_TRANSIENT,
				DurationS:         numArg("duration_s", 0.2),
				TimeStepS:         numArg("step_s", 0.004),
				AmbientTempC:      25.0,
				IncludeParasitics: true,
				IncludeThermal:    true,
			},
		}))
		if err != nil {
			return nil, err
		}
		b, _ := protoMarshaler.Marshal(resp.Msg)
		var out any
		_ = json.Unmarshal(b, &out)
		return out, nil
	default:
		return nil, fmt.Errorf("unknown tool '%s' (hint: run 'opencircuit-engine mcp' stdio server for all 15 native Rust EDA tools)", name)
	}
}

func httpMCPTools() []map[string]any {
	return []map[string]any{
		{"name": "list_presets", "description": "List all built-in OpenCircuit hardware presets.", "inputSchema": map[string]any{"type": "object", "properties": map[string]any{}}},
		{"name": "load_preset", "description": "Load a preset circuit onto the live Rust engine.", "inputSchema": map[string]any{"type": "object", "properties": map[string]any{"preset_id": map[string]any{"type": "string"}}, "required": []string{"preset_id"}}},
		{"name": "list_circuits", "description": "List active circuits stored on the Rust engine.", "inputSchema": map[string]any{"type": "object", "properties": map[string]any{}}},
		{"name": "compile_yaml_circuit", "description": "Compile and persist a declarative OpenCircuit YAML circuit.", "inputSchema": map[string]any{"type": "object", "properties": map[string]any{"yaml_source": map[string]any{"type": "string"}}, "required": []string{"yaml_source"}}},
		{"name": "export_circuit_yaml", "description": "Export a circuit to declarative OpenCircuit YAML.", "inputSchema": map[string]any{"type": "object", "properties": map[string]any{"circuit_id": map[string]any{"type": "string"}}, "required": []string{"circuit_id"}}},
		{"name": "autoroute_board", "description": "Autoroute copper PCB traces for a circuit.", "inputSchema": map[string]any{"type": "object", "properties": map[string]any{"circuit_id": map[string]any{"type": "string"}}, "required": []string{"circuit_id"}}},
		{"name": "run_simulation", "description": "Run MNA transient/DC/AC simulation on the Rust core engine.", "inputSchema": map[string]any{"type": "object", "properties": map[string]any{"circuit_id": map[string]any{"type": "string"}, "duration_s": map[string]any{"type": "number"}, "step_s": map[string]any{"type": "number"}}, "required": []string{"circuit_id"}}},
		{"name": "calculate_trace_impedance", "description": "Calculate IPC-2141 Microstrip/Stripline Z0, Zdiff, propagation delay & IPC-2221 ampacity.", "inputSchema": map[string]any{"type": "object", "properties": map[string]any{"topology": map[string]any{"type": "string"}, "width_mm": map[string]any{"type": "number"}, "spacing_mm": map[string]any{"type": "number"}, "dielectric_h_mm": map[string]any{"type": "number"}, "copper_oz": map[string]any{"type": "number"}, "epsilon_r": map[string]any{"type": "number"}}}},
	}
}

// --- OpenAPI 3.1.0 Specification & Interactive Docs ---

func buildOpenAPISpec() map[string]any {
	return map[string]any{
		"openapi": "3.1.0",
		"info": map[string]any{
			"title":       "OpenCircuit EDA API & MCP Gateway",
			"version":     "0.1.0",
			"description": "Connect-RPC (gRPC / gRPC-Web / Connect JSON), REST /api/v1/*, Real-Time Collab SSE, and Streamable HTTP MCP (POST /mcp) gateway bridging the Rust OpenCircuit Core Engine.",
		},
		"servers": []map[string]any{
			{"url": "http://127.0.0.1:8080", "description": "Local Connect-Go Gateway"},
		},
		"paths": map[string]any{
			"/healthz":                map[string]any{"get": map[string]any{"summary": "Gateway health check"}},
			"/mcp":                    map[string]any{"get": map[string]any{"summary": "MCP server metadata"}, "post": map[string]any{"summary": "Streamable HTTP MCP JSON-RPC 2.0 endpoint"}},
			"/api/v1/presets":         map[string]any{"get": map[string]any{"summary": "List built-in circuit presets"}},
			"/api/v1/presets/{id}/load": map[string]any{"post": map[string]any{"summary": "Load a built-in preset into workspace"}},
			"/api/v1/circuits":        map[string]any{"get": map[string]any{"summary": "List active circuits"}, "post": map[string]any{"summary": "Compile YAML circuit"}},
			"/api/v1/circuits/{id}":   map[string]any{"get": map[string]any{"summary": "Get circuit JSON"}, "delete": map[string]any{"summary": "Delete circuit"}},
			"/api/v1/circuits/{id}/yaml": map[string]any{"get": map[string]any{"summary": "Export circuit YAML"}},
			"/api/v1/circuits/{id}/autoroute": map[string]any{"post": map[string]any{"summary": "Autoroute PCB copper traces"}},
			"/api/v1/simulate":        map[string]any{"post": map[string]any{"summary": "Run MNA DC/Transient/AC simulation"}},
			"/api/v1/render":          map[string]any{"post": map[string]any{"summary": "Render stylized 3D hardware PNG snapshot"}},
			"/api/v1/impedance":       map[string]any{"post": map[string]any{"summary": "IPC-2141 Microstrip/Stripline impedance & IPC-2221 ampacity calculator"}},
			"/api/v1/diff":            map[string]any{"post": map[string]any{"summary": "Structural Hardware ECO Diff & Dual RFC-8785 hash impact report (JSON or PR Markdown)"}},
			"/api/v1/export":          map[string]any{"post": map[string]any{"summary": "Export any of 13 production hardware artifacts (PDF print pack, iBOM HTML, Schematic/Assembly SVGs, KiCad 8/9, SPICE, STEP AP214, IPC-2581, BOM CSV, CAM ZIP, Canonical v2) with X-OpenCircuit-Sha256 provenance"}},
			"/api/v1/mcp/tools/{tool}": map[string]any{"post": map[string]any{"summary": "Invoke any of the 25 OpenCircuit MCP EDA tools over plain REST JSON (auto-broadcasts live SSE sync to 3D Studio)"}},
			"/collab/stream":          map[string]any{"get": map[string]any{"summary": "SSE stream for real-time collaborative design rooms"}},
			"/collab/broadcast":       map[string]any{"post": map[string]any{"summary": "Broadcast YAML/selection update to collaborators"}},
		},
	}
}

func (g *GatewayAPI) handleOpenAPI(w http.ResponseWriter, r *http.Request) {
	writeJSON(w, http.StatusOK, buildOpenAPISpec())
}

// POST /api/v1/diff — Structural Hardware ECO Diff & Dual RFC-8785 Hash Impact Report
// Accepts either preset IDs (`base_preset`, `head_preset`) or inline YAML/KiCad/SPICE (`base_source`, `head_source`),
// plus optional `format: "json" | "markdown"`.
func (g *GatewayAPI) handleDiff(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
		return
	}
	var req struct {
		BasePreset string `json:"base_preset"`
		HeadPreset string `json:"head_preset"`
		BaseSource string `json:"base_source"`
		HeadSource string `json:"head_source"`
		Format     string `json:"format"`
	}
	if err := json.NewDecoder(io.LimitReader(r.Body, 4<<20)).Decode(&req); err != nil {
		writeJSON(w, http.StatusBadRequest, map[string]string{"error": "invalid json body: " + err.Error()})
		return
	}
	bin := discoverEngineBinary()
	if bin == "" {
		writeJSON(w, http.StatusServiceUnavailable, map[string]string{"error": "opencircuit-engine binary not found"})
		return
	}
	tmpDir, err := os.MkdirTemp("", "oc-api-diff-*")
	if err != nil {
		writeJSON(w, http.StatusInternalServerError, map[string]string{"error": err.Error()})
		return
	}
	defer os.RemoveAll(tmpDir)

	resolveArg := func(preset, src, stem string) (string, error) {
		if strings.TrimSpace(src) != "" {
			ext := detectCircuitSourceExt(src)
			p := filepath.Join(tmpDir, stem+ext)
			if err := os.WriteFile(p, []byte(src), 0o600); err != nil {
				return "", err
			}
			return p, nil
		}
		if p := strings.TrimSpace(preset); p != "" {
			if !isSafePresetID(p) {
				return "", fmt.Errorf("invalid %s_preset id", stem)
			}
			return p, nil
		}
		return "", fmt.Errorf("missing %s_preset or %s_source", stem, stem)
	}

	baseArg, err := resolveArg(req.BasePreset, req.BaseSource, "base")
	if err != nil {
		writeJSON(w, http.StatusBadRequest, map[string]string{"error": err.Error()})
		return
	}
	headArg, err := resolveArg(req.HeadPreset, req.HeadSource, "head")
	if err != nil {
		writeJSON(w, http.StatusBadRequest, map[string]string{"error": err.Error()})
		return
	}

	args := []string{"diff", baseArg, headArg}
	wantMd := strings.EqualFold(strings.TrimSpace(req.Format), "markdown") || strings.EqualFold(strings.TrimSpace(req.Format), "md")
	if wantMd {
		args = append(args, "--markdown")
	} else {
		args = append(args, "--json")
	}

	out, err := exec.CommandContext(r.Context(), bin, args...).CombinedOutput()
	if err != nil {
		writeJSON(w, http.StatusBadRequest, map[string]string{"error": strings.TrimSpace(string(out))})
		return
	}
	if wantMd {
		w.Header().Set("Content-Type", "text/markdown; charset=utf-8")
		w.WriteHeader(http.StatusOK)
		_, _ = w.Write(out)
		return
	}
	w.Header().Set("Content-Type", "application/json")
	w.WriteHeader(http.StatusOK)
	_, _ = w.Write(out)
}

func isSafePresetID(s string) bool {
	if s == "" || len(s) > 96 {
		return false
	}
	for _, r := range s {
		if !((r >= 'a' && r <= 'z') || (r >= 'A' && r <= 'Z') || (r >= '0' && r <= '9') || r == '_' || r == '-') {
			return false
		}
	}
	return true
}

func detectCircuitSourceExt(src string) string {
	tr := strings.TrimSpace(src)
	if strings.HasPrefix(tr, "(kicad_sch") {
		return ".kicad_sch"
	}
	if strings.HasPrefix(tr, "(kicad_pcb") {
		return ".kicad_pcb"
	}
	if strings.Contains(strings.ToUpper(tr), ".SUBCKT") {
		return ".cir"
	}
	return ".yaml"
}

type exportFormatSpec struct {
	cliFormat   string
	contentType string
	ext         string
}

var exportFormatTable = map[string]exportFormatSpec{
	"pdf":           {cliFormat: "pdf", contentType: "application/pdf", ext: "printpack.pdf"},
	"printpack-pdf": {cliFormat: "pdf", contentType: "application/pdf", ext: "printpack.pdf"},
	"printpack":     {cliFormat: "pdf", contentType: "application/pdf", ext: "printpack.pdf"},
	"ibom":          {cliFormat: "ibom", contentType: "text/html; charset=utf-8", ext: "ibom.html"},
	"ibom-html":     {cliFormat: "ibom", contentType: "text/html; charset=utf-8", ext: "ibom.html"},
	"schematic-svg": {cliFormat: "schematic-svg", contentType: "image/svg+xml; charset=utf-8", ext: "schematic.svg"},
	"sch-svg":       {cliFormat: "schematic-svg", contentType: "image/svg+xml; charset=utf-8", ext: "schematic.svg"},
	"assembly-svg":  {cliFormat: "assembly-svg", contentType: "image/svg+xml; charset=utf-8", ext: "assembly.svg"},
	"asm-svg":       {cliFormat: "assembly-svg", contentType: "image/svg+xml; charset=utf-8", ext: "assembly.svg"},
	"kicad-sch":     {cliFormat: "kicad-sch", contentType: "text/plain; charset=utf-8", ext: "kicad_sch"},
	"kicad_sch":     {cliFormat: "kicad-sch", contentType: "text/plain; charset=utf-8", ext: "kicad_sch"},
	"kicad-pcb":     {cliFormat: "kicad-pcb", contentType: "text/plain; charset=utf-8", ext: "kicad_pcb"},
	"kicad_pcb":     {cliFormat: "kicad-pcb", contentType: "text/plain; charset=utf-8", ext: "kicad_pcb"},
	"spice":         {cliFormat: "spice", contentType: "text/plain; charset=utf-8", ext: "cir"},
	"cir":           {cliFormat: "spice", contentType: "text/plain; charset=utf-8", ext: "cir"},
	"spice-subckt":  {cliFormat: "spice-subckt", contentType: "text/plain; charset=utf-8", ext: "subckt.cir"},
	"subckt":        {cliFormat: "spice-subckt", contentType: "text/plain; charset=utf-8", ext: "subckt.cir"},
	"step":          {cliFormat: "step", contentType: "model/step; charset=utf-8", ext: "step"},
	"ap214":         {cliFormat: "step", contentType: "model/step; charset=utf-8", ext: "step"},
	"ipc2581":       {cliFormat: "ipc2581", contentType: "application/xml; charset=utf-8", ext: "ipc2581.xml"},
	"xml":           {cliFormat: "ipc2581", contentType: "application/xml; charset=utf-8", ext: "ipc2581.xml"},
	"bom":           {cliFormat: "bom", contentType: "text/csv; charset=utf-8", ext: "bom.csv"},
	"bom-csv":       {cliFormat: "bom", contentType: "text/csv; charset=utf-8", ext: "bom.csv"},
	"cam-zip":       {cliFormat: "cam-zip", contentType: "application/zip", ext: "fab_cam.zip"},
	"gerber-zip":    {cliFormat: "cam-zip", contentType: "application/zip", ext: "fab_cam.zip"},
	"fab-zip":       {cliFormat: "cam-zip", contentType: "application/zip", ext: "fab_cam.zip"},
	"canonical-v2":  {cliFormat: "canonical-v2", contentType: "application/json; charset=utf-8", ext: "canonical.v2.json"},
	"canonical":     {cliFormat: "canonical-v2", contentType: "application/json; charset=utf-8", ext: "canonical.v2.json"},
}

// POST /api/v1/export — Export any of the 13 production hardware artifacts with SHA-256 provenance header.
// Accepts JSON `{ "preset"?: string, "source"?: string, "format": string, "filename"?: string }`.
func (g *GatewayAPI) handleExport(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
		return
	}
	var req struct {
		Preset   string `json:"preset"`
		Source   string `json:"source"`
		Format   string `json:"format"`
		Filename string `json:"filename"`
	}
	if err := json.NewDecoder(io.LimitReader(r.Body, 4<<20)).Decode(&req); err != nil {
		writeJSON(w, http.StatusBadRequest, map[string]string{"error": "invalid json body: " + err.Error()})
		return
	}
	fmtKey := strings.ToLower(strings.TrimSpace(req.Format))
	if fmtKey == "" {
		fmtKey = "pdf"
	}
	spec, ok := exportFormatTable[fmtKey]
	if !ok {
		writeJSON(w, http.StatusBadRequest, map[string]string{
			"error": fmt.Sprintf("unsupported export format %q; expected one of: pdf, ibom, schematic-svg, assembly-svg, kicad-sch, kicad-pcb, spice, spice-subckt, step, ipc2581, bom, cam-zip, canonical-v2", req.Format),
		})
		return
	}
	bin := discoverEngineBinary()
	if bin == "" {
		writeJSON(w, http.StatusServiceUnavailable, map[string]string{"error": "opencircuit-engine binary not found"})
		return
	}
	tmpDir, err := os.MkdirTemp("", "oc-api-export-*")
	if err != nil {
		writeJSON(w, http.StatusInternalServerError, map[string]string{"error": err.Error()})
		return
	}
	defer os.RemoveAll(tmpDir)

	var targetArg string
	stem := "opencircuit"
	if strings.TrimSpace(req.Source) != "" {
		p := filepath.Join(tmpDir, "input"+detectCircuitSourceExt(req.Source))
		if err := os.WriteFile(p, []byte(req.Source), 0o600); err != nil {
			writeJSON(w, http.StatusInternalServerError, map[string]string{"error": err.Error()})
			return
		}
		targetArg = p
	} else if p := strings.TrimSpace(req.Preset); p != "" {
		if !isSafePresetID(p) {
			writeJSON(w, http.StatusBadRequest, map[string]string{"error": "invalid preset id"})
			return
		}
		targetArg = p
		stem = p
	} else {
		writeJSON(w, http.StatusBadRequest, map[string]string{"error": "missing preset or source"})
		return
	}
	if fn := strings.TrimSpace(req.Filename); isSafePresetID(fn) {
		stem = fn
	}

	outPath := filepath.Join(tmpDir, "artifact."+spec.ext)
	cmdOut, err := exec.CommandContext(r.Context(), bin, "export", targetArg, "--format", spec.cliFormat, "-o", outPath).CombinedOutput()
	if err != nil {
		writeJSON(w, http.StatusBadRequest, map[string]string{"error": strings.TrimSpace(string(cmdOut))})
		return
	}
	artifactBytes, err := os.ReadFile(outPath)
	if err != nil {
		writeJSON(w, http.StatusInternalServerError, map[string]string{"error": "failed reading exported artifact: " + err.Error()})
		return
	}
	sum := sha256.Sum256(artifactBytes)
	digest := hex.EncodeToString(sum[:])

	w.Header().Set("Content-Type", spec.contentType)
	w.Header().Set("Content-Disposition", fmt.Sprintf(`attachment; filename="%s.%s"`, stem, spec.ext))
	w.Header().Set("X-OpenCircuit-Sha256", digest)
	w.Header().Set("X-OpenCircuit-Format", spec.cliFormat)
	w.WriteHeader(http.StatusOK)
	_, _ = w.Write(artifactBytes)
}

func (g *GatewayAPI) handleDocs(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "text/html; charset=utf-8")
	w.WriteHeader(http.StatusOK)
	_, _ = w.Write([]byte(`<!doctype html>
<html lang="en"><head><meta charset="utf-8"/><title>OpenCircuit API &amp; MCP Gateway</title>
<style>
body{font:13px/1.55 -apple-system,BlinkMacSystemFont,"Inter",sans-serif;background:#f8f8f7;color:#111;margin:0;padding:32px}
main{max-width:860px;margin:0 auto;background:#fff;border:1px solid #e4e4e2;border-radius:10px;padding:24px 28px}
h1{font-size:18px;margin:0 0 6px} .sub{color:#666;margin:0 0 20px}
code,pre{font-family:ui-monospace,SFMono-Regular,Menlo,monospace;font-size:12px;background:#f4f4f2;border:1px solid #e7e7e4;border-radius:6px}
code{padding:2px 5px} pre{padding:12px;overflow:auto}
.row{display:flex;gap:10px;align-items:center;padding:7px 0;border-bottom:1px solid #f0f0ee}
.m{font-weight:700;min-width:52px;font-family:ui-monospace,monospace;font-size:11px;color:#d9480f}
</style></head><body><main>
<h1>OpenCircuit EDA · Connect-Go, REST &amp; MCP Gateway</h1>
<p class="sub">Unified API surface: Connect-RPC (HTTP/2 gRPC &amp; JSON), REST <code>/api/v1/*</code>, OpenAPI 3.1 (<code><a href="/openapi.json">/openapi.json</a></code>), and Streamable HTTP MCP (<code>POST /mcp</code>).</p>
<div class="row"><span class="m">POST</span><code>/mcp</code><span>Streamable HTTP MCP JSON-RPC 2.0 (also available via stdio: <code>opencircuit-engine mcp</code>)</span></div>
<div class="row"><span class="m">GET</span><code>/openapi.json</code><span>OpenAPI 3.1.0 machine-readable schema</span></div>
<div class="row"><span class="m">GET</span><code>/api/v1/presets</code><span>List 11 built-in circuits</span></div>
<div class="row"><span class="m">POST</span><code>/api/v1/circuits/compile</code><span>Compile OpenCircuit YAML into routed PCB</span></div>
<div class="row"><span class="m">POST</span><code>/api/v1/simulate</code><span>Run MNA DC / Transient / AC simulation</span></div>
<div class="row"><span class="m">POST</span><code>/api/v1/impedance</code><span>IPC-2141 Microstrip/Stripline Z0 &amp; Zdiff calculator</span></div>
<div class="row"><span class="m">POST</span><code>/api/v1/diff</code><span>Structural Hardware ECO Diff &amp; dual RFC-8785 hash impact report (JSON / Markdown)</span></div>
<div class="row"><span class="m">POST</span><code>/api/v1/export</code><span>Export 13 production hardware formats (PDF, iBOM, Schematic/Assembly SVGs, KiCad 8/9, SPICE, STEP, IPC-2581, BOM, CAM ZIP, Canonical v2) + SHA-256 provenance</span></div>
<div class="row"><span class="m">POST</span><code>/opencircuit.v1.CircuitService/*</code><span>Native Connect-RPC / gRPC-Web Protobuf services</span></div>
<h3>Native Stdio MCP Config (Claude Desktop / Cursor / Antigravity)</h3>
<pre>{
  "mcpServers": {
    "opencircuit": {
      "command": "opencircuit-engine",
      "args": ["mcp"]
    }
  }
}</pre>
</main></body></html>`))
}
