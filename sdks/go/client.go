package opencircuit

import (
	"context"
	"net/http"

	"connectrpc.com/connect"
	v1 "github.com/opencircuit/opencircuit/server/gen/opencircuit/v1"
	"github.com/opencircuit/opencircuit/server/gen/opencircuit/v1/opencircuitv1connect"
)

// Client is the high-level Connect-Go SDK client for OpenCircuit.
type Client struct {
	Circuits   opencircuitv1connect.CircuitServiceClient
	Simulation opencircuitv1connect.SimulationServiceClient
	Render     opencircuitv1connect.RenderServiceClient
}

func NewClient(baseURL string, opts ...connect.ClientOption) *Client {
	httpClient := &http.Client{}
	return &Client{
		Circuits:   opencircuitv1connect.NewCircuitServiceClient(httpClient, baseURL, opts...),
		Simulation: opencircuitv1connect.NewSimulationServiceClient(httpClient, baseURL, opts...),
		Render:     opencircuitv1connect.NewRenderServiceClient(httpClient, baseURL, opts...),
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
