"""Fluent Pythonic Circuit-as-Code Builder producing official OpenCircuit Protobuf & YAML."""

from __future__ import annotations

from typing import Any, Dict, List, Optional, Tuple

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
        self._board_style: Optional[str] = None
        self._gnd_copper_pour: Optional[bool] = None
        self._layers: List[Dict[str, Any]] = []
        self._sources: Dict[str, Dict[str, Any]] = {}
        self._catalog_parts: Dict[str, Dict[str, Any]] = {}
        self._keepouts: List[Dict[str, Any]] = []
        self._mounting_holes: List[Dict[str, Any]] = []
        self._noise_probes: List[Dict[str, Any]] = []
        self._routing_strategy: str = "octilinear"
        self._avoid_keepouts: bool = True
        self._net_rules: Dict[str, Dict[str, Any]] = {}
        self._diff_pairs: List[Dict[str, Any]] = []
        self._explicit_traces: List[Dict[str, Any]] = []
        self._explicit_vias: List[Dict[str, Any]] = []
        self._locked_nets: List[str] = []
        self._board_outline: List[List[float]] = []
        self._cutouts: List[Dict[str, Any]] = []
        self._zones: List[Dict[str, Any]] = []
        self._domains: Dict[str, Dict[str, Any]] = {}
        self._bridges: List[Dict[str, Any]] = []
        self._constraints: Optional[Dict[str, Any]] = None
        self._variants: Dict[str, Dict[str, Any]] = {}
        self._assertions: List[Dict[str, Any]] = []
        self._testpoints: List[Dict[str, Any]] = []
        self._analyses: Optional[Dict[str, Any]] = None
        self._connectors: List[Dict[str, Any]] = []
        self._harnesses: List[Dict[str, Any]] = []

    def board(
        self,
        *,
        width_mm: float = 92.0,
        height_mm: float = 64.0,
        solder_mask: int = circuit_pb2.SOLDER_MASK_COLOR_MATTE_OBSIDIAN,
        layers: int = 4,
        style: Optional[str] = None,
        gnd_copper_pour: Optional[bool] = None,
    ) -> "CircuitBuilder":
        self._circuit.board.width_mm = width_mm
        self._circuit.board.height_mm = height_mm
        self._circuit.board.solder_mask = solder_mask
        self._circuit.board.layer_count = layers
        if style is not None:
            self._board_style = style
        if gnd_copper_pour is not None:
            self._gnd_copper_pour = gnd_copper_pour
        return self

    def add_layer(
        self,
        name: str,
        *,
        role: str = "signal",
        copper_oz: float = 1.0,
        dielectric_mm: float = 0.2,
        net: Optional[str] = None,
    ) -> "CircuitBuilder":
        entry: Dict[str, Any] = {"name": name, "role": role, "copper_oz": copper_oz, "dielectric_mm": dielectric_mm}
        if net:
            entry["net"] = net
        self._layers.append(entry)
        return self

    def add_source(
        self,
        source_id: str,
        *,
        kind: str = "dc",
        voltage: Optional[Any] = None,
        amplitude: Optional[Any] = None,
        current: Optional[Any] = None,
        frequency: Optional[Any] = None,
        duty_cycle: Optional[float] = None,
        offset: Optional[Any] = None,
        pos: Optional[Tuple[float, float]] = None,
    ) -> "CircuitBuilder":
        entry: Dict[str, Any] = {"kind": kind}
        if voltage is not None:
            entry["voltage"] = voltage
        if amplitude is not None:
            entry["amplitude"] = amplitude
        if current is not None:
            entry["current"] = current
        if frequency is not None:
            entry["frequency"] = frequency
        if duty_cycle is not None:
            entry["duty_cycle"] = duty_cycle
        if offset is not None:
            entry["offset"] = offset
        if pos is not None:
            entry["position"] = [pos[0], pos[1]]
        self._sources[source_id] = entry
        return self

    def add_catalog_part(
        self,
        comp_id: str,
        part_id: str,
        pos: Tuple[float, float],
        *,
        label: Optional[str] = None,
        value: Optional[Any] = None,
    ) -> "CircuitBuilder":
        entry: Dict[str, Any] = {"part_id": part_id, "position": [pos[0], pos[1]]}
        if label is not None:
            entry["label"] = label
        if value is not None:
            entry["value"] = value
        self._catalog_parts[comp_id] = entry
        return self

    def add_keepout(
        self,
        keepout_id: str,
        kind: str,
        center: Tuple[float, float],
        width_mm: float,
        height_mm: float,
        *,
        label: str = "",
    ) -> "CircuitBuilder":
        self._keepouts.append({
            "id": keepout_id,
            "label": label or keepout_id,
            "kind": kind,
            "center_mm": {"x": center[0], "y": center[1]},
            "width_mm": width_mm,
            "height_mm": height_mm,
        })
        return self

    def add_mounting_hole(
        self,
        hole_id: str,
        pos: Tuple[float, float],
        *,
        drill_mm: float = 3.2,
        pad_mm: float = 6.2,
        plated: bool = True,
    ) -> "CircuitBuilder":
        self._mounting_holes.append({
            "id": hole_id,
            "position_mm": {"x": pos[0], "y": pos[1]},
            "drill_mm": drill_mm,
            "pad_mm": pad_mm,
            "plated": plated,
        })
        return self

    def add_noise_probe(
        self,
        probe_id: str,
        kind: str,
        pos: Tuple[float, float],
        *,
        radius_mm: float = 18.0,
        amplitude_v: float = 1.2,
        frequency_hz: float = 120000.0,
        label: str = "",
    ) -> "CircuitBuilder":
        self._noise_probes.append({
            "id": probe_id,
            "label": label or probe_id,
            "kind": kind,
            "position_mm": {"x": pos[0], "y": pos[1]},
            "radius_mm": radius_mm,
            "amplitude_v": amplitude_v,
            "frequency_hz": frequency_hz,
            "enabled": True,
        })
        return self

    def routing(self, *, strategy: str = "octilinear", avoid_keepouts: bool = True) -> "CircuitBuilder":
        self._routing_strategy = strategy
        self._avoid_keepouts = avoid_keepouts
        return self

    def add_net_rule(
        self,
        net_name: str,
        *,
        layer: Optional[str] = None,
        width_mm: Optional[float] = None,
        clearance_mm: Optional[float] = None,
        impedance_ohms: Optional[float] = None,
        max_length_mm: Optional[float] = None,
        net_class: Optional[str] = None,
        via_stitch: Optional[bool] = None,
    ) -> "CircuitBuilder":
        rule: Dict[str, Any] = {}
        if layer is not None:
            rule["layer"] = layer
        if width_mm is not None:
            rule["width_mm"] = width_mm
        if clearance_mm is not None:
            rule["clearance_mm"] = clearance_mm
        if impedance_ohms is not None:
            rule["impedance_ohms"] = impedance_ohms
        if max_length_mm is not None:
            rule["max_length_mm"] = max_length_mm
        if net_class is not None:
            rule["class"] = net_class
        if via_stitch is not None:
            rule["via_stitch"] = via_stitch
        self._net_rules[net_name] = rule
        return self

    def add_diff_pair(
        self,
        name: str,
        pos: str,
        neg: str,
        *,
        target_zdiff_ohms: float = 90.0,
        spacing_mm: float = 0.2,
        width_mm: float = 0.3,
        layer: str = "top",
    ) -> "CircuitBuilder":
        self._diff_pairs.append({
            "name": name,
            "pos": pos,
            "neg": neg,
            "target_zdiff_ohms": target_zdiff_ohms,
            "spacing_mm": spacing_mm,
            "width_mm": width_mm,
            "layer": layer,
        })
        return self

    def add_explicit_trace(
        self,
        net: str,
        points: List[Tuple[float, float]],
        *,
        layer: str = "top",
        width_mm: float = 0.5,
    ) -> "CircuitBuilder":
        self._explicit_traces.append({
            "net": net,
            "layer": layer,
            "width_mm": width_mm,
            "points": [[p[0], p[1]] for p in points],
        })
        return self

    def add_explicit_via(
        self,
        net_name: str,
        pos: Tuple[float, float],
        *,
        outer_diameter_mm: float = 1.0,
        drill_diameter_mm: float = 0.45,
    ) -> "CircuitBuilder":
        self._explicit_vias.append({
            "net_name": net_name,
            "position_mm": {"x": pos[0], "y": pos[1]},
            "outer_diameter_mm": outer_diameter_mm,
            "drill_diameter_mm": drill_diameter_mm,
        })
        return self

    def lock_net(self, net_name: str) -> "CircuitBuilder":
        if net_name not in self._locked_nets:
            self._locked_nets.append(net_name)
        return self

    def set_board_outline(self, points: List[Tuple[float, float]]) -> "CircuitBuilder":
        self._board_outline = [[p[0], p[1]] for p in points]
        return self

    def add_cutout(
        self,
        cutout_id: str,
        center: Tuple[float, float],
        width_mm: float,
        height_mm: float,
        *,
        label: str = "",
        plated: bool = False,
    ) -> "CircuitBuilder":
        self._cutouts.append({
            "id": cutout_id,
            "label": label or cutout_id,
            "center_mm": {"x": center[0], "y": center[1]},
            "width_mm": width_mm,
            "height_mm": height_mm,
            "plated": plated,
        })
        return self

    def add_zone(
        self,
        zone_id: str,
        net: str,
        outline: List[Tuple[float, float]],
        *,
        layer: str = "top",
        clearance_mm: float = 0.25,
        thermal_spokes: bool = True,
        priority: int = 0,
    ) -> "CircuitBuilder":
        self._zones.append({
            "id": zone_id,
            "net": net,
            "layer": layer,
            "outline": [[p[0], p[1]] for p in outline],
            "clearance_mm": clearance_mm,
            "thermal_spokes": thermal_spokes,
            "priority": priority,
        })
        return self

    def add_domain(
        self,
        net_name: str,
        kind: str = "analog",
        *,
        voltage_nom_v: Optional[float] = None,
        width_bits: Optional[int] = None,
        clock_domain: Optional[str] = None,
        target_z0_ohms: Optional[float] = None,
    ) -> "CircuitBuilder":
        entry: Dict[str, Any] = {"kind": kind}
        if voltage_nom_v is not None:
            entry["voltage_nom_v"] = voltage_nom_v
        if width_bits is not None:
            entry["width_bits"] = width_bits
        if clock_domain is not None:
            entry["clock_domain"] = clock_domain
        if target_z0_ohms is not None:
            entry["target_z0_ohms"] = target_z0_ohms
        self._domains[net_name] = entry
        return self

    def add_testpoint(
        self,
        tp_id: str,
        net: str,
        pos: Tuple[float, float],
        *,
        diameter_mm: float = 1.2,
        side: str = "top",
        kind: str = "ict_nail",
        label: str = "",
    ) -> "CircuitBuilder":
        entry: Dict[str, Any] = {
            "id": tp_id,
            "net": net,
            "pos": [pos[0], pos[1]],
            "diameter_mm": diameter_mm,
            "side": side,
            "kind": kind,
        }
        if label:
            entry["label"] = label
        self._testpoints.append(entry)
        return self

    def set_analyses(
        self,
        *,
        corners: Optional[List[Dict[str, Any]]] = None,
        monte_carlo: Optional[Dict[str, Any]] = None,
        ac_sweep: Optional[Dict[str, Any]] = None,
        parametric: Optional[Dict[str, Any]] = None,
    ) -> "CircuitBuilder":
        an: Dict[str, Any] = {}
        if corners:
            an["corners"] = corners
        if monte_carlo:
            an["monte_carlo"] = monte_carlo
        if ac_sweep:
            an["ac_sweep"] = ac_sweep
        if parametric:
            an["parametric"] = parametric
        self._analyses = an if an else None
        return self

    def add_connector(
        self,
        conn_id: str,
        pos: Tuple[float, float],
        pins: List[Dict[str, Any]],
        *,
        label: str = "",
        family: str = "jst_xh",
        mpn: str = "",
        side: str = "edge",
        rotation_deg: float = 0.0,
    ) -> "CircuitBuilder":
        entry: Dict[str, Any] = {
            "id": conn_id,
            "family": family,
            "pos": [pos[0], pos[1]],
            "side": side,
            "rotation_deg": rotation_deg,
            "pins": pins,
        }
        if label:
            entry["label"] = label
        if mpn:
            entry["mpn"] = mpn
        self._connectors.append(entry)
        return self

    def add_harness(
        self,
        harness_id: str,
        wires: List[Dict[str, Any]],
        *,
        name: str = "",
        length_mm: float = 200.0,
        shielded: bool = False,
        shield_net: Optional[str] = None,
        jacket: str = "PVC",
    ) -> "CircuitBuilder":
        entry: Dict[str, Any] = {
            "id": harness_id,
            "length_mm": length_mm,
            "shielded": shielded,
            "jacket": jacket,
            "wires": wires,
        }
        if name:
            entry["name"] = name
        if shield_net:
            entry["shield_net"] = shield_net
        self._harnesses.append(entry)
        return self

    def add_bridge(
        self,
        bridge_id: str,
        kind: str,
        from_net: str,
        to_net: str,
        **kwargs: Any,
    ) -> "CircuitBuilder":
        entry: Dict[str, Any] = {"id": bridge_id, "kind": kind, "from_net": from_net, "to_net": to_net}
        entry.update(kwargs)
        self._bridges.append(entry)
        return self

    def set_constraints(self, **kwargs: Any) -> "CircuitBuilder":
        self._constraints = dict(kwargs)
        return self

    def add_variant(
        self,
        name: str,
        *,
        description: str = "",
        dnp: Optional[List[str]] = None,
        overrides: Optional[Dict[str, Any]] = None,
    ) -> "CircuitBuilder":
        entry: Dict[str, Any] = {}
        if description:
            entry["description"] = description
        if dnp:
            entry["dnp"] = list(dnp)
        if overrides:
            entry["overrides"] = dict(overrides)
        self._variants[name] = entry
        return self

    def add_assertion(self, assertion_id: str, kind: str, **kwargs: Any) -> "CircuitBuilder":
        entry: Dict[str, Any] = {"id": assertion_id, "kind": kind}
        entry.update(kwargs)
        self._assertions.append(entry)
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
        # The engine puts the pins on the pads of the real package; these are where they end up.
        span = 5.08 if footprint == circuit_pb2.PACKAGE_FOOTPRINT_AXIAL_THT else 1.4625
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
                    circuit_pb2.Pin(name="+", local_position_mm=circuit_pb2.Vec2(x=-1.75, y=0.0)),
                    circuit_pb2.Pin(name="-", local_position_mm=circuit_pb2.Vec2(x=1.75, y=0.0)),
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
                    circuit_pb2.Pin(name="A", local_position_mm=circuit_pb2.Vec2(x=-1.27, y=0.0)),
                    circuit_pb2.Pin(name="K", local_position_mm=circuit_pb2.Vec2(x=1.27, y=0.0)),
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
        for cid, spec in self._catalog_parts.items():
            comps[cid] = dict(spec)
        nets: Dict[str, List[str]] = {n.name: list(n.connections) for n in self._circuit.nets}
        board_doc: Dict[str, Any] = {
            "width_mm": self._circuit.board.width_mm,
            "height_mm": self._circuit.board.height_mm,
            "layers": len(self._layers) if self._layers else self._circuit.board.layer_count,
        }
        if self._board_style:
            board_doc["style"] = self._board_style
        if self._gnd_copper_pour is not None:
            board_doc["gnd_copper_pour"] = self._gnd_copper_pour
        if len(self._board_outline) >= 3:
            board_doc["outline"] = self._board_outline
        if self._keepouts:
            board_doc["keepouts"] = self._keepouts
        if self._cutouts:
            board_doc["cutouts"] = self._cutouts
        if self._mounting_holes:
            board_doc["mounting_holes"] = self._mounting_holes

        doc: Dict[str, Any] = {
            "opencircuit": "v1",
            "id": self._circuit.id,
            "name": self._circuit.name,
            "description": self._circuit.description,
            "board": board_doc,
        }
        if self._layers:
            doc["layers"] = self._layers
        if self._zones:
            doc["zones"] = self._zones
        if self._domains:
            doc["domains"] = self._domains
        if self._bridges:
            doc["bridges"] = self._bridges
        if self._sources:
            doc["sources"] = self._sources
        doc["components"] = comps
        doc["nets"] = nets

        if (
            self._routing_strategy != "octilinear"
            or not self._avoid_keepouts
            or self._net_rules
            or self._diff_pairs
            or self._explicit_traces
            or self._explicit_vias
            or self._locked_nets
        ):
            routing_doc: Dict[str, Any] = {
                "strategy": self._routing_strategy,
                "avoid_keepouts": self._avoid_keepouts,
            }
            if self._net_rules:
                routing_doc["net_rules"] = self._net_rules
            if self._diff_pairs:
                routing_doc["diff_pairs"] = self._diff_pairs
            if self._explicit_traces:
                routing_doc["explicit_traces"] = self._explicit_traces
            if self._explicit_vias:
                routing_doc["explicit_vias"] = self._explicit_vias
            if self._locked_nets:
                routing_doc["locked_nets"] = self._locked_nets
            doc["routing"] = routing_doc

        if self._constraints:
            doc["constraints"] = self._constraints
        if self._variants:
            doc["variants"] = self._variants
        if self._assertions:
            doc["assertions"] = self._assertions
        if self._testpoints:
            doc["testpoints"] = self._testpoints
        if self._analyses:
            doc["analyses"] = self._analyses
        if self._connectors:
            doc["connectors"] = self._connectors
        if self._harnesses:
            doc["harnesses"] = self._harnesses
        if self._noise_probes:
            doc["spatial_noise_probes"] = self._noise_probes

        return yaml.safe_dump(doc, sort_keys=False)


