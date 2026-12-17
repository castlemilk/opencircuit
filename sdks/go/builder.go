package opencircuit

import (
	"fmt"

	v1 "github.com/opencircuit/opencircuit/server/gen/opencircuit/v1"
)

// CircuitBuilder provides a fluent, strongly typed Go DSL for constructing
// OpenCircuit Protobuf circuits, placing hardware components, and wiring nets.
type CircuitBuilder struct {
	circuit *v1.Circuit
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
