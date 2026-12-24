use crate::autorouter::autoroute_board;
use crate::library::make_component;
use crate::model::*;

#[derive(Debug, Clone)]
pub struct PresetMetadata {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub category: &'static str,
}

pub fn list_presets() -> Vec<PresetMetadata> {
    vec![
        PresetMetadata {
            id: "mosfet_led_driver",
            name: "MOSFET PWM LED Driver & Power Stage",
            description: "12V power bus with PWM gate oscillator, IRLZ44N power N-MOSFET, multi-spectral LED array, bulk electrolytic decoupling, and current-limiting resistors.",
            category: "Power & Optoelectronics",
        },
        PresetMetadata {
            id: "rlc_opamp_filter",
            name: "RLC Active Filter & Op-Amp Stage",
            description: "AC/Sine excitation driving a shielded inductor LC resonator into an LM358 non-inverting amplifier stage and status indicator.",
            category: "Analog & Signal Processing",
        },
        PresetMetadata {
            id: "cmos_logic_clock",
            name: "Mixed-Signal CMOS Logic Clock & Indicator",
            description: "Dual-phase clock sources driving 74HC CMOS XOR, AND, and NAND gates coupled to analog LED output drivers.",
            category: "Mixed-Signal & Digital",
        },
        PresetMetadata {
            id: "thermal_stress_array",
            name: "Thermal Stress & Power Shunt Bench",
            description: "24V high-current power rail driving low-ohm shunt resistors and power MOSFET switching stages — designed to showcase live thermal blackbody plumes & fault alerts.",
            category: "Thermal & Power Lab",
        },
        PresetMetadata {
            id: "buck_converter_stage",
            name: "12V→5V Buck Power Stage & LC Filter",
            description: "PWM high-side MOSFET switching stage with Schottky catch diode, shielded power inductor, bulk output capacitor, and load monitor LED.",
            category: "Power Conversion",
        },
        PresetMetadata {
            id: "bjt_amplifier_stage",
            name: "Common-Emitter 2N2222 BJT Gain Stage",
            description: "Voltage-divider biased NPN BJT amplifier with emitter degeneration, AC coupling, and output indicator stage.",
            category: "Discrete Semiconductors",
        },
        PresetMetadata {
            id: "wheatstone_sensor_bridge",
            name: "Precision Wheatstone Sensor Bridge & Amp",
            description: "Balanced resistive sensor bridge feeding an LM358 differential conditioning stage with live signal output LED.",
            category: "Instrumentation & Sensors",
        },
        PresetMetadata {
            id: "dual_rc_cascade",
            name: "2nd-Order Cascaded RC Filter & Switch Lab",
            description: "Square-wave generator feeding a two-stage RC low-pass filter with an interactive load switch and voltage indicator LED.",
            category: "Signal Conditioning",
        },
        PresetMetadata {
            id: "h_bridge_switch_bench",
            name: "Interactive 3-Switch Power & Direction Bench",
            description: "12V power rail with live toggleable Master Enable, Channel A, and Channel B tactile switches driving dual MOSFET power stages and spectral load LEDs.",
            category: "Interactive Controls",
        },
        PresetMetadata {
            id: "breadboard_logic_switches",
            name: "Breadboard 3-Switch CMOS Logic Lab",
            description: "830-tie solderless breadboard with three live toggle switches (IN A, IN B, OVERRIDE) driving 74HC XOR, AND, and OR logic gates with live LED truth-table indicators.",
            category: "Interactive Controls",
        },
        PresetMetadata {
            id: "mixed_signal_pvt_dft",
            name: "Mixed-Signal Schmitt Sensor + PVT/DFT Suite",
            description: "Full Spec v2/Pillar 8 showcase: 3.3V analog sensor filter -> active Schmitt trigger bridge -> 5V digital status stage with 3 ENIG gold ICT/DSO testpoints, GND pour zone, PVT corners, Monte Carlo Cpk, and AC Bode checks.",
            category: "Mixed-Signal & Verification",
        },
    ]
}

pub fn load_preset(preset_id: &str) -> Option<Circuit> {
    load_preset_inner(preset_id, true)
}

/// Builds a preset circuit with components, nets, and board metadata without running the autorouter.
/// Used for instant preset catalog listing in Studio, MCP, and CLI startup.
pub fn load_preset_unrouted(preset_id: &str) -> Option<Circuit> {
    load_preset_inner(preset_id, false)
}

fn load_preset_inner(preset_id: &str, route: bool) -> Option<Circuit> {
    match preset_id {
        "mosfet_led_driver" => Some(build_mosfet_led_driver_inner(route)),
        "rlc_opamp_filter" => Some(build_rlc_opamp_filter_inner(route)),
        "cmos_logic_clock" => Some(build_cmos_logic_clock_inner(route)),
        "thermal_stress_array" => Some(build_thermal_stress_array_inner(route)),
        "buck_converter_stage" => Some(build_buck_converter_stage_inner(route)),
        "bjt_amplifier_stage" => Some(build_bjt_amplifier_stage_inner(route)),
        "wheatstone_sensor_bridge" => Some(build_wheatstone_sensor_bridge_inner(route)),
        "dual_rc_cascade" => Some(build_dual_rc_cascade_inner(route)),
        "h_bridge_switch_bench" => Some(build_h_bridge_switch_bench_inner(route)),
        "breadboard_logic_switches" => Some(build_breadboard_logic_switches_inner(route)),
        "mixed_signal_pvt_dft" => Some(build_mixed_signal_pvt_dft_inner(route)),
        _ => None,
    }
}

fn finish_preset(mut c: Circuit, route: bool) -> Circuit {
    if route {
        autoroute_board(&mut c);
    } else {
        c.rebuild_nets_from_pins();
    }
    c
}

fn bind_pin(comp: &mut Component, pin_name: &str, net: &str) {
    if let Some(p) = comp
        .pins
        .iter_mut()
        .find(|p| p.name.eq_ignore_ascii_case(pin_name))
    {
        p.net_name = net.to_string();
    }
}

/// Showcase #1: MOSFET PWM LED Driver Board (Obsidian Matte PCB + Multi-color glowing LEDs!)
pub fn build_mosfet_led_driver() -> Circuit {
    build_mosfet_led_driver_inner(true)
}

