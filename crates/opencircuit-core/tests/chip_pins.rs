//! Chips with a pin table: names in a design land on the pads the makers give them, the chip gets what it needs to
//! work, and the router reaches closely spaced pads. Pad positions are KiCad's, written out by hand.

use opencircuit_core::*;

/// A part at the middle of a board, with its pins on the given nets.
fn chip(part: &str, nets: &[(&str, &str)]) -> Circuit {
    compiled(part, nets).0
}

/// The same with what the compiler had to say about it.
fn compiled(part: &str, nets: &[(&str, &str)]) -> (Circuit, Vec<String>) {
    let mut by_net: std::collections::BTreeMap<&str, Vec<String>> = Default::default();
    for (pin, net) in nets {
        by_net.entry(net).or_default().push(format!("U1.{pin}"));
    }
    let nets: String = by_net.iter().map(|(net, pins)| format!("  {net}: [{}]\n", pins.join(", "))).collect();
    let yaml = format!(
        "opencircuit: v1\nid: chip\nname: Chip\nboard: {{ width_mm: 60, height_mm: 60, layers: 2 }}\ncomponents:\n  U1: {{ part_id: {part}, position: [0, 0] }}\nnets:\n{nets}routing: {{ auto_route: false }}\n"
    );
    compile_yaml(&yaml).unwrap()
}

/// Middles of the copper pads on `net`, from the middle of the chip.
fn pads_on(c: &Circuit, net: &str) -> Vec<(f64, f64)> {
    let o = c.component("U1").unwrap().position_mm;
    let near = |v: f64| (v * 1e4).round() / 1e4;
    let mut out: Vec<(f64, f64)> =
        board_pads(c).iter().filter(|p| p.net == net).map(|p| (near(p.position_mm.x - o.x), near(p.position_mm.y - o.y))).collect();
    out.sort_by(|a, b| a.partial_cmp(b).unwrap());
    out
}

fn faults(c: &Circuit) -> Vec<String> {
    audit_copper(c).findings.into_iter().map(|f| f.detail).collect()
}

#[test]
fn a_named_pin_is_on_the_makers_pad() {
    for (part, pin, x, y) in [
        ("esp32_wroom_32e", "3V3", -8.75, -3.99),
        ("esp32_wroom_32e", "IO18", 8.75, 4.9),
        ("esp32_wroom_32e", "GPIO18", 8.75, 4.9),
        ("esp32_c3_mini_1", "EN", -5.9, 1.6),
        ("esp32_c3_mini_1", "IO4", 0.0, 4.9),
        ("rp2040", "GPIO0", -3.4375, -2.2),
        ("rp2040", "VREG_VOUT", 1.8, -3.4375),
        ("stm32f103c8t6", "PA0", -4.1625, 1.75),
        ("bme280", "SDA", 0.325, -1.025),
        ("nrf52840_qiaa", "P0.18", 0.0, 2.75),
        ("ams1117_3v3", "VIN", -3.15, 2.3),
    ] {
        let c = chip(part, &[(pin, "SIG")]);
        let at = pads_on(&c, "SIG");
        assert!(at.len() == 1 && (at[0].0 - x).abs() < 0.001 && (at[0].1 - y).abs() < 0.001, "{part} {pin}: {at:?}");
    }
    // One pin can have several pads: a regulator's output is also its tab.
    assert_eq!(pads_on(&chip("ams1117_3v3", &[("VOUT", "OUT")]), "OUT"), [(-3.15, 0.0), (3.15, 0.0)]);
    // A supply that comes in on several pads needs naming only once.
    assert_eq!(pads_on(&chip("rp2040", &[("IOVDD", "V33")]), "V33").len(), 6);

    // A pin it doesn't have is reported, with the ones it does.
    let (c, said) = compiled("rp2040", &[("GPIO44", "SIG")]);
    assert!(pads_on(&c, "SIG").is_empty());
    assert!(said.iter().any(|d| d.contains("'GPIO44' not found on 'U1'") && d.contains("GPIO29")), "{said:?}");
}

#[test]
fn a_chip_that_can_not_work_as_wired_blocks_fabrication() {
    let c = chip("esp32_c3_mini_1", &[("GND", "GND"), ("IO4", "SIG")]);
    let said = faults(&c);
    assert!(said.iter().any(|d| d == "U1 gets no power: its supply pin 3V3 has no net."), "{said:?}");
    assert!(said.iter().any(|d| d == "U1 (ESP32-C3-MINI-1-N4) can't work as wired: its pin EN has no net."), "{said:?}");
    assert!(audit_copper(&c).blocks_fabrication());
}

#[test]
fn a_pin_only_the_simulation_has_gets_no_pad() {
    // The simulated output of a switching regulator is behind its coil, not on the chip.
    let c = chip("mp1584en", &[("+", "VOUT"), ("SW", "SWITCH"), ("GND", "GND")]);
    assert!(pads_on(&c, "VOUT").is_empty());
    assert_eq!(pads_on(&c, "SWITCH").len(), 1);
    assert_eq!(pads_on(&c, "GND").len(), 2, "the pin and the pad under the chip");
}

