package opencircuit

import (
	"context"
	"io"
	"net/http"
	"strings"
	"testing"

	v1 "github.com/opencircuit/opencircuit/server/gen/opencircuit/v1"
)

type roundTripFunc func(*http.Request) (*http.Response, error)

func (f roundTripFunc) RoundTrip(r *http.Request) (*http.Response, error) { return f(r) }

func TestCircuitBuilderWiring(t *testing.T) {
	c := NewCircuit("go-led-demo", "Go SDK LED Demo").
		Board(84, 54, v1.SolderMaskColor_SOLDER_MASK_COLOR_EMERALD).
		AddVoltageSource("V1", 9.0, -28, 0).
		AddResistor("R1", 330, 0, 0, v1.PackageFootprint_PACKAGE_FOOTPRINT_AXIAL_THT).
		AddLED("LED1", 2.1, 0.1, 0.9, 1.0, 26, 0).
		Connect("VCC", "V1.+", "R1.1").
		Connect("ANODE", "R1.2", "LED1.A").
		Connect("GND", "V1.-", "LED1.K").
		Build()

	if len(c.Components) != 3 {
		t.Fatalf("expected 3 components, got %d", len(c.Components))
	}
	if len(c.Nets) != 3 {
		t.Fatalf("expected 3 nets, got %d", len(c.Nets))
	}
	if c.Components[1].Pins[0].NetName != "VCC" {
		t.Fatalf("expected R1.1 wired to VCC, got %q", c.Components[1].Pins[0].NetName)
	}
}

func TestClientMCPAndImpedance(t *testing.T) {
	client := NewClient("http://opencircuit.local")
	client.HTTPClient = &http.Client{
		Transport: roundTripFunc(func(r *http.Request) (*http.Response, error) {
			body := `{}`
			if r.URL.Path == "/api/v1/impedance" {
				body = `{"topology":"microstrip","z0_ohms":51.0}`
			} else if r.URL.Path == "/mcp" {
				body = `{"jsonrpc":"2.0","id":1,"result":{"isError":false,"structuredContent":{"z0_ohms":50.4}}}`
			}
			return &http.Response{
				StatusCode: http.StatusOK,
				Header:     http.Header{"Content-Type": []string{"application/json"}},
				Body:       io.NopCloser(strings.NewReader(body)),
			}, nil
		}),
	}

	imp, err := client.CalculateImpedance(context.Background(), map[string]any{"width_mm": 0.35})
	if err != nil {
		t.Fatalf("CalculateImpedance failed: %v", err)
	}
	if imp["z0_ohms"].(float64) != 51.0 {
		t.Fatalf("unexpected z0: %v", imp)
	}

	out, err := client.CallMCPTool(context.Background(), "calculate_trace_impedance", map[string]any{"width_mm": 0.36})
	if err != nil {
		t.Fatalf("CallMCPTool failed: %v", err)
	}
	if out["z0_ohms"].(float64) != 50.4 {
		t.Fatalf("unexpected mcp result: %v", out)
	}
}