fn build_mosfet_led_driver_inner(route: bool) -> Circuit {
    let mut c = Circuit::new("preset-mosfet-led-driver", "MOSFET PWM LED Driver");
    c.description = "12V power bus with PWM gate drive, IRLZ44N power N-MOSFET low-side switch, 4-channel spectral LED bank, bulk decoupling, and power telemetry.".into();
    c.board = BoardConfig {
        width_mm: 96.0,
        height_mm: 64.0,
        thickness_mm: 1.6,
        solder_mask: SolderMaskColor::MatteObsidian,
        layer_count: 4,
        ambient_temp_c: 25.0,
        silkscreen_title: "OC-DRV-01  PWM MOSFET LED BENCH".into(),
        gnd_copper_pour: false,
        style: BoardStyle::Pcb,
        ..Default::default()
    };

    // 12V main supply
    let mut v1 = make_component("V1", ComponentKind::VoltageSource, Vec2::new(-38.0, -14.0));
    v1.label = "12V BUS".into();
    v1.params.primary_value = 12.0;
    v1.params.waveform = WaveformKind::Dc;
    bind_pin(&mut v1, "+", "VCC_12V");
    bind_pin(&mut v1, "-", "GND");

    // Bulk electrolytic capacitor on 12V rail
    let mut c1 = make_component("C1", ComponentKind::Capacitor, Vec2::new(-24.0, -14.0));
    c1.label = "470µF".into();
    c1.params.primary_value = 470e-6;
    c1.params.parasitics.esr_ohms = 0.12;
    bind_pin(&mut c1, "+", "VCC_12V");
    bind_pin(&mut c1, "-", "GND");

    // PWM Gate Oscillator (5V, 3Hz smooth visible pulse for interactive bench!)
    let mut clk = make_component("CLK1", ComponentKind::Clock, Vec2::new(-38.0, 14.0));
    clk.label = "PWM 3Hz".into();
    clk.params.primary_value = 5.0;
    clk.params.secondary_value = 3.0;
    clk.params.duty_cycle = 0.58;
    clk.params.waveform = WaveformKind::Pwm;
    bind_pin(&mut clk, "+", "PWM_RAW");
    bind_pin(&mut clk, "-", "GND");

    // Gate drive resistor (100 Ohm)
    let mut rg = make_component("R1", ComponentKind::Resistor, Vec2::new(-22.0, 14.0));
    rg.label = "100Ω".into();
    rg.params.primary_value = 100.0;
    bind_pin(&mut rg, "1", "PWM_RAW");
    bind_pin(&mut rg, "2", "GATE");

    // Gate pull-down resistor (10k)
    let mut rpd = make_component("R2", ComponentKind::Resistor, Vec2::new(-12.0, 22.0));
    rpd.label = "10kΩ".into();
    rpd.params.primary_value = 10_000.0;
    bind_pin(&mut rpd, "1", "GATE");
    bind_pin(&mut rpd, "2", "GND");

    // Power N-MOSFET low-side switch
    let mut q1 = make_component("Q1", ComponentKind::MosfetN, Vec2::new(-4.0, 8.0));
    q1.label = "IRLZ44N".into();
    q1.params.primary_value = 2.0; // Vth
    q1.params.secondary_value = 0.05; // Rds_on
    q1.params.gain = 1.2;
    q1.params.thermal.r_theta_ja = 58.0;
    bind_pin(&mut q1, "G", "GATE");
    bind_pin(&mut q1, "D", "DRAIN");
    bind_pin(&mut q1, "S", "SHUNT");

    // Current sense shunt resistor (2.2 Ohm) on MOSFET source
    let mut rshunt = make_component("R3", ComponentKind::Resistor, Vec2::new(-1.0, 22.0));
    rshunt.label = "2.2Ω SHUNT".into();
    rshunt.footprint = PackageFootprint::AxialTht;
    rshunt.params.primary_value = 2.2;
    rshunt.params.thermal.r_theta_ja = 90.0;
    rshunt.params.thermal.rated_power_w = 1.0;
    bind_pin(&mut rshunt, "1", "SHUNT");
    bind_pin(&mut rshunt, "2", "GND");

    // Flyback / clamp diode across load rail
    let mut d1 = make_component("D1", ComponentKind::Diode, Vec2::new(-8.0, -14.0));
    d1.label = "1N5819".into();
    d1.params.primary_value = 0.45;
    bind_pin(&mut d1, "A", "DRAIN");
    bind_pin(&mut d1, "K", "VCC_12V");

    // 4-Channel Multi-Spectral LED Bank (Amber, Cyan, Emerald, Crimson).
    // R5 and R7 sit a row below: in line with the LEDs there is no room for them.
    let led_specs = [
        ("LED1", "R4", "ANODE_1", (12.0, -18.0), (24.0, -18.0), 220.0, 2.1, ColorRgba::rgb(1.0, 0.58, 0.06), "AMBER"),
        ("LED2", "R5", "ANODE_2", (31.0, -11.0), (36.0, -18.0), 200.0, 3.0, ColorRgba::rgb(0.06, 0.88, 1.0), "CYAN"),
        ("LED3", "R6", "ANODE_3", (12.0, 14.0), (24.0, 14.0), 180.0, 2.8, ColorRgba::rgb(0.12, 0.98, 0.42), "EMERALD"),
        ("LED4", "R7", "ANODE_4", (31.0, 21.0), (36.0, 14.0), 150.0, 2.0, ColorRgba::rgb(1.0, 0.16, 0.14), "CRIMSON"),
    ];

    let mut comps = vec![v1, c1, clk, rg, rpd, q1, rshunt, d1];

    for (led_id, res_id, mid_net, res_at, led_at, r_val, vf, col, tag) in led_specs {
        let mut r = make_component(res_id, ComponentKind::Resistor, Vec2::new(res_at.0, res_at.1));
        r.label = format!("{r_val:.0}Ω");
        r.params.primary_value = r_val;
        r.params.thermal.r_theta_ja = 140.0;
        bind_pin(&mut r, "1", "VCC_12V");
        bind_pin(&mut r, "2", mid_net);

        let mut led = make_component(led_id, ComponentKind::Led, Vec2::new(led_at.0, led_at.1));
        led.label = tag.into();
        led.params.primary_value = vf;
        led.params.emission_color = col;
        bind_pin(&mut led, "A", mid_net);
        bind_pin(&mut led, "K", "DRAIN");

        comps.push(r);
        comps.push(led);
    }

    // Always-on power-good indicator LED directly on 12V bus
    let mut r_pg = make_component("R8", ComponentKind::Resistor, Vec2::new(-16.0, -24.0));
    r_pg.label = "470Ω".into();
    r_pg.params.primary_value = 470.0;
    bind_pin(&mut r_pg, "1", "VCC_12V");
    bind_pin(&mut r_pg, "2", "PG_ANODE");

    let mut led_pg = make_component("LED5", ComponentKind::Led, Vec2::new(-2.0, -24.0));
    led_pg.label = "PWR OK".into();
    led_pg.params.primary_value = 2.6;
    led_pg.params.emission_color = ColorRgba::rgb(0.15, 0.95, 0.55);
    bind_pin(&mut led_pg, "A", "PG_ANODE");
    bind_pin(&mut led_pg, "K", "GND");

    comps.push(r_pg);
    comps.push(led_pg);

    c.components = comps;
    finish_preset(c, route)
}

/// Showcase #2: RLC Low-Pass Filter & LM358 Non-Inverting Op-Amp Stage
pub fn build_rlc_opamp_filter() -> Circuit {
    build_rlc_opamp_filter_inner(true)
}

fn build_rlc_opamp_filter_inner(route: bool) -> Circuit {
    let mut c = Circuit::new("preset-rlc-opamp-filter", "RLC Active Filter & Op-Amp");
    c.description = "2Vpp sine excitation driving a second-order LC filter into an LM358 non-inverting 3.2x gain amplifier with output load and peak LED indicator.".into();
    c.board = BoardConfig {
        width_mm: 94.0,
        height_mm: 60.0,
        thickness_mm: 1.6,
        solder_mask: SolderMaskColor::Emerald,
        layer_count: 4,
        ambient_temp_c: 25.0,
        silkscreen_title: "OC-ANA-02  RLC FILTER + LM358".into(),
        gnd_copper_pour: false,
        style: BoardStyle::Pcb,
        ..Default::default()
    };

    let mut vin = make_component("V1", ComponentKind::VoltageSource, Vec2::new(-36.0, 0.0));
    vin.label = "2V SINE".into();
    vin.params.primary_value = 1.5;
    vin.params.secondary_value = 12.0; // 12 Hz visible in interactive scope
    vin.params.offset_value = 2.0;
    vin.params.waveform = WaveformKind::Sine;
    bind_pin(&mut vin, "+", "VIN");
    bind_pin(&mut vin, "-", "GND");

    let mut r_in = make_component("R1", ComponentKind::Resistor, Vec2::new(-22.0, -10.0));
    r_in.label = "47Ω".into();
    r_in.params.primary_value = 47.0;
    bind_pin(&mut r_in, "1", "VIN");
    bind_pin(&mut r_in, "2", "L_IN");

    let mut l1 = make_component("L1", ComponentKind::Inductor, Vec2::new(-8.0, -10.0));
    l1.label = "47mH".into();
    l1.params.primary_value = 47e-3;
    l1.params.parasitics.esr_ohms = 1.2;
    bind_pin(&mut l1, "1", "L_IN");
    bind_pin(&mut l1, "2", "FILT");

    let mut c1 = make_component("C1", ComponentKind::Capacitor, Vec2::new(-8.0, 12.0));
    c1.label = "100µF".into();
    c1.params.primary_value = 100e-6;
    bind_pin(&mut c1, "+", "FILT");
    bind_pin(&mut c1, "-", "GND");

    let mut u1 = make_component("U1", ComponentKind::OpAmp, Vec2::new(10.0, 0.0));
    u1.label = "LM358".into();
    u1.params.primary_value = 20_000.0;
    u1.params.secondary_value = 12.0;
    u1.params.offset_value = 0.0;
    bind_pin(&mut u1, "IN+", "FILT");
    bind_pin(&mut u1, "IN-", "FB");
    bind_pin(&mut u1, "OUT", "VOUT");
    bind_pin(&mut u1, "V+", "VCC");
    bind_pin(&mut u1, "V-", "GND");

    // The LM358 takes its power from here; the signal path doesn't use it.
    let mut vcc = make_component("V2", ComponentKind::VoltageSource, Vec2::new(-36.0, 16.0));
    vcc.label = "12V VCC".into();
    vcc.params.primary_value = 12.0;
    bind_pin(&mut vcc, "+", "VCC");
    bind_pin(&mut vcc, "-", "GND");

    let mut r_fb = make_component("R2", ComponentKind::Resistor, Vec2::new(10.0, 18.0));
    r_fb.label = "2.2kΩ".into();
    r_fb.params.primary_value = 2200.0;
    bind_pin(&mut r_fb, "1", "VOUT");
    bind_pin(&mut r_fb, "2", "FB");

    let mut r_g = make_component("R3", ComponentKind::Resistor, Vec2::new(-2.0, 18.0));
    r_g.label = "1kΩ".into();
    r_g.params.primary_value = 1000.0;
    bind_pin(&mut r_g, "1", "FB");
    bind_pin(&mut r_g, "2", "GND");

    let mut r_load = make_component("R4", ComponentKind::Resistor, Vec2::new(26.0, -10.0));
    r_load.label = "220Ω".into();
    r_load.params.primary_value = 220.0;
    bind_pin(&mut r_load, "1", "VOUT");
    bind_pin(&mut r_load, "2", "LED_A");

    let mut led = make_component("LED1", ComponentKind::Led, Vec2::new(36.0, -10.0));
    led.label = "SIG OUT".into();
    led.params.primary_value = 2.2;
    led.params.emission_color = ColorRgba::rgb(0.10, 0.85, 1.0);
    bind_pin(&mut led, "A", "LED_A");
    bind_pin(&mut led, "K", "GND");

    let mut r_term = make_component("R5", ComponentKind::Resistor, Vec2::new(28.0, 12.0));
    r_term.label = "1kΩ LOAD".into();
    r_term.params.primary_value = 1000.0;
    bind_pin(&mut r_term, "1", "VOUT");
    bind_pin(&mut r_term, "2", "GND");

    c.components = vec![vin, r_in, l1, c1, u1, r_fb, r_g, r_load, led, r_term, vcc];
    finish_preset(c, route)
}