#[test]
fn the_large_pad_under_a_chip_gets_its_solder_through_several_openings() {
    let c = chip("esp32_s3_wroom_1", &[("GND", "GND")]);
    let pad = board_pads(&c).into_iter().find(|p| p.size_mm.x > 3.0 && p.size_mm.y > 3.0).expect("pad under the module");
    let openings = pad.stencil();
    assert_eq!(openings.len(), 9);
    let share = openings.iter().map(|o| o.size_mm.x * o.size_mm.y).sum::<f64>() / (pad.size_mm.x * pad.size_mm.y);
    assert!((0.5..0.8).contains(&share), "{share}");
    // Both files say the same: nine openings in the paste, one whole pad in the copper.
    let kicad = export_kicad_pcb(&c);
    assert_eq!(kicad.matches("(layers \"F.Paste\")").count(), 9);
    let paste = generate_cam_package(&c).files.into_iter().find(|f| f.filename.ends_with(".gtp")).unwrap().content;
    assert_eq!(paste.matches("D03*").count(), 40 + 9);
}

#[test]
fn chips_come_back_from_kicad_with_their_pins() {
    let nets = [("3V3", "VCC"), ("GND", "GND"), ("EN", "CHIP_EN"), ("IO4", "PWM"), ("TXD0", "TX"), ("IO19", "USB")];
    let c = chip("esp32_c3_mini_1", &nets);
    for back in [import_kicad_pcb(&export_kicad_pcb(&c)).unwrap(), import_kicad_sch(&export_kicad_sch(&c)).unwrap()] {
        let u1 = back.component("U1").unwrap();
        assert_eq!((u1.part_number.as_str(), u1.kind), ("ESP32-C3-MINI-1-N4", ComponentKind::Clock));
        for (pin, net) in nets {
            assert_eq!(pads_on(&back, net), pads_on(&c, net), "{pin}");
        }
    }
}

/// A chip with its supply, ground and must-have pins wired to parts round it, so the router has to reach all of them.
fn wired(part: &str, supply: &str, ground: &str, tied: &str) -> Circuit {
    let pins = |names: &str| names.split_whitespace().map(|p| format!(", U1.{p}")).collect::<String>();
    let yaml = format!(
        "opencircuit: v1\nid: wired\nname: Wired\nboard: {{ width_mm: 70, height_mm: 60, layers: 2, style: pcb, gnd_copper_pour: true }}\nsources:\n  V1: {{ kind: dc, voltage: 3.3V, position: [-28, 0] }}\ncomponents:\n  U1: {{ part_id: {part}, position: [0, 0] }}\n  C1: {{ type: capacitor, value: 100nF, footprint: smd0603, position: [-14, -14] }}\n  R1: {{ type: resistor, value: 10kohm, footprint: smd0603, position: [20, -20] }}\nnets:\n  VCC: [V1.+, C1.+, R1.2{}]\n  GND: [V1.-, C1.-{}]\n  TIED: [R1.1{}]\n",
        pins(supply),
        pins(ground),
        pins(tied)
    );
    compile_yaml(&yaml).unwrap().0
}

#[test]
fn the_router_reaches_the_pins_of_fine_pitch_chips() {
    for (part, supply, ground, tied) in [
        ("rp2040", "IOVDD DVDD ADC_AVDD VREG_IN USB_VDD", "GND", "TESTEN GPIO0"),
        ("stm32f103c8t6", "VDD VDDA VBAT", "VSS VSSA", "PA8"),
        ("stm32f405rgt6", "VDD VDDA VBAT", "VSS VSSA", "VCAP_1 VCAP_2"),
        ("bme280", "VDD VDDIO", "GND", "SDA SCL"),
        ("ina219", "VS", "GND", "IN+ IN- SDA SCL"),
        ("esp32_c3_mini_1", "3V3", "GND", "EN"),
    ] {
        let c = wired(part, supply, ground, tied);
        assert_eq!(faults(&c), Vec::<String>::new(), "{part}");
        assert_eq!(run_drc_erc(&c, None).error_count, 0, "{part}");
        // The narrow stretches are short, so none of them counts as a supply track that is too thin, except where the
        // whole way is.
        let pads = board_pads(&c);
        for t in c.traces.iter().filter(|t| t.net_name == "VCC" && t.width_mm < 0.6 && t.width_mm > 0.2) {
            let long: f64 = t.points_mm.windows(2).map(|s| s[0].dist(s[1])).sum();
            let from_pad = pads.iter().any(|p| t.points_mm.iter().any(|q| q.dist(p.position_mm) < 0.001));
            assert!(from_pad && long < 4.5, "{part}: {long:.2} mm at {:.2} mm", t.width_mm);
        }
    }
}

