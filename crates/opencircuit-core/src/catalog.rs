//! Normalized 100-Component OpenCircuit Hardware Vault & Datasheet Database
//!
//! Provides 100 real-world electronic components (ESP32-WROOM-32E, RP2040, STM32F103, ATmega328P,
//! AMS1117, TPS54302, LM358, NE555, IRLZ44N, AO3400A, 2N2222A, 1N5819, WS2812B, SN74HCxx, BME280,
//! passives, connectors, and switches) normalized into OpenCircuit's native `Component` format
//! with complete datasheet limits, process tolerances, tempco, ESD HBM ratings, and pinout specs.

use crate::model::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogPin {
    pub number: u32,
    pub name: String,
    pub pin_type: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatasheetSpecs {
    pub v_supply_min_v: f64,
    pub v_supply_nom_v: f64,
    pub v_supply_max_v: f64,
    pub v_abs_max_v: f64,
    pub i_max_a: f64,
    pub p_max_w: f64,
    pub temp_min_c: f64,
    pub temp_max_c: f64,
    pub r_theta_ja_c_w: f64,
    pub tolerance_pct: f64,
    pub tempco_ppm: f64,
    pub esd_hbm_kv: f64,
    pub technology: String,
    pub key_specs: Vec<(String, String)>,
    pub datasheet_url: String,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogPart {
    pub part_id: String,
    pub mpn: String,
    pub manufacturer: String,
    pub name: String,
    pub category: String,
    pub summary: String,
    pub package: String,
    pub kind: ComponentKind,
    pub footprint: PackageFootprint,
    pub primary_value: f64,
    pub secondary_value: f64,
    pub gain: f64,
    pub duty_cycle: f64,
    pub waveform: WaveformKind,
    pub esr_ohms: f64,
    pub emission_color: Option<ColorRgba>,
    pub lcsc_part: String,
    pub unit_price_usd: f64,
    pub rohs_compliant: bool,
    pub lifecycle: String,
    pub specs: DatasheetSpecs,
    pub pins: Vec<CatalogPin>,
}

impl CatalogPart {
    /// Normalizes this catalog entry via `ComponentSpec` (`ocspec/v1`) directly into a fully
    /// simulatable, routable, parametrically 3D-rendered OpenCircuit `Component`.
    pub fn to_opencircuit_component(&self, designator: &str, pos: Vec2) -> Component {
        crate::component_spec::ComponentSpec::from_catalog_part(self)
            .to_opencircuit_component(designator, pos)
    }

    /// Exports this catalog part as a standalone normalized OpenCircuit v1 `.oc.yaml` definition.
    pub fn to_opencircuit_yaml(&self) -> String {
        let mut c = Circuit::new(&self.part_id, &self.name);
        c.description = self.summary.clone();
        let desig = format!("{}1", self.kind.designator_prefix());
        c.components.push(self.to_opencircuit_component(&desig, Vec2::new(0.0, 0.0)));
        crate::yaml_ir::export_yaml(&c).unwrap_or_default()
    }
}

struct PartSeed {
    id: &'static str,
    mpn: &'static str,
    mfr: &'static str,
    name: &'static str,
    cat: &'static str,
    summary: &'static str,
    pkg: &'static str,
    kind: ComponentKind,
    fp: PackageFootprint,
    v1: f64,
    v2: f64,
    gain: f64,
    tol: f64,
    tempco: f64,
    rth: f64,
    pmax: f64,
    imax: f64,
    vmax: f64,
    vnom: f64,
    tmax: f64,
    esd: f64,
    tech: &'static str,
    lcsc: &'static str,
    price: f64,
    url: &'static str,
    spec1: (&'static str, &'static str),
    spec2: (&'static str, &'static str),
    spec3: (&'static str, &'static str),
}

/// The pins of a part with a pin table, by the names in its data sheet. A pin with several pads is listed once, under
/// the first of them.
fn pins_from_table(mpn: &str, kind: ComponentKind) -> Option<Vec<CatalogPin>> {
    let part = crate::parts::part_pins(mpn, kind)?;
    let mut pins: Vec<(Vec<String>, Vec<&'static str>)> = Vec::new();
    for (number, names) in part.pads() {
        match pins.iter_mut().find(|(_, n)| n[0] == names[0]) {
            Some((numbers, _)) => numbers.push(number),
            None => pins.push((vec![number], names)),
        }
    }
    let list = pins.into_iter().enumerate().map(|(i, (numbers, names))| {
        let is = |of: Vec<&str>| of.iter().any(|n| names.contains(n));
        let ground = crate::parts::is_ground_name(names[0]);
        let (supply, needed) = (is(part.supply().collect()), is(part.needs().collect()));
        let mut said = format!("{} {}", if numbers.len() > 1 { "Pads" } else { "Pad" }, numbers.join(", "));
        if names.len() > 1 {
            said += &format!(", also called {}", names[1..].join(" or "));
        }
        if supply || needed {
            said += ". Has to be connected";
        }
        CatalogPin {
            // Some packages number their pads like A8.
            number: numbers[0].parse().unwrap_or(i as u32 + 1),
            name: names[0].into(),
            pin_type: if ground { "Power" } else if supply { "Power In" } else { "I/O" }.into(),
            description: said + ".",
        }
    });
    Some(list.collect())
}

fn default_pins_for(kind: ComponentKind, cat: &str) -> Vec<CatalogPin> {
    if cat == "MCUs & Wireless" {
        return vec![
            CatalogPin { number: 1, name: "3V3 / VDD".into(), pin_type: "Power In".into(), description: "Regulated core & I/O power supply".into() },
            CatalogPin { number: 2, name: "GND".into(), pin_type: "Power".into(), description: "Ground reference plane".into() },
            CatalogPin { number: 3, name: "GPIO_PWM (+)".into(), pin_type: "I/O Out".into(), description: "Primary timer/PWM driver output (mapped to MNA +)".into() },
            CatalogPin { number: 4, name: "EN / NRST".into(), pin_type: "Input".into(), description: "Active-high chip enable / reset supervisor".into() },
            CatalogPin { number: 5, name: "TXD / MOSI".into(), pin_type: "I/O".into(), description: "Serial UART / SPI data transmit".into() },
            CatalogPin { number: 6, name: "RXD / MISO".into(), pin_type: "I/O".into(), description: "Serial UART / SPI data receive".into() },
        ];
    }
    match kind {
        ComponentKind::Resistor => vec![
            CatalogPin { number: 1, name: "1".into(), pin_type: "Passive".into(), description: "Terminal A (non-polarized)".into() },
            CatalogPin { number: 2, name: "2".into(), pin_type: "Passive".into(), description: "Terminal B (non-polarized)".into() },
        ],
        ComponentKind::Capacitor => vec![
            CatalogPin { number: 1, name: "+".into(), pin_type: "Passive".into(), description: "Anode / positive plate".into() },
            CatalogPin { number: 2, name: "-".into(), pin_type: "Passive".into(), description: "Cathode / negative plate".into() },
        ],
        ComponentKind::Inductor => vec![
            CatalogPin { number: 1, name: "1".into(), pin_type: "Passive".into(), description: "Winding start (dot)".into() },
            CatalogPin { number: 2, name: "2".into(), pin_type: "Passive".into(), description: "Winding finish".into() },
        ],
        ComponentKind::Diode | ComponentKind::Led => vec![
            CatalogPin { number: 1, name: "A".into(), pin_type: "Passive".into(), description: "Anode (+)".into() },
            CatalogPin { number: 2, name: "K".into(), pin_type: "Passive".into(), description: "Cathode (-)".into() },
        ],
        ComponentKind::MosfetN | ComponentKind::MosfetP => vec![
            CatalogPin { number: 1, name: "G".into(), pin_type: "Input".into(), description: "Insulated gate control electrode".into() },
            CatalogPin { number: 2, name: "D".into(), pin_type: "Power".into(), description: "Drain power terminal / heatsink tab".into() },
            CatalogPin { number: 3, name: "S".into(), pin_type: "Power".into(), description: "Source reference terminal".into() },
        ],
        ComponentKind::BjtNpn => vec![
            CatalogPin { number: 1, name: "B".into(), pin_type: "Input".into(), description: "Base current control junction".into() },
            CatalogPin { number: 2, name: "C".into(), pin_type: "Power".into(), description: "Collector load terminal".into() },
            CatalogPin { number: 3, name: "E".into(), pin_type: "Power".into(), description: "Emitter return terminal".into() },
        ],
        ComponentKind::OpAmp => vec![
            CatalogPin { number: 1, name: "IN+".into(), pin_type: "Analog In".into(), description: "Non-inverting differential input".into() },
            CatalogPin { number: 2, name: "IN-".into(), pin_type: "Analog In".into(), description: "Inverting differential input".into() },
            CatalogPin { number: 3, name: "OUT".into(), pin_type: "Analog Out".into(), description: "Push-pull amplifier output".into() },
            CatalogPin { number: 4, name: "V+".into(), pin_type: "Power In".into(), description: "Positive supply rail".into() },
            CatalogPin { number: 5, name: "V-".into(), pin_type: "Power".into(), description: "Negative / ground supply rail".into() },
        ],
        ComponentKind::LogicNot => vec![
            CatalogPin { number: 1, name: "A".into(), pin_type: "Digital In".into(), description: "CMOS Schmitt/standard logic input".into() },
            CatalogPin { number: 2, name: "Y".into(), pin_type: "Digital Out".into(), description: "Inverted push-pull output".into() },
        ],
        ComponentKind::LogicAnd
        | ComponentKind::LogicOr
        | ComponentKind::LogicNand
        | ComponentKind::LogicXor => vec![
            CatalogPin { number: 1, name: "A".into(), pin_type: "Digital In".into(), description: "Logic input channel A".into() },
            CatalogPin { number: 2, name: "B".into(), pin_type: "Digital In".into(), description: "Logic input channel B".into() },
            CatalogPin { number: 3, name: "Y".into(), pin_type: "Digital Out".into(), description: "Push-pull CMOS logic output".into() },
        ],
        ComponentKind::Switch => vec![
            CatalogPin { number: 1, name: "1".into(), pin_type: "Passive".into(), description: "Contact pole terminal 1".into() },
            CatalogPin { number: 2, name: "2".into(), pin_type: "Passive".into(), description: "Contact throw terminal 2".into() },
        ],
        ComponentKind::VoltageSource | ComponentKind::Clock | ComponentKind::CurrentSource => vec![
            CatalogPin { number: 1, name: "+".into(), pin_type: "Power Out".into(), description: "Regulated / driven positive output".into() },
            CatalogPin { number: 2, name: "-".into(), pin_type: "Power".into(), description: "Ground return".into() },
        ],
        ComponentKind::Ground | ComponentKind::Probe => vec![
            CatalogPin { number: 1, name: "1".into(), pin_type: "Passive".into(), description: "Sense / reference terminal".into() },
        ],
    }
}

fn led_color_for(id: &str) -> Option<ColorRgba> {
    if id.contains("red") {
        Some(ColorRgba { r: 1.0, g: 0.16, b: 0.14, a: 1.0 })
    } else if id.contains("grn") || id.contains("green") {
        Some(ColorRgba { r: 0.12, g: 0.94, b: 0.45, a: 1.0 })
    } else if id.contains("blu") || id.contains("blue") {
        Some(ColorRgba { r: 0.14, g: 0.52, b: 1.0, a: 1.0 })
    } else if id.contains("amb") || id.contains("amber") {
        Some(ColorRgba { r: 1.0, g: 0.64, b: 0.08, a: 1.0 })
    } else if id.contains("wht") || id.contains("ws2812") {
        Some(ColorRgba { r: 0.88, g: 0.96, b: 1.0, a: 1.0 })
    } else {
        None
    }
}

fn build_part(s: PartSeed) -> CatalogPart {
    let wf = if s.kind == ComponentKind::Clock {
        WaveformKind::Pwm
    } else {
        WaveformKind::Dc
    };
    let esr = match s.kind {
        ComponentKind::Capacitor => if s.v1 >= 100e-6 { 0.18 } else { 0.03 },
        ComponentKind::Inductor => 0.08,
        _ => 0.05,
    };
    let v_min = (s.vnom * 0.72).max(0.0);
    CatalogPart {
        part_id: s.id.into(),
        mpn: s.mpn.into(),
        manufacturer: s.mfr.into(),
        name: s.name.into(),
        category: s.cat.into(),
        summary: s.summary.into(),
        package: s.pkg.into(),
        kind: s.kind,
        footprint: s.fp,
        primary_value: s.v1,
        secondary_value: s.v2,
        gain: s.gain,
        duty_cycle: 0.5,
        waveform: wf,
        esr_ohms: esr,
        emission_color: led_color_for(s.id),
        lcsc_part: s.lcsc.into(),
        unit_price_usd: s.price,
        rohs_compliant: true,
        lifecycle: "Active".into(),
        specs: DatasheetSpecs {
            v_supply_min_v: v_min,
            v_supply_nom_v: s.vnom,
            v_supply_max_v: (s.vmax * 0.85).max(s.vnom),
            v_abs_max_v: s.vmax,
            i_max_a: s.imax,
            p_max_w: s.pmax,
            temp_min_c: -40.0,
            temp_max_c: s.tmax,
            r_theta_ja_c_w: s.rth,
            tolerance_pct: s.tol,
            tempco_ppm: s.tempco,
            esd_hbm_kv: s.esd,
            technology: s.tech.into(),
            key_specs: vec![
                (s.spec1.0.into(), s.spec1.1.into()),
                (s.spec2.0.into(), s.spec2.1.into()),
                (s.spec3.0.into(), s.spec3.1.into()),
            ],
            datasheet_url: s.url.into(),
            notes: format!(
                "Normalized OpenCircuit model ({:?}, ±{:.1}% process tolerance, {:.0} ppm/°C drift, {:.1} kV HBM ESD).",
                s.kind, s.tol, s.tempco, s.esd
            ),
        },
        pins: pins_from_table(s.mpn, s.kind).unwrap_or_else(|| default_pins_for(s.kind, s.cat)),
    }
}

/// Returns the complete normalized 100-component OpenCircuit Hardware Vault.
pub fn component_catalog() -> Vec<CatalogPart> {
    use ComponentKind::*;
    use PackageFootprint::*;

    let seeds: Vec<PartSeed> = vec![
        // ================= 1. MCUs & Wireless Modules (10) =================
        PartSeed { id: "esp32_wroom_32e", mpn: "ESP32-WROOM-32E-N4", mfr: "Espressif Systems", name: "ESP32-WROOM-32E Wi-Fi/BLE MCU", cat: "MCUs & Wireless", summary: "Dual-core 240MHz Xtensa LX6 Wi-Fi 802.11b/g/n + Bluetooth LE module with 4MB QSPI flash & PCB antenna.", pkg: "Module-38P (18×25.5mm)", kind: Clock, fp: Qfp32, v1: 3.3, v2: 4.0, gain: 1.0, tol: 2.0, tempco: 50.0, rth: 38.0, pmax: 1.8, imax: 0.5, vmax: 3.6, vnom: 3.3, tmax: 85.0, esd: 2.0, tech: "40nm TSMC CMOS RF", lcsc: "C701341", price: 2.85, url: "https://www.espressif.com/sites/default/files/documentation/esp32-wroom-32e_esp32-wroom-32ue_datasheet_en.pdf", spec1: ("Core", "Dual Xtensa LX6 240MHz"), spec2: ("Memory", "520KB SRAM · 4MB Flash"), spec3: ("Radio", "2.4GHz Wi-Fi + BLE 4.2") },
        PartSeed { id: "esp32_s3_wroom_1", mpn: "ESP32-S3-WROOM-1-N16R8", mfr: "Espressif Systems", name: "ESP32-S3 AI / USB-OTG Module", cat: "MCUs & Wireless", summary: "Dual-core Xtensa LX7 with vector AI instructions, native USB-OTG, 16MB flash & 8MB octal PSRAM.", pkg: "Module-41P", kind: Clock, fp: Qfp32, v1: 3.3, v2: 5.0, gain: 1.0, tol: 2.0, tempco: 45.0, rth: 36.0, pmax: 2.1, imax: 0.6, vmax: 3.6, vnom: 3.3, tmax: 85.0, esd: 2.0, tech: "40nm Low-Power CMOS", lcsc: "C2913202", price: 4.10, url: "https://www.espressif.com/sites/default/files/documentation/esp32-s3-wroom-1_wroom-1u_datasheet_en.pdf", spec1: ("Core", "Dual LX7 240MHz + SIMD"), spec2: ("Memory", "16MB Flash · 8MB PSRAM"), spec3: ("USB", "Full-Speed USB OTG") },
        PartSeed { id: "esp32_c3_mini_1", mpn: "ESP32-C3-MINI-1-N4", mfr: "Espressif Systems", name: "ESP32-C3 RISC-V BLE5 Module", cat: "MCUs & Wireless", summary: "Ultra-compact 160MHz 32-bit RISC-V Wi-Fi + Bluetooth 5 (LE) module for IoT edge nodes.", pkg: "Module-53P (13×16.6mm)", kind: Clock, fp: Qfp32, v1: 3.3, v2: 3.0, gain: 1.0, tol: 2.0, tempco: 40.0, rth: 42.0, pmax: 1.2, imax: 0.35, vmax: 3.6, vnom: 3.3, tmax: 105.0, esd: 2.0, tech: "40nm RISC-V CMOS", lcsc: "C2838502", price: 1.95, url: "https://www.espressif.com/sites/default/files/documentation/esp32-c3-mini-1_datasheet_en.pdf", spec1: ("Core", "32-bit RISC-V 160MHz"), spec2: ("Radio", "Wi-Fi 4 + BLE 5.0"), spec3: ("Active I", "335mA TX / 5µA Deep Sleep") },
        PartSeed { id: "rp2040", mpn: "RP2040", mfr: "Raspberry Pi", name: "RP2040 Dual Cortex-M0+ MCU", cat: "MCUs & Wireless", summary: "Dual ARM Cortex-M0+ @ 133MHz with 264KB SRAM and 8 programmable PIO state machines.", pkg: "QFN-56 (7×7mm)", kind: Clock, fp: Qfp32, v1: 3.3, v2: 6.0, gain: 1.0, tol: 1.5, tempco: 35.0, rth: 44.0, pmax: 0.9, imax: 0.25, vmax: 3.63, vnom: 3.3, tmax: 85.0, esd: 2.0, tech: "40nm TSMC LP", lcsc: "C2040", price: 0.80, url: "https://datasheets.raspberrypi.com/rp2040/rp2040-datasheet.pdf", spec1: ("Core", "Dual Cortex-M0+ 133MHz"), spec2: ("PIO", "2× PIO Blocks (8 SM)"), spec3: ("SRAM", "264KB 6-Bank Striped") },
        PartSeed { id: "stm32f103c8t6", mpn: "STM32F103C8T6", mfr: "STMicroelectronics", name: "STM32F103C8T6 ARM Cortex-M3", cat: "MCUs & Wireless", summary: "72MHz ARM Cortex-M3 industrial workhorse with 64KB flash, CAN, USB, dual 12-bit 1MSPS ADCs.", pkg: "LQFP-48", kind: Clock, fp: Qfp32, v1: 3.3, v2: 4.0, gain: 1.0, tol: 1.5, tempco: 30.0, rth: 52.0, pmax: 0.65, imax: 0.15, vmax: 3.6, vnom: 3.3, tmax: 85.0, esd: 2.0, tech: "130nm Embedded Flash", lcsc: "C8734", price: 1.65, url: "https://www.st.com/resource/en/datasheet/stm32f103c8.pdf", spec1: ("Core", "Cortex-M3 72MHz"), spec2: ("ADC", "2× 12-bit 1µs 10ch"), spec3: ("Comms", "CAN 2.0B · USB · 3× USART") },
        PartSeed { id: "stm32f405rgt6", mpn: "STM32F405RGT6", mfr: "STMicroelectronics", name: "STM32F405 Cortex-M4F DSP MCU", cat: "MCUs & Wireless", summary: "168MHz ARM Cortex-M4 with hardware FPU, 1MB flash, 192KB SRAM & high-speed timers for FOC/flight control.", pkg: "LQFP-64", kind: Clock, fp: Qfp32, v1: 3.3, v2: 8.0, gain: 1.0, tol: 1.0, tempco: 25.0, rth: 45.0, pmax: 1.1, imax: 0.24, vmax: 3.6, vnom: 3.3, tmax: 85.0, esd: 2.0, tech: "90nm ART Flash CMOS", lcsc: "C15742", price: 5.40, url: "https://www.st.com/resource/en/datasheet/stm32f405rg.pdf", spec1: ("Core", "Cortex-M4F 168MHz (210 DMIPS)"), spec2: ("Memory", "1MB Flash · 192KB SRAM"), spec3: ("DAC/ADC", "2× 12-bit DAC · 3× 2.4MSPS ADC") },
        PartSeed { id: "atmega328p_au", mpn: "ATMEGA328P-AU", mfr: "Microchip", name: "ATmega328P 8-bit AVR MCU", cat: "MCUs & Wireless", summary: "Classic 20MHz 5V/3.3V AVR microcontroller with 32KB flash, 6 PWM channels & 10-bit ADC.", pkg: "TQFP-32", kind: Clock, fp: Qfp32, v1: 5.0, v2: 2.5, gain: 1.0, tol: 2.0, tempco: 40.0, rth: 64.0, pmax: 0.5, imax: 0.2, vmax: 5.5, vnom: 5.0, tmax: 85.0, esd: 2.0, tech: "350nm AVR picoPower", lcsc: "C14877", price: 1.85, url: "https://ww1.microchip.com/downloads/en/DeviceDoc/ATmega48A-PA-88A-PA-168A-PA-328-P-DS-DS40002061B.pdf", spec1: ("Core", "8-bit AVR 20MHz"), spec2: ("Supply", "1.8V–5.5V Wide Rail"), spec3: ("I/O Drive", "40mA Abs Max / Pin") },
        PartSeed { id: "attiny85_20su", mpn: "ATTINY85-20SU", mfr: "Microchip", name: "ATtiny85 8-Pin AVR MCU", cat: "MCUs & Wireless", summary: "Tiny 8-pin 20MHz microcontroller with 8KB flash and 64MHz PLL high-speed PWM timer.", pkg: "SOIC-8", kind: Clock, fp: Soic8, v1: 5.0, v2: 5.0, gain: 1.0, tol: 3.0, tempco: 50.0, rth: 115.0, pmax: 0.35, imax: 0.1, vmax: 5.5, vnom: 5.0, tmax: 85.0, esd: 2.0, tech: "AVR CMOS", lcsc: "C19036", price: 1.15, url: "https://ww1.microchip.com/downloads/en/DeviceDoc/Atmel-2586-AVR-8-bit-Microcontroller-ATtiny25-ATtiny45-ATtiny85_Datasheet.pdf", spec1: ("Flash/RAM", "8KB Flash · 512B SRAM"), spec2: ("Timers", "2× 8-bit w/ 64MHz PLL"), spec3: ("Package", "Compact 8-Pin SOIC") },
        PartSeed { id: "nrf52840_qiaa", mpn: "NRF52840-QIAA-R", mfr: "Nordic Semiconductor", name: "nRF52840 BLE 5.3 / Thread SoC", cat: "MCUs & Wireless", summary: "Ultra-low-power 64MHz Cortex-M4F multiprotocol BLE 5.3, Zigbee, Thread & Matter SoC with USB & NFC.", pkg: "aQFN-73", kind: Clock, fp: Qfp32, v1: 3.3, v2: 3.5, gain: 1.0, tol: 1.5, tempco: 30.0, rth: 40.0, pmax: 0.6, imax: 0.15, vmax: 5.5, vnom: 3.3, tmax: 85.0, esd: 2.0, tech: "55nm Ultra-LP RF", lcsc: "C190794", price: 3.60, url: "https://infocenter.nordicsemi.com/pdf/nRF52840_PS_v1.7.pdf", spec1: ("Radio", "+8dBm BLE 5.3 / 802.15.4"), spec2: ("Memory", "1MB Flash · 256KB RAM"), spec3: ("RX Current", "4.6mA @ 3V DC/DC") },
        PartSeed { id: "pic16f877a", mpn: "PIC16F877A-I/PT", mfr: "Microchip", name: "PIC16F877A Industrial 8-bit MCU", cat: "MCUs & Wireless", summary: "Rugged 5V industrial PIC microcontroller with 14KB flash, CCP PWM, and 8-ch 10-bit ADC.", pkg: "TQFP-44", kind: Clock, fp: Qfp32, v1: 5.0, v2: 2.0, gain: 1.0, tol: 2.0, tempco: 40.0, rth: 62.0, pmax: 0.8, imax: 0.25, vmax: 5.5, vnom: 5.0, tmax: 85.0, esd: 2.5, tech: "High-Noise-Margin CMOS", lcsc: "C10715", price: 3.20, url: "https://ww1.microchip.com/downloads/en/devicedoc/39582b.pdf", spec1: ("Core", "20MHz Harvard RISC"), spec2: ("EEPROM", "256B Integrated"), spec3: ("Noise Margin", "5V Schmitt Trigger I/O") },

        // ================= 2. Power Regulators & PMICs (10) =================
        PartSeed { id: "ams1117_3v3", mpn: "AMS1117-3.3", mfr: "Advanced Monolithic", name: "AMS1117-3.3 1A LDO Regulator", cat: "Power & PMIC", summary: "Low-dropout 3.3V linear voltage regulator rated to 1A output with internal thermal shutdown.", pkg: "SOT-223", kind: VoltageSource, fp: Sot23, v1: 3.3, v2: 0.0, gain: 1.0, tol: 1.5, tempco: 60.0, rth: 68.0, pmax: 1.2, imax: 1.0, vmax: 15.0, vnom: 3.3, tmax: 125.0, esd: 2.0, tech: "Bipolar LDO", lcsc: "C6186", price: 0.06, url: "http://www.advanced-monolithic.com/pdf/ds1117.pdf", spec1: ("Vout", "3.30V ±1.5%"), spec2: ("Dropout", "1.1V @ 800mA"), spec3: ("PSRR", "75dB @ 120Hz") },
        PartSeed { id: "lm7805", mpn: "L7805CV", mfr: "STMicroelectronics", name: "LM7805 5V 1.5A Linear Regulator", cat: "Power & PMIC", summary: "Classic TO-220 5.0V fixed positive linear regulator with SOA & short-circuit protection.", pkg: "TO-220", kind: VoltageSource, fp: To220, v1: 5.0, v2: 0.0, gain: 1.0, tol: 2.0, tempco: 80.0, rth: 50.0, pmax: 15.0, imax: 1.5, vmax: 35.0, vnom: 5.0, tmax: 150.0, esd: 2.5, tech: "Bipolar Linear", lcsc: "C7617", price: 0.28, url: "https://www.st.com/resource/en/datasheet/l78.pdf", spec1: ("Vout", "5.00V ±2%"), spec2: ("Vin Max", "35V DC"), spec3: ("Iout Max", "1.5A Thermal-Protected") },
        PartSeed { id: "lm317t", mpn: "LM317T", mfr: "Texas Instruments", name: "LM317 Adjustable 1.25–37V Reg", cat: "Power & PMIC", summary: "Adjustable 3-terminal linear regulator delivering 1.5A across 1.25V to 37V with 0.01%/V line reg.", pkg: "TO-220", kind: VoltageSource, fp: To220, v1: 9.0, v2: 0.0, gain: 1.0, tol: 1.5, tempco: 70.0, rth: 48.0, pmax: 15.0, imax: 1.5, vmax: 40.0, vnom: 9.0, tmax: 150.0, esd: 2.0, tech: "Bipolar Linear", lcsc: "C8220", price: 0.32, url: "https://www.ti.com/lit/ds/symlink/lm317.pdf", spec1: ("Range", "1.25V – 37V Adj"), spec2: ("Vref", "1.25V ±1.5%"), spec3: ("Ripple Rej", "80dB @ 120Hz") },
        PartSeed { id: "tps54302", mpn: "TPS54302DDCR", mfr: "Texas Instruments", name: "TPS54302 28V 3A Sync Buck", cat: "Power & PMIC", summary: "400kHz synchronous step-down buck converter (4.5–28V in, 3A out, 94% efficiency, EMI spread-spectrum).", pkg: "SOT-23-6", kind: VoltageSource, fp: Sot23, v1: 5.0, v2: 0.0, gain: 1.0, tol: 1.0, tempco: 30.0, rth: 96.0, pmax: 1.5, imax: 3.0, vmax: 28.0, vnom: 5.0, tmax: 150.0, esd: 2.0, tech: "Sync Buck CMOS", lcsc: "C116592", price: 0.62, url: "https://www.ti.com/lit/ds/symlink/tps54302.pdf", spec1: ("Efficiency", "94% @ 12V→5V 1.5A"), spec2: ("Fsw", "400kHz Eco-Mode"), spec3: ("Rds(on)", "85mΩ HS / 40mΩ LS") },
        PartSeed { id: "mp1584en", mpn: "MP1584EN-LF-Z", mfr: "Monolithic Power", name: "MP1584EN 28V 3A Step-Down", cat: "Power & PMIC", summary: "High-frequency (up to 1.5MHz) 3A compact buck converter with adjustable switching frequency.", pkg: "SOIC-8E", kind: VoltageSource, fp: Soic8, v1: 5.0, v2: 0.0, gain: 1.0, tol: 1.5, tempco: 40.0, rth: 50.0, pmax: 2.0, imax: 3.0, vmax: 28.0, vnom: 5.0, tmax: 150.0, esd: 2.0, tech: "BCDMOS Buck", lcsc: "C14259", price: 0.48, url: "https://www.monolithicpower.com/en/documentview/productdocument/index/version/2/document_type/Datasheet/lang/en/sku/MP1584EN-LF-Z/", spec1: ("Fsw", "100kHz – 1.5MHz"), spec2: ("Iq", "100µA Quiescent"), spec3: ("Vout", "0.8V – 25V Adj") },
        PartSeed { id: "mt3608", mpn: "MT3608", mfr: "Aerosemi", name: "MT3608 1.2MHz 2A Boost Reg", cat: "Power & PMIC", summary: "Compact 2V–24V input step-up DC/DC boost converter up to 28V output at 93% efficiency.", pkg: "SOT-23-6", kind: VoltageSource, fp: Sot23, v1: 12.0, v2: 0.0, gain: 1.0, tol: 2.0, tempco: 50.0, rth: 110.0, pmax: 1.0, imax: 2.0, vmax: 28.0, vnom: 12.0, tmax: 150.0, esd: 2.0, tech: "Current-Mode Boost", lcsc: "C84817", price: 0.09, url: "https://www.olimex.com/Products/Breadboarding/BB-PWR-3608/resources/MT3608.pdf", spec1: ("Vin Range", "2.0V – 24V"), spec2: ("Vout Max", "28V Step-Up"), spec3: ("Fsw", "1.2MHz Fixed") },
        PartSeed { id: "mcp73831", mpn: "MCP73831T-2ACI/OT", mfr: "Microchip", name: "MCP73831 500mA LiPo Charger", cat: "Power & PMIC", summary: "Single-cell 4.20V CC/CV Li-Ion / Li-Po charge management controller with programmable charge current.", pkg: "SOT-23-5", kind: VoltageSource, fp: Sot23, v1: 4.2, v2: 0.0, gain: 1.0, tol: 0.75, tempco: 25.0, rth: 130.0, pmax: 0.8, imax: 0.5, vmax: 6.0, vnom: 4.2, tmax: 125.0, esd: 2.0, tech: "Linear Li-Ion PMIC", lcsc: "C424093", price: 0.52, url: "https://ww1.microchip.com/downloads/en/DeviceDoc/MCP73831-Family-Data-Sheet-DS20001984H.pdf", spec1: ("Vreg", "4.20V ±0.75%"), spec2: ("Icharge", "15mA – 500mA Prog"), spec3: ("Status", "Tri-State STAT Pin") },
        PartSeed { id: "tp4056", mpn: "TP4056-42-ESOP8", mfr: "NanJing Top Power", name: "TP4056 1A Standalone Li-Ion", cat: "Power & PMIC", summary: "1A constant-current/constant-voltage linear charger for single-cell Li-Ion batteries with thermal foldback.", pkg: "ESOP-8", kind: VoltageSource, fp: Soic8, v1: 4.2, v2: 0.0, gain: 1.0, tol: 1.5, tempco: 40.0, rth: 62.0, pmax: 1.6, imax: 1.0, vmax: 8.0, vnom: 4.2, tmax: 145.0, esd: 2.0, tech: "Linear Charger", lcsc: "C16581", price: 0.08, url: "https://dlnmh9ip6v2uc.cloudfront.net/datasheets/Prototyping/TP4056.pdf", spec1: ("Icharge", "Up to 1000mA"), spec2: ("Vfloat", "4.20V ±1.5%"), spec3: ("Thermal", "Auto Current Foldback") },
        PartSeed { id: "tps63020", mpn: "TPS63020DSJR", mfr: "Texas Instruments", name: "TPS63020 4A Buck-Boost", cat: "Power & PMIC", summary: "High-efficiency 2.4MHz single-inductor buck-boost converter maintaining rock-solid 3.3V across 1.8–5.5V battery rails.", pkg: "VSON-14", kind: VoltageSource, fp: Soic8, v1: 3.3, v2: 0.0, gain: 1.0, tol: 1.0, tempco: 25.0, rth: 48.0, pmax: 2.2, imax: 4.0, vmax: 5.5, vnom: 3.3, tmax: 125.0, esd: 2.0, tech: "4-Switch Buck-Boost", lcsc: "C15483", price: 2.15, url: "https://www.ti.com/lit/ds/symlink/tps63020.pdf", spec1: ("Efficiency", "Up to 96%"), spec2: ("Vin Range", "1.8V – 5.5V Li-Ion"), spec3: ("Fsw", "2.4MHz Sync") },
        PartSeed { id: "ap2112k_3v3", mpn: "AP2112K-3.3TRG1", mfr: "Diodes Inc.", name: "AP2112K-3.3 Low-Noise 600mA LDO", cat: "Power & PMIC", summary: "Ultra-low dropout (250mV @ 600mA), low-noise 3.3V CMOS LDO with enable pin for ESP32/RF boards.", pkg: "SOT-23-5", kind: VoltageSource, fp: Sot23, v1: 3.3, v2: 0.0, gain: 1.0, tol: 1.5, tempco: 35.0, rth: 120.0, pmax: 0.65, imax: 0.6, vmax: 6.0, vnom: 3.3, tmax: 125.0, esd: 2.0, tech: "CMOS Ultra-LDO", lcsc: "C51118", price: 0.14, url: "https://www.diodes.com/assets/Datasheets/AP2112.pdf", spec1: ("Dropout", "250mV @ 600mA"), spec2: ("Iq", "55µA Low Quiescent"), spec3: ("Noise", "50µVrms (10Hz–100kHz)") },

        // ================= 3. Op-Amps, Comparators & Timers (10) =================
        PartSeed { id: "lm358", mpn: "LM358DR", mfr: "Texas Instruments", name: "LM358 Dual General Op-Amp", cat: "Op-Amps & Analog", summary: "Industry-standard dual single-supply operational amplifier (3–32V, 1MHz GBWP, ground-sensing inputs).", pkg: "SOIC-8", kind: OpAmp, fp: Soic8, v1: 100000.0, v2: 12.0, gain: 100000.0, tol: 3.0, tempco: 7.0, rth: 112.0, pmax: 0.65, imax: 0.04, vmax: 32.0, vnom: 12.0, tmax: 125.0, esd: 2.0, tech: "Bipolar Op-Amp", lcsc: "C7950", price: 0.08, url: "https://www.ti.com/lit/ds/symlink/lm358.pdf", spec1: ("GBWP", "1.0 MHz"), spec2: ("Vos", "2.0 mV typ"), spec3: ("Supply", "3V – 32V Single") },
        PartSeed { id: "tl072", mpn: "TL072IDR", mfr: "Texas Instruments", name: "TL072 Low-Noise JFET Op-Amp", cat: "Op-Amps & Analog", summary: "Dual low-noise JFET-input audio & instrumentation op-amp with 13V/µs slew rate & ultra-low bias current.", pkg: "SOIC-8", kind: OpAmp, fp: Soic8, v1: 200000.0, v2: 15.0, gain: 200000.0, tol: 2.0, tempco: 18.0, rth: 112.0, pmax: 0.68, imax: 0.04, vmax: 36.0, vnom: 15.0, tmax: 125.0, esd: 2.0, tech: "BiFET JFET-Input", lcsc: "C6962", price: 0.24, url: "https://www.ti.com/lit/ds/symlink/tl072.pdf", spec1: ("Noise", "18 nV/√Hz @ 1kHz"), spec2: ("Slew Rate", "13 V/µs"), spec3: ("Ibias", "65 pA JFET Input") },
        PartSeed { id: "ne5532", mpn: "NE5532DR", mfr: "Texas Instruments", name: "NE5532 Low-Noise Audio Op-Amp", cat: "Op-Amps & Analog", summary: "Studio-reference dual audio op-amp (5 nV/√Hz noise floor, 10MHz GBWP, 600Ω output drive).", pkg: "SOIC-8", kind: OpAmp, fp: Soic8, v1: 100000.0, v2: 15.0, gain: 100000.0, tol: 2.0, tempco: 10.0, rth: 97.0, pmax: 0.85, imax: 0.06, vmax: 44.0, vnom: 15.0, tmax: 150.0, esd: 2.0, tech: "Low-Noise Bipolar", lcsc: "C7426", price: 0.22, url: "https://www.ti.com/lit/ds/symlink/ne5532.pdf", spec1: ("Noise", "5.0 nV/√Hz"), spec2: ("GBWP", "10 MHz"), spec3: ("Drive", "10Vrms into 600Ω") },
        PartSeed { id: "opa2134", mpn: "OPA2134UA", mfr: "Texas Instruments", name: "OPA2134 Ultra-Low THD Audio Op-Amp", cat: "Op-Amps & Analog", summary: "Hi-Fi FET-input dual op-amp boasting 0.00008% THD+N, 20V/µs slew rate & 8MHz bandwidth.", pkg: "SOIC-8", kind: OpAmp, fp: Soic8, v1: 300000.0, v2: 15.0, gain: 300000.0, tol: 1.0, tempco: 5.0, rth: 110.0, pmax: 0.7, imax: 0.035, vmax: 36.0, vnom: 15.0, tmax: 125.0, esd: 2.0, tech: "Difet Audio", lcsc: "C10360", price: 3.10, url: "https://www.ti.com/lit/ds/symlink/opa2134.pdf", spec1: ("THD+N", "0.00008% @ 1kHz"), spec2: ("Slew Rate", "20 V/µs"), spec3: ("Noise", "8 nV/√Hz") },
        PartSeed { id: "mcp6002", mpn: "MCP6002-I/SN", mfr: "Microchip", name: "MCP6002 Rail-to-Rail 1MHz Op-Amp", cat: "Op-Amps & Analog", summary: "Low-voltage 1.8V–6.0V rail-to-rail I/O dual CMOS op-amp ideal for 3.3V ADC sensor conditioning.", pkg: "SOIC-8", kind: OpAmp, fp: Soic8, v1: 100000.0, v2: 5.0, gain: 100000.0, tol: 2.0, tempco: 2.0, rth: 125.0, pmax: 0.4, imax: 0.025, vmax: 6.5, vnom: 3.3, tmax: 125.0, esd: 4.0, tech: "Rail-to-Rail CMOS", lcsc: "C7377", price: 0.36, url: "https://ww1.microchip.com/downloads/en/DeviceDoc/21733j.pdf", spec1: ("Rail-to-Rail", "Input & Output R2R"), spec2: ("Iq", "100µA / ch"), spec3: ("Supply", "1.8V – 6.0V") },
        PartSeed { id: "lm393", mpn: "LM393DR", mfr: "Texas Instruments", name: "LM393 Dual Voltage Comparator", cat: "Op-Amps & Analog", summary: "Fast open-collector dual differential comparator for zero-crossing, threshold & window detection.", pkg: "SOIC-8", kind: OpAmp, fp: Soic8, v1: 200000.0, v2: 5.0, gain: 200000.0, tol: 3.0, tempco: 10.0, rth: 112.0, pmax: 0.57, imax: 0.02, vmax: 36.0, vnom: 5.0, tmax: 125.0, esd: 2.0, tech: "Bipolar Comparator", lcsc: "C7953", price: 0.07, url: "https://www.ti.com/lit/ds/symlink/lm393.pdf", spec1: ("Response", "300ns Large-Signal"), spec2: ("Output", "Open-Collector 16mA"), spec3: ("Supply", "2V – 36V") },
        PartSeed { id: "lm339", mpn: "LM339DR", mfr: "Texas Instruments", name: "LM339 Quad Differential Comparator", cat: "Op-Amps & Analog", summary: "Four independent precision voltage comparators in one 14-pin package for multi-level fault supervisors.", pkg: "SOIC-14", kind: OpAmp, fp: Soic8, v1: 200000.0, v2: 12.0, gain: 200000.0, tol: 3.0, tempco: 10.0, rth: 86.0, pmax: 0.78, imax: 0.02, vmax: 36.0, vnom: 12.0, tmax: 125.0, esd: 2.0, tech: "Bipolar Comparator", lcsc: "C7952", price: 0.10, url: "https://www.ti.com/lit/ds/symlink/lm339.pdf", spec1: ("Channels", "4× Comparators"), spec2: ("Vos", "2.0mV typ"), spec3: ("Supply", "2V – 36V") },
        PartSeed { id: "ina219", mpn: "INA219AIDCNR", mfr: "Texas Instruments", name: "INA219 26V High-Side Current Mon", cat: "Op-Amps & Analog", summary: "Zero-drift bidirectional current/power shunt monitor with 12-bit ADC & I2C telemetry up to 26V bus.", pkg: "SOT-23-8", kind: OpAmp, fp: Soic8, v1: 50000.0, v2: 5.0, gain: 50000.0, tol: 0.5, tempco: 10.0, rth: 120.0, pmax: 0.3, imax: 0.02, vmax: 26.0, vnom: 3.3, tmax: 125.0, esd: 2.5, tech: "Zero-Drift CMOS", lcsc: "C87469", price: 1.45, url: "https://www.ti.com/lit/ds/symlink/ina219.pdf", spec1: ("Accuracy", "0.5% Max Gain Err"), spec2: ("Bus Range", "0V – 26V High-Side"), spec3: ("Interface", "I2C 12-bit Telemetry") },
        PartSeed { id: "ina240", mpn: "INA240A1DR", mfr: "Texas Instruments", name: "INA240 80V PWM-Reject Current Amp", cat: "Op-Amps & Analog", summary: "Enhanced PWM rejection current-sense amplifier (-4V to +80V CMR) for motor phases & H-bridges.", pkg: "SOIC-8", kind: OpAmp, fp: Soic8, v1: 20000.0, v2: 5.0, gain: 20.0, tol: 0.2, tempco: 2.5, rth: 112.0, pmax: 0.4, imax: 0.03, vmax: 80.0, vnom: 5.0, tmax: 125.0, esd: 3.0, tech: "Zero-Drift HV BiCMOS", lcsc: "C143572", price: 2.30, url: "https://www.ti.com/lit/ds/symlink/ina240.pdf", spec1: ("CMRR", "132dB DC / 93dB 50kHz"), spec2: ("Gain", "20 V/V ±0.2%"), spec3: ("CMR", "-4V to +80V") },
        PartSeed { id: "ne555", mpn: "NE555DR", mfr: "Texas Instruments", name: "NE555 Precision Timer / Oscillator", cat: "Op-Amps & Analog", summary: "Iconic astable/monostable precision timer generating clean square/PWM pulses with 200mA push-pull output.", pkg: "SOIC-8", kind: Clock, fp: Dip8, v1: 5.0, v2: 3.0, gain: 1.0, tol: 1.0, tempco: 50.0, rth: 97.0, pmax: 0.6, imax: 0.2, vmax: 16.0, vnom: 5.0, tmax: 125.0, esd: 2.0, tech: "Bipolar Timer", lcsc: "C46749", price: 0.07, url: "https://www.ti.com/lit/ds/symlink/ne555.pdf", spec1: ("Output", "200mA Source/Sink"), spec2: ("Supply", "4.5V – 16V"), spec3: ("Stability", "50 ppm/°C Timing") },

        // ================= 4. MOSFETs & Power Switches (10) =================
        PartSeed { id: "irlz44n", mpn: "IRLZ44NPBF", mfr: "Infineon", name: "IRLZ44N 55V 47A Logic N-MOSFET", cat: "MOSFETs", summary: "Logic-level 5V-gate power N-MOSFET with ultra-low 22mΩ Rds(on) for high-current PWM switching.", pkg: "TO-220", kind: MosfetN, fp: To220, v1: 1.6, v2: 0.022, gain: 4.5, tol: 10.0, tempco: 4500.0, rth: 62.0, pmax: 110.0, imax: 47.0, vmax: 55.0, vnom: 12.0, tmax: 175.0, esd: 2.0, tech: "HEXFET Trench", lcsc: "C107424", price: 0.72, url: "https://www.infineon.com/dgdl/Infineon-IRLZ44N-DataSheet-v01_01-EN.pdf", spec1: ("Rds(on)", "22 mΩ @ Vgs=5V"), spec2: ("Vth", "1.0V – 2.0V Logic"), spec3: ("Qg", "48 nC Total Gate") },
        PartSeed { id: "irf540n", mpn: "IRF540NPBF", mfr: "Infineon", name: "IRF540N 100V 33A Power N-MOSFET", cat: "MOSFETs", summary: "Rugged 100V Vds power MOSFET for 24V/48V motor controllers, audio amps & DC-DC converters.", pkg: "TO-220", kind: MosfetN, fp: To220, v1: 3.0, v2: 0.044, gain: 3.8, tol: 10.0, tempco: 4800.0, rth: 62.0, pmax: 130.0, imax: 33.0, vmax: 100.0, vnom: 24.0, tmax: 175.0, esd: 2.0, tech: "HEXFET Planar", lcsc: "C107419", price: 0.65, url: "https://www.infineon.com/dgdl/Infineon-IRF540N-DataSheet-v01_01-EN.pdf", spec1: ("Vds Max", "100V Avalanche Rated"), spec2: ("Rds(on)", "44 mΩ @ Vgs=10V"), spec3: ("Id Cont", "33A @ 25°C") },
        PartSeed { id: "irfz44n", mpn: "IRFZ44NPBF", mfr: "Infineon", name: "IRFZ44N 55V 49A Power N-MOSFET", cat: "MOSFETs", summary: "High-current 17.5mΩ general-purpose switching N-MOSFET for 10V gate drivers.", pkg: "TO-220", kind: MosfetN, fp: To220, v1: 2.8, v2: 0.018, gain: 5.0, tol: 10.0, tempco: 4500.0, rth: 62.0, pmax: 94.0, imax: 49.0, vmax: 55.0, vnom: 12.0, tmax: 175.0, esd: 2.0, tech: "HEXFET Trench", lcsc: "C107420", price: 0.54, url: "https://www.infineon.com/dgdl/Infineon-IRFZ44N-DataSheet-v01_01-EN.pdf", spec1: ("Rds(on)", "17.5 mΩ @ 10V"), spec2: ("Id Cont", "49A"), spec3: ("Tj Max", "175°C") },
        PartSeed { id: "mos_2n7002", mpn: "2N7002", mfr: "ON Semiconductor", name: "2N7002 60V Small-Signal N-MOS", cat: "MOSFETs", summary: "Ubiquitous SOT-23 logic-level signal N-MOSFET for I2C level shifting, LED drivers & relay coils.", pkg: "SOT-23", kind: MosfetN, fp: Sot23, v1: 1.8, v2: 1.6, gain: 0.35, tol: 12.0, tempco: 3800.0, rth: 357.0, pmax: 0.35, imax: 0.3, vmax: 60.0, vnom: 5.0, tmax: 150.0, esd: 2.0, tech: "DMOS Signal FET", lcsc: "C8545", price: 0.02, url: "https://www.onsemi.com/pdf/datasheet/nds7002a-d.pdf", spec1: ("Rds(on)", "1.6 Ω @ 5V"), spec2: ("Ciss", "22 pF Ultra-Low"), spec3: ("Use", "I2C Shift · Logic Buf") },
        PartSeed { id: "bs170", mpn: "BS170", mfr: "ON Semiconductor", name: "BS170 60V 500mA TO-92 N-MOSFET", cat: "MOSFETs", summary: "Breadboard-friendly through-hole small-signal N-MOSFET for prototyping logic & audio stages.", pkg: "TO-92", kind: MosfetN, fp: Sot23, v1: 2.1, v2: 1.2, gain: 0.45, tol: 12.0, tempco: 3800.0, rth: 150.0, pmax: 0.83, imax: 0.5, vmax: 60.0, vnom: 5.0, tmax: 150.0, esd: 1.5, tech: "DMOS Trench", lcsc: "C91003", price: 0.08, url: "https://www.onsemi.com/pdf/datasheet/bs170-d.pdf", spec1: ("Id Max", "500 mA"), spec2: ("Vth", "2.1V typ"), spec3: ("Pitch", "2.54mm Breadboard") },
        PartSeed { id: "ao3400a", mpn: "AO3400A", mfr: "Alpha & Omega", name: "AO3400A 30V 5.7A 3.3V N-MOS", cat: "MOSFETs", summary: "Ultra-low 26.5mΩ SMD N-MOSFET that turns fully ON at 2.5V–3.3V directly from ESP32/STM32 GPIO!", pkg: "SOT-23", kind: MosfetN, fp: Sot23, v1: 1.05, v2: 0.027, gain: 5.5, tol: 10.0, tempco: 3500.0, rth: 125.0, pmax: 1.4, imax: 5.7, vmax: 30.0, vnom: 3.3, tmax: 150.0, esd: 2.0, tech: "Trench LV-MOS", lcsc: "C20917", price: 0.04, url: "https://www.aosmd.com/res/datasheets/AO3400A.pdf", spec1: ("Rds(on)", "26.5 mΩ @ Vgs=4.5V"), spec2: ("3.3V Drive", "33 mΩ @ Vgs=2.5V"), spec3: ("Id Cont", "5.7A in SOT-23") },
        PartSeed { id: "ao3401a", mpn: "AO3401A", mfr: "Alpha & Omega", name: "AO3401A -30V 4A High-Side P-MOS", cat: "MOSFETs", summary: "Complementary 3.3V-compatible P-channel MOSFET for high-side load switching & reverse-polarity protection.", pkg: "SOT-23", kind: MosfetP, fp: Sot23, v1: 1.0, v2: 0.05, gain: 3.5, tol: 10.0, tempco: 3600.0, rth: 125.0, pmax: 1.4, imax: 4.0, vmax: 30.0, vnom: 5.0, tmax: 150.0, esd: 2.0, tech: "Trench P-MOS", lcsc: "C15127", price: 0.05, url: "https://www.aosmd.com/res/datasheets/AO3401A.pdf", spec1: ("Rds(on)", "50 mΩ @ -4.5V"), spec2: ("Id Cont", "4.0A High-Side"), spec3: ("Use", "Power Path · Rev Prot") },
        PartSeed { id: "si2301ds", mpn: "SI2301CDS-T1-GE3", mfr: "Vishay", name: "Si2301 -20V 2.3A Low-Vth P-MOS", cat: "MOSFETs", summary: "Low-threshold P-channel MOSFET for 1.8V–5V battery power gating & USB load switching.", pkg: "SOT-23", kind: MosfetP, fp: Sot23, v1: 0.85, v2: 0.11, gain: 2.4, tol: 10.0, tempco: 3400.0, rth: 166.0, pmax: 0.75, imax: 2.3, vmax: 20.0, vnom: 3.3, tmax: 150.0, esd: 2.0, tech: "TrenchFET Gen2", lcsc: "C10487", price: 0.04, url: "https://www.vishay.com/docs/68741/si2301cd.pdf", spec1: ("Vth", "-0.85V Ultra-Low"), spec2: ("Rds(on)", "112 mΩ @ -4.5V"), spec3: ("Id", "2.3A") },
        PartSeed { id: "irf9540n", mpn: "IRF9540NPBF", mfr: "Infineon", name: "IRF9540N -100V 23A Power P-MOS", cat: "MOSFETs", summary: "High-voltage TO-220 P-channel power MOSFET pairing cleanly with IRF540N in H-bridges.", pkg: "TO-220", kind: MosfetP, fp: To220, v1: 3.0, v2: 0.117, gain: 2.6, tol: 10.0, tempco: 4500.0, rth: 62.0, pmax: 140.0, imax: 23.0, vmax: 100.0, vnom: 24.0, tmax: 175.0, esd: 2.0, tech: "HEXFET P-Ch", lcsc: "C107428", price: 0.82, url: "https://www.infineon.com/dgdl/Infineon-IRF9540N-DataSheet-v01_01-EN.pdf", spec1: ("Vds Max", "-100V"), spec2: ("Rds(on)", "117 mΩ"), spec3: ("Id Cont", "23A") },
        PartSeed { id: "csd18532kcs", mpn: "CSD18532KCS", mfr: "Texas Instruments", name: "CSD18532 60V 100A NexFET", cat: "MOSFETs", summary: "Ultra-low 2.6mΩ NexFET power N-MOSFET for high-power BLDC ESCs, solar MPPT & DC buses.", pkg: "TO-220", kind: MosfetN, fp: To220, v1: 1.9, v2: 0.01, gain: 8.5, tol: 8.0, tempco: 4000.0, rth: 45.0, pmax: 185.0, imax: 100.0, vmax: 60.0, vnom: 24.0, tmax: 175.0, esd: 2.5, tech: "TI NexFET Trench", lcsc: "C192440", price: 1.65, url: "https://www.ti.com/lit/ds/symlink/csd18532kcs.pdf", spec1: ("Rds(on)", "2.6 mΩ @ 10V"), spec2: ("Id Max", "100A Silicon Limit"), spec3: ("Qg", "51 nC Fast Switch") },

        // ================= 5. BJTs & Darlingtons (8) =================
        PartSeed { id: "bjt_2n2222a", mpn: "2N2222A", mfr: "ON Semiconductor", name: "2N2222A 40V 800mA NPN BJT", cat: "BJTs", summary: "Iconic high-speed NPN switching and linear amplifier transistor (fT=300MHz, hFE≈180).", pkg: "TO-92", kind: BjtNpn, fp: Sot23, v1: 0.7, v2: 0.68, gain: 180.0, tol: 15.0, tempco: -2000.0, rth: 180.0, pmax: 0.625, imax: 0.8, vmax: 40.0, vnom: 12.0, tmax: 150.0, esd: 2.0, tech: "Epitaxial Planar NPN", lcsc: "C118537", price: 0.05, url: "https://www.onsemi.com/pdf/datasheet/p2n2222a-d.pdf", spec1: ("hFE", "100 – 300"), spec2: ("fT", "300 MHz"), spec3: ("Ic Max", "800 mA") },
        PartSeed { id: "bjt_2n3904", mpn: "2N3904BU", mfr: "ON Semiconductor", name: "2N3904 40V 200mA General NPN", cat: "BJTs", summary: "Low-noise small-signal NPN transistor for analog preamps, oscillators & breadboard logic.", pkg: "TO-92", kind: BjtNpn, fp: Sot23, v1: 0.7, v2: 0.66, gain: 200.0, tol: 15.0, tempco: -2000.0, rth: 200.0, pmax: 0.625, imax: 0.2, vmax: 40.0, vnom: 12.0, tmax: 150.0, esd: 2.0, tech: "Planar NPN", lcsc: "C107442", price: 0.03, url: "https://www.onsemi.com/pdf/datasheet/2n3903-d.pdf", spec1: ("hFE", "100 – 300"), spec2: ("NF", "5 dB Low Noise"), spec3: ("Ic Max", "200 mA") },
        PartSeed { id: "bjt_2n3906", mpn: "2N3906BU", mfr: "ON Semiconductor", name: "2N3906 40V 200mA Complement BJT", cat: "BJTs", summary: "Complementary small-signal BJT matched to 2N3904 for push-pull & current mirror stages.", pkg: "TO-92", kind: BjtNpn, fp: Sot23, v1: 0.7, v2: 0.66, gain: 180.0, tol: 15.0, tempco: -2000.0, rth: 200.0, pmax: 0.625, imax: 0.2, vmax: 40.0, vnom: 12.0, tmax: 150.0, esd: 2.0, tech: "Planar Bipolar", lcsc: "C107444", price: 0.03, url: "https://www.onsemi.com/pdf/datasheet/2n3906-d.pdf", spec1: ("hFE", "100 – 300"), spec2: ("fT", "250 MHz"), spec3: ("Match", "2N3904 Pair") },
        PartSeed { id: "bc547b", mpn: "BC547B", mfr: "Nexperia", name: "BC547B 45V Low-Noise NPN", cat: "BJTs", summary: "High-gain European standard small-signal NPN transistor (hFE 200–450) for precision audio & sensors.", pkg: "TO-92", kind: BjtNpn, fp: Sot23, v1: 0.7, v2: 0.65, gain: 300.0, tol: 12.0, tempco: -2000.0, rth: 200.0, pmax: 0.5, imax: 0.1, vmax: 45.0, vnom: 12.0, tmax: 150.0, esd: 2.0, tech: "Low-Noise NPN", lcsc: "C17654", price: 0.04, url: "https://assets.nexperia.com/documents/data-sheet/BC547_SER.pdf", spec1: ("hFE Bin B", "200 – 450"), spec2: ("Vce(sat)", "90 mV typ"), spec3: ("Vceo", "45 V") },
        PartSeed { id: "bc557b", mpn: "BC557B", mfr: "Nexperia", name: "BC557B 45V High-Gain BJT", cat: "BJTs", summary: "High-gain complementary bipolar transistor for differential pairs and low-noise preamplifiers.", pkg: "TO-92", kind: BjtNpn, fp: Sot23, v1: 0.7, v2: 0.65, gain: 280.0, tol: 12.0, tempco: -2000.0, rth: 200.0, pmax: 0.5, imax: 0.1, vmax: 45.0, vnom: 12.0, tmax: 150.0, esd: 2.0, tech: "Low-Noise Bipolar", lcsc: "C17655", price: 0.04, url: "https://assets.nexperia.com/documents/data-sheet/BC556_557.pdf", spec1: ("hFE Bin B", "220 – 475"), spec2: ("NF", "2 dB typ"), spec3: ("Vceo", "45 V") },
        PartSeed { id: "tip120", mpn: "TIP120", mfr: "STMicroelectronics", name: "TIP120 60V 5A NPN Darlington", cat: "BJTs", summary: "Monolithic high-gain (hFE=1000) Darlington power transistor for solenoids, relays & DC motors.", pkg: "TO-220", kind: BjtNpn, fp: To220, v1: 1.4, v2: 0.85, gain: 450.0, tol: 20.0, tempco: -4000.0, rth: 62.5, pmax: 65.0, imax: 5.0, vmax: 60.0, vnom: 24.0, tmax: 150.0, esd: 2.5, tech: "Monolithic Darlington", lcsc: "C11867", price: 0.42, url: "https://www.st.com/resource/en/datasheet/tip120.pdf", spec1: ("hFE Min", "1000 @ 3A"), spec2: ("Ic Cont", "5.0A / 8A Peak"), spec3: ("Vceo", "60V") },
        PartSeed { id: "tip31c", mpn: "TIP31C", mfr: "STMicroelectronics", name: "TIP31C 100V 3A Power NPN", cat: "BJTs", summary: "Medium-power 100V linear audio & power pass transistor in TO-220 package.", pkg: "TO-220", kind: BjtNpn, fp: To220, v1: 0.75, v2: 0.72, gain: 60.0, tol: 18.0, tempco: -2000.0, rth: 62.5, pmax: 40.0, imax: 3.0, vmax: 100.0, vnom: 24.0, tmax: 150.0, esd: 2.5, tech: "Power Planar NPN", lcsc: "C11869", price: 0.36, url: "https://www.st.com/resource/en/datasheet/tip31a.pdf", spec1: ("Vceo", "100V"), spec2: ("Ic Cont", "3.0A"), spec3: ("Ptot", "40W @ Tc=25°C") },
        PartSeed { id: "mmbt2222a", mpn: "MMBT2222ALT1G", mfr: "ON Semiconductor", name: "MMBT2222A SMD 40V 600mA NPN", cat: "BJTs", summary: "Surface-mount SOT-23 edition of the 2N2222A for compact automated SMT assemblies.", pkg: "SOT-23", kind: BjtNpn, fp: Sot23, v1: 0.7, v2: 0.68, gain: 180.0, tol: 15.0, tempco: -2000.0, rth: 357.0, pmax: 0.3, imax: 0.6, vmax: 40.0, vnom: 12.0, tmax: 150.0, esd: 2.0, tech: "SMT Planar NPN", lcsc: "C8512", price: 0.02, url: "https://www.onsemi.com/pdf/datasheet/mmbt2222alt1-d.pdf", spec1: ("hFE", "100 – 300"), spec2: ("fT", "300 MHz"), spec3: ("Package", "SOT-23 SMT") },

        // ================= 6. Diodes, Zeners & TVS (10) =================
        PartSeed { id: "d_1n4148", mpn: "1N4148W", mfr: "Vishay", name: "1N4148 100V 4ns Signal Diode", cat: "Diodes & TVS", summary: "Ultra-fast 4ns reverse-recovery switching diode for logic clamping, flyback & signal detection.", pkg: "SOD-123", kind: Diode, fp: Smd0805, v1: 0.72, v2: 0.15, gain: 1.0, tol: 5.0, tempco: -2000.0, rth: 300.0, pmax: 0.4, imax: 0.3, vmax: 100.0, vnom: 12.0, tmax: 150.0, esd: 4.0, tech: "Fast Silicon PN", lcsc: "C81598", price: 0.01, url: "https://www.vishay.com/docs/81857/1n4148.pdf", spec1: ("trr", "4 ns Ultra-Fast"), spec2: ("Vf", "0.72V @ 10mA"), spec3: ("Vrrm", "100V") },
        PartSeed { id: "d_1n4007", mpn: "1N4007", mfr: "Vishay", name: "1N4007 1000V 1A Rectifier Diode", cat: "Diodes & TVS", summary: "General-purpose 1kV 1A silicon power rectifier for AC-DC bridges & reverse-polarity protection.", pkg: "DO-41 / SMA", kind: Diode, fp: Smd0805, v1: 0.92, v2: 1.0, gain: 1.0, tol: 5.0, tempco: -2000.0, rth: 100.0, pmax: 1.1, imax: 1.0, vmax: 1000.0, vnom: 24.0, tmax: 150.0, esd: 4.0, tech: "Diffused PN Rectifier", lcsc: "C2144", price: 0.02, url: "https://www.vishay.com/docs/88503/1n4001.pdf", spec1: ("Vrrm", "1000V"), spec2: ("Ifsm", "30A Surge"), spec3: ("Vf", "0.95V @ 1A") },
        PartSeed { id: "d_1n5819", mpn: "1N5819HW", mfr: "Diodes Inc.", name: "1N5819 40V 1A Schottky Barrier", cat: "Diodes & TVS", summary: "Low forward-drop (0.38V) fast Schottky diode for buck catch stages & OR-ing power rails.", pkg: "SOD-123", kind: Diode, fp: Smd0805, v1: 0.38, v2: 1.0, gain: 1.0, tol: 5.0, tempco: -1500.0, rth: 160.0, pmax: 0.5, imax: 1.0, vmax: 40.0, vnom: 12.0, tmax: 125.0, esd: 4.0, tech: "Metal-Silicon Schottky", lcsc: "C8598", price: 0.02, url: "https://www.diodes.com/assets/Datasheets/ds30217.pdf", spec1: ("Vf", "0.38V @ 0.5A"), spec2: ("Vrrm", "40V"), spec3: ("Switching", "Zero Minority Recovery") },
        PartSeed { id: "ss14", mpn: "SS14", mfr: "Vishay", name: "SS14 40V 1A SMA Schottky", cat: "Diodes & TVS", summary: "Compact SMA surface-mount 40V 1A Schottky freewheeling & reverse-protection diode.", pkg: "SMA (DO-214AC)", kind: Diode, fp: Smd0805, v1: 0.42, v2: 1.0, gain: 1.0, tol: 5.0, tempco: -1500.0, rth: 88.0, pmax: 1.2, imax: 1.0, vmax: 40.0, vnom: 12.0, tmax: 150.0, esd: 4.0, tech: "SMA Schottky", lcsc: "C2480", price: 0.02, url: "https://www.vishay.com/docs/88746/ss12.pdf", spec1: ("Vf", "0.42V @ 1A"), spec2: ("If(av)", "1.0A"), spec3: ("Package", "SMA SMT") },
        PartSeed { id: "ss34", mpn: "SS34", mfr: "Vishay", name: "SS34 40V 3A Power Schottky", cat: "Diodes & TVS", summary: "High-current 3A SMB Schottky barrier rectifier for switching buck/boost converters.", pkg: "SMB (DO-214AA)", kind: Diode, fp: Smd0805, v1: 0.45, v2: 3.0, gain: 1.0, tol: 5.0, tempco: -1500.0, rth: 55.0, pmax: 2.4, imax: 3.0, vmax: 40.0, vnom: 12.0, tmax: 150.0, esd: 4.0, tech: "Power Schottky", lcsc: "C8678", price: 0.04, url: "https://www.vishay.com/docs/88751/ss32.pdf", spec1: ("If(av)", "3.0A Cont / 100A Surge"), spec2: ("Vf", "0.45V @ 3A"), spec3: ("Vrrm", "40V") },
        PartSeed { id: "bat54s", mpn: "BAT54S", mfr: "Nexperia", name: "BAT54S Dual Series Schottky", cat: "Diodes & TVS", summary: "Dual series-connected low-Vf Schottky diodes in SOT-23 for ADC input rail clamping.", pkg: "SOT-23", kind: Diode, fp: Sot23, v1: 0.34, v2: 0.2, gain: 1.0, tol: 5.0, tempco: -1500.0, rth: 350.0, pmax: 0.25, imax: 0.2, vmax: 30.0, vnom: 3.3, tmax: 150.0, esd: 4.0, tech: "Planar Schottky", lcsc: "C37704", price: 0.02, url: "https://assets.nexperia.com/documents/data-sheet/BAT54_SER.pdf", spec1: ("Vf", "0.32V @ 1mA"), spec2: ("Cd", "10 pF Low Cap"), spec3: ("Config", "Dual Series Clamp") },
        PartSeed { id: "bzx84c5v1", mpn: "BZX84C5V1", mfr: "Nexperia", name: "BZX84C5V1 5.1V Zener Clamp", cat: "Diodes & TVS", summary: "Precision 5.1V ±5% Zener voltage reference and over-voltage clamping diode in SOT-23.", pkg: "SOT-23", kind: Diode, fp: Sot23, v1: 0.72, v2: 0.05, gain: 1.0, tol: 5.0, tempco: 500.0, rth: 350.0, pmax: 0.3, imax: 0.06, vmax: 5.1, vnom: 5.1, tmax: 150.0, esd: 8.0, tech: "Zener Silicon", lcsc: "C8062", price: 0.02, url: "https://assets.nexperia.com/documents/data-sheet/BZX84_SER.pdf", spec1: ("Vz", "5.1V ±5%"), spec2: ("Ptot", "300 mW"), spec3: ("Zz", "60Ω Dynamic") },
        PartSeed { id: "bzx84c3v3", mpn: "BZX84C3V3", mfr: "Nexperia", name: "BZX84C3V3 3.3V Zener Clamp", cat: "Diodes & TVS", summary: "3.3V Zener protection diode safeguarding 3.3V MCU ADC & GPIO inputs.", pkg: "SOT-23", kind: Diode, fp: Sot23, v1: 0.70, v2: 0.05, gain: 1.0, tol: 5.0, tempco: -400.0, rth: 350.0, pmax: 0.3, imax: 0.08, vmax: 3.3, vnom: 3.3, tmax: 150.0, esd: 8.0, tech: "Zener Silicon", lcsc: "C8058", price: 0.02, url: "https://assets.nexperia.com/documents/data-sheet/BZX84_SER.pdf", spec1: ("Vz", "3.3V ±5%"), spec2: ("Ptot", "300 mW"), spec3: ("Use", "3.3V Rail Clamp") },
        PartSeed { id: "smbj15a", mpn: "SMBJ15A", mfr: "Littelfuse", name: "SMBJ15A 600W 15V TVS Surge", cat: "Diodes & TVS", summary: "600W peak-pulse transient voltage suppressor protecting 12V industrial/automotive rails from load dump & ESD.", pkg: "SMB", kind: Diode, fp: Smd0805, v1: 0.85, v2: 2.0, gain: 1.0, tol: 5.0, tempco: 600.0, rth: 65.0, pmax: 5.0, imax: 24.6, vmax: 15.0, vnom: 12.0, tmax: 150.0, esd: 30.0, tech: "Avalanche TVS", lcsc: "C17652", price: 0.09, url: "https://www.littelfuse.com/media?resourcetype=datasheets&itemid=8a49c002-770e-4e40-8b2f-2cfbe9cf83b4", spec1: ("Pppm", "600W (10/1000µs)"), spec2: ("Vrwm / Vc", "15V / 24.4V Clamp"), spec3: ("IEC ESD", "±30kV Air/Contact") },
        PartSeed { id: "usblc6_2sc6", mpn: "USBLC6-2SC6", mfr: "STMicroelectronics", name: "USBLC6-2SC6 USB 2.0 ESD Array", cat: "Diodes & TVS", summary: "Ultra-low capacitance (1.8pF) rail-to-rail ESD protection IC for USB D+/D- & VBUS.", pkg: "SOT-23-6", kind: Diode, fp: Sot23, v1: 0.72, v2: 0.1, gain: 1.0, tol: 5.0, tempco: 400.0, rth: 220.0, pmax: 0.3, imax: 0.5, vmax: 5.25, vnom: 5.0, tmax: 150.0, esd: 15.0, tech: "Low-C TVS Array", lcsc: "C7519", price: 0.11, url: "https://www.st.com/resource/en/datasheet/usblc6-2.pdf", spec1: ("Cline", "1.8 pF (USB HS OK)"), spec2: ("IEC 61000-4-2", "±15kV Contact"), spec3: ("Channels", "2 Data + VBUS") },

        // ================= 7. Optoelectronics & LEDs (8) =================
        PartSeed { id: "led_red_5mm", mpn: "OSRAM-LS-T67K", mfr: "Osram Opto", name: "Crimson Red 625nm Indicator LED", cat: "Opto & LEDs", summary: "High-efficiency AlGaInP 625nm crimson red LED (Vf=1.95V @ 20mA) for fault/alarm telemetry.", pkg: "5mm / 0805", kind: Led, fp: Led5mm, v1: 1.95, v2: 0.02, gain: 1.0, tol: 5.0, tempco: -2000.0, rth: 240.0, pmax: 0.12, imax: 0.03, vmax: 5.0, vnom: 2.0, tmax: 100.0, esd: 2.0, tech: "AlGaInP Thinfilm", lcsc: "C2286", price: 0.03, url: "https://look.ams-osram.com/m/30b4227b9d4c25e5/original/LS-T67K.pdf", spec1: ("λdom", "625 nm Red"), spec2: ("Vf @ 20mA", "1.95 V typ"), spec3: ("Luminous", "450 mcd") },
        PartSeed { id: "led_grn_5mm", mpn: "OSRAM-LT-T67C", mfr: "Osram Opto", name: "Emerald Green 525nm True-Green LED", cat: "Opto & LEDs", summary: "Vivid InGaN 525nm emerald power-good status LED with crisp optical dome.", pkg: "5mm / 0805", kind: Led, fp: Led5mm, v1: 2.15, v2: 0.02, gain: 1.0, tol: 5.0, tempco: -2200.0, rth: 240.0, pmax: 0.14, imax: 0.03, vmax: 5.0, vnom: 2.2, tmax: 100.0, esd: 2.0, tech: "InGaN Opto", lcsc: "C2297", price: 0.04, url: "https://look.ams-osram.com/m/43b155b70bf45d44/original/LT-T67C.pdf", spec1: ("λdom", "525 nm Emerald"), spec2: ("Vf @ 20mA", "2.15 V typ"), spec3: ("Luminous", "820 mcd") },
        PartSeed { id: "led_blu_5mm", mpn: "OSRAM-LB-T67C", mfr: "Osram Opto", name: "Cobalt Blue 470nm Indicator LED", cat: "Opto & LEDs", summary: "High-brightness 470nm blue InGaN LED for Bluetooth/comms link telemetry.", pkg: "5mm / 0805", kind: Led, fp: Led5mm, v1: 2.85, v2: 0.02, gain: 1.0, tol: 5.0, tempco: -2400.0, rth: 240.0, pmax: 0.14, imax: 0.03, vmax: 5.0, vnom: 2.9, tmax: 100.0, esd: 2.0, tech: "InGaN Opto", lcsc: "C2293", price: 0.04, url: "https://look.ams-osram.com/m/1a04a1e8f9a6672e/original/LB-T67C.pdf", spec1: ("λdom", "470 nm Blue"), spec2: ("Vf @ 20mA", "2.85 V typ"), spec3: ("Luminous", "360 mcd") },
        PartSeed { id: "led_amb_5mm", mpn: "OSRAM-LY-T67K", mfr: "Osram Opto", name: "Amber 590nm Warning LED", cat: "Opto & LEDs", summary: "Warm amber-gold 590nm indicator LED for UART TX/RX activity and thermal warnings.", pkg: "5mm / 0805", kind: Led, fp: Led5mm, v1: 2.0, v2: 0.02, gain: 1.0, tol: 5.0, tempco: -2000.0, rth: 240.0, pmax: 0.12, imax: 0.03, vmax: 5.0, vnom: 2.0, tmax: 100.0, esd: 2.0, tech: "AlGaInP Opto", lcsc: "C2296", price: 0.03, url: "https://look.ams-osram.com/m/30b4227b9d4c25e5/original/LY-T67K.pdf", spec1: ("λdom", "590 nm Amber"), spec2: ("Vf @ 20mA", "2.00 V typ"), spec3: ("Luminous", "500 mcd") },
        PartSeed { id: "led_wht_smd", mpn: "CREE-CLM3C-WKW", mfr: "Cree LED", name: "Daylight White 5700K Power LED", cat: "Opto & LEDs", summary: "High-CRI phosphor-converted white illumination SMD LED (Vf=3.1V @ 30mA).", pkg: "PLCC-2", kind: Led, fp: LedSmd, v1: 3.1, v2: 0.03, gain: 1.0, tol: 5.0, tempco: -2500.0, rth: 180.0, pmax: 0.2, imax: 0.06, vmax: 5.0, vnom: 3.1, tmax: 110.0, esd: 2.0, tech: "InGaN + YAG", lcsc: "C2290", price: 0.06, url: "https://downloads.cree-led.com/files/ds/h/HB-CLM3C-WKW.pdf", spec1: ("CCT", "5700K Daylight"), spec2: ("Vf @ 30mA", "3.10 V"), spec3: ("CRI", "82 typ") },
        PartSeed { id: "ws2812b", mpn: "WS2812B-B/T", mfr: "Worldsemi", name: "WS2812B Addressable RGB LED", cat: "Opto & LEDs", summary: "Intelligent 5050 RGB pixel with integrated 800kHz single-wire constant-current PWM controller.", pkg: "SMD-5050", kind: Led, fp: LedSmd, v1: 2.6, v2: 0.04, gain: 1.0, tol: 5.0, tempco: -2000.0, rth: 160.0, pmax: 0.3, imax: 0.06, vmax: 5.3, vnom: 5.0, tmax: 85.0, esd: 2.0, tech: "Smart RGB IC+LED", lcsc: "C114586", price: 0.09, url: "https://cdn-shop.adafruit.com/datasheets/WS2812B.pdf", spec1: ("Protocol", "800kHz NRZ Daisy-Chain"), spec2: ("Depth", "24-bit True Color"), spec3: ("Current", "60mA Max White") },
        PartSeed { id: "pc817", mpn: "PC817X1NSZ0F", mfr: "Sharp", name: "PC817 5kV Galvanic Optocoupler", cat: "Opto & LEDs", summary: "5000Vrms isolated IR LED + phototransistor coupler for safe mains/relay galvanic isolation.", pkg: "DIP-4 / SOP-4", kind: Led, fp: Dip8, v1: 1.2, v2: 0.015, gain: 1.0, tol: 10.0, tempco: -1800.0, rth: 160.0, pmax: 0.2, imax: 0.05, vmax: 35.0, vnom: 5.0, tmax: 100.0, esd: 4.0, tech: "GaAs IR + Si Photo", lcsc: "C6646", price: 0.11, url: "https://www.farnell.com/datasheets/73758.pdf", spec1: ("Viso", "5000 Vrms 1 min"), spec2: ("CTR", "80% – 160%"), spec3: ("Vf IR", "1.2V @ 20mA") },
        PartSeed { id: "sfh203", mpn: "SFH203P", mfr: "Osram Opto", name: "SFH203 5ns PIN Photodiode", cat: "Opto & LEDs", summary: "High-speed silicon PIN photodiode (5ns rise time, 400–1100nm) for optical receivers & pulse oximeters.", pkg: "5mm Clear", kind: Diode, fp: Led5mm, v1: 0.65, v2: 0.01, gain: 1.0, tol: 8.0, tempco: -1500.0, rth: 260.0, pmax: 0.1, imax: 0.02, vmax: 50.0, vnom: 5.0, tmax: 100.0, esd: 2.0, tech: "Si PIN Optical", lcsc: "C143202", price: 0.68, url: "https://look.ams-osram.com/m/649b72a5710dc149/original/SFH-203.pdf", spec1: ("tr / tf", "5 ns Fast PIN"), spec2: ("Spectral", "400 – 1100 nm"), spec3: ("Dark I", "1 nA @ 20V") },

        // ================= 8. Digital Logic & Interface ICs (10) =================
        PartSeed { id: "sn74hc00", mpn: "SN74HC00DR", mfr: "Texas Instruments", name: "SN74HC00 Quad 2-Input NAND", cat: "Logic & Interface", summary: "High-speed 2V–6V CMOS quad 2-input NAND gate (8ns prop delay, ±4mA balanced drive).", pkg: "SOIC-14", kind: LogicNand, fp: Soic8, v1: 5.0, v2: 2.5, gain: 1.0, tol: 5.0, tempco: 30.0, rth: 86.0, pmax: 0.5, imax: 0.05, vmax: 7.0, vnom: 5.0, tmax: 125.0, esd: 2.0, tech: "High-Speed CMOS", lcsc: "C5947", price: 0.08, url: "https://www.ti.com/lit/ds/symlink/sn74hc00.pdf", spec1: ("tpd", "8 ns @ 5V"), spec2: ("Vth", "2.5V CMOS Midpoint"), spec3: ("Supply", "2.0V – 6.0V") },
        PartSeed { id: "sn74hc04", mpn: "SN74HC04DR", mfr: "Texas Instruments", name: "SN74HC04 Hex Inverter (NOT)", cat: "Logic & Interface", summary: "Six independent high-speed CMOS inverting buffers for clock shaping and signal inversion.", pkg: "SOIC-14", kind: LogicNot, fp: Soic8, v1: 5.0, v2: 2.5, gain: 1.0, tol: 5.0, tempco: 30.0, rth: 86.0, pmax: 0.5, imax: 0.05, vmax: 7.0, vnom: 5.0, tmax: 125.0, esd: 2.0, tech: "High-Speed CMOS", lcsc: "C5949", price: 0.08, url: "https://www.ti.com/lit/ds/symlink/sn74hc04.pdf", spec1: ("tpd", "7 ns @ 5V"), spec2: ("Channels", "6× Inverters"), spec3: ("Iq", "2 µA Static") },
        PartSeed { id: "sn74hc08", mpn: "SN74HC08DR", mfr: "Texas Instruments", name: "SN74HC08 Quad 2-Input AND", cat: "Logic & Interface", summary: "Quad 2-input positive AND gate for hardware interlocks, enable gating & clock qualification.", pkg: "SOIC-14", kind: LogicAnd, fp: Soic8, v1: 5.0, v2: 2.5, gain: 1.0, tol: 5.0, tempco: 30.0, rth: 86.0, pmax: 0.5, imax: 0.05, vmax: 7.0, vnom: 5.0, tmax: 125.0, esd: 2.0, tech: "High-Speed CMOS", lcsc: "C5950", price: 0.09, url: "https://www.ti.com/lit/ds/symlink/sn74hc08.pdf", spec1: ("tpd", "9 ns @ 5V"), spec2: ("Output", "±4mA Push-Pull"), spec3: ("Supply", "2.0V – 6.0V") },
        PartSeed { id: "sn74hc32", mpn: "SN74HC32DR", mfr: "Texas Instruments", name: "SN74HC32 Quad 2-Input OR", cat: "Logic & Interface", summary: "Quad 2-input OR gate for fault-bus aggregation, override logic & wake-up triggers.", pkg: "SOIC-14", kind: LogicOr, fp: Soic8, v1: 5.0, v2: 2.5, gain: 1.0, tol: 5.0, tempco: 30.0, rth: 86.0, pmax: 0.5, imax: 0.05, vmax: 7.0, vnom: 5.0, tmax: 125.0, esd: 2.0, tech: "High-Speed CMOS", lcsc: "C5951", price: 0.09, url: "https://www.ti.com/lit/ds/symlink/sn74hc32.pdf", spec1: ("tpd", "9 ns @ 5V"), spec2: ("Noise Margin", "1.4V @ 5V"), spec3: ("Supply", "2.0V – 6.0V") },
        PartSeed { id: "sn74hc86", mpn: "SN74HC86DR", mfr: "Texas Instruments", name: "SN74HC86 Quad 2-Input XOR", cat: "Logic & Interface", summary: "Quad exclusive-OR gate for phase detectors, parity generators, edge detectors & half-adders.", pkg: "SOIC-14", kind: LogicXor, fp: Soic8, v1: 5.0, v2: 2.5, gain: 1.0, tol: 5.0, tempco: 30.0, rth: 86.0, pmax: 0.5, imax: 0.05, vmax: 7.0, vnom: 5.0, tmax: 125.0, esd: 2.0, tech: "High-Speed CMOS", lcsc: "C5954", price: 0.10, url: "https://www.ti.com/lit/ds/symlink/sn74hc86.pdf", spec1: ("tpd", "11 ns @ 5V"), spec2: ("Function", "A ⊕ B Exclusive-OR"), spec3: ("Supply", "2.0V – 6.0V") },
        PartSeed { id: "sn74hc595", mpn: "SN74HC595DR", mfr: "Texas Instruments", name: "SN74HC595 8-Bit Shift Register", cat: "Logic & Interface", summary: "SPI-compatible 8-bit serial-in parallel-out shift register with tri-state output latches for LED/GPIO expansion.", pkg: "SOIC-16", kind: LogicAnd, fp: Soic8, v1: 5.0, v2: 2.5, gain: 1.0, tol: 5.0, tempco: 35.0, rth: 73.0, pmax: 0.5, imax: 0.07, vmax: 7.0, vnom: 5.0, tmax: 125.0, esd: 2.0, tech: "High-Speed CMOS", lcsc: "C5947", price: 0.09, url: "https://www.ti.com/lit/ds/symlink/sn74hc595.pdf", spec1: ("Clock Max", "25 MHz @ 5V"), spec2: ("Outputs", "8× 6mA Tri-State"), spec3: ("Cascade", "QH' Daisy-Chain") },
        PartSeed { id: "cd4017", mpn: "CD4017BM96", mfr: "Texas Instruments", name: "CD4017 10-Stage Decade Counter", cat: "Logic & Interface", summary: "Wide-supply (3V–18V) Johnson decade counter with 10 decoded sequential outputs.", pkg: "SOIC-16", kind: LogicXor, fp: Dip8, v1: 5.0, v2: 2.5, gain: 1.0, tol: 5.0, tempco: 40.0, rth: 78.0, pmax: 0.5, imax: 0.02, vmax: 18.0, vnom: 5.0, tmax: 125.0, esd: 2.0, tech: "4000-Series CMOS", lcsc: "C7593", price: 0.14, url: "https://www.ti.com/lit/ds/symlink/cd4017b.pdf", spec1: ("Supply", "3V – 18V Wide"), spec2: ("Stages", "10 Decoded Outputs"), spec3: ("Fmax", "5.5 MHz @ 10V") },
        PartSeed { id: "max485", mpn: "MAX485ESA+", mfr: "Analog Devices", name: "MAX485 RS-485 Differential Xcvr", cat: "Logic & Interface", summary: "2.5Mbps half-duplex differential RS-485 / Modbus transceiver for 1.2km noise-immune industrial links.", pkg: "SOIC-8", kind: LogicXor, fp: Soic8, v1: 5.0, v2: 2.5, gain: 1.0, tol: 5.0, tempco: 40.0, rth: 110.0, pmax: 0.5, imax: 0.06, vmax: 12.0, vnom: 5.0, tmax: 85.0, esd: 15.0, tech: "BiCMOS Transceiver", lcsc: "C19738", price: 0.38, url: "https://www.analog.com/media/en/technical-documentation/data-sheets/MAX1487-MAX491.pdf", spec1: ("Data Rate", "2.5 Mbps Diff Pair"), spec2: ("Bus Loads", "Up to 32 Nodes"), spec3: ("CMR", "-7V to +12V") },
        PartSeed { id: "mcp2515", mpn: "MCP2515-I/SO", mfr: "Microchip", name: "MCP2515 SPI CAN 2.0B Controller", cat: "Logic & Interface", summary: "Standalone 1Mbps CAN 2.0B protocol controller interfacing any MCU over 10MHz SPI.", pkg: "SOIC-18", kind: LogicAnd, fp: Qfp32, v1: 5.0, v2: 2.5, gain: 1.0, tol: 2.0, tempco: 30.0, rth: 75.0, pmax: 0.4, imax: 0.025, vmax: 5.5, vnom: 5.0, tmax: 125.0, esd: 2.0, tech: "Automotive CMOS", lcsc: "C31884", price: 1.45, url: "https://ww1.microchip.com/downloads/en/DeviceDoc/MCP2515-Stand-Alone-CAN-Controller-with-SPI-20001801J.pdf", spec1: ("CAN Spec", "CAN 2.0B 1 Mbps"), spec2: ("SPI", "10 MHz Host Bus"), spec3: ("Buffers", "3 TX · 2 RX + 6 Filters") },
        PartSeed { id: "cp2102n", mpn: "CP2102N-A02-GQFN28", mfr: "Silicon Labs", name: "CP2102N 3Mbps USB-to-UART Bridge", cat: "Logic & Interface", summary: "Crystal-less single-chip USB 2.0 to UART serial bridge with integrated 3.3V LDO & ESP32 auto-reset.", pkg: "QFN-28", kind: LogicOr, fp: Qfp32, v1: 3.3, v2: 1.65, gain: 1.0, tol: 1.5, tempco: 30.0, rth: 58.0, pmax: 0.5, imax: 0.1, vmax: 5.25, vnom: 3.3, tmax: 85.0, esd: 2.0, tech: "USB Mixed-Signal", lcsc: "C6568", price: 1.55, url: "https://www.silabs.com/documents/public/data-sheets/cp2102n-datasheet.pdf", spec1: ("Baud Rate", "300 bps – 3 Mbps"), spec2: ("Clock", "Integrated Clockless"), spec3: ("LDO", "Built-in 5V→3.3V") },

        // ================= 9. Sensors & MEMS (6) =================
        PartSeed { id: "bme280", mpn: "BME280", mfr: "Bosch Sensortec", name: "BME280 Temp/Humidity/Pressure MEMS", cat: "Sensors & MEMS", summary: "Precision ±1hPa barometric, ±3% RH humidity & ±0.5°C temperature I2C/SPI sensor (3.6µA @ 1Hz).", pkg: "LGA-8 (2.5×2.5mm)", kind: Resistor, fp: Soic8, v1: 10000.0, v2: 0.0, gain: 1.0, tol: 1.0, tempco: 20.0, rth: 180.0, pmax: 0.05, imax: 0.001, vmax: 3.6, vnom: 3.3, tmax: 85.0, esd: 2.0, tech: "MEMS Piezo + CMOS", lcsc: "C92489", price: 2.95, url: "https://www.bosch-sensortec.com/media/boschsensortec/downloads/datasheets/bst-bme280-ds002.pdf", spec1: ("Pressure", "300–1100 hPa (±1 hPa)"), spec2: ("Humidity", "±3% RH Accuracy"), spec3: ("Current", "3.6 µA @ 1Hz") },
        PartSeed { id: "mpu6050", mpn: "MPU-6050", mfr: "TDK InvenSense", name: "MPU6050 6-Axis Gyro + Accel IMU", cat: "Sensors & MEMS", summary: "3-axis MEMS gyroscope (±2000°/s) + 3-axis accelerometer (±16g) with onboard DMP motion fusion.", pkg: "QFN-24 (4×4mm)", kind: Resistor, fp: Qfp32, v1: 4700.0, v2: 0.0, gain: 1.0, tol: 2.0, tempco: 35.0, rth: 90.0, pmax: 0.1, imax: 0.004, vmax: 3.46, vnom: 3.3, tmax: 85.0, esd: 2.0, tech: "6-Axis MEMS IMU", lcsc: "C24112", price: 1.85, url: "https://invensense.tdk.com/wp-content/uploads/2015/02/MPU-6000-Datasheet1.pdf", spec1: ("Gyro", "±250 to ±2000 °/s 16-bit"), spec2: ("Accel", "±2g to ±16g 16-bit"), spec3: ("Bus", "400kHz I2C + DMP") },
        PartSeed { id: "ads1115", mpn: "ADS1115IDGSR", mfr: "Texas Instruments", name: "ADS1115 16-Bit 4-Ch Delta-Sigma ADC", cat: "Sensors & MEMS", summary: "Ultra-small 16-bit precision ADC (860 SPS) with integrated programmable gain amp (PGA) & internal Vref.", pkg: "VSSOP-10", kind: OpAmp, fp: Soic8, v1: 50000.0, v2: 5.0, gain: 16.0, tol: 0.05, tempco: 5.0, rth: 165.0, pmax: 0.2, imax: 0.01, vmax: 5.5, vnom: 3.3, tmax: 125.0, esd: 2.0, tech: "16-Bit ΔΣ CMOS", lcsc: "C37593", price: 1.90, url: "https://www.ti.com/lit/ds/symlink/ads1115.pdf", spec1: ("Resolution", "16-Bit No Missing Codes"), spec2: ("PGA", "±0.256V to ±6.144V"), spec3: ("Drift", "5 ppm/°C Int Vref") },
        PartSeed { id: "ds18b20", mpn: "DS18B20+", mfr: "Analog Devices", name: "DS18B20 1-Wire ±0.5°C Temp Sensor", cat: "Sensors & MEMS", summary: "Digital 12-bit 1-Wire thermometer with unique 64-bit ROM address for multi-drop thermal telemetry.", pkg: "TO-92 / SOIC-8", kind: Resistor, fp: Sot23, v1: 4700.0, v2: 0.0, gain: 1.0, tol: 0.5, tempco: 10.0, rth: 160.0, pmax: 0.05, imax: 0.002, vmax: 5.5, vnom: 3.3, tmax: 125.0, esd: 4.0, tech: "Bandgap 1-Wire", lcsc: "C376006", price: 0.85, url: "https://www.analog.com/media/en/technical-documentation/data-sheets/DS18B20.pdf", spec1: ("Accuracy", "±0.5°C (-10 to +85°C)"), spec2: ("Resolution", "9 to 12-bit Prog"), spec3: ("Bus", "Single-Wire Parasite") },
        PartSeed { id: "acs712_20a", mpn: "ACS712ELCTR-20A-T", mfr: "Allegro MicroSystems", name: "ACS712 20A Hall-Effect Current", cat: "Sensors & MEMS", summary: "2.1kVrms isolated Hall-effect linear current sensor (100 mV/A, 1.2mΩ internal copper conductor).", pkg: "SOIC-8", kind: OpAmp, fp: Soic8, v1: 10000.0, v2: 5.0, gain: 10.0, tol: 1.5, tempco: 50.0, rth: 85.0, pmax: 0.8, imax: 20.0, vmax: 5.5, vnom: 5.0, tmax: 85.0, esd: 4.0, tech: "Hall-Effect BiCMOS", lcsc: "C7066", price: 1.75, url: "https://www.allegromicro.com/~/media/Files/Datasheets/ACS712-Datasheet.ashx", spec1: ("Sensitivity", "100 mV/A (±20A)"), spec2: ("R_path", "1.2 mΩ Copper Lead"), spec3: ("Isolation", "2.1 kVrms Galvanic") },
        PartSeed { id: "bh1750", mpn: "BH1750FVI-TR", mfr: "ROHM", name: "BH1750 16-Bit Ambient Lux Sensor", cat: "Sensors & MEMS", summary: "Human-eye spectral response I2C digital ambient light sensor covering 1 to 65,535 lux.", pkg: "WSOF-6", kind: Resistor, fp: Soic8, v1: 10000.0, v2: 0.0, gain: 1.0, tol: 5.0, tempco: 40.0, rth: 200.0, pmax: 0.05, imax: 0.001, vmax: 3.6, vnom: 3.3, tmax: 85.0, esd: 2.0, tech: "Optical CMOS", lcsc: "C78960", price: 0.72, url: "https://www.mouser.com/datasheet/2/348/bh1750fvi-e-186247.pdf", spec1: ("Range", "1 – 65,535 lx (16-bit)"), spec2: ("50/60Hz Rej", "Flicker Rejection"), spec3: ("Bus", "I2C 2-Address") },

        // ================= 10. Resistors & Shunts (8) =================
        PartSeed { id: "rc0603_100r", mpn: "RC0603FR-07100RL", mfr: "Yageo", name: "100 Ω 1% 0603 Thin-Film Resistor", cat: "Resistors", summary: "Precision 100Ω ±1% thick/thin-film chip resistor for MOSFET gate damping & series termination.", pkg: "0603 (1608)", kind: Resistor, fp: Smd0603, v1: 100.0, v2: 0.0, gain: 1.0, tol: 1.0, tempco: 100.0, rth: 220.0, pmax: 0.1, imax: 0.032, vmax: 75.0, vnom: 5.0, tmax: 155.0, esd: 8.0, tech: "RuO2 Thick Film", lcsc: "C22775", price: 0.004, url: "https://www.yageo.com/upload/media/product/productsearch/datasheet/rchip/PYu-RC_Group_51_RoHS_L_12.pdf", spec1: ("Resistance", "100 Ω ±1%"), spec2: ("Power", "0.10W (1/10W)"), spec3: ("TCR", "±100 ppm/°C") },
        PartSeed { id: "rc0603_220r", mpn: "RC0603FR-07220RL", mfr: "Yageo", name: "220 Ω 1% 0603 LED Limiter", cat: "Resistors", summary: "Standard 220Ω ±1% current-limiting resistor for 5V/3.3V LEDs and signal lines.", pkg: "0603 (1608)", kind: Resistor, fp: Smd0603, v1: 220.0, v2: 0.0, gain: 1.0, tol: 1.0, tempco: 100.0, rth: 220.0, pmax: 0.1, imax: 0.022, vmax: 75.0, vnom: 5.0, tmax: 155.0, esd: 8.0, tech: "RuO2 Thick Film", lcsc: "C22962", price: 0.004, url: "https://www.yageo.com/upload/media/product/productsearch/datasheet/rchip/PYu-RC_Group_51_RoHS_L_12.pdf", spec1: ("Resistance", "220 Ω ±1%"), spec2: ("Power", "0.10W"), spec3: ("TCR", "±100 ppm/°C") },
        PartSeed { id: "rc0603_1k", mpn: "RC0603FR-071KL", mfr: "Yageo", name: "1.0 kΩ 1% 0603 Resistor", cat: "Resistors", summary: "Precision 1.00kΩ ±1% resistor for voltage dividers, BJT base bias & Op-Amp feedback.", pkg: "0603 (1608)", kind: Resistor, fp: Smd0603, v1: 1000.0, v2: 0.0, gain: 1.0, tol: 1.0, tempco: 100.0, rth: 220.0, pmax: 0.1, imax: 0.01, vmax: 75.0, vnom: 5.0, tmax: 155.0, esd: 8.0, tech: "RuO2 Thick Film", lcsc: "C21190", price: 0.004, url: "https://www.yageo.com/upload/media/product/productsearch/datasheet/rchip/PYu-RC_Group_51_RoHS_L_12.pdf", spec1: ("Resistance", "1.00 kΩ ±1%"), spec2: ("Power", "0.10W"), spec3: ("Noise", "Low Excess Noise") },
        PartSeed { id: "rc0603_4k7", mpn: "RC0603FR-074K7L", mfr: "Yageo", name: "4.7 kΩ 1% 0603 I2C Pull-Up", cat: "Resistors", summary: "Go-to 4.7kΩ ±1% pull-up resistor for 100kHz/400kHz I2C SDA/SCL buses & 1-Wire lines.", pkg: "0603 (1608)", kind: Resistor, fp: Smd0603, v1: 4700.0, v2: 0.0, gain: 1.0, tol: 1.0, tempco: 100.0, rth: 220.0, pmax: 0.1, imax: 0.005, vmax: 75.0, vnom: 3.3, tmax: 155.0, esd: 8.0, tech: "RuO2 Thick Film", lcsc: "C23162", price: 0.004, url: "https://www.yageo.com/upload/media/product/productsearch/datasheet/rchip/PYu-RC_Group_51_RoHS_L_12.pdf", spec1: ("Resistance", "4.70 kΩ ±1%"), spec2: ("Use", "I2C Pull-Up / Bias"), spec3: ("TCR", "±100 ppm/°C") },
        PartSeed { id: "rc0603_10k", mpn: "RC0603FR-0710KL", mfr: "Yageo", name: "10 kΩ 1% 0603 Pull-Down/Feedback", cat: "Resistors", summary: "Universal 10.0kΩ ±1% chip resistor for reset pull-ups, MOSFET gate pull-downs & gain networks.", pkg: "0603 (1608)", kind: Resistor, fp: Smd0603, v1: 10000.0, v2: 0.0, gain: 1.0, tol: 1.0, tempco: 100.0, rth: 220.0, pmax: 0.1, imax: 0.003, vmax: 75.0, vnom: 5.0, tmax: 155.0, esd: 8.0, tech: "RuO2 Thick Film", lcsc: "C25804", price: 0.004, url: "https://www.yageo.com/upload/media/product/productsearch/datasheet/rchip/PYu-RC_Group_51_RoHS_L_12.pdf", spec1: ("Resistance", "10.0 kΩ ±1%"), spec2: ("Thermal Noise", "12.9 nV/√Hz @ 25°C"), spec3: ("TCR", "±100 ppm/°C") },
        PartSeed { id: "rc0603_100k", mpn: "RC0603FR-07100KL", mfr: "Yageo", name: "100 kΩ 1% 0603 High-Z Resistor", cat: "Resistors", summary: "High-impedance 100kΩ ±1% resistor for low-quiescent battery dividers & RC timing filters.", pkg: "0603 (1608)", kind: Resistor, fp: Smd0603, v1: 100000.0, v2: 0.0, gain: 1.0, tol: 1.0, tempco: 100.0, rth: 220.0, pmax: 0.1, imax: 0.001, vmax: 75.0, vnom: 5.0, tmax: 155.0, esd: 8.0, tech: "RuO2 Thick Film", lcsc: "C25803", price: 0.004, url: "https://www.yageo.com/upload/media/product/productsearch/datasheet/rchip/PYu-RC_Group_51_RoHS_L_12.pdf", spec1: ("Resistance", "100 kΩ ±1%"), spec2: ("Thermal Noise", "40.7 nV/√Hz @ 25°C"), spec3: ("EMI Note", "High-Z Susceptible") },
        PartSeed { id: "wsl2512_0r05", mpn: "WSL2512R0500FEA", mfr: "Vishay Dale", name: "0.05 Ω 1W Current Sense Shunt", cat: "Resistors", summary: "Low-inductance (<5nH) solid metal-strip 50mΩ ±1% current sense resistor for INA219/INA240.", pkg: "2512 (6432)", kind: Resistor, fp: Smd0805, v1: 0.05, v2: 0.0, gain: 1.0, tol: 1.0, tempco: 75.0, rth: 58.0, pmax: 1.0, imax: 4.47, vmax: 50.0, vnom: 12.0, tmax: 170.0, esd: 15.0, tech: "Power Metal Strip", lcsc: "C25455", price: 0.34, url: "https://www.vishay.com/docs/30100/wsl.pdf", spec1: ("Resistance", "50 mΩ ±1%"), spec2: ("Power", "1.0W @ 70°C"), spec3: ("ESL", "< 5 nH Non-Inductive") },
        PartSeed { id: "cfr25_2r2", mpn: "CFR-25JB-52-2R2", mfr: "Yageo", name: "2.2 Ω 0.25W Axial Power Resistor", cat: "Resistors", summary: "Through-hole 2.2Ω ±5% axial carbon-film resistor with EIA color bands for breadboard shunts.", pkg: "Axial 0207", kind: Resistor, fp: AxialTht, v1: 2.2, v2: 0.0, gain: 1.0, tol: 5.0, tempco: 350.0, rth: 110.0, pmax: 0.25, imax: 0.34, vmax: 250.0, vnom: 12.0, tmax: 155.0, esd: 15.0, tech: "Carbon Film Axial", lcsc: "C60921", price: 0.02, url: "https://www.yageo.com/upload/media/product/productsearch/datasheet/rlead/Yageo_CFR_2013.pdf", spec1: ("Resistance", "2.2 Ω ±5%"), spec2: ("Power", "0.25W (1/4W)"), spec3: ("Color Code", "Red-Red-Gold-Gold") },

        // ================= 11. Capacitors & Inductors (6) =================
        PartSeed { id: "cl10b104kb8", mpn: "CL10B104KB8NNNC", mfr: "Samsung Electro", name: "100 nF 50V X7R 0603 Bypass Cap", cat: "Caps & Inductors", summary: "Ubiquitous 0.1µF 50V X7R multilayer ceramic decoupling capacitor for every IC VDD pin.", pkg: "0603 (1608)", kind: Capacitor, fp: Smd0603, v1: 100e-9, v2: 0.0, gain: 1.0, tol: 10.0, tempco: 1500.0, rth: 240.0, pmax: 0.1, imax: 1.0, vmax: 50.0, vnom: 5.0, tmax: 125.0, esd: 15.0, tech: "X7R Class II MLCC", lcsc: "C1591", price: 0.005, url: "https://product.samsungsem.com/mlcc/CL10B104KB8NNNC.do", spec1: ("Capacitance", "100 nF ±10%"), spec2: ("Dielectric", "X7R (±15% -55..125°C)"), spec3: ("SRF", "~26 MHz Bypass") },
        PartSeed { id: "cl21a106k", mpn: "CL21A106KAYNNNE", mfr: "Samsung Electro", name: "10 µF 25V X5R 0805 Bulk MLCC", cat: "Caps & Inductors", summary: "Low-ESR 10µF 25V ceramic bulk capacitor for LDO & switching buck input/output filtering.", pkg: "0805 (2012)", kind: Capacitor, fp: Smd0805, v1: 10e-6, v2: 0.0, gain: 1.0, tol: 10.0, tempco: 2000.0, rth: 180.0, pmax: 0.25, imax: 2.5, vmax: 25.0, vnom: 12.0, tmax: 85.0, esd: 15.0, tech: "X5R MLCC", lcsc: "C15850", price: 0.02, url: "https://product.samsungsem.com/mlcc/CL21A106KAYNNNE.do", spec1: ("Capacitance", "10 µF ±10%"), spec2: ("ESR", "< 8 mΩ @ 100kHz"), spec3: ("DC Bias", "25V Rated") },
        PartSeed { id: "eeu_fr1e471", mpn: "EEU-FR1E471", mfr: "Panasonic", name: "470 µF 25V Low-ESR Electrolytic", cat: "Caps & Inductors", summary: "Long-life (10,000h @ 105°C) radial aluminum electrolytic bulk storage capacitor for power rails.", pkg: "Radial 8×15mm", kind: Capacitor, fp: ElectrolyticRadial, v1: 470e-6, v2: 0.0, gain: 1.0, tol: 20.0, tempco: 3000.0, rth: 65.0, pmax: 0.8, imax: 1.56, vmax: 25.0, vnom: 12.0, tmax: 105.0, esd: 15.0, tech: "Low-Z Al Electrolytic", lcsc: "C134743", price: 0.24, url: "https://industrial.panasonic.com/cdbs/www-data/pdf/RDF0000/ABA0000C1022.pdf", spec1: ("Capacitance", "470 µF ±20%"), spec2: ("Ripple I", "1.56A RMS @ 100kHz"), spec3: ("Endurance", "10,000h @ 105°C") },
        PartSeed { id: "c0603_22pf", mpn: "C0603C220J5GACTU", mfr: "KEMET", name: "22 pF 50V C0G/NP0 Crystal Load", cat: "Caps & Inductors", summary: "Ultra-stable zero-drift C0G/NP0 dielectric capacitor for 16MHz MCU crystal load & RF matching.", pkg: "0603 (1608)", kind: Capacitor, fp: Smd0603, v1: 22e-12, v2: 0.0, gain: 1.0, tol: 5.0, tempco: 30.0, rth: 260.0, pmax: 0.05, imax: 0.2, vmax: 50.0, vnom: 5.0, tmax: 125.0, esd: 15.0, tech: "C0G / NP0 Class I", lcsc: "C1653", price: 0.008, url: "https://content.kemet.com/datasheets/KEM_C1003_C0G_SMD.pdf", spec1: ("Dielectric", "C0G/NP0 ±30ppm/°C"), spec2: ("Q Factor", "> 1000 Low Loss"), spec3: ("Use", "XTAL Load · RF Filter") },
        PartSeed { id: "srr1260_470m", mpn: "SRR1260-470M", mfr: "Bourns", name: "47 µH 3.2A Shielded Power Choke", cat: "Caps & Inductors", summary: "Magnetically shielded ferrite drum power inductor for low-EMI buck/boost SMPS output filters.", pkg: "SMD 12×12mm", kind: Inductor, fp: InductorShielded, v1: 47e-6, v2: 0.0, gain: 1.0, tol: 20.0, tempco: 200.0, rth: 42.0, pmax: 1.6, imax: 3.2, vmax: 60.0, vnom: 12.0, tmax: 125.0, esd: 15.0, tech: "Shielded Ferrite", lcsc: "C86117", price: 0.58, url: "https://www.bourns.com/docs/Product-Datasheets/SRR1260.pdf", spec1: ("Inductance", "47 µH ±20%"), spec2: ("Isat / Irms", "3.8A / 3.2A"), spec3: ("DCR", "75 mΩ Max") },
        PartSeed { id: "we_lhmi_10u", mpn: "74437349100", mfr: "Wurth Elektronik", name: "10 µH 6.5A Molded Alloy Inductor", cat: "Caps & Inductors", summary: "Soft-saturation iron-powder molded inductor with ultra-low radiated EMI for high-frequency bucks.", pkg: "SMD 7×7mm", kind: Inductor, fp: InductorShielded, v1: 10e-6, v2: 0.0, gain: 1.0, tol: 20.0, tempco: 150.0, rth: 48.0, pmax: 1.8, imax: 6.5, vmax: 60.0, vnom: 12.0, tmax: 125.0, esd: 15.0, tech: "Molded Metal Alloy", lcsc: "C169389", price: 0.85, url: "https://www.we-online.com/components/products/datasheet/74437349100.pdf", spec1: ("Inductance", "10 µH ±20%"), spec2: ("Isat", "9.5A Soft-Sat"), spec3: ("EMI", "Full Molded Shield") },

        // ================= 12. Sources, Clocks, Switches & Connectors (4) =================
        PartSeed { id: "b3f_1000", mpn: "B3F-1000", mfr: "Omron", name: "Omron B3F Tactile Push Switch", cat: "Sources & Switches", summary: "Crisp 6×6mm SPST tactile switch rated to 1,000,000 mechanical cycles — live toggleable on board!", pkg: "6×6mm THT/SMD", kind: Switch, fp: Terminal2P, v1: 0.05, v2: 0.0, gain: 1.0, tol: 10.0, tempco: 100.0, rth: 200.0, pmax: 0.25, imax: 0.05, vmax: 24.0, vnom: 5.0, tmax: 70.0, esd: 15.0, tech: "Silver Snap-Dome", lcsc: "C318884", price: 0.16, url: "https://omronfs.omron.com/en_US/ecb/products/pdf/en-b3f.pdf", spec1: ("Contact R", "50 mΩ Max Closed"), spec2: ("Bounce", "< 5 ms Crisp Snap"), spec3: ("Life", "1M Operations") },
        PartSeed { id: "ecs_160_osc", mpn: "ECS-2520MV-160-BN", mfr: "ECS Inc.", name: "16MHz CMOS Clock Oscillator", cat: "Sources & Switches", summary: "Low-jitter ±25ppm 1.8V–3.6V CMOS crystal clock oscillator for MCUs & FPGA timebases.", pkg: "SMD 2.5×2.0mm", kind: Clock, fp: Soic8, v1: 3.3, v2: 8.0, gain: 1.0, tol: 0.0025, tempco: 25.0, rth: 180.0, pmax: 0.05, imax: 0.01, vmax: 3.6, vnom: 3.3, tmax: 85.0, esd: 2.0, tech: "AT-Cut Quartz + CMOS", lcsc: "C284512", price: 0.65, url: "https://ecsxtal.com/store/pdf/ECS-2520MV.pdf", spec1: ("Stability", "±25 ppm Total"), spec2: ("Jitter", "0.5 ps RMS Phase"), spec3: ("Supply", "1.6V – 3.6V MultiVolt") },
        PartSeed { id: "usb4105_5v", mpn: "USB4105-GF-A", mfr: "GCT", name: "USB-C 5V 3A Power Receptacle", cat: "Sources & Switches", summary: "16-pin USB Type-C power/USB2.0 receptacle delivering regulated 5.0V up to 3.0A onto VBUS.", pkg: "USB-C Mid-Mount", kind: VoltageSource, fp: Terminal2P, v1: 5.0, v2: 0.0, gain: 1.0, tol: 5.0, tempco: 50.0, rth: 55.0, pmax: 15.0, imax: 3.0, vmax: 20.0, vnom: 5.0, tmax: 85.0, esd: 15.0, tech: "Gold-Flash USB-C", lcsc: "C2765186", price: 0.42, url: "https://gct.co/files/drawings/usb4105.pdf", spec1: ("Rating", "5V–20V · 3.0A VBUS"), spec2: ("Mating", "10,000 Cycles"), spec3: ("Shield", "4× Through-Hole Tabs") },
        PartSeed { id: "pt15_12v_term", mpn: "1935161", mfr: "Phoenix Contact", name: "Phoenix 12V 2-Pin Screw Terminal", cat: "Sources & Switches", summary: "Industrial 5.0mm-pitch green rising-cage 2-position power supply terminal block (12V rail, 17.5A).", pkg: "5.0mm 2-Pos THT", kind: VoltageSource, fp: Terminal2P, v1: 12.0, v2: 0.0, gain: 1.0, tol: 1.0, tempco: 20.0, rth: 35.0, pmax: 60.0, imax: 17.5, vmax: 300.0, vnom: 12.0, tmax: 105.0, esd: 30.0, tech: "Tin-Plated Brass", lcsc: "C8465", price: 0.38, url: "https://www.phoenixcontact.com/en-us/products/pcb-terminal-block-pt-15-2-50-h-1935161", spec1: ("Current", "17.5A @ 300V UL"), spec2: ("Wire Gauge", "26 – 14 AWG"), spec3: ("Pitch", "5.00 mm Modular") },
    ];

    seeds.into_iter().map(build_part).collect()
}

fn normalize_part_key(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

pub fn find_catalog_part(part_id: &str) -> Option<CatalogPart> {
    let parts = component_catalog();
    // 1. Exact case-insensitive match on part_id or MPN
    if let Some(found) = parts
        .iter()
        .find(|p| p.part_id.eq_ignore_ascii_case(part_id) || p.mpn.eq_ignore_ascii_case(part_id))
    {
        return Some(found.clone());
    }
    // 2. Normalized alphanumeric match (ignores underscores, hyphens, spaces)
    let key = normalize_part_key(part_id);
    if key.is_empty() {
        return None;
    }
    if let Some(found) = parts
        .iter()
        .find(|p| normalize_part_key(&p.part_id) == key || normalize_part_key(&p.mpn) == key)
    {
        return Some(found.clone());
    }
    // 3. Unique prefix match (e.g. `esp32_c3_mini` -> `esp32_c3_mini_1`) without hiding ambiguity
    if key.len() >= 5 {
        let mut matches = parts.into_iter().filter(|p| {
            normalize_part_key(&p.part_id).starts_with(&key)
                || normalize_part_key(&p.mpn).starts_with(&key)
        });
        if let Some(first) = matches.next() {
            if matches.next().is_none() {
                return Some(first);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::yaml_ir::export_yaml;

    #[test]
    fn catalog_has_100_unique_normalized_components_with_datasheets() {
        let cat = component_catalog();
        assert_eq!(cat.len(), 100, "expected exactly 100 normalized catalog components, got {}", cat.len());

        let mut ids = std::collections::HashSet::new();
        for p in &cat {
            assert!(ids.insert(p.part_id.clone()), "duplicate part_id: {}", p.part_id);
            assert!(!p.mpn.is_empty());
            assert!(!p.specs.datasheet_url.is_empty());
            assert!(p.specs.tolerance_pct > 0.0);
            assert!(!p.pins.is_empty());

            // Verify every single catalog part normalizes cleanly into an OpenCircuit component & YAML!
            let comp = p.to_opencircuit_component("U1", Vec2::new(0.0, 0.0));
            assert_eq!(comp.part_number, p.mpn);
            assert!(!comp.pins.is_empty());
        }

        // Verify flagship ESP32-WROOM-32E roundtrips to OpenCircuit YAML cleanly
        let esp = find_catalog_part("esp32_wroom_32e").expect("ESP32 present");
        let mut c = Circuit::new("esp_test", "ESP32 Test");
        c.components.push(esp.to_opencircuit_component("U1", Vec2::new(0.0, 0.0)));
        let y = export_yaml(&c).expect("yaml export");
        assert!(y.contains("ESP32-WROOM-32E"));
    }
}
