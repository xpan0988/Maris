# Maris documentation

Maris is **Agent Continuity Infrastructure** (the product), built as **a vendor-independent Agent Governance Plane** (the architecture), toward **Personal Distributed Intelligence Infrastructure** (the long-term vision). See [Agent Continuity](concepts/agent-continuity.md).

## Status labels

Every document that describes a capability says which of these it is:

| Label | Meaning |
|---|---|
| **Released** | In a published release. The latest is Pastey 2.0.0 (October 2026). |
| **On main** | Implemented on `main`, not yet released. Arrives with the next release, planned as Maris 2.1 — Agent Continuity, after its physical acceptance. |
| **Built, off** | Implemented, but switched off in the product until its acceptance passes. |
| **In development** | Being built; not usable yet. |
| **Long-term vision** | A design direction with no implementation. |

The authoritative status of each feature is the [feature inventory](feature-inventory.md); the evidence for it is in [development](development.md#automated-local-and-physical-evidence).

## For users

| Document | What it covers |
|---|---|
| [Getting started](guides/getting-started.md) | Install, pair two devices, run an agent |
| [Continue with… and Sources](guides/continue-with.md) | Continue a session with another agent, here or on another device |
| [Working across devices](guides/across-devices.md) | Sharing, Accept, Full Access, workspace movement, the internet, recovery |
| [Upgrading from Pastey](guides/upgrading-from-pastey.md) | What carries over, and how to upgrade on macOS and Windows |

## Concepts

| Document | What it covers |
|---|---|
| [Agent Continuity](concepts/agent-continuity.md) | Product, architecture and vision; Places, Runs and Sources; pull-based continuity and its evidence |
| [Security model](security-model.md) | Identity, authority, Sources, movement, recovery, and what the model does not cover |

## Architecture and reference

| Document | What it covers |
|---|---|
| [Architecture](architecture.md) | The governance plane, layers, invariants, the Generic Managed subsystem, platform availability |
| [Layer 5: Agent execution](layers/layer-5-agent.md) | Native agents, adapters, admission, sessions, Sources, movement; the managed path |
| [Layer 4: Bridge](layers/layer-4-bridge.md), [connectivity](layers/layer-4-connectivity.md) | Pairing, identity, sessions, LAN, overlay and internet carriers |
| [Layer 3](layers/layer-3-orchestration.md), [Layer 2](layers/layer-2-device-intelligence.md), [Layer 1](layers/layer-1-transfer.md) | Orchestration and capacity, device observation, encrypted transfer |
| [Windows managed execution](platform/windows-managed-execution.md) | The Codex-derived Windows sandbox used by managed execution |
| [Reference](reference.md) | Protocols, schemas, bounds, tables and source maps |
| [UX and information architecture](ux-information-architecture.md) | How the desktop app is organised |

## Status, evidence and release

| Document | What it covers |
|---|---|
| [Development, validation and release](development.md) | Builds, the validation stack, physical acceptance checklists, the release procedure and its gates |
| [Feature inventory](feature-inventory.md) ([map](feature-map.html)) | Every feature and its status |
| [Release scope review](release-scope-review.md) | Release blockers, known limitations, experimental, deferred and dead-code items, with updates |
| [CHANGELOG](../CHANGELOG.md) | Release history; `Unreleased` is what is on main |
| [Third-party notices](../THIRD_PARTY_NOTICES.md) | Licenses of the third-party code the desktop packages contain |

## Design records

[Research](research/README.md): proposals, investigations, experiments and reviews, kept as reviewed, with each one's current standing.

## Demo

The README's demo is not recorded yet. It is to be recorded during the physical acceptance of the Maris 2.1 release candidate, as the Sources checks 1, 3 and 7 and the desktop closure checks B and C in [development](development.md), and stored in `docs/assets/`. Planned scenes, from the [repository positioning](research/repository-positioning.md#5-demo-方案) plan: a session continued by another agent on another device; Detach and revocation; sending a folder with its Sources; recovery after a dropped connection. Capabilities that are off in the product (the phone Companion, multi-device Bridges) are not shown until they are released.