/// Showcase #3: Mixed-Signal CMOS Logic Clock & LED Driver
pub fn build_cmos_logic_clock() -> Circuit {
    build_cmos_logic_clock_inner(true)
}

fn build_cmos_logic_clock_inner(route: bool) -> Circuit {
    let mut c = Circuit::new("preset-cmos-logic-clock", "Mixed-Signal CMOS Logic Array");
    c.description = "Dual asynchronous clocks feeding 74HC CMOS XOR, AND, and NAND gates with analog LED output stages.".into();
    c.board = BoardConfig {
        width_mm: 96.0,
        height_mm: 62.0,
        thickness_mm: 1.6,
        solder_mask: SolderMaskColor::Cobalt,
        layer_count: 4,
        ambient_temp_c: 25.0,
        silkscreen_title: "OC-DIG-03  74HC MIXED-SIGNAL".into(),
        gnd_copper_pour: false,
        style: BoardStyle::Pcb,
        ..Default::default()
    };

    let mut clk_a = make_component("CLK1", ComponentKind::Clock, Vec2::new(-38.0, -14.0));
    clk_a.label = "CLK A 2Hz".into();
    clk_a.params.primary_value = 5.0;
    clk_a.params.secondary_value = 2.0;
    clk_a.params.duty_cycle = 0.5;
    clk_a.params.waveform = WaveformKind::Square;
    bind_pin(&mut clk_a, "+", "CLK_A");
    bind_pin(&mut clk_a, "-", "GND");

    let mut clk_b = make_component("CLK2", ComponentKind::Clock, Vec2::new(-38.0, 14.0));
    clk_b.label = "CLK B 5Hz".into();
    clk_b.params.primary_value = 5.0;
    clk_b.params.secondary_value = 5.0;
    clk_b.params.duty_cycle = 0.5;
    clk_b.params.waveform = WaveformKind::Square;
    bind_pin(&mut clk_b, "+", "CLK_B");
    bind_pin(&mut clk_b, "-", "GND");

    let mut u_xor = make_component("U1", ComponentKind::LogicXor, Vec2::new(-8.0, -16.0));
    u_xor.label = "74HC86 XOR".into();
    bind_pin(&mut u_xor, "A", "CLK_A");
    bind_pin(&mut u_xor, "B", "CLK_B");
    bind_pin(&mut u_xor, "Y", "OUT_XOR");

    let mut u_and = make_component("U2", ComponentKind::LogicAnd, Vec2::new(-8.0, 0.0));
    u_and.label = "74HC08 AND".into();
    bind_pin(&mut u_and, "A", "CLK_A");
    bind_pin(&mut u_and, "B", "CLK_B");
    bind_pin(&mut u_and, "Y", "OUT_AND");

    let mut u_nand = make_component("U3", ComponentKind::LogicNand, Vec2::new(-8.0, 16.0));
    u_nand.label = "74HC00 NAND".into();
    bind_pin(&mut u_nand, "A", "CLK_A");
    bind_pin(&mut u_nand, "B", "CLK_B");
    bind_pin(&mut u_nand, "Y", "OUT_NAND");

    // Supply for the three gate chips, whose VCC pins start on this net.
    let mut v5 = make_component("V1", ComponentKind::VoltageSource, Vec2::new(-38.0, 0.0));
    v5.label = "5V VCC".into();
    v5.params.primary_value = 5.0;
    bind_pin(&mut v5, "+", "VCC");
    bind_pin(&mut v5, "-", "GND");

    let mut comps = vec![clk_a, clk_b, u_xor, u_and, u_nand, v5];

    let outs = [
        ("R1", "LED1", "OUT_XOR", "L1_A", -16.0, ColorRgba::rgb(0.08, 0.88, 1.0), "XOR"),
        ("R2", "LED2", "OUT_AND", "L2_A", 0.0, ColorRgba::rgb(0.15, 0.98, 0.42), "AND"),
        ("R3", "LED3", "OUT_NAND", "L3_A", 16.0, ColorRgba::rgb(1.0, 0.52, 0.08), "NAND"),
    ];

    for (rid, lid, src, mid, y, col, tag) in outs {
        let mut r = make_component(rid, ComponentKind::Resistor, Vec2::new(14.0, y));
        r.label = "180Ω".into();
        r.params.primary_value = 180.0;
        bind_pin(&mut r, "1", src);
        bind_pin(&mut r, "2", mid);

        let mut led = make_component(lid, ComponentKind::Led, Vec2::new(30.0, y));
        led.label = tag.into();
        led.params.primary_value = 2.0;
        led.params.emission_color = col;
        bind_pin(&mut led, "A", mid);
        bind_pin(&mut led, "K", "GND");

        comps.push(r);
        comps.push(led);
    }

    c.components = comps;
    finish_preset(c, route)
}

/// Showcase #4: High-Power Shunt & Thermal Dissipation Lab
pub fn build_thermal_stress_array() -> Circuit {
    build_thermal_stress_array_inner(true)
}

fn build_thermal_stress_array_inner(route: bool) -> Circuit {
    let mut c = Circuit::new("preset-thermal-stress-array", "Thermal Stress & Power Bench");
    c.description = "24V high-current bus driving power shunt resistors and a hot MOSFET switching stage to demonstrate live thermal gradients and over-temp telemetry.".into();
    c.board = BoardConfig {
        width_mm: 92.0,
        height_mm: 64.0,
        thickness_mm: 2.0,
        solder_mask: SolderMaskColor::Crimson,
        layer_count: 4,
        ambient_temp_c: 26.0,
        silkscreen_title: "OC-THM-04  24V THERMAL BENCH".into(),
        gnd_copper_pour: false,
        style: BoardStyle::Pcb,
        ..Default::default()
    };

    let mut v1 = make_component("V1", ComponentKind::VoltageSource, Vec2::new(-36.0, 0.0));
    v1.label = "24V PWR".into();
    v1.params.primary_value = 24.0;
    v1.params.waveform = WaveformKind::Dc;
    bind_pin(&mut v1, "+", "VIN_24V");
    bind_pin(&mut v1, "-", "GND");

    let mut c1 = make_component("C1", ComponentKind::Capacitor, Vec2::new(-22.0, -14.0));
    c1.label = "1000µF".into();
    c1.params.primary_value = 1000e-6;
    bind_pin(&mut c1, "+", "VIN_24V");
    bind_pin(&mut c1, "-", "GND");

    // Hot power bank: three parallel low-ohm shunt resistors carrying high current
    let mut r1 = make_component("R1", ComponentKind::Resistor, Vec2::new(0.0, -18.0));
    r1.label = "33Ω 3W".into();
    r1.footprint = PackageFootprint::AxialTht;
    r1.params.primary_value = 33.0;
    r1.params.thermal = ThermalSpec {
        r_theta_ja: 48.0,
        thermal_capacitance: 0.12,
        max_temp_c: 135.0,
        rated_power_w: 3.0,
    };
    bind_pin(&mut r1, "1", "VIN_24V");
    bind_pin(&mut r1, "2", "HOT_BUS");

    let mut r2 = make_component("R2", ComponentKind::Resistor, Vec2::new(0.0, 0.0));
    r2.label = "22Ω HOT".into();
    r2.footprint = PackageFootprint::AxialTht;
    r2.params.primary_value = 22.0;
    r2.params.thermal = ThermalSpec {
        r_theta_ja: 60.0,
        thermal_capacitance: 0.10,
        max_temp_c: 115.0,
        rated_power_w: 2.0,
    };
    bind_pin(&mut r2, "1", "VIN_24V");
    bind_pin(&mut r2, "2", "HOT_BUS");

    let mut r3 = make_component("R3", ComponentKind::Resistor, Vec2::new(0.0, 18.0));
    r3.label = "47Ω".into();
    r3.footprint = PackageFootprint::Smd1206;
    r3.params.primary_value = 47.0;
    r3.params.thermal = ThermalSpec {
        r_theta_ja: 110.0,
        thermal_capacitance: 0.05,
        max_temp_c: 120.0,
        rated_power_w: 0.5,
    };
    bind_pin(&mut r3, "1", "VIN_24V");
    bind_pin(&mut r3, "2", "HOT_BUS");

    // Load resistor to ground
    let mut r4 = make_component("R4", ComponentKind::Resistor, Vec2::new(22.0, 0.0));
    r4.label = "15Ω LOAD".into();
    r4.footprint = PackageFootprint::AxialTht;
    r4.params.primary_value = 15.0;
    r4.params.thermal = ThermalSpec {
        r_theta_ja: 35.0,
        thermal_capacitance: 0.15,
        max_temp_c: 140.0,
        rated_power_w: 5.0,
    };
    bind_pin(&mut r4, "1", "HOT_BUS");
    bind_pin(&mut r4, "2", "GND");

    // Hot status LED
    let mut r_led = make_component("R5", ComponentKind::Resistor, Vec2::new(22.0, -18.0));
    r_led.label = "1kΩ".into();
    r_led.params.primary_value = 1000.0;
    bind_pin(&mut r_led, "1", "HOT_BUS");
    bind_pin(&mut r_led, "2", "WARN_A");

    let mut led = make_component("LED1", ComponentKind::Led, Vec2::new(34.0, -18.0));
    led.label = "HOT BUS".into();
    led.params.primary_value = 2.0;
    led.params.emission_color = ColorRgba::rgb(1.0, 0.18, 0.06);
    bind_pin(&mut led, "A", "WARN_A");
    bind_pin(&mut led, "K", "GND");

    c.components = vec![v1, c1, r1, r2, r3, r4, r_led, led];
    finish_preset(c, route)
}

