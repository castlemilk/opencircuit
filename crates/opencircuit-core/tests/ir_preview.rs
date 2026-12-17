use opencircuit_core::ir_preview::{project_legacy_connectivity, ProjectionError};
use opencircuit_core::{compile_yaml, Circuit};
use serde_json::json;

const SENSOR: &str = r#"
opencircuit: v1
id: sensor-divider
name: 3.3 V sensor reference divider
components:
  V1: { type: voltage_source, value: 3.3V }
  R1: { type: resistor, value: 1k }
  R2: { type: resistor, value: 1k }
  TP1: { type: probe }
nets:
  VDD: [V1.+, R1.1]
  SENSE: [R1.2, R2.1]
  GND: [V1.-, R2.2]
"#;

fn source() -> Circuit {
    let (source, diagnostics) = compile_yaml(SENSOR).unwrap();
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    source
}

#[test]
fn low_voltage_fixture_produces_typed_unknown_domain_and_explicit_exclusions() {
    let mut source = source();
    source.revision = u64::MAX;
    let graph = project_legacy_connectivity(&source).unwrap();
    assert_eq!(graph.parts.len(), 4);
    assert_eq!(graph.nets.len(), 3);
    let encoded = serde_json::to_value(&graph).unwrap();
    assert_eq!(encoded["schema"], "opencircuit.connectivity-review/0.1");
    assert_eq!(encoded["source"]["revision"], u64::MAX.to_string());
    let sense = &encoded["nets"][1];
    assert_eq!(sense["name"], "SENSE");
    assert_eq!(sense["domain"], "unclassified_electrical");
    assert_eq!(
        sense["terminals"],
        json!([
            "legacy:terminal:73656e736f722d64697669646572:5231:32",
            "legacy:terminal:73656e736f722d64697669646572:5232:31"
        ])
    );
    assert_eq!(
        encoded["excluded"],
        json!([
            "geometry_and_library_bindings",
            "electrical_behavior_and_domain_inference",
            "hierarchy_and_constraints",
            "presentation_metadata"
        ])
    );
    let probe = graph.parts.iter().find(|p| p.designator == "TP1").unwrap();
    assert!(!probe.terminals.is_empty());
    assert!(probe
        .terminals
        .iter()
        .all(|pin| !graph.nets.iter().any(|n| n.terminals.contains(&pin.id))));
}

#[test]
fn reordered_legacy_members_produce_identical_json_without_changing_source() {
    let source = source();
    let mut reordered = source.clone();
    reordered.components.reverse();
    for comp in &mut reordered.components {
        comp.pins.reverse();
    }
    reordered.nets.reverse();
    for net in &mut reordered.nets {
        net.connections.reverse();
    }
    let freeze = reordered.clone();
    let render = |s| serde_json::to_vec(&project_legacy_connectivity(s).unwrap()).unwrap();
    assert_eq!(render(&source), render(&reordered));
    assert_eq!(reordered, freeze);
    reordered.id = "another-project".into();
    let graph = project_legacy_connectivity(&reordered).unwrap();
    assert_ne!(
        graph.nets[0].id,
        project_legacy_connectivity(&source).unwrap().nets[0].id
    );
}

#[test]
fn rejects_disagreement_unknown_endpoints_and_missing_links() {
    let mut wrong = source();
    wrong.component_mut("R1").unwrap().pins[1].net_name = "VDD".into();
    assert_eq!(
        project_legacy_connectivity(&wrong).unwrap_err(),
        ProjectionError::ConnectivityConflict {
            endpoint: "R1.2".into(),
            pin_net: "VDD".into(),
            table_net: "SENSE".into()
        }
    );
    let mut unknown = source();
    unknown.nets[0].connections.push("R999.1".into());
    assert!(matches!(
        project_legacy_connectivity(&unknown),
        Err(ProjectionError::UnknownEndpoint { .. })
    ));
    let mut missing = source();
    missing
        .nets
        .iter_mut()
        .find(|n| n.name == "SENSE")
        .unwrap()
        .connections
        .retain(|p| p != "R1.2");
    assert!(matches!(
        project_legacy_connectivity(&missing),
        Err(ProjectionError::MissingConnection { endpoint, .. }) if endpoint == "R1.2"
    ));
}

#[test]
fn rejects_duplicate_parts_nets_connections_and_ambiguous_pin_aliases() {
    let mut copy = source();
    copy.components.push(copy.components[0].clone());
    assert!(matches!(
        project_legacy_connectivity(&copy),
        Err(ProjectionError::DuplicatePart(_))
    ));

    let mut copy = source();
    copy.nets.push(copy.nets[0].clone());
    assert!(matches!(
        project_legacy_connectivity(&copy),
        Err(ProjectionError::DuplicateNet(_))
    ));

    let mut copy = source();
    let first = copy.nets[0].connections[0].clone();
    copy.nets[0].connections.push(first);
    assert!(matches!(
        project_legacy_connectivity(&copy),
        Err(ProjectionError::DuplicateConnection(_))
    ));

    let mut copy = source();
    let part = copy.component_mut("R1").unwrap();
    let mut pin = part.pins[0].clone();
    part.pins[0].name = "SIG".into();
    pin.name = "sig".into();
    part.pins.push(pin);
    assert!(matches!(
        project_legacy_connectivity(&copy),
        Err(ProjectionError::AmbiguousPin { .. })
    ));

    let mut copy = source();
    let part = copy.component_mut("R1").unwrap();
    part.id = "UNIT.X".into();
    part.pins[0].name = "1".into();
    let part = copy.component_mut("R2").unwrap();
    part.id = "UNIT".into();
    part.pins[0].name = "X.1".into();
    assert_eq!(
        project_legacy_connectivity(&copy).unwrap_err(),
        ProjectionError::AmbiguousEndpoint("UNIT.X.1".into())
    );
}

#[test]
fn all_shipped_demo_snapshots_project_without_losing_part_or_net_counts() {
    for preset in opencircuit_core::list_presets() {
        let source = opencircuit_core::load_preset(preset.id).unwrap();
        let graph = project_legacy_connectivity(&source)
            .unwrap_or_else(|error| panic!("{}: {error}", preset.id));
        assert_eq!(graph.parts.len(), source.components.len(), "{}", preset.id);
        assert_eq!(graph.nets.len(), source.nets.len(), "{}", preset.id);
    }
}
