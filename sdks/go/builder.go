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

type BoardCutoutSpec struct {
	ID, Label string
	X, Y      float64
	WidthMm   float64
	HeightMm  float64
	Plated    bool
}

type CopperZoneSpec struct {
	ID, Net, Layer string
	Outline        [][2]float64
	ClearanceMm    float64
	ThermalSpokes  bool
	Priority       int
}

type NetDomainSpec struct {
	Kind         string
	VoltageNomV  float64
	WidthBits    int
	ClockDomain  string
	TargetZ0Ohms float64
}

type DomainBridgeSpec struct {
	ID, Kind, FromNet, ToNet string
	VIhV, VIlV               float64
	SamplePeriodNs           float64
}

type BoardConstraintsSpec struct {
	FabProfile      string
	MinTraceWidthMm float64
	MinClearanceMm  float64
}

type VariantSpec struct {
	Description string
	DNP         []string
}

type AssertionSpec struct {
	ID, Kind, Net, Component string
	TargetV, TolerancePct    float64
	MaxErrors                int
}

type TestpointSpec struct {
	ID, Net, Side, Kind, Label string
	X, Y, DiameterMm           float64
}

type PvtCornerSpec struct {
	Name           string
	AmbientTempC   float64
	SupplyScale    float64
	ToleranceSigma float64
}

type DeclaredAnalysesSpec struct {
	Corners []PvtCornerSpec
}

type ConnectorPinSpec struct {
	Pin         int
	Name, Net   string
	MaxCurrentA float64
}

type ConnectorSpec struct {
	ID, Label, Family, MPN, Side string
	X, Y, RotationDeg            float64
	Pins                         []ConnectorPinSpec
}

type WireSpec struct {
	ID, FromConnector, ToConnector, Net, Color, TwistedPairGroup string
	FromPin, ToPin, AWG                                          int
}