/// Showcase #5: 12V->5V Buck Power Stage & LC Filter
pub fn build_buck_converter_stage() -> Circuit {
    build_buck_converter_stage_inner(true)
}

fn build_buck_converter_stage_inner(route: bool) -> Circuit {
    let mut c = Circuit::new("preset-buck-converter", "12V→5V Buck Power Stage");
    c.description = "PWM switching buck converter stage with Schottky catch diode, 22mH shielded power inductor, 470µF output cap, and 5V rail status LED.".into();
    c.board = BoardConfig {
        width_mm: 96.0,
        height_mm: 62.0,
        thickness_mm: 1.6,
        solder_mask: SolderMaskColor::AmberPolyimide,
        layer_count: 4,
        ambient_temp_c: 25.0,
        silkscreen_title: "OC-PWR-05  BUCK 12V TO 5V".into(),
        gnd_copper_pour: false,
        style: BoardStyle::Pcb,
        ..Default::default()
    };

    let mut vin = make_component("V1", ComponentKind::VoltageSource, Vec2::new(-38.0, -10.0));
    vin.label = "12V PWM".into();
    vin.params.primary_value = 12.0;
    vin.params.secondary_value = 45.0;
    vin.params.duty_cycle = 0.45;
    vin.params.waveform = WaveformKind::Pwm;
    bind_pin(&mut vin, "+", "SW_NODE");
    bind_pin(&mut vin, "-", "GND");

    let mut d1 = make_component("D1", ComponentKind::Diode, Vec2::new(-20.0, 12.0));
    d1.label = "SS34".into();
    d1.params.primary_value = 0.42;
    bind_pin(&mut d1, "A", "GND");
    bind_pin(&mut d1, "K", "SW_NODE");

    let mut l1 = make_component("L1", ComponentKind::Inductor, Vec2::new(-6.0, -10.0));
    l1.label = "22mH PWR".into();
    l1.params.primary_value = 22e-3;
    l1.params.parasitics.esr_ohms = 0.65;
    bind_pin(&mut l1, "1", "SW_NODE");
    bind_pin(&mut l1, "2", "VOUT_5V");

    let mut cout = make_component("C1", ComponentKind::Capacitor, Vec2::new(10.0, 10.0));
    cout.label = "470µF".into();
    cout.params.primary_value = 470e-6;
    cout.params.parasitics.esr_ohms = 0.14;
    bind_pin(&mut cout, "+", "VOUT_5V");
    bind_pin(&mut cout, "-", "GND");

    let mut rload = make_component("R1", ComponentKind::Resistor, Vec2::new(24.0, 12.0));
    rload.label = "47Ω LOAD".into();
    rload.footprint = PackageFootprint::AxialTht;
    rload.params.primary_value = 47.0;
    rload.params.thermal.rated_power_w = 1.0;
    bind_pin(&mut rload, "1", "VOUT_5V");
    bind_pin(&mut rload, "2", "GND");

    let mut rled = make_component("R2", ComponentKind::Resistor, Vec2::new(18.0, -14.0));
    rled.label = "180Ω".into();
    rled.params.primary_value = 180.0;
    bind_pin(&mut rled, "1", "VOUT_5V");
    bind_pin(&mut rled, "2", "LED_A");

    let mut led = make_component("LED1", ComponentKind::Led, Vec2::new(34.0, -14.0));
    led.label = "5V RAIL".into();
    led.params.primary_value = 2.2;
    led.params.emission_color = ColorRgba::rgb(0.10, 0.96, 0.45);
    bind_pin(&mut led, "A", "LED_A");
    bind_pin(&mut led, "K", "GND");

    c.components = vec![vin, d1, l1, cout, rload, rled, led];
    finish_preset(c, route)
}

/// Showcase #6: Common-Emitter 2N2222 BJT Gain Stage
pub fn build_bjt_amplifier_stage() -> Circuit {
    build_bjt_amplifier_stage_inner(true)
}

fn build_bjt_amplifier_stage_inner(route: bool) -> Circuit {
    let mut c = Circuit::new("preset-bjt-amplifier", "2N2222 BJT Common-Emitter Amp");
    c.description = "Voltage-divider biased 2N2222 NPN BJT amplifier stage with collector load, emitter degeneration, and live signal drive.".into();
    c.board = BoardConfig {
        width_mm: 92.0,
        height_mm: 60.0,
        thickness_mm: 1.6,
        solder_mask: SolderMaskColor::ArcticWhite,
        layer_count: 4,
        ambient_temp_c: 25.0,
        silkscreen_title: "OC-BJT-06  2N2222 GAIN STAGE".into(),
        gnd_copper_pour: false,
        style: BoardStyle::Pcb,
        ..Default::default()
    };

    let mut vcc = make_component("V1", ComponentKind::VoltageSource, Vec2::new(-36.0, -14.0));
    vcc.label = "12V VCC".into();
    vcc.params.primary_value = 12.0;
    bind_pin(&mut vcc, "+", "VCC");
    bind_pin(&mut vcc, "-", "GND");

    let mut vin = make_component("V2", ComponentKind::VoltageSource, Vec2::new(-36.0, 14.0));
    vin.label = "1V SINE".into();
    vin.params.primary_value = 0.6;
    vin.params.secondary_value = 6.0;
    vin.params.offset_value = 1.6;
    vin.params.waveform = WaveformKind::Sine;
    bind_pin(&mut vin, "+", "SIG_IN");
    bind_pin(&mut vin, "-", "GND");

    let mut rb = make_component("R1", ComponentKind::Resistor, Vec2::new(-18.0, 12.0));
    rb.label = "4.7kΩ".into();
    rb.params.primary_value = 4700.0;
    bind_pin(&mut rb, "1", "SIG_IN");
    bind_pin(&mut rb, "2", "BASE");

    let mut rbias = make_component("R2", ComponentKind::Resistor, Vec2::new(-18.0, -12.0));
    rbias.label = "22kΩ".into();
    rbias.params.primary_value = 22_000.0;
    bind_pin(&mut rbias, "1", "VCC");
    bind_pin(&mut rbias, "2", "BASE");

    let mut q1 = make_component("Q1", ComponentKind::BjtNpn, Vec2::new(0.0, 0.0));
    q1.label = "2N2222A".into();
    q1.params.gain = 150.0;
    bind_pin(&mut q1, "B", "BASE");
    bind_pin(&mut q1, "C", "COLL");
    bind_pin(&mut q1, "E", "EMIT");

    let mut rc = make_component("R3", ComponentKind::Resistor, Vec2::new(6.0, -16.0));
    rc.label = "330Ω RC".into();
    rc.footprint = PackageFootprint::AxialTht;
    rc.params.primary_value = 330.0;
    bind_pin(&mut rc, "1", "VCC");
    bind_pin(&mut rc, "2", "COLL");

    let mut re = make_component("R4", ComponentKind::Resistor, Vec2::new(6.0, 16.0));
    re.label = "100Ω RE".into();
    re.params.primary_value = 100.0;
    bind_pin(&mut re, "1", "EMIT");
    bind_pin(&mut re, "2", "GND");

    let mut rled = make_component("R5", ComponentKind::Resistor, Vec2::new(22.0, -6.0));
    rled.label = "220Ω".into();
    rled.params.primary_value = 220.0;
    bind_pin(&mut rled, "1", "COLL");
    bind_pin(&mut rled, "2", "LED_A");

    let mut led = make_component("LED1", ComponentKind::Led, Vec2::new(34.0, -6.0));
    led.label = "AMP OUT".into();
    led.params.primary_value = 2.0;
    led.params.emission_color = ColorRgba::rgb(1.0, 0.48, 0.08);
    bind_pin(&mut led, "A", "LED_A");
    bind_pin(&mut led, "K", "GND");

    c.components = vec![vcc, vin, rb, rbias, q1, rc, re, rled, led];
    finish_preset(c, route)
}

