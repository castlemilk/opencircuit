from opencircuit import CircuitBuilder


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
