"""Fluent Pythonic Circuit-as-Code Builder producing official OpenCircuit Protobuf & YAML."""

from __future__ import annotations

from typing import Dict, List, Tuple

import yaml

from opencircuit.v1 import circuit_pb2


class CircuitBuilder:
    def __init__(self, circuit_id: str, name: str, description: str = "") -> None:
        self._circuit = circuit_pb2.Circuit(
            id=circuit_id,
            name=name,
            description=description,
            revision=1,
            board=circuit_pb2.BoardConfig(
                width_mm=92.0,
                height_mm=64.0,
                thickness_mm=1.6,
                solder_mask=circuit_pb2.SOLDER_MASK_COLOR_MATTE_OBSIDIAN,
                layer_count=4,
                ambient_temp_c=25.0,
                silkscreen_title=name.upper(),
            ),
        )

    def board(
        self,
        *,
        width_mm: float = 92.0,
        height_mm: float = 64.0,
        solder_mask: int = circuit_pb2.SOLDER_MASK_COLOR_MATTE_OBSIDIAN,
        layers: int = 4,
    ) -> "CircuitBuilder":
        self._circuit.board.width_mm = width_mm
        self._circuit.board.height_mm = height_mm
        self._circuit.board.solder_mask = solder_mask
        self._circuit.board.layer_count = layers
        return self

    def add_voltage_source(
        self,
        comp_id: str,
        volts: float,
        pos: Tuple[float, float],
        *,
        waveform: int = circuit_pb2.WAVEFORM_KIND_DC,
        frequency_hz: float = 0.0,
        offset_v: float = 0.0,
    ) -> "CircuitBuilder":
        self._circuit.components.append(
            circuit_pb2.Component(
                id=comp_id,
                label=f"{volts:g}V",
                kind=circuit_pb2.COMPONENT_KIND_VOLTAGE_SOURCE,
                footprint=circuit_pb2.PACKAGE_FOOTPRINT_TERMINAL_2P,
                position_mm=circuit_pb2.Vec2(x=pos[0], y=pos[1]),
                params=circuit_pb2.ComponentParams(
                    primary_value=volts,
                    secondary_value=frequency_hz,
                    offset_value=offset_v,
                    waveform=waveform,
                ),
                pins=[
                    circuit_pb2.Pin(name="+", local_position_mm=circuit_pb2.Vec2(x=0.0, y=-2.54)),
                    circuit_pb2.Pin(name="-", local_position_mm=circuit_pb2.Vec2(x=0.0, y=2.54)),
                ],
            )
        )
        return self

    def add_resistor(
        self,
        comp_id: str,
        ohms: float,
        pos: Tuple[float, float],
        *,
        footprint: int = circuit_pb2.PACKAGE_FOOTPRINT_SMD_1206,
    ) -> "CircuitBuilder":
        span = 5.0 if footprint == circuit_pb2.PACKAGE_FOOTPRINT_AXIAL_THT else 2.2
        self._circuit.components.append(
            circuit_pb2.Component(
                id=comp_id,
                label=f"{ohms:g}Ω",
                kind=circuit_pb2.COMPONENT_KIND_RESISTOR,
                footprint=footprint,
                position_mm=circuit_pb2.Vec2(x=pos[0], y=pos[1]),
                params=circuit_pb2.ComponentParams(
                    primary_value=ohms,
                    thermal=circuit_pb2.ThermalSpec(
                        r_theta_ja=120.0,
                        thermal_capacitance=0.08,
                        max_temp_c=125.0,
                        rated_power_w=0.5,
                    ),
                ),
                pins=[
                    circuit_pb2.Pin(name="1", local_position_mm=circuit_pb2.Vec2(x=-span, y=0.0)),
                    circuit_pb2.Pin(name="2", local_position_mm=circuit_pb2.Vec2(x=span, y=0.0)),
                ],
            )
        )
        return self

    def add_capacitor(
        self,
        comp_id: str,
        farads: float,
        pos: Tuple[float, float],
        *,
        esr_ohms: float = 0.15,
    ) -> "CircuitBuilder":
        self._circuit.components.append(
            circuit_pb2.Component(
                id=comp_id,
                label=f"{farads * 1e6:g}µF",
                kind=circuit_pb2.COMPONENT_KIND_CAPACITOR,
                footprint=circuit_pb2.PACKAGE_FOOTPRINT_ELECTROLYTIC_RADIAL,
                position_mm=circuit_pb2.Vec2(x=pos[0], y=pos[1]),
                params=circuit_pb2.ComponentParams(
                    primary_value=farads,
                    parasitics=circuit_pb2.ParasiticSpec(esr_ohms=esr_ohms),
                ),
                pins=[
                    circuit_pb2.Pin(name="+", local_position_mm=circuit_pb2.Vec2(x=-1.8, y=0.0)),
                    circuit_pb2.Pin(name="-", local_position_mm=circuit_pb2.Vec2(x=1.8, y=0.0)),
                ],
            )
        )
        return self

    def add_led(
        self,
        comp_id: str,
        vf: float,
        rgb: Tuple[float, float, float],
        pos: Tuple[float, float],
        *,
        label: str = "LED",
    ) -> "CircuitBuilder":
        self._circuit.components.append(
            circuit_pb2.Component(
                id=comp_id,
                label=label,
                kind=circuit_pb2.COMPONENT_KIND_LED,
                footprint=circuit_pb2.PACKAGE_FOOTPRINT_LED_5MM,
                position_mm=circuit_pb2.Vec2(x=pos[0], y=pos[1]),
                params=circuit_pb2.ComponentParams(
                    primary_value=vf,
                    secondary_value=0.02,
                    emission_color=circuit_pb2.ColorRgba(r=rgb[0], g=rgb[1], b=rgb[2], a=1.0),
                ),
                pins=[
                    circuit_pb2.Pin(name="A", local_position_mm=circuit_pb2.Vec2(x=-1.6, y=0.0)),
                    circuit_pb2.Pin(name="K", local_position_mm=circuit_pb2.Vec2(x=1.6, y=0.0)),
                ],
            )
        )
        return self

    def connect(self, net_name: str, *endpoints: str) -> "CircuitBuilder":
        self._circuit.nets.append(
            circuit_pb2.Net(
                name=net_name,
                connections=list(endpoints),
                is_ground=net_name.upper() in ("GND", "0", "VSS"),
            )
        )
        for ep in endpoints:
            comp_id, pin_name = ep.split(".", 1)
            for comp in self._circuit.components:
                if comp.id == comp_id:
                    for pin in comp.pins:
                        if pin.name.lower() == pin_name.lower():
                            pin.net_name = net_name
        return self

    def build(self) -> circuit_pb2.Circuit:
        return self._circuit

    def to_yaml(self) -> str:
        kind_names = {
            circuit_pb2.COMPONENT_KIND_RESISTOR: "resistor",
            circuit_pb2.COMPONENT_KIND_CAPACITOR: "capacitor",
            circuit_pb2.COMPONENT_KIND_INDUCTOR: "inductor",
            circuit_pb2.COMPONENT_KIND_VOLTAGE_SOURCE: "voltage_source",
            circuit_pb2.COMPONENT_KIND_LED: "led",
            circuit_pb2.COMPONENT_KIND_DIODE: "diode",
            circuit_pb2.COMPONENT_KIND_MOSFET_N: "mosfet_n",
            circuit_pb2.COMPONENT_KIND_OP_AMP: "op_amp",
            circuit_pb2.COMPONENT_KIND_CLOCK: "clock",
        }
        comps: Dict[str, object] = {}
        for c in self._circuit.components:
            comps[c.id] = {
                "type": kind_names.get(c.kind, "resistor"),
                "value": c.params.primary_value,
                "position": [c.position_mm.x, c.position_mm.y],
                "label": c.label,
            }
        nets: Dict[str, List[str]] = {n.name: list(n.connections) for n in self._circuit.nets}
        doc = {
            "opencircuit": "v1",
            "id": self._circuit.id,
            "name": self._circuit.name,
            "description": self._circuit.description,
            "board": {
                "width_mm": self._circuit.board.width_mm,
                "height_mm": self._circuit.board.height_mm,
                "layers": self._circuit.board.layer_count,
            },
            "components": comps,
            "nets": nets,
        }
        return yaml.safe_dump(doc, sort_keys=False)