/// Showcase #7: Precision Wheatstone Sensor Bridge & Instrumentation Stage
pub fn build_wheatstone_sensor_bridge() -> Circuit {
    build_wheatstone_sensor_bridge_inner(true)
}

fn build_wheatstone_sensor_bridge_inner(route: bool) -> Circuit {
    let mut c = Circuit::new("preset-wheatstone-bridge", "Wheatstone Sensor Bridge + Amp");
    c.description = "4-resistor Wheatstone bridge with 10% sensor imbalance driving an LM358 amplifier stage and threshold indicator LED.".into();
    c.board = BoardConfig {
        width_mm: 94.0,
        height_mm: 62.0,
        thickness_mm: 1.6,
        solder_mask: SolderMaskColor::Emerald,
        layer_count: 4,
        ambient_temp_c: 25.0,
        silkscreen_title: "OC-SNS-07  WHEATSTONE BRIDGE".into(),
        gnd_copper_pour: false,
        style: BoardStyle::Pcb,
        ..Default::default()
    };

    let mut vref = make_component("V1", ComponentKind::VoltageSource, Vec2::new(-36.0, 0.0));
    vref.label = "5V REF".into();
    vref.params.primary_value = 5.0;
    bind_pin(&mut vref, "+", "VREF");
    bind_pin(&mut vref, "-", "GND");

    let mut r1 = make_component("R1", ComponentKind::Resistor, Vec2::new(-18.0, -14.0));
    r1.label = "1kΩ".into();
    r1.params.primary_value = 1000.0;
    bind_pin(&mut r1, "1", "VREF");
    bind_pin(&mut r1, "2", "BR_L");

    let mut r2 = make_component("R2", ComponentKind::Resistor, Vec2::new(-18.0, 14.0));
    r2.label = "1kΩ".into();
    r2.params.primary_value = 1000.0;
    bind_pin(&mut r2, "1", "BR_L");
    bind_pin(&mut r2, "2", "GND");

    let mut r3 = make_component("R3", ComponentKind::Resistor, Vec2::new(-2.0, -14.0));
    r3.label = "1kΩ".into();
    r3.params.primary_value = 1000.0;
    bind_pin(&mut r3, "1", "VREF");
    bind_pin(&mut r3, "2", "BR_R");

    let mut rsns = make_component("R4", ComponentKind::Resistor, Vec2::new(-2.0, 14.0));
    rsns.label = "1.25kΩ SNS".into();
    rsns.footprint = PackageFootprint::AxialTht;
    rsns.params.primary_value = 1250.0;
    bind_pin(&mut rsns, "1", "BR_R");
    bind_pin(&mut rsns, "2", "GND");

    let mut u1 = make_component("U1", ComponentKind::OpAmp, Vec2::new(14.0, 0.0));
    u1.label = "LM358".into();
    u1.params.secondary_value = 5.0;
    bind_pin(&mut u1, "IN+", "BR_R");
    bind_pin(&mut u1, "IN-", "FB");
    bind_pin(&mut u1, "OUT", "VOUT");
    bind_pin(&mut u1, "V+", "VREF");
    bind_pin(&mut u1, "V-", "GND");

    let mut rfb = make_component("R5", ComponentKind::Resistor, Vec2::new(14.0, 16.0));
    rfb.label = "4.7kΩ".into();
    rfb.params.primary_value = 4700.0;
    bind_pin(&mut rfb, "1", "VOUT");
    bind_pin(&mut rfb, "2", "FB");

    let mut rfg = make_component("R6", ComponentKind::Resistor, Vec2::new(26.0, 16.0));
    rfg.label = "2.2kΩ".into();
    rfg.params.primary_value = 2200.0;
    bind_pin(&mut rfg, "1", "FB");
    bind_pin(&mut rfg, "2", "BR_L");

    let mut rled = make_component("R7", ComponentKind::Resistor, Vec2::new(26.0, -10.0));
    rled.label = "150Ω".into();
    rled.params.primary_value = 150.0;
    bind_pin(&mut rled, "1", "VOUT");
    bind_pin(&mut rled, "2", "LED_A");

    let mut led = make_component("LED1", ComponentKind::Led, Vec2::new(36.0, -10.0));
    led.label = "DETECT".into();
    led.params.primary_value = 2.0;
    led.params.emission_color = ColorRgba::rgb(0.08, 0.88, 1.0);
    bind_pin(&mut led, "A", "LED_A");
    bind_pin(&mut led, "K", "GND");

    c.components = vec![vref, r1, r2, r3, rsns, u1, rfb, rfg, rled, led];
    finish_preset(c, route)
}

/// Showcase #8: 2nd-Order Cascaded RC Filter & Interactive Switch Lab
pub fn build_dual_rc_cascade() -> Circuit {
    build_dual_rc_cascade_inner(true)
}

fn build_dual_rc_cascade_inner(route: bool) -> Circuit {
    let mut c = Circuit::new("preset-dual-rc-cascade", "2nd-Order RC Filter & Switch");
    c.description = "5V square wave driving two cascaded RC low-pass stages with an interactive load switch and smooth LED ramp indicator.".into();
    c.board = BoardConfig {
        width_mm: 92.0,
        height_mm: 58.0,
        thickness_mm: 1.6,
        solder_mask: SolderMaskColor::Cobalt,
        layer_count: 4,
        ambient_temp_c: 25.0,
        silkscreen_title: "OC-RC-08  2-STAGE RC FILTER".into(),
        gnd_copper_pour: false,
        style: BoardStyle::Pcb,
        ..Default::default()
    };

    let mut clk = make_component("CLK1", ComponentKind::Clock, Vec2::new(-36.0, 0.0));
    clk.label = "8V 3Hz".into();
    clk.params.primary_value = 8.0;
    clk.params.secondary_value = 3.0;
    clk.params.duty_cycle = 0.5;
    clk.params.waveform = WaveformKind::Square;
    bind_pin(&mut clk, "+", "VIN");
    bind_pin(&mut clk, "-", "GND");

    let mut r1 = make_component("R1", ComponentKind::Resistor, Vec2::new(-18.0, -8.0));
    r1.label = "150Ω".into();
    r1.params.primary_value = 150.0;
    bind_pin(&mut r1, "1", "VIN");
    bind_pin(&mut r1, "2", "STAGE1");

    let mut c1 = make_component("C1", ComponentKind::Capacitor, Vec2::new(-10.0, 12.0));
    c1.label = "220µF".into();
    c1.params.primary_value = 220e-6;
    bind_pin(&mut c1, "+", "STAGE1");
    bind_pin(&mut c1, "-", "GND");

    let mut r2 = make_component("R2", ComponentKind::Resistor, Vec2::new(2.0, -8.0));
    r2.label = "150Ω".into();
    r2.params.primary_value = 150.0;
    bind_pin(&mut r2, "1", "STAGE1");
    bind_pin(&mut r2, "2", "STAGE2");

    let mut c2 = make_component("C2", ComponentKind::Capacitor, Vec2::new(10.0, 12.0));
    c2.label = "220µF".into();
    c2.params.primary_value = 220e-6;
    bind_pin(&mut c2, "+", "STAGE2");
    bind_pin(&mut c2, "-", "GND");

    let mut sw = make_component("SW1", ComponentKind::Switch, Vec2::new(22.0, -8.0));
    sw.label = "LOAD SW".into();
    sw.params.state_active = true;
    bind_pin(&mut sw, "1", "STAGE2");
    bind_pin(&mut sw, "2", "LED_A");

    let mut led = make_component("LED1", ComponentKind::Led, Vec2::new(36.0, -8.0));
    led.label = "RAMP LED".into();
    led.params.primary_value = 2.1;
    led.params.emission_color = ColorRgba::rgb(0.75, 0.25, 1.0);
    bind_pin(&mut led, "A", "LED_A");
    bind_pin(&mut led, "K", "GND");

    c.components = vec![clk, r1, c1, r2, c2, sw, led];
    finish_preset(c, route)
}

