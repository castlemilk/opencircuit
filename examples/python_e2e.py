import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "sdks" / "python"))

from opencircuit import CircuitBuilder, OpenCircuitClient
from opencircuit.v1 import render_pb2, simulation_pb2

client = OpenCircuitClient("http://127.0.0.1:8080")

# 1. Compile YAML SDK example directly through Connect-Go -> Rust Engine!
yaml_path = Path(__file__).resolve().parent.parent / "sdks" / "yaml" / "examples" / "buck_led_driver.oc.yaml"
compiled = client.compile_yaml(yaml_path.read_text(), persist=True)
print(
    f"[Python SDK] Compiled YAML '{compiled.circuit.name}' "
    f"(components={len(compiled.circuit.components)}, traces={len(compiled.circuit.traces)})"
)

# 2. Run transient simulation
res = client.run_simulation(
    circuit_id=compiled.circuit.id,
    mode=simulation_pb2.ANALYSIS_MODE_TRANSIENT,
    time_step_s=0.005,
    duration_s=0.1,
)
last = res.frames[-1]
print(
    f"[Python SDK] Simulated {len(res.frames)} frames: "
    f"total_power={last.total_power_w:.3f}W peak_temp={last.peak_temperature_c:.1f}°C"
)

# 3. Stream live telemetry over Connect+Proto streaming envelope!
frames = list(client.stream_simulation(compiled.circuit.id, frame_count=8, time_step_s=0.004))
print(f"[Python SDK] Streamed {len(frames)} Connect+Proto frames (last idx={frames[-1].frame_index})")

# 4. Also build programmatically with Python CircuitBuilder
b = (
    CircuitBuilder("py-sdk-e2e", "Python Thermal LED Stage")
    .add_voltage_source("V1", 12.0, (-28.0, 0.0))
    .add_resistor("R1", 150.0, (0.0, 0.0))
    .add_led("LED1", 2.1, (1.0, 0.5, 0.05), (26.0, 0.0))
    .connect("VCC", "V1.+", "R1.1")
    .connect("A", "R1.2", "LED1.A")
    .connect("GND", "V1.-", "LED1.K")
)
created = client.create_circuit(b.build())
print(f"[Python SDK] Created programmatic circuit '{created.name}' (traces={len(created.traces)})")

if os.environ.get("RENDER_OUT"):
    png = client.render_snapshot(
        compiled.circuit.id,
        mode=render_pb2.RENDER_MODE_STUDIO_PBR,
        width_px=1024,
        height_px=576,
    )
    Path(os.environ["RENDER_OUT"]).write_bytes(png)
    print(f"[Python SDK] Saved 3D hardware render ({len(png)} bytes) -> {os.environ['RENDER_OUT']}")
