package opencircuit

import (
	"testing"

	v1 "github.com/opencircuit/opencircuit/server/gen/opencircuit/v1"
)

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