/// Showcase #9: Interactive 3-Switch Dual-Channel Power & MOSFET Bench (Click switches live!)
pub fn build_h_bridge_switch_bench() -> Circuit {
    build_h_bridge_switch_bench_inner(true)
}

fn build_h_bridge_switch_bench_inner(route: bool) -> Circuit {
    let mut c = Circuit::new("preset-h-bridge-switch-bench", "Interactive 3-Switch Power Bench");
    c.description = "12V power bus gated by a live Master Enable switch plus independent Forward/Channel A and Reverse/Channel B tactile switches driving dual IRLZ44N MOSFET power stages, inductive choke, and status LEDs.".into();
    c.board = BoardConfig {
        width_mm: 96.0,
        height_mm: 64.0,
        thickness_mm: 1.6,
        solder_mask: SolderMaskColor::MatteObsidian,
        layer_count: 4,
        ambient_temp_c: 25.0,
        silkscreen_title: "OC-SW-09  DUAL-SWITCH POWER BENCH".into(),
        gnd_copper_pour: false,
        style: BoardStyle::Pcb,
        ..Default::default()
    };

    let mut v1 = make_component("V1", ComponentKind::VoltageSource, Vec2::new(-38.0, -14.0));
    v1.label = "12V SUPPLY".into();
    v1.params.primary_value = 12.0;
    v1.params.waveform = WaveformKind::Dc;
    bind_pin(&mut v1, "+", "VIN_RAW");
    bind_pin(&mut v1, "-", "GND");

    let mut sw_pwr = make_component("SW1", ComponentKind::Switch, Vec2::new(-24.0, -14.0));
    sw_pwr.label = "MASTER PWR".into();
    sw_pwr.params.primary_value = 0.05;
    sw_pwr.params.state_active = true;
    bind_pin(&mut sw_pwr, "1", "VIN_RAW");
    bind_pin(&mut sw_pwr, "2", "VCC_BUS");

    let mut c_bus = make_component("C1", ComponentKind::Capacitor, Vec2::new(-24.0, 14.0));
    c_bus.label = "470µF".into();
    c_bus.params.primary_value = 470e-6;
    bind_pin(&mut c_bus, "+", "VCC_BUS");
    bind_pin(&mut c_bus, "-", "GND");

    // Channel A tactile drive switch + pulldown + N-MOSFET + Emerald Forward LED
    let mut sw_a = make_component("SW2", ComponentKind::Switch, Vec2::new(-8.0, -14.0));
    sw_a.label = "FWD DRIVE".into();
    sw_a.params.primary_value = 0.08;
    sw_a.params.state_active = true;
    bind_pin(&mut sw_a, "1", "VCC_BUS");
    bind_pin(&mut sw_a, "2", "GATE_A");

    let mut r_pda = make_component("R1", ComponentKind::Resistor, Vec2::new(-8.0, -2.0));
    r_pda.label = "10kΩ PD".into();
    r_pda.params.primary_value = 10_000.0;
    bind_pin(&mut r_pda, "1", "GATE_A");
    bind_pin(&mut r_pda, "2", "GND");

    let mut q_a = make_component("Q1", ComponentKind::MosfetN, Vec2::new(10.0, -14.0));
    q_a.label = "MOSFET FWD".into();
    q_a.params.primary_value = 2.0;
    q_a.params.gain = 0.65;
    bind_pin(&mut q_a, "G", "GATE_A");
    bind_pin(&mut q_a, "D", "DRAIN_A");
    bind_pin(&mut q_a, "S", "GND");

    let mut r_la = make_component("R2", ComponentKind::Resistor, Vec2::new(24.0, -16.0));
    r_la.label = "180Ω".into();
    r_la.params.primary_value = 180.0;
    bind_pin(&mut r_la, "1", "VCC_BUS");
    bind_pin(&mut r_la, "2", "LED_A_AN");

    let mut led_a = make_component("LED1", ComponentKind::Led, Vec2::new(36.0, -16.0));
    led_a.label = "FWD RUN".into();
    led_a.params.primary_value = 2.2;
    led_a.params.emission_color = ColorRgba::rgb(0.12, 0.96, 0.44);
    bind_pin(&mut led_a, "A", "LED_A_AN");
    bind_pin(&mut led_a, "K", "DRAIN_A");

    // Channel B tactile drive switch (initially OFF so user can flip live!) + pulldown + N-MOSFET + Amber Reverse LED
    let mut sw_b = make_component("SW3", ComponentKind::Switch, Vec2::new(-8.0, 14.0));
    sw_b.label = "REV DRIVE".into();
    sw_b.params.primary_value = 0.08;
    sw_b.params.state_active = false;
    bind_pin(&mut sw_b, "1", "VCC_BUS");
    bind_pin(&mut sw_b, "2", "GATE_B");

    let mut r_pdb = make_component("R3", ComponentKind::Resistor, Vec2::new(-8.0, 24.0));
    r_pdb.label = "10kΩ PD".into();
    r_pdb.params.primary_value = 10_000.0;
    bind_pin(&mut r_pdb, "1", "GATE_B");
    bind_pin(&mut r_pdb, "2", "GND");

    let mut q_b = make_component("Q2", ComponentKind::MosfetN, Vec2::new(10.0, 14.0));
    q_b.label = "MOSFET REV".into();
    q_b.params.primary_value = 2.0;
    q_b.params.gain = 0.65;
    bind_pin(&mut q_b, "G", "GATE_B");
    bind_pin(&mut q_b, "D", "DRAIN_B");
    bind_pin(&mut q_b, "S", "GND");

    let mut r_lb = make_component("R4", ComponentKind::Resistor, Vec2::new(24.0, 14.0));
    r_lb.label = "180Ω".into();
    r_lb.params.primary_value = 180.0;
    bind_pin(&mut r_lb, "1", "VCC_BUS");
    bind_pin(&mut r_lb, "2", "LED_B_AN");

    let mut led_b = make_component("LED2", ComponentKind::Led, Vec2::new(36.0, 14.0));
    led_b.label = "REV RUN".into();
    led_b.params.primary_value = 2.1;
    led_b.params.emission_color = ColorRgba::rgb(1.0, 0.56, 0.08);
    bind_pin(&mut led_b, "A", "LED_B_AN");
    bind_pin(&mut led_b, "K", "DRAIN_B");

    // Bus Power OK LED indicator
    let mut r_pwr = make_component("R5", ComponentKind::Resistor, Vec2::new(24.0, 0.0));
    r_pwr.label = "470Ω".into();
    r_pwr.params.primary_value = 470.0;
    bind_pin(&mut r_pwr, "1", "VCC_BUS");
    bind_pin(&mut r_pwr, "2", "PWR_OK_AN");

    let mut led_pwr = make_component("LED3", ComponentKind::Led, Vec2::new(36.0, 0.0));
    led_pwr.label = "BUS PWR".into();
    led_pwr.params.primary_value = 2.0;
    led_pwr.params.emission_color = ColorRgba::rgb(0.08, 0.86, 1.0);
    bind_pin(&mut led_pwr, "A", "PWR_OK_AN");
    bind_pin(&mut led_pwr, "K", "GND");

    c.components = vec![
        v1, sw_pwr, c_bus, sw_a, r_pda, q_a, r_la, led_a, sw_b, r_pdb, q_b, r_lb, led_b, r_pwr,
        led_pwr,
    ];
    finish_preset(c, route)
}

/// Showcase #10: Breadboard 3-Switch Interactive CMOS Logic & Alarm Lab (Default Breadboard!)
pub fn build_breadboard_logic_switches() -> Circuit {
    build_breadboard_logic_switches_inner(true)
}

