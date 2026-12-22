package opencircuit

import (
	"bytes"
	"context"
	"encoding/json"
	"fmt"
	"net/http"
	"strings"

	"connectrpc.com/connect"
	v1 "github.com/opencircuit/opencircuit/server/gen/opencircuit/v1"
	"github.com/opencircuit/opencircuit/server/gen/opencircuit/v1/opencircuitv1connect"
)

// Client is the high-level Connect-Go + REST + MCP SDK client for OpenCircuit.
type Client struct {
	BaseURL    string
	HTTPClient *http.Client
	Circuits   opencircuitv1connect.CircuitServiceClient
	Simulation opencircuitv1connect.SimulationServiceClient
	Render     opencircuitv1connect.RenderServiceClient
}

func NewClient(baseURL string, opts ...connect.ClientOption) *Client {
	httpClient := &http.Client{}
	cleanURL := strings.TrimRight(baseURL, "/")
	return &Client{
		BaseURL:    cleanURL,
		HTTPClient: httpClient,
		Circuits:   opencircuitv1connect.NewCircuitServiceClient(httpClient, cleanURL, opts...),
		Simulation: opencircuitv1connect.NewSimulationServiceClient(httpClient, cleanURL, opts...),
		Render:     opencircuitv1connect.NewRenderServiceClient(httpClient, cleanURL, opts...),
	}
}

func (c *Client) CreateCircuit(ctx context.Context, circuit *v1.Circuit) (*v1.Circuit, error) {
	resp, err := c.Circuits.CreateCircuit(ctx, connect.NewRequest(&v1.CreateCircuitRequest{Circuit: circuit}))
	if err != nil {
		return nil, err
	}
	return resp.Msg.Circuit, nil
}

func (c *Client) CompileYAML(ctx context.Context, yamlSource string, persist bool) (*v1.Circuit, []string, error) {
	resp, err := c.Circuits.CompileYaml(ctx, connect.NewRequest(&v1.CompileYamlRequest{
		YamlSource: yamlSource,
		Persist:    persist,
	}))
	if err != nil {
		return nil, nil, err
	}
	return resp.Msg.Circuit, resp.Msg.Diagnostics, nil
}

func (c *Client) RunSimulation(ctx context.Context, circuitID string, inline *v1.Circuit, cfg *v1.SimulationConfig) (*v1.SimulationResult, error) {
	resp, err := c.Simulation.RunSimulation(ctx, connect.NewRequest(&v1.RunSimulationRequest{
		CircuitId:     circuitID,
		InlineCircuit: inline,
		Config:        cfg,
	}))
	if err != nil {
		return nil, err
	}
	return resp.Msg.Result, nil
}

func (c *Client) StreamSimulation(
	ctx context.Context,
	circuitID string,
	cfg *v1.SimulationConfig,
	frameCount uint32,
	onFrame func(index uint32, frame *v1.SimulationFrame) error,
) error {
	stream, err := c.Simulation.StreamSimulation(ctx, connect.NewRequest(&v1.StreamSimulationRequest{
		CircuitId:  circuitID,
		Config:     cfg,
		FrameCount: frameCount,
	}))
	if err != nil {
		return err
	}
	defer stream.Close()

	for stream.Receive() {
		msg := stream.Msg()
		if err := onFrame(msg.FrameIndex, msg.Frame); err != nil {
			return err
		}
	}
	return stream.Err()
}

func (c *Client) RenderSnapshot(ctx context.Context, circuitID string, mode v1.RenderMode, width, height uint32) ([]byte, error) {
	resp, err := c.Render.RenderSnapshot(ctx, connect.NewRequest(&v1.RenderSnapshotRequest{
		CircuitId: circuitID,
		Settings: &v1.RenderSettings{
			Mode:                 mode,
			ShowCurrentFlow:      true,
			CurrentFlowIntensity: 1.1,
			ShowGrid:             true,
			ShowSilkscreen:       true,
			BloomIntensity:       0.9,
			Exposure:             1.15,
			WidthPx:              width,
			HeightPx:             height,
		},
	}))
	if err != nil {
		return nil, err
	}
	return resp.Msg.PngBytes, nil
}

// CalculateImpedance invokes the REST IPC-2141 Microstrip/Stripline impedance calculator.
func (c *Client) CalculateImpedance(ctx context.Context, input map[string]any) (map[string]any, error) {
	body, err := json.Marshal(input)
	if err != nil {
		return nil, err
	}
	req, err := http.NewRequestWithContext(ctx, http.MethodPost, c.BaseURL+"/api/v1/impedance", bytes.NewReader(body))
	if err != nil {
		return nil, err
	}
	req.Header.Set("Content-Type", "application/json")
	resp, err := c.HTTPClient.Do(req)
	if err != nil {
		return nil, err
	}
	defer resp.Body.Close()
	if resp.StatusCode >= 300 {
		return nil, fmt.Errorf("POST /api/v1/impedance returned %d", resp.StatusCode)
	}
	var out map[string]any
	if err := json.NewDecoder(resp.Body).Decode(&out); err != nil {
		return nil, err
	}
	return out, nil
}

// CallMCPTool invokes any OpenCircuit MCP tool over Streamable HTTP JSON-RPC 2.0 (POST /mcp).
func (c *Client) CallMCPTool(ctx context.Context, toolName string, args map[string]any) (map[string]any, error) {
	if args == nil {
		args = map[string]any{}
	}
	payload, err := json.Marshal(map[string]any{
		"jsonrpc": "2.0",
		"id":      1,
		"method":  "tools/call",
		"params": map[string]any{
			"name":      toolName,
			"arguments": args,
		},
	})
	if err != nil {
		return nil, err
	}
	req, err := http.NewRequestWithContext(ctx, http.MethodPost, c.BaseURL+"/mcp", bytes.NewReader(payload))
	if err != nil {
		return nil, err
	}
	req.Header.Set("Content-Type", "application/json")
	resp, err := c.HTTPClient.Do(req)
	if err != nil {
		return nil, err
	}
	defer resp.Body.Close()
	var rpc struct {
		Error  *struct{ Message string `json:"message"` } `json:"error"`
		Result struct {
			IsError           bool           `json:"isError"`
			StructuredContent map[string]any `json:"structuredContent"`
		} `json:"result"`
	}
	if err := json.NewDecoder(resp.Body).Decode(&rpc); err != nil {
		return nil, err
	}
	if rpc.Error != nil {
		return nil, fmt.Errorf("mcp error: %s", rpc.Error.Message)
	}
	if rpc.Result.IsError {
		return nil, fmt.Errorf("mcp tool %q returned error", toolName)
	}
	return rpc.Result.StructuredContent, nil
}

// GetOpenCircuitSpec retrieves the machine-readable `opencircuit: v1` schema & canonical YAML via MCP.
func (c *Client) GetOpenCircuitSpec(ctx context.Context) (map[string]any, error) {
	return c.CallMCPTool(ctx, "get_opencircuit_spec", map[string]any{})
}

// BuildAndVerify compiles, routes, simulates, runs DRC/ERC, and optionally auto-fixes a YAML circuit via MCP.
func (c *Client) BuildAndVerify(ctx context.Context, yamlSource string, autoFixDRC, runSimulation bool) (map[string]any, error) {
	return c.CallMCPTool(ctx, "build_and_verify_circuit", map[string]any{
		"yaml_source":    yamlSource,
		"auto_fix_drc":   autoFixDRC,
		"run_simulation": runSimulation,
	})
}
