package opencircuit

import (
	"fmt"
	"strings"

	v1 "github.com/opencircuit/opencircuit/server/gen/opencircuit/v1"
)

type LayerSpec struct {
	Name         string
	Role         string
	CopperOz     float64
	DielectricMm float64
	Net          string
}

type SourceSpec struct {
	Kind      string
	Voltage   string
	Amplitude string
	Frequency string
	DutyCycle float64
	X, Y      float64
}

type CatalogPartSpec struct {
	PartID string
	X, Y   float64
	Label  string
}

type KeepoutSpec struct {
	ID, Label, Kind string
	X, Y            float64
	WidthMm         float64
	HeightMm        float64
}

type NetRuleSpec struct {
	Layer         string
	WidthMm       float64
	ClearanceMm   float64
	ImpedanceOhms float64
	MaxLengthMm   float64
	Class         string
	ViaStitch     bool
}

type DiffPairSpec struct {
	Name            string
	Pos, Neg        string
	TargetZdiffOhms float64
	SpacingMm       float64
	WidthMm         float64
	Layer           string
}

type ExplicitTraceSpec struct {
	Net     string
	Layer   string
	WidthMm float64
	Points  [][2]float64
}

// CircuitBuilder provides a fluent, strongly typed Go DSL for constructing
// OpenCircuit Protobuf circuits and full `opencircuit: v1` YAML documents.
type CircuitBuilder struct {
	circuit        *v1.Circuit
	boardStyle     string
	gndCopperPour  bool
	layers         []LayerSpec
	sources        map[string]SourceSpec
	sourceOrder    []string
	catalogParts   map[string]CatalogPartSpec
	catalogOrder   []string
	keepouts       []KeepoutSpec
	netRules       map[string]NetRuleSpec
	netRuleOrder   []string
	diffPairs      []DiffPairSpec
	explicitTraces []ExplicitTraceSpec
}

func NewCircuit(id, name string) *CircuitBuilder {
	return &CircuitBuilder{
		circuit: &v1.Circuit{
			Id:   id,
			Name: name,
			Board: &v1.BoardConfig{
				WidthMm:         92,
				HeightMm:        64,
				ThicknessMm:     1.6,
				SolderMask:      v1.SolderMaskColor_SOLDER_MASK_COLOR_MATTE_OBSIDIAN,
				LayerCount:      4,
				AmbientTempC:    25.0,
				SilkscreenTitle: name,
			},
			Revision: 1,
		},
		sources:      make(map[string]SourceSpec),
		catalogParts: make(map[string]CatalogPartSpec),
		netRules:     make(map[string]NetRuleSpec),
	}
}

func (b *CircuitBuilder) Description(desc string) *CircuitBuilder {
	b.circuit.Description = desc
	return b
}

func (b *CircuitBuilder) Board(widthMm, heightMm float64, mask v1.SolderMaskColor) *CircuitBuilder {
	b.circuit.Board.WidthMm = widthMm
	b.circuit.Board.HeightMm = heightMm
	b.circuit.Board.SolderMask = mask
	return b
}

func (b *CircuitBuilder) AddVoltageSource(id string, volts float64, x, y float64) *CircuitBuilder {
	b.circuit.Components = append(b.circuit.Components, &v1.Component{
		Id:         id,
		Label:      fmt.Sprintf("%.1fV", volts),
		Kind:       v1.ComponentKind_COMPONENT_KIND_VOLTAGE_SOURCE,
		Footprint:  v1.PackageFootprint_PACKAGE_FOOTPRINT_TERMINAL_2P,
		PositionMm: &v1.Vec2{X: x, Y: y},
		Params: &v1.ComponentParams{
			PrimaryValue: volts,
			Waveform:     v1.WaveformKind_WAVEFORM_KIND_DC,
		},
		Pins: []*v1.Pin{
			{Name: "+", LocalPositionMm: &v1.Vec2{X: 0, Y: -2.54}},
			{Name: "-", LocalPositionMm: &v1.Vec2{X: 0, Y: 2.54}},
		},
	})
	return b
}

