use opencircuit_core::{
    export_spice_netlist, make_component, Circuit, Component, ComponentKind, Vec2, WaveformKind,
};

fn source(id: &str, kind: ComponentKind, node: &str) -> Component {
    let mut c = make_component(id, kind, Vec2::default());
    for pin in &mut c.pins {
        pin.net_name = if pin.name == "+" {
            node.into()
        } else {
            "GND".into()
        };
    }
    c.params.primary_value = 1.0;
    c.params.secondary_value = 200.0;
    c.params.offset_value = 0.2;
    c.params.waveform = if kind == ComponentKind::Clock {
        WaveformKind::Square
    } else {
        WaveformKind::Dc
    };
    c
}

#[test]
fn clock_is_exported_as_a_voltage_source_without_renaming_normal_sources() {
    let mut c = Circuit::new("test", "Clock naming");
    c.components
        .push(source("CLK1", ComponentKind::Clock, "clk"));
    c.components
        .push(source("v_clk1", ComponentKind::VoltageSource, "bias"));
    c.components
        .push(source("Vgood", ComponentKind::Clock, "other"));
    let deck = export_spice_netlist(&c);
    assert!(deck.contains("\nV_CLK1_2 clk 0 PULSE(0.2 1.2 "), "{deck}");
    assert!(deck.contains("\nv_clk1 bias 0 DC 1\n"), "{deck}");
    assert!(deck.contains("\nVgood other 0 PULSE("), "{deck}");
    assert_eq!(deck, export_spice_netlist(&c));
}

#[test]
fn clock_names_remain_unique_when_sanitized_to_the_same_token() {
    let mut c = Circuit::new("test", "Sanitized clock naming");
    c.components
        .push(source("CLK A", ComponentKind::Clock, "first"));
    c.components
        .push(source("CLK/A", ComponentKind::Clock, "second"));
    let deck = export_spice_netlist(&c);
    assert!(deck.contains("\nV_CLK_A first 0 PULSE("), "{deck}");
    assert!(deck.contains("\nV_CLK_A_2 second 0 PULSE("), "{deck}");
}