fn build_breadboard_logic_switches_inner(route: bool) -> Circuit {
    let mut c = Circuit::new(
        "preset-breadboard-logic-switches",
        "Breadboard 3-Switch Logic Lab",
    );
    c.description = "Solderless 830-tie breadboard with three interactive tactile switches (IN A, IN B, OVERRIDE) driving 74HC CMOS XOR, AND, and OR gates with color-coded truth-table output LEDs and 3D arched jumper wires.".into();
    c.board = BoardConfig {
        width_mm: 96.0,
        height_mm: 64.0,
        thickness_mm: 1.6,
        solder_mask: SolderMaskColor::ArcticWhite,
        layer_count: 4,
        ambient_temp_c: 25.0,
        silkscreen_title: "OC-BB-10  BREADBOARD LOGIC LAB".into(),
        gnd_copper_pour: false,
        style: BoardStyle::Breadboard,
        ..Default::default()
    };

    let mut v5 = make_component("V1", ComponentKind::VoltageSource, Vec2::new(-38.1, -15.24));
    v5.label = "5V RAIL".into();
    v5.params.primary_value = 5.0;
    v5.params.waveform = WaveformKind::Dc;
    bind_pin(&mut v5, "+", "VDD_5V");
    bind_pin(&mut v5, "-", "GND");

    // 3 Tactile Input Switches (SW1=IN A ON, SW2=IN B OFF, SW3=OVERRIDE OFF) + 10k pulldowns
    let mut sw1 = make_component("SW1", ComponentKind::Switch, Vec2::new(-25.4, -15.24));
    sw1.label = "IN A".into();
    sw1.params.primary_value = 0.05;
    sw1.params.state_active = true;
    bind_pin(&mut sw1, "1", "VDD_5V");
    bind_pin(&mut sw1, "2", "SIG_A");

    let mut r_pda = make_component("R1", ComponentKind::Resistor, Vec2::new(-25.4, -7.62));
    r_pda.label = "10kΩ PD".into();
    r_pda.params.primary_value = 10_000.0;
    bind_pin(&mut r_pda, "1", "SIG_A");
    bind_pin(&mut r_pda, "2", "GND");

    let mut sw2 = make_component("SW2", ComponentKind::Switch, Vec2::new(-25.4, 7.62));
    sw2.label = "IN B".into();
    sw2.params.primary_value = 0.05;
    sw2.params.state_active = false;
    bind_pin(&mut sw2, "1", "VDD_5V");
    bind_pin(&mut sw2, "2", "SIG_B");

    let mut r_pdb = make_component("R2", ComponentKind::Resistor, Vec2::new(-25.4, 15.24));
    r_pdb.label = "10kΩ PD".into();
    r_pdb.params.primary_value = 10_000.0;
    bind_pin(&mut r_pdb, "1", "SIG_B");
    bind_pin(&mut r_pdb, "2", "GND");

    let mut sw3 = make_component("SW3", ComponentKind::Switch, Vec2::new(-38.1, 15.24));
    sw3.label = "OVERRIDE".into();
    sw3.params.primary_value = 0.05;
    sw3.params.state_active = false;
    bind_pin(&mut sw3, "1", "VDD_5V");
    bind_pin(&mut sw3, "2", "SIG_OVR");

    let mut r_pdo = make_component("R3", ComponentKind::Resistor, Vec2::new(-38.1, 7.62));
    r_pdo.label = "10kΩ PD".into();
    r_pdo.params.primary_value = 10_000.0;
    bind_pin(&mut r_pdo, "1", "SIG_OVR");
    bind_pin(&mut r_pdo, "2", "GND");

    // CMOS Logic Gates straddling/mounted cleanly on the 2.54mm breadboard matrix
    let mut u_xor = make_component("U1", ComponentKind::LogicXor, Vec2::new(-5.08, -17.78));
    u_xor.label = "74HC86 XOR".into();
    bind_pin(&mut u_xor, "A", "SIG_A");
    bind_pin(&mut u_xor, "B", "SIG_B");
    bind_pin(&mut u_xor, "Y", "OUT_XOR");

    let mut u_and = make_component("U2", ComponentKind::LogicAnd, Vec2::new(-5.08, 0.0));
    u_and.label = "74HC08 AND".into();
    bind_pin(&mut u_and, "A", "SIG_A");
    bind_pin(&mut u_and, "B", "SIG_B");
    bind_pin(&mut u_and, "Y", "OUT_AND");

    let mut u_or = make_component("U3", ComponentKind::LogicOr, Vec2::new(-5.08, 17.78));
    u_or.label = "74HC32 OR".into();
    bind_pin(&mut u_or, "A", "OUT_AND");
    bind_pin(&mut u_or, "B", "SIG_OVR");
    bind_pin(&mut u_or, "Y", "OUT_ALARM");

    // Only packages with leads go into a breadboard.
    for gate in [&mut u_xor, &mut u_and, &mut u_or] {
        gate.footprint = PackageFootprint::Dip8;
        bind_pin(gate, "VCC", "VDD_5V");
    }
    for r in [&mut r_pda, &mut r_pdb, &mut r_pdo] {
        r.footprint = PackageFootprint::AxialTht;
    }

    let mut comps = vec![v5, sw1, r_pda, sw2, r_pdb, sw3, r_pdo, u_xor, u_and, u_or];

    let outs = [
        ("R4", "LED1", "OUT_XOR", "L_XOR", -12.7, ColorRgba::rgb(0.08, 0.88, 1.0), "XOR"),
        ("R5", "LED2", "OUT_AND", "L_AND", 5.08, ColorRgba::rgb(0.14, 0.96, 0.42), "AND"),
        ("R6", "LED3", "OUT_ALARM", "L_ALM", 15.24, ColorRgba::rgb(1.0, 0.22, 0.16), "ALARM"),
    ];

    for (rid, lid, src, mid, y, col, tag) in outs {
        let mut r = make_component(rid, ComponentKind::Resistor, Vec2::new(15.24, y));
        r.label = "180Ω".into();
        r.footprint = PackageFootprint::AxialTht;
        r.params.primary_value = 180.0;
        bind_pin(&mut r, "1", src);
        bind_pin(&mut r, "2", mid);

        let mut led = make_component(lid, ComponentKind::Led, Vec2::new(30.48, y));
        led.label = tag.into();
        led.params.primary_value = 2.0;
        led.params.emission_color = col;
        bind_pin(&mut led, "A", mid);
        bind_pin(&mut led, "K", "GND");

        comps.push(r);
        comps.push(led);
    }

    c.components = comps;
    finish_preset(c, route)
}

/// Showcase #11: Mixed-Signal Schmitt Sensor + Full Pillar 8 PVT / Monte Carlo Cpk / AC / DFT Suite
pub fn build_mixed_signal_pvt_dft() -> Circuit {
    build_mixed_signal_pvt_dft_inner(true)
}