func (b *CircuitBuilder) AddClock(id string, volts, freqHz, duty float64, x, y float64) *CircuitBuilder {
	b.circuit.Components = append(b.circuit.Components, &v1.Component{
		Id:         id,
		Label:      fmt.Sprintf("%.0fHz PWM", freqHz),
		Kind:       v1.ComponentKind_COMPONENT_KIND_CLOCK,
		Footprint:  v1.PackageFootprint_PACKAGE_FOOTPRINT_TERMINAL_2P,
		PositionMm: &v1.Vec2{X: x, Y: y},
		Params: &v1.ComponentParams{
			PrimaryValue:   volts,
			SecondaryValue: freqHz,
			DutyCycle:      duty,
			Waveform:       v1.WaveformKind_WAVEFORM_KIND_PWM,
		},
		Pins: []*v1.Pin{
			{Name: "+", LocalPositionMm: &v1.Vec2{X: 0, Y: -2.54}},
			{Name: "-", LocalPositionMm: &v1.Vec2{X: 0, Y: 2.54}},
		},
	})
	return b
}

func (b *CircuitBuilder) AddResistor(id string, ohms, x, y float64, footprint v1.PackageFootprint) *CircuitBuilder {
	if footprint == v1.PackageFootprint_PACKAGE_FOOTPRINT_UNSPECIFIED {
		footprint = v1.PackageFootprint_PACKAGE_FOOTPRINT_SMD_1206
	}
	span := 2.2
	if footprint == v1.PackageFootprint_PACKAGE_FOOTPRINT_AXIAL_THT {
		span = 5.0
	}
	b.circuit.Components = append(b.circuit.Components, &v1.Component{
		Id:         id,
		Label:      fmt.Sprintf("%.0fΩ", ohms),
		Kind:       v1.ComponentKind_COMPONENT_KIND_RESISTOR,
		Footprint:  footprint,
		PositionMm: &v1.Vec2{X: x, Y: y},
		Params: &v1.ComponentParams{
			PrimaryValue: ohms,
			Thermal: &v1.ThermalSpec{
				RThetaJa:           120,
				ThermalCapacitance: 0.08,
				MaxTempC:           125,
				RatedPowerW:        0.5,
			},
		},
		Pins: []*v1.Pin{
			{Name: "1", LocalPositionMm: &v1.Vec2{X: -span, Y: 0}},
			{Name: "2", LocalPositionMm: &v1.Vec2{X: span, Y: 0}},
		},
	})
	return b
}

func (b *CircuitBuilder) AddCapacitor(id string, farads, x, y float64) *CircuitBuilder {
	b.circuit.Components = append(b.circuit.Components, &v1.Component{
		Id:         id,
		Label:      fmt.Sprintf("%.1fµF", farads*1e6),
		Kind:       v1.ComponentKind_COMPONENT_KIND_CAPACITOR,
		Footprint:  v1.PackageFootprint_PACKAGE_FOOTPRINT_ELECTROLYTIC_RADIAL,
		PositionMm: &v1.Vec2{X: x, Y: y},
		Params: &v1.ComponentParams{
			PrimaryValue: farads,
			Parasitics:   &v1.ParasiticSpec{EsrOhms: 0.15},
		},
		Pins: []*v1.Pin{
			{Name: "+", LocalPositionMm: &v1.Vec2{X: -1.8, Y: 0}},
			{Name: "-", LocalPositionMm: &v1.Vec2{X: 1.8, Y: 0}},
		},
	})
	return b
}

func (b *CircuitBuilder) AddLED(id string, vf float64, r, g, bl float32, x, y float64) *CircuitBuilder {
	b.circuit.Components = append(b.circuit.Components, &v1.Component{
		Id:         id,
		Label:      "LED",
		Kind:       v1.ComponentKind_COMPONENT_KIND_LED,
		Footprint:  v1.PackageFootprint_PACKAGE_FOOTPRINT_LED_5MM,
		PositionMm: &v1.Vec2{X: x, Y: y},
		Params: &v1.ComponentParams{
			PrimaryValue:   vf,
			SecondaryValue: 0.02,
			EmissionColor:  &v1.ColorRgba{R: r, G: g, B: bl, A: 1.0},
		},
		Pins: []*v1.Pin{
			{Name: "A", LocalPositionMm: &v1.Vec2{X: -1.6, Y: 0}},
			{Name: "K", LocalPositionMm: &v1.Vec2{X: 1.6, Y: 0}},
		},
	})
	return b
}

