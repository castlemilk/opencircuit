"""ConnectRPC binary Protobuf client for OpenCircuit (Unary + Server Streaming)."""

from __future__ import annotations

from dataclasses import dataclass
import json
import struct
import urllib.request
from typing import Any, Dict, Iterator, List, Optional, Type, TypeVar

from google.protobuf.message import Message

from opencircuit.v1 import circuit_pb2, render_pb2, service_pb2, simulation_pb2

T = TypeVar("T", bound=Message)


@dataclass
class ExportArtifactResult:
    """Result returned by POST /api/v1/export with SHA-256 provenance."""

    data: bytes
    content_type: str
    sha256: str
    format: str


class OpenCircuitClient:
    """Connect-protocol Protobuf client talking directly to the Connect-Go API Gateway."""

    def __init__(self, base_url: str = "http://127.0.0.1:8080", timeout_s: float = 30.0) -> None:
        self.base_url = base_url.rstrip("/")
        self.timeout_s = timeout_s

    def _unary(self, procedure: str, req: Message, resp_cls: Type[T]) -> T:
        url = f"{self.base_url}/{procedure}"
        data = req.SerializeToString()
        http_req = urllib.request.Request(
            url,
            data=data,
            method="POST",
            headers={
                "Content-Type": "application/proto",
                "Connect-Protocol-Version": "1",
            },
        )
        with urllib.request.urlopen(http_req, timeout=self.timeout_s) as resp:
            raw = resp.read()
        out = resp_cls()
        out.ParseFromString(raw)
        return out

    def _server_stream(self, procedure: str, req: Message, resp_cls: Type[T]) -> Iterator[T]:
        url = f"{self.base_url}/{procedure}"
        payload = req.SerializeToString()
        # Connect streaming envelope: 1 byte flags (0 = uncompressed) + 4-byte big-endian length
        framed = struct.pack(">BI", 0, len(payload)) + payload
        http_req = urllib.request.Request(
            url,
            data=framed,
            method="POST",
            headers={
                "Content-Type": "application/connect+proto",
                "Connect-Protocol-Version": "1",
            },
        )
        with urllib.request.urlopen(http_req, timeout=self.timeout_s) as resp:
            while True:
                header = resp.read(5)
                if not header or len(header) < 5:
                    break
                flags, length = struct.unpack(">BI", header)
                body = resp.read(length)
                # EndStreamResponse carries flag bit 0x02
                if flags & 0x02:
                    break
                msg = resp_cls()
                msg.ParseFromString(body)
                yield msg

    def list_presets(self) -> service_pb2.ListPresetsResponse:
        return self._unary(
            "opencircuit.v1.CircuitService/ListPresets",
            service_pb2.ListPresetsRequest(),
            service_pb2.ListPresetsResponse,
        )

    def create_circuit(self, circuit: circuit_pb2.Circuit) -> circuit_pb2.Circuit:
        resp = self._unary(
            "opencircuit.v1.CircuitService/CreateCircuit",
            service_pb2.CreateCircuitRequest(circuit=circuit),
            service_pb2.CreateCircuitResponse,
        )
        return resp.circuit

    def compile_yaml(self, yaml_source: str, persist: bool = True) -> service_pb2.CompileYamlResponse:
        return self._unary(
            "opencircuit.v1.CircuitService/CompileYaml",
            service_pb2.CompileYamlRequest(yaml_source=yaml_source, persist=persist),
            service_pb2.CompileYamlResponse,
        )

    def run_simulation(
        self,
        *,
        circuit_id: str = "",
        inline_circuit: Optional[circuit_pb2.Circuit] = None,
        mode: int = simulation_pb2.ANALYSIS_MODE_TRANSIENT,
        time_step_s: float = 0.002,
        duration_s: float = 0.2,
    ) -> simulation_pb2.SimulationResult:
        req = service_pb2.RunSimulationRequest(
            circuit_id=circuit_id,
            config=simulation_pb2.SimulationConfig(
                mode=mode,
                time_step_s=time_step_s,
                duration_s=duration_s,
                ambient_temp_c=25.0,
                include_parasitics=True,
                include_thermal=True,
            ),
        )
        if inline_circuit is not None:
            req.inline_circuit.CopyFrom(inline_circuit)
        resp = self._unary(
            "opencircuit.v1.SimulationService/RunSimulation",
            req,
            service_pb2.RunSimulationResponse,
        )
        return resp.result

    def stream_simulation(
        self,
        circuit_id: str,
        *,
        frame_count: int = 30,
        time_step_s: float = 0.004,
    ) -> Iterator[service_pb2.StreamSimulationResponse]:
        req = service_pb2.StreamSimulationRequest(
            circuit_id=circuit_id,
            frame_count=frame_count,
            config=simulation_pb2.SimulationConfig(
                mode=simulation_pb2.ANALYSIS_MODE_TRANSIENT,
                time_step_s=time_step_s,
                include_parasitics=True,
                include_thermal=True,
            ),
        )
        return self._server_stream(
            "opencircuit.v1.SimulationService/StreamSimulation",
            req,
            service_pb2.StreamSimulationResponse,
        )

    def render_snapshot(
        self,
        circuit_id: str,
        *,
        mode: int = render_pb2.RENDER_MODE_STUDIO_PBR,
        width_px: int = 1280,
        height_px: int = 720,
    ) -> bytes:
        resp = self._unary(
            "opencircuit.v1.RenderService/RenderSnapshot",
            service_pb2.RenderSnapshotRequest(
                circuit_id=circuit_id,
                settings=render_pb2.RenderSettings(
                    mode=mode,
                    show_current_flow=True,
                    current_flow_intensity=1.1,
                    show_grid=True,
                    show_silkscreen=True,
                    bloom_intensity=0.9,
                    exposure=1.15,
                    width_px=width_px,
                    height_px=height_px,
                ),
            ),
            service_pb2.RenderSnapshotResponse,
        )
        return resp.png_bytes

    def _json_request(self, path: str, payload: Optional[Dict[str, Any]] = None) -> Dict[str, Any]:
        url = f"{self.base_url}{path}"
        data = json.dumps(payload).encode("utf-8") if payload is not None else None
        req = urllib.request.Request(
            url,
            data=data,
            method="POST" if payload is not None else "GET",
            headers={"Content-Type": "application/json", "Accept": "application/json"},
        )
        with urllib.request.urlopen(req, timeout=self.timeout_s) as resp:
            return json.loads(resp.read().decode("utf-8"))

    def get_openapi_spec(self) -> Dict[str, Any]:
        """Fetch the gateway's OpenAPI 3.1 specification."""
        return self._json_request("/openapi.json")

    def calculate_impedance(
        self,
        *,
        topology: str = "microstrip",
        width_mm: float = 0.35,
        spacing_mm: float = 0.20,
        dielectric_h_mm: float = 0.20,
        copper_oz: float = 1.0,
        epsilon_r: float = 4.2,
    ) -> Dict[str, Any]:
        """Compute IPC-2141 Microstrip/Stripline Z0, Zdiff & IPC-2221 ampacity via REST."""
        return self._json_request(
            "/api/v1/impedance",
            {
                "topology": topology,
                "width_mm": width_mm,
                "spacing_mm": spacing_mm,
                "dielectric_h_mm": dielectric_h_mm,
                "copper_oz": copper_oz,
                "epsilon_r": epsilon_r,
            },
        )

    def export_artifact(
        self,
        *,
        format: str = "pdf",
        preset: str = "",
        source: str = "",
        filename: str = "",
    ) -> ExportArtifactResult:
        """Export any of 13 production hardware formats via POST /api/v1/export."""
        payload: Dict[str, Any] = {"format": format}
        if preset:
            payload["preset"] = preset
        if source:
            payload["source"] = source
        if filename:
            payload["filename"] = filename
        req = urllib.request.Request(
            f"{self.base_url}/api/v1/export",
            data=json.dumps(payload).encode("utf-8"),
            method="POST",
            headers={"Content-Type": "application/json"},
        )
        with urllib.request.urlopen(req, timeout=self.timeout_s) as resp:
            raw = resp.read()
            headers = getattr(resp, "headers", None)
            ct = headers.get("Content-Type", "application/octet-stream") if headers else "application/octet-stream"
            sha = headers.get("X-OpenCircuit-Sha256", "") if headers else ""
            fmt = headers.get("X-OpenCircuit-Format", format) if headers else format
            return ExportArtifactResult(data=raw, content_type=ct, sha256=sha, format=fmt)

    def diff_circuits(
        self,
        *,
        base_preset: str = "",
        head_preset: str = "",
        base_source: str = "",
        head_source: str = "",
        format: str = "json",
    ) -> Any:
        """Run a Structural Hardware ECO Diff & Dual RFC-8785 Hash Impact Report via POST /api/v1/diff."""
        payload: Dict[str, Any] = {"format": format}
        if base_preset:
            payload["base_preset"] = base_preset
        if head_preset:
            payload["head_preset"] = head_preset
        if base_source:
            payload["base_source"] = base_source
        if head_source:
            payload["head_source"] = head_source
        req = urllib.request.Request(
            f"{self.base_url}/api/v1/diff",
            data=json.dumps(payload).encode("utf-8"),
            method="POST",
            headers={"Content-Type": "application/json"},
        )
        with urllib.request.urlopen(req, timeout=self.timeout_s) as resp:
            raw = resp.read().decode("utf-8")
        if format.lower() in ("markdown", "md"):
            return raw
        return json.loads(raw)

    def list_mcp_tools(self) -> List[Dict[str, Any]]:
        """List tools exposed over Streamable HTTP MCP (POST /mcp)."""
        resp = self._json_request("/mcp", {"jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {}})
        return resp.get("result", {}).get("tools", [])

    def call_mcp_tool(self, name: str, arguments: Optional[Dict[str, Any]] = None) -> Any:
        """Execute an OpenCircuit MCP tool over Streamable HTTP JSON-RPC 2.0 (POST /mcp)."""
        resp = self._json_request(
            "/mcp",
            {
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": {"name": name, "arguments": arguments or {}},
            },
        )
        if "error" in resp:
            raise RuntimeError(resp["error"].get("message", "MCP error"))
        res = resp.get("result", {})
        if res.get("isError"):
            raise RuntimeError(res.get("content", [{}])[0].get("text", f"MCP tool {name} failed"))
        return res.get("structuredContent", res)

    def get_opencircuit_spec(self) -> Dict[str, Any]:
        """Fetch the machine-readable `opencircuit: v1` schema and canonical YAML via MCP."""
        return self.call_mcp_tool("get_opencircuit_spec", {})

    def build_and_verify(
        self,
        yaml_source: str,
        *,
        auto_fix_drc: bool = True,
        run_simulation: bool = True,
        sim_steps: int = 40,
    ) -> Dict[str, Any]:
        """Single-call compile, route, transient MNA sim, DRC/ERC & optional auto-fix via MCP."""
        return self.call_mcp_tool(
            "build_and_verify_circuit",
            {
                "yaml_source": yaml_source,
                "auto_fix_drc": auto_fix_drc,
                "run_simulation": run_simulation,
                "sim_steps": sim_steps,
            },
        )