fn build_mixed_signal_pvt_dft_inner(route: bool) -> Circuit {
    let mut c = Circuit::new(
        "preset-mixed-signal-pvt-dft",
        "Mixed-Signal Schmitt Sensor + PVT/DFT Suite",
    );
    c.description = "3.3V RC-filtered analog sensor bridge driving an active Schmitt comparator into a 5.0V digital LED status stage, complete with ENIG gold DFT testpoints, GND pour zone, PVT operating corners, Monte Carlo yield/Cpk, and AC Bode verification.".into();
    c.board = BoardConfig {
        width_mm: 96.0,
        height_mm: 64.0,
        thickness_mm: 1.6,
        solder_mask: SolderMaskColor::Cobalt,
        layer_count: 4,
        ambient_temp_c: 25.0,
        silkscreen_title: "OC-MS-08  SCHMITT PVT/DFT BENCH".into(),
        gnd_copper_pour: false,
        style: BoardStyle::Pcb,
        zones: vec![CopperZone {
            id: "Z_GND_L4".into(),
            net: "GND".into(),
            layer: CopperLayer::Bottom,
            outline: vec![[-42.0, -26.0], [42.0, -26.0], [42.0, 26.0], [-42.0, 26.0]],
            clearance_mm: 0.25,
            thermal_spokes: true,
            priority: 1,
        }],
        testpoints: vec![
            TestpointSpec {
                id: "TP_3V3".into(),
                net: "VCC_3V3".into(),
                position_mm: Vec2::new(-28.0, 20.0),
                diameter_mm: 1.3,
                side: TestpointSide::Top,
                kind: TestpointKind::IctNail,
                label: "3.3V Analog Rail".into(),
            },
            TestpointSpec {
                id: "TP_SENSE".into(),
                net: "SENSE_ANALOG".into(),
                position_mm: Vec2::new(-4.0, 20.0),
                diameter_mm: 1.3,
                side: TestpointSide::Top,
                kind: TestpointKind::DsoProbe,
                label: "Analog Sensor Node".into(),
            },
            TestpointSpec {
                id: "TP_DIG5V".into(),
                net: "DIG_OUT_5V".into(),
                position_mm: Vec2::new(22.0, 20.0),
                diameter_mm: 1.3,
                side: TestpointSide::Top,
                kind: TestpointKind::IctNail,
                label: "5V Schmitt Out".into(),
            },
        ],
        ..Default::default()
    };

    let mut v33 = make_component("V1", ComponentKind::VoltageSource, Vec2::new(-34.0, 0.0));
    v33.label = "3.3V ANALOG".into();
    v33.params.primary_value = 3.3;
    bind_pin(&mut v33, "+", "VCC_3V3");
    bind_pin(&mut v33, "-", "GND");

    let mut r_top = make_component("R1", ComponentKind::Resistor, Vec2::new(-16.0, 6.0));
    r_top.label = "4.7kΩ 1%".into();
    r_top.params.primary_value = 4_700.0;
    r_top.params.parasitics.tolerance_ratio = 0.01;
    bind_pin(&mut r_top, "1", "VCC_3V3");
    bind_pin(&mut r_top, "2", "SENSE_ANALOG");

    let mut r_bot = make_component("R2", ComponentKind::Resistor, Vec2::new(-16.0, -8.0));
    r_bot.label = "10kΩ 1%".into();
    r_bot.params.primary_value = 10_000.0;
    r_bot.params.parasitics.tolerance_ratio = 0.01;
    bind_pin(&mut r_bot, "1", "SENSE_ANALOG");
    bind_pin(&mut r_bot, "2", "GND");

    let mut c_filt = make_component("C1", ComponentKind::Capacitor, Vec2::new(-2.0, -10.0));
    c_filt.label = "10nF RC".into();
    c_filt.params.primary_value = 10e-9;
    bind_pin(&mut c_filt, "+", "SENSE_ANALOG");
    bind_pin(&mut c_filt, "-", "GND");

    let mut r_led = make_component("R3", ComponentKind::Resistor, Vec2::new(14.0, 4.0));
    r_led.label = "220Ω".into();
    r_led.params.primary_value = 220.0;
    r_led.params.parasitics.tolerance_ratio = 0.01;
    bind_pin(&mut r_led, "1", "DIG_OUT_5V");
    bind_pin(&mut r_led, "2", "LED_ANODE");

    let mut led1 = make_component("LED1", ComponentKind::Led, Vec2::new(30.0, 4.0));
    led1.label = "TRIG OK".into();
    led1.params.primary_value = 2.1;
    led1.params.emission_color = ColorRgba::rgb(0.12, 0.92, 0.65);
    bind_pin(&mut led1, "A", "LED_ANODE");
    bind_pin(&mut led1, "K", "GND");

    c.components = vec![v33, r_top, r_bot, c_filt, r_led, led1];

    c.net_domains.insert(
        "VCC_3V3".into(),
        NetDomainSpec { kind: NetDomainKind::Power, voltage_nom_v: Some(3.3), ..Default::default() },
    );
    c.net_domains.insert(
        "SENSE_ANALOG".into(),
        NetDomainSpec { kind: NetDomainKind::Analog, voltage_nom_v: Some(3.3), ..Default::default() },
    );
    c.net_domains.insert(
        "DIG_OUT_5V".into(),
        NetDomainSpec { kind: NetDomainKind::Digital, voltage_nom_v: Some(5.0), ..Default::default() },
    );
    c.bridges.push(DomainBridgeSpec {
        id: "BR_SCHMITT_5V".into(),
        kind: BridgeKind::SchmittComparator,
        from_net: "SENSE_ANALOG".into(),
        to_net: "DIG_OUT_5V".into(),
        v_ref_v: Some(1.65),
        v_ih_v: Some(1.95),
        v_il_v: Some(1.10),
        hysteresis_v: Some(0.85),
        sample_period_ns: None,
        isolation_kv: None,
    });

    c.assertions = vec![
        CircuitAssertion {
            id: "sense_window".into(),
            kind: AssertionKind::NetVoltage,
            net: Some("SENSE_ANALOG".into()),
            component: None,
            target_v: None,
            tolerance_pct: None,
            min_v: Some(1.95),
            max_v: Some(2.60),
            max_c: None,
            min_ma: None,
            max_ma: None,
            min_luminance: None,
            max_w: None,
            max_errors: None,
        },
        CircuitAssertion {
            id: "dig_5v_active".into(),
            kind: AssertionKind::NetVoltage,
            net: Some("DIG_OUT_5V".into()),
            component: None,
            target_v: None,
            tolerance_pct: None,
            min_v: Some(4.4),
            max_v: Some(5.15),
            max_c: None,
            min_ma: None,
            max_ma: None,
            min_luminance: None,
            max_w: None,
            max_errors: None,
        },
        CircuitAssertion {
            id: "drc_zero".into(),
            kind: AssertionKind::DrcClean,
            net: None,
            component: None,
            target_v: None,
            tolerance_pct: None,
            min_v: None,
            max_v: None,
            max_c: None,
            min_ma: None,
            max_ma: None,
            min_luminance: None,
            max_w: None,
            max_errors: Some(0),
        },
    ];

    c.analyses = Some(DeclaredAnalysesSpec {
        corners: vec![
            PvtCornerSpec { name: "cold_brownout".into(), ambient_temp_c: -20.0, supply_scale: 0.92, tolerance_sigma: -2.0 },
            PvtCornerSpec { name: "nominal_25c".into(), ambient_temp_c: 25.0, supply_scale: 1.0, tolerance_sigma: 0.0 },
            PvtCornerSpec { name: "hot_overvolt".into(), ambient_temp_c: 75.0, supply_scale: 1.08, tolerance_sigma: 2.0 },
        ],
        monte_carlo: Some(MonteCarloAnalysisSpec {
            trials: 25,
            seed: 42,
            target_net: Some("SENSE_ANALOG".into()),
            min_v: Some(2.10),
            max_v: Some(2.40),
            max_temp_c: Some(95.0),
        }),
        ac_sweep: Some(AcSweepAnalysisSpec {
            start_hz: 10.0,
            stop_hz: 200_000.0,
            target_net: "SENSE_ANALOG".into(),
            min_bw_hz: Some(3_000.0),
            max_peaking_db: Some(1.0),
        }),
        parametric: Some(ParametricAnalysisSpec {
            component: "R1".into(),
            start_value: 2_000.0,
            stop_value: 10_000.0,
            steps: 5,
            target_net: Some("SENSE_ANALOG".into()),
        }),
    });

    // Pillar 9: Off-Board JST-XH Connectors & Shielded Sensor Cable Harness
    c.connectors = vec![
        ConnectorSpec {
            id: "J1_SENS".into(),
            label: "Analog Sensor In".into(),
            family: ConnectorFamily::JstXh,
            mpn: "B3B-XH-A".into(),
            position_mm: Vec2::new(-43.0, -14.0),
            rotation_deg: 0.0,
            side: ConnectorSide::Edge,
            pins: vec![
                ConnectorPinSpec { pin: 1, name: "3V3".into(), net: "VCC_3V3".into(), max_current_a: 1.0 },
                ConnectorPinSpec { pin: 2, name: "SENSE".into(), net: "SENSE_ANALOG".into(), max_current_a: 0.5 },
                ConnectorPinSpec { pin: 3, name: "GND".into(), net: "GND".into(), max_current_a: 1.5 },
            ],
        },
        ConnectorSpec {
            id: "J2_IO".into(),
            label: "5V Digital Status Out".into(),
            family: ConnectorFamily::JstXh,
            mpn: "B3B-XH-A".into(),
            position_mm: Vec2::new(43.0, -14.0),
            rotation_deg: 0.0,
            side: ConnectorSide::Edge,
            pins: vec![
                ConnectorPinSpec { pin: 1, name: "3V3_REF".into(), net: "VCC_3V3".into(), max_current_a: 1.0 },
                ConnectorPinSpec { pin: 2, name: "DOUT".into(), net: "DIG_OUT_5V".into(), max_current_a: 0.5 },
                ConnectorPinSpec { pin: 3, name: "GND".into(), net: "GND".into(), max_current_a: 1.5 },
            ],
        },
    ];
    c.harnesses = vec![HarnessSpec {
        id: "H1_BUS_LOOM".into(),
        name: "250mm Shielded Bench Interconnect".into(),
        length_mm: 250.0,
        shielded: true,
        shield_net: Some("GND".into()),
        jacket: "Silicone-24AWG".into(),
        wires: vec![
            WireSpec {
                id: "W1".into(),
                from_connector: "J1_SENS".into(),
                from_pin: 1,
                to_connector: "J2_IO".into(),
                to_pin: 1,
                net: "VCC_3V3".into(),
                awg: 24,
                color: "RD".into(),
                twisted_pair_group: Some("PWR".into()),
            },
            WireSpec {
                id: "W2".into(),
                from_connector: "J1_SENS".into(),
                from_pin: 3,
                to_connector: "J2_IO".into(),
                to_pin: 3,
                net: "GND".into(),
                awg: 24,
                color: "BK".into(),
                twisted_pair_group: Some("PWR".into()),
            },
        ],
    }];

    finish_preset(c, route)
}