func (b *CircuitBuilder) AddMosfetN(id string, vth, gain, x, y float64) *CircuitBuilder {
	b.circuit.Components = append(b.circuit.Components, &v1.Component{
		Id:         id,
		Label:      "N-MOS",
		Kind:       v1.ComponentKind_COMPONENT_KIND_MOSFET_N,
		Footprint:  v1.PackageFootprint_PACKAGE_FOOTPRINT_TO_220,
		PositionMm: &v1.Vec2{X: x, Y: y},
		Params: &v1.ComponentParams{
			PrimaryValue:   vth,
			SecondaryValue: 0.05,
			Gain:           gain,
		},
		Pins: []*v1.Pin{
			{Name: "G", LocalPositionMm: &v1.Vec2{X: -2.54, Y: 1.8}},
			{Name: "D", LocalPositionMm: &v1.Vec2{X: 0, Y: -1.8}},
			{Name: "S", LocalPositionMm: &v1.Vec2{X: 2.54, Y: 1.8}},
		},
	})
	return b
}

// Connect wires a named net to a set of "ComponentID.PinName" endpoints.
func (b *CircuitBuilder) Connect(netName string, endpoints ...string) *CircuitBuilder {
	b.circuit.Nets = append(b.circuit.Nets, &v1.Net{
		Name:        netName,
		Connections: endpoints,
		IsGround:    netName == "GND" || netName == "0",
	})
	for _, ep := range endpoints {
		var compID, pinName string
		for i := 0; i < len(ep); i++ {
			if ep[i] == '.' {
				compID = ep[:i]
				pinName = ep[i+1:]
				break
			}
		}
		for _, c := range b.circuit.Components {
			if c.Id == compID {
				for _, p := range c.Pins {
					if p.Name == pinName {
						p.NetName = netName
					}
				}
			}
		}
	}
	return b
}

func (b *CircuitBuilder) Build() *v1.Circuit {
	return b.circuit
}

func (b *CircuitBuilder) AddLayer(spec LayerSpec) *CircuitBuilder {
	if spec.Role == "" {
		spec.Role = "signal"
	}
	if spec.CopperOz == 0 {
		spec.CopperOz = 1.0
	}
	b.layers = append(b.layers, spec)
	return b
}

func (b *CircuitBuilder) AddSource(id string, spec SourceSpec) *CircuitBuilder {
	if spec.Kind == "" {
		spec.Kind = "dc"
	}
	if _, exists := b.sources[id]; !exists {
		b.sourceOrder = append(b.sourceOrder, id)
	}
	b.sources[id] = spec
	return b
}

func (b *CircuitBuilder) AddCatalogPart(id, partID string, x, y float64) *CircuitBuilder {
	if _, exists := b.catalogParts[id]; !exists {
		b.catalogOrder = append(b.catalogOrder, id)
	}
	b.catalogParts[id] = CatalogPartSpec{PartID: partID, X: x, Y: y}
	return b
}

func (b *CircuitBuilder) AddKeepout(spec KeepoutSpec) *CircuitBuilder {
	b.keepouts = append(b.keepouts, spec)
	return b
}

func (b *CircuitBuilder) AddNetRule(netName string, rule NetRuleSpec) *CircuitBuilder {
	if _, exists := b.netRules[netName]; !exists {
		b.netRuleOrder = append(b.netRuleOrder, netName)
	}
	b.netRules[netName] = rule
	return b
}

func (b *CircuitBuilder) AddDiffPair(dp DiffPairSpec) *CircuitBuilder {
	if dp.TargetZdiffOhms == 0 {
		dp.TargetZdiffOhms = 90
	}
	if dp.SpacingMm == 0 {
		dp.SpacingMm = 0.2
	}
	if dp.WidthMm == 0 {
		dp.WidthMm = 0.3
	}
	if dp.Layer == "" {
		dp.Layer = "top"
	}
	b.diffPairs = append(b.diffPairs, dp)
	return b
}

