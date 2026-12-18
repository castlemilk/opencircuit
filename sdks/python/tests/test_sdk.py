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
        def __enter__(self):
            return self

        def __exit__(self, *args):
            self.close()

    def fake_urlopen(req, timeout=30.0):
        url = req.full_url
        if url.endswith("/api/v1/impedance"):
            return FakeResp(json.dumps({"topology": "microstrip", "z0_ohms": 51.0}).encode())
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