type HarnessSpec struct {
	ID, Name, ShieldNet, Jacket string
	LengthMm                    float64
	Shielded                    bool
	Wires                       []WireSpec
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
	lockedNets     []string
	boardOutline   [][2]float64
	cutouts        []BoardCutoutSpec
	zones          []CopperZoneSpec
	domains        map[string]NetDomainSpec
	domainOrder    []string
	bridges        []DomainBridgeSpec
	constraints    *BoardConstraintsSpec
	variants       map[string]VariantSpec
	variantOrder   []string
	assertions     []AssertionSpec
	testpoints     []TestpointSpec
	analyses       *DeclaredAnalysesSpec
	connectors     []ConnectorSpec
	harnesses      []HarnessSpec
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
		domains:      make(map[string]NetDomainSpec),
		variants:     make(map[string]VariantSpec),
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
	// The engine puts the pins on the pads of the real package; these are where they end up.
	span := 1.4625
	if footprint == v1.PackageFootprint_PACKAGE_FOOTPRINT_AXIAL_THT {
		span = 5.08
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
			{Name: "+", LocalPositionMm: &v1.Vec2{X: -1.75, Y: 0}},
			{Name: "-", LocalPositionMm: &v1.Vec2{X: 1.75, Y: 0}},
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
			{Name: "A", LocalPositionMm: &v1.Vec2{X: -1.27, Y: 0}},
			{Name: "K", LocalPositionMm: &v1.Vec2{X: 1.27, Y: 0}},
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
			{Name: "G", LocalPositionMm: &v1.Vec2{X: -2.54, Y: 0}},
			{Name: "D", LocalPositionMm: &v1.Vec2{X: 0, Y: 0}},
			{Name: "S", LocalPositionMm: &v1.Vec2{X: 2.54, Y: 0}},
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

func (b *CircuitBuilder) AddTestpoint(spec TestpointSpec) *CircuitBuilder {
	if spec.DiameterMm <= 0 {
		spec.DiameterMm = 1.2
	}
	if spec.Side == "" {
		spec.Side = "top"
	}
	if spec.Kind == "" {
		spec.Kind = "ict_nail"
	}
	b.testpoints = append(b.testpoints, spec)
	return b
}

func (b *CircuitBuilder) SetAnalyses(spec DeclaredAnalysesSpec) *CircuitBuilder {
	cp := spec
	b.analyses = &cp
	return b
}

func (b *CircuitBuilder) AddConnector(spec ConnectorSpec) *CircuitBuilder {
	if spec.Family == "" {
		spec.Family = "jst_xh"
	}
	if spec.Side == "" {
		spec.Side = "edge"
	}
	b.connectors = append(b.connectors, spec)
	return b
}

func (b *CircuitBuilder) AddHarness(spec HarnessSpec) *CircuitBuilder {
	if spec.LengthMm <= 0 {
		spec.LengthMm = 200
	}
	if spec.Jacket == "" {
		spec.Jacket = "PVC"
	}
	b.harnesses = append(b.harnesses, spec)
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

func (b *CircuitBuilder) LockNet(netName string) *CircuitBuilder {
	b.lockedNets = append(b.lockedNets, netName)
	return b
}

func (b *CircuitBuilder) SetBoardOutline(pts [][2]float64) *CircuitBuilder {
	b.boardOutline = append([][2]float64(nil), pts...)
	return b
}

func (b *CircuitBuilder) AddCutout(c BoardCutoutSpec) *CircuitBuilder {
	b.cutouts = append(b.cutouts, c)
	return b
}

func (b *CircuitBuilder) AddZone(z CopperZoneSpec) *CircuitBuilder {
	if z.Layer == "" {
		z.Layer = "top"
	}
	if z.ClearanceMm == 0 {
		z.ClearanceMm = 0.25
	}
	b.zones = append(b.zones, z)
	return b
}

func (b *CircuitBuilder) AddDomain(netName string, d NetDomainSpec) *CircuitBuilder {
	if _, exists := b.domains[netName]; !exists {
		b.domainOrder = append(b.domainOrder, netName)
	}
	b.domains[netName] = d
	return b
}

func (b *CircuitBuilder) AddBridge(br DomainBridgeSpec) *CircuitBuilder {
	b.bridges = append(b.bridges, br)
	return b
}

func (b *CircuitBuilder) SetConstraints(c BoardConstraintsSpec) *CircuitBuilder {
	b.constraints = &c
	return b
}

func (b *CircuitBuilder) AddVariant(name string, v VariantSpec) *CircuitBuilder {
	if _, exists := b.variants[name]; !exists {
		b.variantOrder = append(b.variantOrder, name)
	}
	b.variants[name] = v
	return b
}

func (b *CircuitBuilder) AddAssertion(a AssertionSpec) *CircuitBuilder {
	b.assertions = append(b.assertions, a)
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
	if len(b.boardOutline) >= 3 {
		pts := make([]string, 0, len(b.boardOutline))
		for _, pt := range b.boardOutline {
			pts = append(pts, fmt.Sprintf("[%g, %g]", pt[0], pt[1]))
		}
		fmt.Fprintf(&sb, "  outline: [%s]\n", strings.Join(pts, ", "))
	}
	if len(b.keepouts) > 0 {
		sb.WriteString("  keepouts:\n")
		for _, k := range b.keepouts {
			fmt.Fprintf(&sb, "    - { id: %s, label: %q, kind: %s, center_mm: { x: %g, y: %g }, width_mm: %g, height_mm: %g }\n",
				k.ID, k.Label, k.Kind, k.X, k.Y, k.WidthMm, k.HeightMm)
		}
	}
	if len(b.cutouts) > 0 {
		sb.WriteString("  cutouts:\n")
		for _, c := range b.cutouts {
			fmt.Fprintf(&sb, "    - { id: %s, label: %q, center_mm: { x: %g, y: %g }, width_mm: %g, height_mm: %g, plated: %t }\n",
				c.ID, c.Label, c.X, c.Y, c.WidthMm, c.HeightMm, c.Plated)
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
	if len(b.netRuleOrder) > 0 || len(b.diffPairs) > 0 || len(b.explicitTraces) > 0 || len(b.lockedNets) > 0 {
		sb.WriteString("routing:\n  strategy: octilinear\n  avoid_keepouts: true\n")
		if len(b.lockedNets) > 0 {
			fmt.Fprintf(&sb, "  locked_nets: [%s]\n", strings.Join(b.lockedNets, ", "))
		}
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
	if len(b.zones) > 0 {
		sb.WriteString("zones:\n")
		for _, z := range b.zones {
			pts := make([]string, 0, len(z.Outline))
			for _, pt := range z.Outline {
				pts = append(pts, fmt.Sprintf("[%g, %g]", pt[0], pt[1]))
			}
			fmt.Fprintf(&sb, "  - { id: %s, net: %s, layer: %s, outline: [%s], clearance_mm: %g, thermal_spokes: %t, priority: %d }\n",
				z.ID, z.Net, z.Layer, strings.Join(pts, ", "), z.ClearanceMm, z.ThermalSpokes, z.Priority)
		}
	}
	if len(b.domainOrder) > 0 {
		sb.WriteString("domains:\n")
		for _, netName := range b.domainOrder {
			d := b.domains[netName]
			parts := []string{fmt.Sprintf("kind: %s", d.Kind)}
			if d.VoltageNomV > 0 {
				parts = append(parts, fmt.Sprintf("voltage_nom_v: %g", d.VoltageNomV))
			}
			if d.WidthBits > 0 {
				parts = append(parts, fmt.Sprintf("width_bits: %d", d.WidthBits))
			}
			if d.ClockDomain != "" {
				parts = append(parts, fmt.Sprintf("clock_domain: %s", d.ClockDomain))
			}
			fmt.Fprintf(&sb, "  %s: { %s }\n", netName, strings.Join(parts, ", "))
		}
	}
	if len(b.bridges) > 0 {
		sb.WriteString("bridges:\n")
		for _, br := range b.bridges {
			fmt.Fprintf(&sb, "  - { id: %s, kind: %s, from_net: %s, to_net: %s, v_il_v: %g, v_ih_v: %g }\n",
				br.ID, br.Kind, br.FromNet, br.ToNet, br.VIlV, br.VIhV)
		}
	}
	if b.constraints != nil {
		sb.WriteString("constraints:\n")
		if b.constraints.FabProfile != "" {
			fmt.Fprintf(&sb, "  fab_profile: %s\n", b.constraints.FabProfile)
		}
		if b.constraints.MinTraceWidthMm > 0 {
			fmt.Fprintf(&sb, "  min_trace_width_mm: %g\n", b.constraints.MinTraceWidthMm)
		}
		if b.constraints.MinClearanceMm > 0 {
			fmt.Fprintf(&sb, "  min_clearance_mm: %g\n", b.constraints.MinClearanceMm)
		}
	}
	if len(b.variantOrder) > 0 {
		sb.WriteString("variants:\n")
		for _, name := range b.variantOrder {
			v := b.variants[name]
			fmt.Fprintf(&sb, "  %s:\n    description: %q\n    dnp: [%s]\n", name, v.Description, strings.Join(v.DNP, ", "))
		}
	}
	if len(b.assertions) > 0 {
		sb.WriteString("assertions:\n")
		for _, a := range b.assertions {
			parts := []string{fmt.Sprintf("id: %s", a.ID), fmt.Sprintf("kind: %s", a.Kind)}
			if a.Net != "" {
				parts = append(parts, fmt.Sprintf("net: %s", a.Net))
			}
			if a.TargetV != 0 {
				parts = append(parts, fmt.Sprintf("target_v: %g", a.TargetV))
			}
			if a.Kind == "drc_clean" {
				parts = append(parts, fmt.Sprintf("max_errors: %d", a.MaxErrors))
			}
			fmt.Fprintf(&sb, "  - { %s }\n", strings.Join(parts, ", "))
		}
	}
	if len(b.testpoints) > 0 {
		sb.WriteString("testpoints:\n")
		for _, tp := range b.testpoints {
			fmt.Fprintf(&sb, "  - { id: %s, net: %s, pos: [%g, %g], diameter_mm: %g, side: %s, kind: %s }\n",
				tp.ID, tp.Net, tp.X, tp.Y, tp.DiameterMm, tp.Side, tp.Kind)
		}
	}
	if b.analyses != nil && len(b.analyses.Corners) > 0 {
		sb.WriteString("analyses:\n  corners:\n")
		for _, c := range b.analyses.Corners {
			ss := c.SupplyScale
			if ss == 0 {
				ss = 1.0
			}
			fmt.Fprintf(&sb, "    - { name: %s, ambient_temp_c: %g, supply_scale: %g, tolerance_sigma: %g }\n",
				c.Name, c.AmbientTempC, ss, c.ToleranceSigma)
		}
	}
	if len(b.connectors) > 0 {
		sb.WriteString("connectors:\n")
		for _, cn := range b.connectors {
			fmt.Fprintf(&sb, "  - id: %s\n    family: %s\n    pos: [%g, %g]\n    side: %s\n    pins:\n",
				cn.ID, cn.Family, cn.X, cn.Y, cn.Side)
			for _, p := range cn.Pins {
				mc := p.MaxCurrentA
				if mc <= 0 {
					mc = 3.0
				}
				fmt.Fprintf(&sb, "      - { pin: %d, name: %s, net: %s, max_current_a: %g }\n", p.Pin, p.Name, p.Net, mc)
			}
		}
	}
	if len(b.harnesses) > 0 {
		sb.WriteString("harnesses:\n")
		for _, h := range b.harnesses {
			fmt.Fprintf(&sb, "  - id: %s\n    length_mm: %g\n    shielded: %v\n", h.ID, h.LengthMm, h.Shielded)
			if h.ShieldNet != "" {
				fmt.Fprintf(&sb, "    shield_net: %s\n", h.ShieldNet)
			}
			sb.WriteString("    wires:\n")
			for _, w := range h.Wires {
				awg := w.AWG
				if awg == 0 {
					awg = 24
				}
				col := w.Color
				if col == "" {
					col = "BK"
				}
				fmt.Fprintf(&sb, "      - { id: %s, from_connector: %s, from_pin: %d, to_connector: %s, to_pin: %d, net: %s, awg: %d, color: %s }\n",
					w.ID, w.FromConnector, w.FromPin, w.ToConnector, w.ToPin, w.Net, awg, col)
			}
		}
	}
	return sb.String()
}

type SystemBoardNodeSpec struct {
	ID, Name, PresetID string
	Quantity           int
}

type SystemWireLinkSpec struct {
	ID, Net, Color                         string
	FromPin, ToPin, AWG                    int
	EstimatedCurrentA, MaxVdropMv          float64
}

type SystemInterconnectSpec struct {
	ID, Name, FromBoard, FromConnector, ToBoard, ToConnector, ShieldNet, Jacket string
	LengthMm                                                                    float64
	Shielded                                                                    bool
	Wires                                                                       []SystemWireLinkSpec
}

type SystemAssertionSpec struct {
	ID, Kind, Target string
	Limit            float64
}

type SystemEnclosureSpec struct {
	Name, Material                               string
	InnerWidthMm, InnerDepthMm, InnerHeightMm    float64
	WallThicknessMm, MinClearanceMm, AirflowCfm  float64
	MaxCavityTempC, MaxBoardJunctionC            float64
	OriginMm                                     [3]float64
}

// SystemBuilder builds `opencircuit_system: v1` multi-board assembly manifests (Pillar 10).
type SystemBuilder struct {
	ID, Name, Description string
	AmbientTempC          float64
	Enclosure             *SystemEnclosureSpec
	Boards                []SystemBoardNodeSpec
	Interconnects         []SystemInterconnectSpec
	Assertions            []SystemAssertionSpec
}

func NewSystem(id, name string) *SystemBuilder {
	return &SystemBuilder{ID: id, Name: name, AmbientTempC: 25.0}
}

func (s *SystemBuilder) AddBoard(b SystemBoardNodeSpec) *SystemBuilder {
	if b.Quantity <= 0 {
		b.Quantity = 1
	}
	s.Boards = append(s.Boards, b)
	return s
}

func (s *SystemBuilder) AddInterconnect(ic SystemInterconnectSpec) *SystemBuilder {
	if ic.LengthMm <= 0 {
		ic.LengthMm = 300
	}
	if ic.Jacket == "" {
		ic.Jacket = "Silicone"
	}
	s.Interconnects = append(s.Interconnects, ic)
	return s
}

func (s *SystemBuilder) AddAssertion(a SystemAssertionSpec) *SystemBuilder {
	s.Assertions = append(s.Assertions, a)
	return s
}

func (s *SystemBuilder) SetEnclosure(e SystemEnclosureSpec) *SystemBuilder {
	if e.WallThicknessMm <= 0 {
		e.WallThicknessMm = 2.0
	}
	if e.MinClearanceMm <= 0 {
		e.MinClearanceMm = 1.0
	}
	cp := e
	s.Enclosure = &cp
	return s
}

func (s *SystemBuilder) ToYAML() string {
	var sb strings.Builder
	fmt.Fprintf(&sb, "opencircuit_system: v1\nid: %s\nname: %q\nambient_temp_c: %g\n", s.ID, s.Name, s.AmbientTempC)
	if s.Enclosure != nil {
		e := s.Enclosure
		mat := e.Material
		if mat == "" {
			mat = "aluminum_cnc"
		}
		fmt.Fprintf(&sb, "enclosure:\n  name: %q\n  inner_width_mm: %g\n  inner_depth_mm: %g\n  inner_height_mm: %g\n  wall_thickness_mm: %g\n  min_clearance_mm: %g\n  origin_mm: [%g, %g, %g]\n  material: %s\n  airflow_cfm: %g\n",
			e.Name, e.InnerWidthMm, e.InnerDepthMm, e.InnerHeightMm, e.WallThicknessMm, e.MinClearanceMm, e.OriginMm[0], e.OriginMm[1], e.OriginMm[2], mat, e.AirflowCfm)
		if e.MaxCavityTempC > 0 {
			fmt.Fprintf(&sb, "  max_cavity_temp_c: %g\n", e.MaxCavityTempC)
		}
		if e.MaxBoardJunctionC > 0 {
			fmt.Fprintf(&sb, "  max_board_junction_c: %g\n", e.MaxBoardJunctionC)
		}
	}
	sb.WriteString("boards:\n")
	for _, b := range s.Boards {
		fmt.Fprintf(&sb, "  - { id: %s, name: %q, preset_id: %s, quantity: %d }\n", b.ID, b.Name, b.PresetID, b.Quantity)
	}
	sb.WriteString("interconnects:\n")
	for _, ic := range s.Interconnects {
		fmt.Fprintf(&sb, "  - id: %s\n    from_board: %s\n    from_connector: %s\n    to_board: %s\n    to_connector: %s\n    length_mm: %g\n    shielded: %v\n    wires:\n",
			ic.ID, ic.FromBoard, ic.FromConnector, ic.ToBoard, ic.ToConnector, ic.LengthMm, ic.Shielded)
		for _, w := range ic.Wires {
			awg := w.AWG
			if awg == 0 {
				awg = 22
			}
			col := w.Color
			if col == "" {
				col = "BK"
			}
			fmt.Fprintf(&sb, "      - { id: %s, from_pin: %d, to_pin: %d, net: %s, awg: %d, color: %s, estimated_current_a: %g }\n",
				w.ID, w.FromPin, w.ToPin, w.Net, awg, col, w.EstimatedCurrentA)
		}
	}
	if len(s.Assertions) > 0 {
		sb.WriteString("system_assertions:\n")
		for _, a := range s.Assertions {
			fmt.Fprintf(&sb, "  - { id: %s, kind: %s, limit: %g }\n", a.ID, a.Kind, a.Limit)
		}
	}
	return sb.String()
}