func (b *CircuitBuilder) AddExplicitTrace(tr ExplicitTraceSpec) *CircuitBuilder {
	if tr.Layer == "" {
		tr.Layer = "top"
	}
	if tr.WidthMm == 0 {
		tr.WidthMm = 0.5
	}
	b.explicitTraces = append(b.explicitTraces, tr)
	return b
}

// ToYAML serializes the circuit into a complete `opencircuit: v1` YAML document.
func (b *CircuitBuilder) ToYAML() string {
	var sb strings.Builder
	sb.WriteString("opencircuit: v1\n")
	fmt.Fprintf(&sb, "id: %s\n", b.circuit.Id)
	fmt.Fprintf(&sb, "name: %q\n", b.circuit.Name)
	if b.circuit.Description != "" {
		fmt.Fprintf(&sb, "description: %q\n", b.circuit.Description)
	}
	layerCount := int(b.circuit.Board.LayerCount)
	if len(b.layers) > 0 {
		layerCount = len(b.layers)
	}
	sb.WriteString("board:\n")
	fmt.Fprintf(&sb, "  width_mm: %g\n", b.circuit.Board.WidthMm)
	fmt.Fprintf(&sb, "  height_mm: %g\n", b.circuit.Board.HeightMm)
	fmt.Fprintf(&sb, "  layers: %d\n", layerCount)
	if b.boardStyle != "" {
		fmt.Fprintf(&sb, "  style: %s\n", b.boardStyle)
	}
	if b.gndCopperPour {
		sb.WriteString("  gnd_copper_pour: true\n")
	}
	if len(b.keepouts) > 0 {
		sb.WriteString("  keepouts:\n")
		for _, k := range b.keepouts {
			fmt.Fprintf(&sb, "    - { id: %s, label: %q, kind: %s, center_mm: { x: %g, y: %g }, width_mm: %g, height_mm: %g }\n",
				k.ID, k.Label, k.Kind, k.X, k.Y, k.WidthMm, k.HeightMm)
		}
	}
	if len(b.layers) > 0 {
		sb.WriteString("layers:\n")
		for _, l := range b.layers {
			if l.Net != "" {
				fmt.Fprintf(&sb, "  - { name: %s, role: %s, net: %s, copper_oz: %g }\n", l.Name, l.Role, l.Net, l.CopperOz)
			} else if l.DielectricMm > 0 {
				fmt.Fprintf(&sb, "  - { name: %s, role: %s, copper_oz: %g, dielectric_mm: %g }\n", l.Name, l.Role, l.CopperOz, l.DielectricMm)
			} else {
				fmt.Fprintf(&sb, "  - { name: %s, role: %s, copper_oz: %g }\n", l.Name, l.Role, l.CopperOz)
			}
		}
	}
	if len(b.sourceOrder) > 0 {
		sb.WriteString("sources:\n")
		for _, id := range b.sourceOrder {
			s := b.sources[id]
			fmt.Fprintf(&sb, "  %s:\n    kind: %s\n", id, s.Kind)
			if s.Voltage != "" {
				fmt.Fprintf(&sb, "    voltage: %s\n", s.Voltage)
			}
			if s.Amplitude != "" {
				fmt.Fprintf(&sb, "    amplitude: %s\n", s.Amplitude)
			}
			if s.Frequency != "" {
				fmt.Fprintf(&sb, "    frequency: %s\n", s.Frequency)
			}
			if s.DutyCycle > 0 {
				fmt.Fprintf(&sb, "    duty_cycle: %g\n", s.DutyCycle)
			}
			fmt.Fprintf(&sb, "    position: [%g, %g]\n", s.X, s.Y)
		}
	}
	sb.WriteString("components:\n")
	kindName := func(k v1.ComponentKind) string {
		switch k {
		case v1.ComponentKind_COMPONENT_KIND_RESISTOR:
			return "resistor"
		case v1.ComponentKind_COMPONENT_KIND_CAPACITOR:
			return "capacitor"
		case v1.ComponentKind_COMPONENT_KIND_INDUCTOR:
			return "inductor"
		case v1.ComponentKind_COMPONENT_KIND_VOLTAGE_SOURCE:
			return "voltage_source"
		case v1.ComponentKind_COMPONENT_KIND_LED:
			return "led"
		case v1.ComponentKind_COMPONENT_KIND_MOSFET_N:
			return "mosfet_n"
		case v1.ComponentKind_COMPONENT_KIND_CLOCK:
			return "clock"
		default:
			return "resistor"
		}
	}
	for _, c := range b.circuit.Components {
		fmt.Fprintf(&sb, "  %s:\n    type: %s\n    value: %g\n    position: [%g, %g]\n",
			c.Id, kindName(c.Kind), c.Params.GetPrimaryValue(), c.PositionMm.GetX(), c.PositionMm.GetY())
	}
	for _, id := range b.catalogOrder {
		cp := b.catalogParts[id]
		fmt.Fprintf(&sb, "  %s:\n    part_id: %s\n    position: [%g, %g]\n", id, cp.PartID, cp.X, cp.Y)
	}
	sb.WriteString("nets:\n")
	for _, n := range b.circuit.Nets {
		fmt.Fprintf(&sb, "  %s: [%s]\n", n.Name, strings.Join(n.Connections, ", "))
	}
	if len(b.netRuleOrder) > 0 || len(b.diffPairs) > 0 || len(b.explicitTraces) > 0 {
		sb.WriteString("routing:\n  strategy: octilinear\n  avoid_keepouts: true\n")
		if len(b.netRuleOrder) > 0 {
			sb.WriteString("  net_rules:\n")
			for _, name := range b.netRuleOrder {
				r := b.netRules[name]
				parts := []string{}
				if r.Layer != "" {
					parts = append(parts, fmt.Sprintf("layer: %s", r.Layer))
				}
				if r.WidthMm > 0 {
					parts = append(parts, fmt.Sprintf("width_mm: %g", r.WidthMm))
				}
				if r.ClearanceMm > 0 {
					parts = append(parts, fmt.Sprintf("clearance_mm: %g", r.ClearanceMm))
				}
				if r.ImpedanceOhms > 0 {
					parts = append(parts, fmt.Sprintf("impedance_ohms: %g", r.ImpedanceOhms))
				}
				if r.MaxLengthMm > 0 {
					parts = append(parts, fmt.Sprintf("max_length_mm: %g", r.MaxLengthMm))
				}
				if r.Class != "" {
					parts = append(parts, fmt.Sprintf("class: %s", r.Class))
				}
				if r.ViaStitch {
					parts = append(parts, "via_stitch: true")
				}
				fmt.Fprintf(&sb, "    %s: { %s }\n", name, strings.Join(parts, ", "))
			}
		}
		if len(b.diffPairs) > 0 {
			sb.WriteString("  diff_pairs:\n")
			for _, dp := range b.diffPairs {
				fmt.Fprintf(&sb, "    - { name: %s, pos: %s, neg: %s, target_zdiff_ohms: %g, spacing_mm: %g, width_mm: %g, layer: %s }\n",
					dp.Name, dp.Pos, dp.Neg, dp.TargetZdiffOhms, dp.SpacingMm, dp.WidthMm, dp.Layer)
			}
		}
		if len(b.explicitTraces) > 0 {
			sb.WriteString("  explicit_traces:\n")
			for _, tr := range b.explicitTraces {
				pts := make([]string, 0, len(tr.Points))
				for _, pt := range tr.Points {
					pts = append(pts, fmt.Sprintf("[%g, %g]", pt[0], pt[1]))
				}
				fmt.Fprintf(&sb, "    - { net: %s, layer: %s, width_mm: %g, points: [%s] }\n",
					tr.Net, tr.Layer, tr.WidthMm, strings.Join(pts, ", "))
			}
		}
	}
	return sb.String()
}