#[test]
fn widening_supply_tracks_never_closes_a_gap() {
    let mut c = wired("stm32f103c8t6", "VDD VDDA VBAT", "VSS VSSA", "PA8");
    for t in c.traces.iter_mut().filter(|t| t.net_name == "VCC") {
        t.width_mm = t.width_mm.min(0.2);
    }
    let rules = resolve_design_rules_for_circuit(&c);
    auto_fix_drc_with_rules(&mut c, None, &rules);
    assert!(c.traces.iter().any(|t| t.net_name == "VCC" && t.width_mm >= 0.6), "tracks with room are widened");
    assert_eq!(faults(&c), Vec::<String>::new());
}

#[test]
fn only_the_antenna_of_a_module_may_reach_into_an_antenna_keepout() {
    let zone = |y: f64| KeepoutZone {
        id: "KO1".into(),
        label: "Antenna".into(),
        kind: KeepoutKind::RfAntenna,
        center_mm: Vec2::new(0.0, y),
        width_mm: 20.0,
        height_mm: 8.0,
    };
    let intrudes = |part: &str, y: f64| {
        let mut c = chip(part, &[]);
        c.board.keepouts.push(zone(y));
        run_drc_erc(&c, None).violations.iter().any(|v| v.code == "DRC-301")
    };
    assert!(!intrudes("esp32_c3_mini_1", -10.0));
    assert!(intrudes("esp32_c3_mini_1", -7.0), "its pads are in the zone");
    assert!(intrudes("stm32f103c8t6", -7.0), "a chip without an antenna has no business there");
}

#[test]
fn the_esp32_example_is_ready_to_order() {
    let c = compile_yaml(include_str!("../../../sdks/yaml/examples/esp32_4layer_driver.oc.yaml")).unwrap().0;
    assert_eq!(faults(&c), Vec::<String>::new());
    assert_eq!(run_drc_erc(&c, None).error_count, 0);
}

#[test]
fn the_catalogue_lists_a_chips_own_pins() {
    let pins = find_catalog_part("esp32_c3_mini_1").unwrap().pins;
    let pin = |name: &str| pins.iter().find(|p| p.name == name).unwrap_or_else(|| panic!("no {name}"));
    assert_eq!((pin("IO18").number, pin("IO18").description.as_str()), (26, "Pad 26, also called USB_D-."));
    assert_eq!((pin("EN").number, pin("EN").description.as_str()), (8, "Pad 8. Has to be connected."));
    assert_eq!(pin("3V3").pin_type, "Power In");
    // Every listed name works in a design, and every catalogue part still makes a valid spec.
    for part in component_catalog() {
        let c = chip(&part.part_id, &[]);
        let mut u1 = c.component("U1").unwrap().clone();
        for pin in part.pins.iter().filter(|_| chip_outline(&u1).is_some()).map(|p| p.name.clone()).collect::<Vec<_>>() {
            assert!(footprints::pin_for_name(&mut u1, &pin).is_some(), "{} {pin}", part.part_id);
        }
        let report = validate_component_spec(&ComponentSpec::from_catalog_part(&part));
        assert!(report.valid, "{}: {report:?}", part.part_id);
    }
}

#[test]
fn the_3d_view_draws_the_real_body() {
    let of = |part: &str| chip_outline(chip(part, &[]).component("U1").unwrap()).unwrap();
    let module = of("esp32_c3_mini_1");
    assert_eq!((module.middle_mm, module.half_mm), (Vec2::new(0.0, -2.7), Vec2::new(6.6, 8.3)));
    let near = |v: Vec2, x: f64, y: f64| (v.x - x).abs() < 0.35 && (v.y - y).abs() < 0.35;
    assert!(near(of("stm32f103c8t6").half_mm, 3.5, 3.5), "{:?}", of("stm32f103c8t6").half_mm);
    assert!(near(of("ne555").half_mm, 1.95, 2.45), "{:?}", of("ne555").half_mm);
    assert_eq!(of("rp2040").leads.len(), 56);
}

#[test]
fn all_100_catalog_parts_have_measured_land_patterns_and_usb4105_emits_g85_slots() {
    let catalog = component_catalog();
    assert_eq!(catalog.len(), 100);
    for part in &catalog {
        let c = chip(&part.part_id, &[]);
        let comp = c.component("U1").unwrap();
        let pat = footprints::land_pattern(comp).unwrap_or_else(|e| panic!("Catalog part {} ({}) unsettled: {e}", part.part_id, part.mpn));
        assert!(!pat.lands.is_empty(), "{} has empty lands", part.part_id);
    }
    // Verify USB4105-GF-A emits 4 G85 routed shield slots in Excellon and passes drill readback check
    let usb = chip("usb4105_5v", &[("VBUS", "VBUS"), ("GND", "GND"), ("SHIELD", "GND")]);
    let drl = export_excellon_drill(&usb);
    let g85_count = drl.lines().filter(|l| l.contains("G85")).count();
    assert_eq!(g85_count, 4, "USB4105-GF-A must emit 4 G85 shield slots, got {g85_count}:\n{drl}");
    let npth = export_excellon_drill_unplated(&usb);
    let drill_faults = check_drill_files(&usb, &drl, npth.as_deref());
    assert!(drill_faults.is_empty(), "USB4105-GF-A drill check failed: {drill_faults:?}");
}
