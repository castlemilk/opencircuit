import io
import json
from unittest.mock import patch

from opencircuit import CircuitBuilder, OpenCircuitClient


def test_python_circuit_builder_and_yaml():
    b = (
        CircuitBuilder("py-led-demo", "Python SDK LED Demo")
        .board(width_mm=84.0, height_mm=52.0)
        .add_voltage_source("V1", 9.0, (-26.0, 0.0))
        .add_resistor("R1", 330.0, (0.0, 0.0))
        .add_led("LED1", 2.1, (1.0, 0.55, 0.08), (24.0, 0.0), label="AMBER")
        .connect("VCC", "V1.+", "R1.1")
        .connect("ANODE", "R1.2", "LED1.A")
        .connect("GND", "V1.-", "LED1.K")
    )

    circuit = b.build()
    assert len(circuit.components) == 3
    assert len(circuit.nets) == 3
    assert circuit.components[1].pins[0].net_name == "VCC"

    yaml_text = b.to_yaml()
    assert "opencircuit: v1" in yaml_text
    assert "Python SDK LED Demo" in yaml_text


def test_python_client_mcp_and_rest_impedance():
    class FakeResp(io.BytesIO):
        def __init__(self, data: bytes, headers: dict | None = None):
            super().__init__(data)
            self.headers = headers or {}

        def __enter__(self):
            return self

        def __exit__(self, *args):
            self.close()

    def fake_urlopen(req, timeout=30.0):
        url = req.full_url
        if url.endswith("/api/v1/impedance"):
            return FakeResp(json.dumps({"topology": "microstrip", "z0_ohms": 51.0}).encode())
        if url.endswith("/api/v1/export"):
            return FakeResp(
                b"%PDF-1.4\n%%EOF\n",
                headers={
                    "Content-Type": "application/pdf",
                    "X-OpenCircuit-Sha256": "b" * 64,
                    "X-OpenCircuit-Format": "pdf",
                },
            )
        if url.endswith("/api/v1/diff"):
            payload = json.loads(req.data.decode("utf-8"))
            if payload.get("format") == "markdown":
                return FakeResp(b"## OpenCircuit ECO Diff\n- Impact: ELECTRICAL_CHANGE\n")
            return FakeResp(json.dumps({"impact_class": "ELECTRICAL_CHANGE"}).encode())
        rpc = json.loads(req.data.decode("utf-8"))
        if rpc["method"] == "tools/list":
            return FakeResp(
                json.dumps({"jsonrpc": "2.0", "id": 1, "result": {"tools": [{"name": "calculate_trace_impedance"}]}}).encode()
            )
        return FakeResp(
            json.dumps({"jsonrpc": "2.0", "id": 1, "result": {"isError": False, "structuredContent": {"z0_ohms": 50.1}}}).encode()
        )

    client = OpenCircuitClient("http://opencircuit.local")
    with patch("urllib.request.urlopen", side_effect=fake_urlopen):
        imp = client.calculate_impedance(width_mm=0.35)
        assert imp["z0_ohms"] == 51.0
        tools = client.list_mcp_tools()
        assert tools[0]["name"] == "calculate_trace_impedance"
        res = client.call_mcp_tool("calculate_trace_impedance", {"width_mm": 0.36})
        assert res["z0_ohms"] == 50.1
        spec = client.get_opencircuit_spec()
        assert spec is not None
        built = client.build_and_verify("opencircuit: v1\nname: Test\n")
        assert built is not None

        art = client.export_artifact(preset="mosfet_led_driver", format="pdf")
        assert art.data.startswith(b"%PDF-1.4")
        assert art.content_type == "application/pdf"
        assert len(art.sha256) == 64

        diff_json = client.diff_circuits(base_preset="mosfet_led_driver", head_preset="mixed_signal_pvt_dft")
        assert diff_json["impact_class"] == "ELECTRICAL_CHANGE"

        diff_md = client.diff_circuits(
            base_preset="mosfet_led_driver",
            head_preset="mixed_signal_pvt_dft",
            format="markdown",
        )
        assert "ELECTRICAL_CHANGE" in diff_md


def test_python_extended_spec_layers_sources_catalog_and_routing():
    yaml_text = (
        CircuitBuilder("py-4l-driver", "Python 4-Layer Driver")
        .board(width_mm=100.0, height_mm=68.0, style="pcb", gnd_copper_pour=True)
        .add_layer("top", role="signal", dielectric_mm=0.2)
        .add_layer("inner1", role="ground_plane", net="GND")
        .add_layer("inner2", role="power_plane", net="V12")
        .add_layer("bottom", role="signal")
        .add_source("V1", kind="dc", voltage="12V", pos=(-34.0, 14.0))
        .add_source("PWM1", kind="pwm", amplitude="3.3V", frequency="15kHz", duty_cycle=0.5, pos=(-34.0, -14.0))
        .add_catalog_part("U1", "esp32_c3_mini_1", (-14.0, -14.0))
        .add_catalog_part("Q1", "ao3400a", (12.0, 0.0))
        .add_keepout("KO1", "rf_antenna", (38.0, -22.0), 14.0, 10.0, label="BLE Antenna")
        .add_net_rule("V12", layer="inner2", width_mm=1.15, via_stitch=True)
        .add_diff_pair("RF_BUS", "GATE_SIG", "MOS_GATE", target_zdiff_ohms=90.0)
        .add_explicit_trace("MOS_DRAIN", [(26.0, 16.0), (12.0, 0.0)], width_mm=1.05)
        .connect("V12", "V1.pos", "Q1.drain")
        .connect("GND", "V1.neg", "Q1.source")
        .to_yaml()
    )
    for needle in ("layers:", "ground_plane", "sources:", "part_id: esp32_c3_mini_1", "routing:", "net_rules:", "diff_pairs:", "explicit_traces:", "rf_antenna"):
        assert needle in yaml_text, f"missing {needle} in YAML"


def test_python_spec_v2_seven_pillars():
    yaml_text = (
        CircuitBuilder("py-v2-full", "Python 7-Pillar Board")
        .set_board_outline([(-45.0, -28.0), (45.0, -28.0), (45.0, 20.0), (35.0, 28.0), (-45.0, 28.0)])
        .add_cutout("HV_SLOT", (0.0, -20.0), 12.0, 2.5, label="Creepage Slot")
        .add_zone("Z_GND", "GND", [(-40.0, -14.0), (40.0, -14.0), (40.0, 20.0), (-40.0, 20.0)], layer="inner1", clearance_mm=0.3)
        .add_domain("SENSE_A", "analog", voltage_nom_v=3.3)
        .add_domain("DIG_OUT", "digital", voltage_nom_v=3.3, width_bits=1)
        .add_bridge("BR1", "schmitt_comparator", "SENSE_A", "DIG_OUT", v_il_v=0.9, v_ih_v=2.1)
        .set_constraints(fab_profile="jlcpcb_4l_standard", min_trace_width_mm=0.15)
        .add_variant("prod", description="Production SKU", dnp=["LED_DBG"])
        .add_assertion("drc0", "drc_clean", max_errors=0)
        .lock_net("SENSE_A")
        .to_yaml()
    )
    for needle in ("outline:", "cutouts:", "zones:", "domains:", "bridges:", "constraints:", "variants:", "assertions:", "locked_nets:"):
        assert needle in yaml_text, f"missing {needle} in Python v2 YAML"
