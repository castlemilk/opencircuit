package api

import (
	"context"
	"crypto/tls"
	"net"
	"net/http"

	"connectrpc.com/connect"
	v1 "github.com/opencircuit/opencircuit/server/gen/opencircuit/v1"
	"github.com/opencircuit/opencircuit/server/gen/opencircuit/v1/opencircuitv1connect"
	"golang.org/x/net/http2"
)

// EngineBridge proxies Connect/gRPC/gRPC-Web requests to the Rust opencircuit-engine
// over HTTP/2 h2c gRPC using pure Connect-Go generated clients.
type EngineBridge struct {
	circuits   opencircuitv1connect.CircuitServiceClient
	simulation opencircuitv1connect.SimulationServiceClient
	render     opencircuitv1connect.RenderServiceClient
}

func NewEngineBridge(engineURL string) *EngineBridge {
	h2cClient := &http.Client{
		Transport: &http2.Transport{
			AllowHTTP: true,
			DialTLSContext: func(ctx context.Context, network, addr string, _ *tls.Config) (net.Conn, error) {
				var d net.Dialer
				return d.DialContext(ctx, network, addr)
			},
		},
	}

	opts := []connect.ClientOption{connect.WithGRPC()}
	return &EngineBridge{
		circuits:   opencircuitv1connect.NewCircuitServiceClient(h2cClient, engineURL, opts...),
		simulation: opencircuitv1connect.NewSimulationServiceClient(h2cClient, engineURL, opts...),
		render:     opencircuitv1connect.NewRenderServiceClient(h2cClient, engineURL, opts...),
	}
}

// --- CircuitService ---

func (b *EngineBridge) CreateCircuit(ctx context.Context, req *connect.Request[v1.CreateCircuitRequest]) (*connect.Response[v1.CreateCircuitResponse], error) {
	return b.circuits.CreateCircuit(ctx, connect.NewRequest(req.Msg))
}

func (b *EngineBridge) GetCircuit(ctx context.Context, req *connect.Request[v1.GetCircuitRequest]) (*connect.Response[v1.GetCircuitResponse], error) {
	return b.circuits.GetCircuit(ctx, connect.NewRequest(req.Msg))
}

func (b *EngineBridge) ListCircuits(ctx context.Context, req *connect.Request[v1.ListCircuitsRequest]) (*connect.Response[v1.ListCircuitsResponse], error) {
	return b.circuits.ListCircuits(ctx, connect.NewRequest(req.Msg))
}

func (b *EngineBridge) UpdateCircuit(ctx context.Context, req *connect.Request[v1.UpdateCircuitRequest]) (*connect.Response[v1.UpdateCircuitResponse], error) {
	return b.circuits.UpdateCircuit(ctx, connect.NewRequest(req.Msg))
}

func (b *EngineBridge) DeleteCircuit(ctx context.Context, req *connect.Request[v1.DeleteCircuitRequest]) (*connect.Response[v1.DeleteCircuitResponse], error) {
	return b.circuits.DeleteCircuit(ctx, connect.NewRequest(req.Msg))
}

func (b *EngineBridge) UpsertComponent(ctx context.Context, req *connect.Request[v1.UpsertComponentRequest]) (*connect.Response[v1.UpsertComponentResponse], error) {
	return b.circuits.UpsertComponent(ctx, connect.NewRequest(req.Msg))
}

func (b *EngineBridge) AutoRouteBoard(ctx context.Context, req *connect.Request[v1.AutoRouteBoardRequest]) (*connect.Response[v1.AutoRouteBoardResponse], error) {
	return b.circuits.AutoRouteBoard(ctx, connect.NewRequest(req.Msg))
}

func (b *EngineBridge) CompileYaml(ctx context.Context, req *connect.Request[v1.CompileYamlRequest]) (*connect.Response[v1.CompileYamlResponse], error) {
	return b.circuits.CompileYaml(ctx, connect.NewRequest(req.Msg))
}

func (b *EngineBridge) ExportYaml(ctx context.Context, req *connect.Request[v1.ExportYamlRequest]) (*connect.Response[v1.ExportYamlResponse], error) {
	return b.circuits.ExportYaml(ctx, connect.NewRequest(req.Msg))
}

func (b *EngineBridge) ListPresets(ctx context.Context, req *connect.Request[v1.ListPresetsRequest]) (*connect.Response[v1.ListPresetsResponse], error) {
	return b.circuits.ListPresets(ctx, connect.NewRequest(req.Msg))
}

func (b *EngineBridge) LoadPreset(ctx context.Context, req *connect.Request[v1.LoadPresetRequest]) (*connect.Response[v1.LoadPresetResponse], error) {
	return b.circuits.LoadPreset(ctx, connect.NewRequest(req.Msg))
}

// --- SimulationService ---

func (b *EngineBridge) RunSimulation(ctx context.Context, req *connect.Request[v1.RunSimulationRequest]) (*connect.Response[v1.RunSimulationResponse], error) {
	return b.simulation.RunSimulation(ctx, connect.NewRequest(req.Msg))
}

func (b *EngineBridge) StreamSimulation(
	ctx context.Context,
	req *connect.Request[v1.StreamSimulationRequest],
	stream *connect.ServerStream[v1.StreamSimulationResponse],
) error {
	upstream, err := b.simulation.StreamSimulation(ctx, connect.NewRequest(req.Msg))
	if err != nil {
		return err
	}
	defer upstream.Close()

	for upstream.Receive() {
		if err := stream.Send(upstream.Msg()); err != nil {
			return err
		}
	}
	return upstream.Err()
}

func (b *EngineBridge) EvaluateOperatingPoint(ctx context.Context, req *connect.Request[v1.EvaluateOperatingPointRequest]) (*connect.Response[v1.EvaluateOperatingPointResponse], error) {
	return b.simulation.EvaluateOperatingPoint(ctx, connect.NewRequest(req.Msg))
}

// --- RenderService ---

func (b *EngineBridge) RenderSnapshot(ctx context.Context, req *connect.Request[v1.RenderSnapshotRequest]) (*connect.Response[v1.RenderSnapshotResponse], error) {
	return b.render.RenderSnapshot(ctx, connect.NewRequest(req.Msg))
}
