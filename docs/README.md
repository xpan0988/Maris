# Maris documentation

Maris is **Agent Continuity Infrastructure** (the product), built as **a vendor-independent Agent Governance Plane** (the architecture), toward **Personal Distributed Intelligence Infrastructure** (the long-term vision). See [Agent Continuity](concepts/agent-continuity.md).

## Status labels

Every document that describes a capability says which of these it is:

| Label | Meaning |
|---|---|
| **Released** | Available in a published release. Check [Releases](https://github.com/xpan0988/Maris/releases) for the latest version. |
| **On main** | Implemented on `main`. Check the [2.1 release notes](../.github/release-notes/v2.1.0.md) for availability and Preview limits. |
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
| [Upgrading from Pastey](guides/upgrading-from-pastey.md) | Version support and precautions for shared data folders |

## Concepts

| Document | What it covers |
|---|---|
| [Agent Continuity](concepts/agent-continuity.md) | Product, architecture and vision; Places, Runs and Sources; pull-based continuity and its evidence |
| [Security model](security-model.md) | Identity, authority, Sources, movement, recovery, and what the model does not cover |

## Architecture and reference

| Document | What it covers |
|---|---|
| [Architecture](architecture.md) | The governance plane, layers, invariants, platform availability |
| [Layer 5: Agent execution](layers/layer-5-agent.md) | Native agents, adapters, admission, sessions, Sources, movement, file plans |
| [Layer 4: Bridge](layers/layer-4-bridge.md), [connectivity](layers/layer-4-connectivity.md) | Pairing, identity, sessions, LAN, overlay and internet carriers |
| [Layer 3](layers/layer-3-orchestration.md), [Layer 2](layers/layer-2-device-intelligence.md), [Layer 1](layers/layer-1-transfer.md) | Orchestration and capacity, device observation, encrypted transfer |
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

The [Maris 2.1 demo](guides/continue-with.md#gpt--deepseek-demo) follows **GPT ↔ DeepSeek**. The [offline runner](../.github/release-notes/v2.1.0.md#acceptance-evidence) exercises both directions without account quota.

The desktop recording is pending physical acceptance. Capture these scenes during Sources checks 1, 2, 3 and 7 and desktop checks B and C in [development](development.md), then save the recording in `docs/assets/`.

1. GPT leaves two files unfinished. Show the original constraint and the later correction.
2. Choose **Continue with… → DeepSeek** in the same folder. Show the S1 reads, both edits, tests and the next turn in the same DSH session.
3. Hand the DeepSeek session to GPT on the paired computer. For **Send this folder**, use a receiver advertising movement for the chosen Agent. Show Accept and the linked session IDs.
4. Detach the Source and show a refused read. Drop the connection and use Reconcile to check the existing task.

Keep the recording to two desktop Hosts. The iOS Companion has a separate acceptance checklist.