class SystemBuilder:
    """Fluent Python Multi-Board System Assembly Builder (`opencircuit_system: v1` — Pillar 10)."""

    def __init__(self, system_id: str, name: str, description: str = "", ambient_temp_c: float = 25.0):
        self._id = system_id
        self._name = name
        self._description = description
        self._ambient_temp_c = ambient_temp_c
        self._boards: List[Dict[str, Any]] = []
        self._interconnects: List[Dict[str, Any]] = []
        self._assertions: List[Dict[str, Any]] = []
        self._enclosure: Optional[Dict[str, Any]] = None

    def set_enclosure(
        self,
        inner_width_mm: float,
        inner_depth_mm: float,
        inner_height_mm: float,
        *,
        name: str = "System Housing",
        wall_thickness_mm: float = 2.0,
        min_clearance_mm: float = 1.0,
        origin_mm: Tuple[float, float, float] = (0.0, 0.0, -2.0),
        material: str = "aluminum_cnc",
        airflow_cfm: float = 0.0,
        max_cavity_temp_c: Optional[float] = None,
        max_board_junction_c: Optional[float] = None,
    ) -> "SystemBuilder":
        enc: Dict[str, Any] = {
            "name": name,
            "inner_width_mm": inner_width_mm,
            "inner_depth_mm": inner_depth_mm,
            "inner_height_mm": inner_height_mm,
            "wall_thickness_mm": wall_thickness_mm,
            "min_clearance_mm": min_clearance_mm,
            "origin_mm": list(origin_mm),
            "material": material,
            "airflow_cfm": airflow_cfm,
        }
        if max_cavity_temp_c is not None:
            enc["max_cavity_temp_c"] = max_cavity_temp_c
        if max_board_junction_c is not None:
            enc["max_board_junction_c"] = max_board_junction_c
        self._enclosure = enc
        return self

    def add_board(
        self,
        board_id: str,
        *,
        name: str = "",
        preset_id: Optional[str] = None,
        circuit_yaml: Optional[str] = None,
        position_3d_mm: Tuple[float, float, float] = (0.0, 0.0, 0.0),
        quantity: int = 1,
    ) -> "SystemBuilder":
        entry: Dict[str, Any] = {
            "id": board_id,
            "name": name or board_id,
            "position_3d_mm": list(position_3d_mm),
            "quantity": quantity,
        }
        if preset_id:
            entry["preset_id"] = preset_id
        if circuit_yaml:
            entry["circuit_yaml"] = circuit_yaml
        self._boards.append(entry)
        return self

    def add_interconnect(
        self,
        interconnect_id: str,
        from_board: str,
        from_connector: str,
        to_board: str,
        to_connector: str,
        wires: List[Dict[str, Any]],
        *,
        name: str = "",
        length_mm: float = 300.0,
        shielded: bool = False,
        shield_net: Optional[str] = None,
        jacket: str = "Silicone",
    ) -> "SystemBuilder":
        entry: Dict[str, Any] = {
            "id": interconnect_id,
            "name": name or interconnect_id,
            "from_board": from_board,
            "from_connector": from_connector,
            "to_board": to_board,
            "to_connector": to_connector,
            "length_mm": length_mm,
            "shielded": shielded,
            "jacket": jacket,
            "wires": wires,
        }
        if shield_net:
            entry["shield_net"] = shield_net
        self._interconnects.append(entry)
        return self

    def add_assertion(self, assertion_id: str, kind: str, limit: float, target: Optional[str] = None) -> "SystemBuilder":
        entry: Dict[str, Any] = {"id": assertion_id, "kind": kind, "limit": limit}
        if target:
            entry["target"] = target
        self._assertions.append(entry)
        return self

    def to_yaml(self) -> str:
        doc: Dict[str, Any] = {
            "opencircuit_system": "v1",
            "id": self._id,
            "name": self._name,
            "description": self._description,
            "ambient_temp_c": self._ambient_temp_c,
            "boards": self._boards,
            "interconnects": self._interconnects,
        }
        if self._enclosure:
            doc["enclosure"] = self._enclosure
        if self._assertions:
            doc["system_assertions"] = self._assertions
        return yaml.safe_dump(doc, sort_keys=False)
