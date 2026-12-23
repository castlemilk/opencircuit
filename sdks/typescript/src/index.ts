export {
  CircuitBuilder,
  type BoardOptions,
  type CopperLayerName,
  type LayerSpec,
  type SourceSpec,
  type KeepoutSpec,
  type MountingHoleSpec,
  type NoiseProbeSpec,
  type NetRuleSpec,
  type DiffPairSpec,
  type ExplicitTraceSpec,
  type ExplicitViaSpec,
  type ConnectorPinSpec,
  type ConnectorSpec,
  type WireSpec,
  type HarnessSpec,
  SystemBuilder,
  type SystemBoardNodeSpec,
  type SystemWireLinkSpec,
  type SystemInterconnectSpec,
  type SystemAssertionSpec,
  type SystemEnclosureSpec,
} from "./builder.js";
export {
  OpenCircuitClient,
  type ImpedanceInput,
  type ImpedanceResult,
  type ExportFormat,
  type ExportArtifactRequest,
  type ExportArtifactResult,
  type DiffCircuitsRequest,
  type DiffCircuitsResult,
} from "./client.js";
export * from "./gen/opencircuit/v1/circuit_pb.js";
export * from "./gen/opencircuit/v1/render_pb.js";
export * from "./gen/opencircuit/v1/service_pb.js";
export * from "./gen/opencircuit/v1/simulation_pb.js";
