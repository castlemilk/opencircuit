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
			hdr := http.Header{"Content-Type": []string{"application/json"}}
			if r.URL.Path == "/api/v1/impedance" {
				body = `{"topology":"microstrip","z0_ohms":51.0}`
			} else if r.URL.Path == "/api/v1/export" {
				body = "%PDF-1.4\n%%EOF\n"
				hdr = http.Header{}
				hdr.Set("Content-Type", "application/pdf")
				hdr.Set("X-OpenCircuit-Sha256", strings.Repeat("c", 64))
				hdr.Set("X-OpenCircuit-Format", "pdf")
			} else if r.URL.Path == "/api/v1/diff" {
				rawReq, _ := io.ReadAll(r.Body)
				if strings.Contains(string(rawReq), `"markdown"`) {
					body = "## OpenCircuit ECO Diff\n- Impact: ELECTRICAL_CHANGE\n"
					hdr = http.Header{"Content-Type": []string{"text/markdown; charset=utf-8"}}
				} else {
					body = `{"impact_class":"ELECTRICAL_CHANGE"}`
				}
			} else if r.URL.Path == "/mcp" {
				body = `{"jsonrpc":"2.0","id":1,"result":{"isError":false,"structuredContent":{"z0_ohms":50.4}}}`
			}
			return &http.Response{
				StatusCode: http.StatusOK,
				Header:     hdr,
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
	if _, err := client.GetOpenCircuitSpec(context.Background()); err != nil {
		t.Fatalf("GetOpenCircuitSpec failed: %v", err)
	}
	if _, err := client.BuildAndVerify(context.Background(), "opencircuit: v1\nname: Test\n", true, true); err != nil {
		t.Fatalf("BuildAndVerify failed: %v", err)
	}

	art, err := client.ExportArtifact(context.Background(), ExportArtifactRequest{Preset: "mosfet_led_driver", Format: "pdf"})
	if err != nil {
		t.Fatalf("ExportArtifact failed: %v", err)
	}
	if !strings.HasPrefix(string(art.Bytes), "%PDF-1.4") || len(art.Sha256) != 64 || art.ContentType != "application/pdf" {
		t.Fatalf("unexpected ExportArtifact result: ct=%q sha=%q len=%d", art.ContentType, art.Sha256, len(art.Bytes))
	}

	diffRes, err := client.DiffCircuits(context.Background(), DiffCircuitsRequest{BasePreset: "mosfet_led_driver", HeadPreset: "mixed_signal_pvt_dft"})
	if err != nil {
		t.Fatalf("DiffCircuits failed: %v", err)
	}
	if diffRes["impact_class"] != "ELECTRICAL_CHANGE" {
		t.Fatalf("unexpected DiffCircuits impact_class: %v", diffRes)
	}

	diffMd, err := client.DiffCircuitsMarkdown(context.Background(), DiffCircuitsRequest{BasePreset: "mosfet_led_driver", HeadPreset: "mixed_signal_pvt_dft"})
	if err != nil {
		t.Fatalf("DiffCircuitsMarkdown failed: %v", err)
	}
	if !strings.Contains(diffMd, "ELECTRICAL_CHANGE") {
		t.Fatalf("unexpected DiffCircuitsMarkdown output: %q", diffMd)
	}
}

func TestGoBuilderExtendedSpecYAML(t *testing.T) {
	yaml := NewCircuit("go-4l-driver", "Go 4-Layer Driver").
		AddLayer(LayerSpec{Name: "top", Role: "signal", DielectricMm: 0.2}).
		AddLayer(LayerSpec{Name: "inner1", Role: "ground_plane", Net: "GND"}).
		AddLayer(LayerSpec{Name: "inner2", Role: "power_plane", Net: "V12"}).
		AddLayer(LayerSpec{Name: "bottom", Role: "signal"}).
		AddSource("V1", SourceSpec{Kind: "dc", Voltage: "12V", X: -34, Y: 14}).
		AddCatalogPart("U1", "esp32_c3_mini_1", -14, -14).
		AddCatalogPart("Q1", "ao3400a", 12, 0).
		AddKeepout(KeepoutSpec{ID: "KO1", Label: "BLE Antenna", Kind: "rf_antenna", X: 38, Y: -22, WidthMm: 14, HeightMm: 10}).
		AddNetRule("V12", NetRuleSpec{Layer: "inner2", WidthMm: 1.15, ViaStitch: true}).
		AddDiffPair(DiffPairSpec{Name: "RF_BUS", Pos: "GATE_SIG", Neg: "MOS_GATE", TargetZdiffOhms: 90}).
		AddExplicitTrace(ExplicitTraceSpec{Net: "MOS_DRAIN", Layer: "top", WidthMm: 1.05, Points: [][2]float64{{26, 16}, {12, 0}}}).
		Connect("V12", "V1.pos", "Q1.drain").
		Connect("GND", "V1.neg", "Q1.source").
		ToYAML()

	for _, needle := range []string{"opencircuit: v1", "layers:", "ground_plane", "sources:", "part_id: esp32_c3_mini_1", "routing:", "net_rules:", "diff_pairs:", "explicit_traces:", "rf_antenna"} {
		if !strings.Contains(yaml, needle) {
			t.Fatalf("expected %q in generated YAML:\n%s", needle, yaml)
		}
	}
}

func TestGoBuilderSevenPillarsSpecV2(t *testing.T) {
	yaml := NewCircuit("go-v2-full", "Go 7-Pillar Board").
		SetBoardOutline([][2]float64{{-45, -28}, {45, -28}, {45, 20}, {35, 28}, {-45, 28}}).
		AddCutout(BoardCutoutSpec{ID: "HV_SLOT", Label: "Creepage Slot", X: 0, Y: -20, WidthMm: 12, HeightMm: 2.5}).
		AddZone(CopperZoneSpec{ID: "Z_GND", Net: "GND", Layer: "inner1", Outline: [][2]float64{{-40, -14}, {40, -14}, {40, 20}, {-40, 20}}, ClearanceMm: 0.3, ThermalSpokes: true}).
		AddDomain("SENSE_A", NetDomainSpec{Kind: "analog", VoltageNomV: 3.3}).
		AddDomain("DIG_OUT", NetDomainSpec{Kind: "digital", VoltageNomV: 3.3, WidthBits: 1}).
		AddBridge(DomainBridgeSpec{ID: "BR1", Kind: "schmitt_comparator", FromNet: "SENSE_A", ToNet: "DIG_OUT", VIlV: 0.9, VIhV: 2.1}).
		SetConstraints(BoardConstraintsSpec{FabProfile: "jlcpcb_4l_standard", MinTraceWidthMm: 0.15}).
		AddVariant("prod", VariantSpec{Description: "Production SKU", DNP: []string{"LED_DBG"}}).
		AddAssertion(AssertionSpec{ID: "drc0", Kind: "drc_clean", MaxErrors: 0}).
		LockNet("SENSE_A").
		ToYAML()

	for _, needle := range []string{"outline:", "cutouts:", "zones:", "domains:", "bridges:", "constraints:", "variants:", "assertions:", "locked_nets:"} {
		if !strings.Contains(yaml, needle) {
			t.Fatalf("expected %q in Go v2 YAML:\n%s", needle, yaml)
		}
	}
}
