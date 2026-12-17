# Layer 2 — Host and capability observation

Layer 2 describes factual Host, capability, device, and current-link observations that can inform higher-level Agent task decisions. It neither chooses which capability an Agent should use nor grants authority. Its profiles and benchmarks do not define a universal intelligence score for a device.

## Owned observations

The Rust diagnostics model exposes `DeviceProfile`, `DeviceCapabilities`, and `LinkBenchmarkResult` (presented as link benchmarks). These cover device profile information, discovered runtime/capability facts, GPU acceleration facts, local and peer benchmark observations, and timestamps/measurement mode. Capability probes support quick and full modes; full probing does not reuse an insufficient quick capability result.

`BridgeNodeListProjectionV1` (`pastey-bridge-node-list-v1`) is the renderer-safe Bridge topology projection. It projects the local durable `HostRef` and each durable remote `HostRef` exactly once; retained historical peer rows are grouped rather than becoming duplicate nodes. A node carries the local `DeviceProfile`/`DeviceCapabilities` when observed locally and `0..N` bounded `HostCapabilityFact` children. A remote profile remains absent until a bounded existing observation supplies it; absence is not an availability inference. The projection never exposes executable paths, provider credentials, endpoint/route identifiers, session identifiers or keys, bindings, or authority handles.

Links are directional observations from the local Host to one exact remote `HostRef`. They own current-session liveness, semantic control/data health, and an optional `LinkBenchmarkResult`; benchmark data is never copied onto either node. Remote capability and benchmark facts appear only for one unambiguous currently connected peer row and the matching current Room Control observation/session cache. Stale, disconnected, replaced, or ambiguous rows retain durable membership but contribute neither current capability facts nor a link. Benchmark cache entries are process-local and keyed to the exact Bridge/Host/current peer association; Bridge teardown removes them. `get_bridge_node_list_projection` reads these facts only. It neither resolves a route nor selects a Host, changes a Plan, inserts a Transfer, grants admission, or authorizes execution.

Current diagnostics also carry current-session liveness through the Bridge peer model. The Bridge Devices view can run one explicit, bounded Check for a remote durable `HostRef`; Layer 4 resolves and revalidates its exact current session, sends the existing authenticated Room Control capability query, and runs the existing one-second in-memory Maris pipeline benchmark. The renderer receives only semantic connection states and the existing `LinkBenchmarkResult`, never endpoints, keys, route ids, or session bindings. The check does not poll automatically and does not create persistent diagnostic state.

The generic peer capability projection carries `0..N` bounded capability facts. An empty projection remains a valid compatibility observation meaning that the Host currently advertises no concrete bounded capabilities. Hosts advertise native capabilities and requested system probes. Legacy facts from Pastey 2.0 remain readable.

Native capabilities are observed the same way. Each native capability registered on a Host contributes one fact with its capability ID (for example `agent.coding.codex`), effect `native_agent_compatibility`, and either `available` with the exact Maris Native Agent protocols it supports, or an `unavailable` observation with reason `native_agent_incompatible` (detected but not usable by this build) or `native_agent_unavailable`. Protocol support decides only which Native Agent messages the requester may send. Availability is not invocation permission: a remote invocation still waits for the executing Host's executor Review ([Layer 5](layer-5-agent.md)).

The bounded system-probe request vocabulary is global, but its fixed probe implementations are Host-local. For one requested vocabulary ID, a successful local probe yields `Available`, a failed local probe yields `Unavailable`, and a Host without a fixed implementation yields `Unsupported`; no matching current-session fact means no observation and remains unknown. These states are observations only. They are separate from generic semantic capability IDs accepted by the capability-acquisition confirmation contract.

## Scope

Observations are local or current-session scoped unless a different feature explicitly defines persistence. PATH-based runtime/version probes are capability detection only and never feed executable authority.

NodeList is therefore a display/inspection seam, not current-session truth: any execution or readiness path must revalidate through its existing Host and Core path.

## Boundary

Layer 2 describes facts. It does not produce Agent decisions, planner commands, peer rankings, recommended devices, trust, consent, Host selection, topology rewrites, or authority. In particular, device facts do not command Layer 3 scheduler policy and paired-device display metadata does not establish Layer 4 routeability.

See [Layer 3](layer-3-orchestration.md) for the scheduler that makes policy decisions and [Layer 4](layer-4-bridge.md) for current-session liveness and routeability semantics.
