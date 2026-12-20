# Maris

**Different agents. Different devices. One continuous workflow.**

Vendor-independent infrastructure for AI agent continuity across providers, sessions, workspaces, and devices.

Preserve native agent capabilities. Maintain local authority. Keep work continuous.

> **Release status.** The latest release is **Pastey 2.0.0** (October 2026), Maris's previous name. Most of the continuity features below are **on main**: built and covered by deterministic tests, but not yet physically accepted on real devices or released. They are planned for **Maris 2.1 — Agent Continuity**. Every feature on this page is labelled with its status; see [Status](#status).

<!-- Demo: docs/assets/demo-continue-with.gif. A Claude Code session on a Mac is continued by Codex on a Windows PC. Recorded during the physical acceptance of the release candidate; see docs/README.md#demo. -->

## Why Maris

Work an AI agent does stays where it was done, locked in by four boundaries:

- **Provider.** You hit a usage limit, or another model suits the next step better.
- **Session.** The context is exhausted or compacted, or another client holds the session.
- **Device and workspace.** The files, hardware or credentials the next step needs are on another computer.
- **Time.** You come back tomorrow, on a different machine.

Crossing any of them today means copying, pasting and re-explaining, and context is lost on the way. Maris makes earlier work addressable and readable, under your authority, wherever and by whichever agent it continues.

## Product, architecture, vision

| | |
|---|---|
| **Product: Agent Continuity Infrastructure** | Work continues across AI providers, agents, sessions, workspaces and devices. |
| **Architecture: a vendor-independent Agent Governance Plane** | Native agents keep their own capabilities. Maris governs where work runs and who may start it, moves resources, owns the task lifecycle and recovery, and coordinates continuity. |
| **Vision: Personal Distributed Intelligence Infrastructure** | The devices and compute you own, and the intelligence different vendors provide, organised into one governable distributed environment. This is a long-term direction, not a current feature. |

Maris is not a remote-execution tool, a multi-agent collaboration framework, or a client for any one AI vendor. Running an agent on another device is one way work continues; it is not the product.

## What you can do

| Capability | Status |
|---|---|
| **Continue with…** any session using another agent, here or on another of your devices. The new conversation records that it continues the earlier one. | On main |
| **Sources.** Attach up to 8 earlier sessions to a conversation. Its agent reads them read-only and decides itself what to read and how much. Maris writes no summary. | On main |
| **Work in another workspace or on another device.** Start or continue a native agent in a folder another device shares with you, after that device's Accept or under the Full Access its user gave you. | Released for Codex · On main for Claude Code |
| **Hand off a whole folder.** Send a workspace to another device, together with read access to the conversation's Sources; run there; bring the result back. The result is applied only if your copy is unchanged. | Released for Codex (without Sources) · On main with Sources |
| **Keep every run under control.** Follow progress, answer the agent's own approvals, Stop, Reconcile an uncertain outcome, and get notified when a run needs you. | Released for Codex · On main for Claude Code and notifications |
| **Your phone as a Companion** to your own computers: see runs, answer approvals, keep work moving. | In development; off in the product |

## Native agents

Maris uses each agent through its own interface. It does not reimplement agents, wrap their models or answer their approvals. Two native agents are supported today:

| Native agent | Provider | On this device | On another device | Continue an existing session | Send a folder |
|---|---|---|---|---|---|
| Codex | OpenAI | Released | Released | Released (Codex 0.163.0-alpha.10.2 or later) | Released |
| Claude Code | Anthropic | On main (2.1.317+ on macOS, 2.1.319+ on Windows) | On main | On main | Not supported |

Sources and Continue with… work across both agents in either direction: a Codex conversation can read a Claude Code session, and the reverse. Each agent plugs into the same capability-neutral lifecycle through an adapter. Support for more native agents is a design direction, not a current feature.

## How continuity works

Continuity rests on three ideas:

- A **Place** is a folder where an agent runs: on this device, or one another device shares with you.
- A **Run** is a turn you start there, in the agent's own native session.
- A **Source** is an earlier session you attach to a conversation so its agent may read it.

The current core design is **pull-based continuity**. Maris does not compile a handoff, summarise the earlier work or relay messages between agents. It gives the next agent a short pointer and authorised, read-only tools (`sources`, `outline`, `read`, `search`, `changes`, over MCP or the agent's shell), and that agent reads as much of the earlier session as it needs. This design came out of Maris's own experiments, which found that value came from independent work and direct access to the source, not from agents talking to each other ([evidence](docs/concepts/agent-continuity.md#why-pull-based)). It is how continuity is implemented today, not the definition of the product.

```mermaid
flowchart LR
  S1["Session S1<br/>agent A · device 1"] -- "attached as a Source<br/>read-only, revocable" --> C["New conversation<br/>agent B · device 2"]
  C -- "reads what it needs<br/>through Maris's tools" --> S1
  C -. "lineage: continues S1" .-> S1
```

## The governance plane

| The native agent owns | Maris owns |
|---|---|
| Its model, tools and reasoning | Where a run happens, and who may start it |
| Its own sandbox, approvals and questions (Maris can relay explicit one-time user decisions for supported requests) | Which earlier sessions a run may read, and revoking that access |
| Its session record and its interpretation of its input | Task ownership, Stop, and reconciliation of uncertain outcomes |
| What to read from a Source, and how much | Moving a workspace between devices and returning the result exactly |
| | Device pairing, identity and the connections between your devices |

**Local authority** means the device that runs the work decides:

- **Every request from another device waits for Accept on the device that runs it**, unless that device's user gave yours Full Access. Full Access works in one direction and ends with Revoke, Forget, re-pairing or Burn.
- **Reading sessions is a separate permission.** Another device's sessions are readable only where it shares the folder with *Agents may read sessions* on. Full Access does not include it, and Detach stops the next read.
- **Identity is cryptographic.** Devices pair once with a one-time code (the password of a SPAKE2 exchange), pin each other's identity key, and prove it on every reconnect. Addresses and names never count as identity.
- **Nothing reruns by itself.** A dropped connection never re-sends agent work, an uncertain outcome says so and offers Reconcile, and a returned result never overwrites a folder that changed in the meantime.
- **Burn** revokes everything a Bridge authorised.
- **No Maris account or server.** Devices connect directly. Across the internet they fall back to a relay: n0's public relays by default, or your own. Your agents still use their own providers and sign-ins.

More: [security model](docs/security-model.md), [architecture](docs/architecture.md).

## Status

**Released in Pastey 2.0.0 (October 2026):** pairing and authenticated reconnect; Bridges on the LAN and across the internet; Codex on another device with Accept, Full Access, Stop and Reconcile; workspace movement with Return and Apply; read-only views of another device's sessions.

**On main, not yet released:** Sources; Continue with… across agents and devices, with lineage; Claude Code as a native agent, on this device and on another; one handoff that moves a folder together with its Sources; first pairing across the internet; choosing the model and effort for a turn; resuming interrupted transfers; settings and notifications for the runs you start.

**Built but off in the product:** Bridges with more than two devices; the Host side of the phone Companion. Each stays off until its physical acceptance passes.

**In development:** the iOS Companion app. It runs in the simulator; Secure Enclave, Face ID, push notifications and real-device networking are not yet verified.

**Long-term vision, not implemented:** more native agents; agents choosing where work runs; headless Hosts; Linux as a supported platform; Personal Distributed Intelligence Infrastructure.

## Verification and known limitations

What was verified, and how, is recorded in [development](docs/development.md#automated-local-and-physical-evidence).

- **Physically verified** with packaged builds on a Mac and a Windows PC: a Bridge across separate networks; Codex on another device; identity and the secure session; Full Access, including while Windows is locked; connection and agent recovery; workspace movement, Return and Apply.
- **Covered by deterministic tests, physical acceptance pending:** Sources, Continue with…, Claude Code on another device, sending a folder with its Sources, and first pairing across the internet. The checklists are in [development](docs/development.md#sources-validation-and-physical-acceptance) and the [rename release gate](docs/development.md#release-gate-the-rename-from-pastey-to-maris).
- **Not verified:** relay-only connections, sleep and wake.

Known limitations:

- macOS (Apple Silicon) and Windows 11 x64 are the supported platforms. Linux is not supported, and its CI job fails.
- The builds are not code-signed or notarized.
- A production Bridge connects two devices.
- Throughput across the internet is low in tests so far: about 0.4 MB/s over a phone hotspot, and about 1 MiB/s through n0's public relays.
- Sending a folder is Codex only. A second movement or Return that starts while one is still sending is refused, not queued.
- Workspace movement carries at most 1,024 regular files. Symlinks, special files, empty folders, executable modes, names that collide when case is ignored, and names that are not portable between macOS and Windows are refused before review.
- On Windows, a run notification needs a program you choose; there is no system notification.
- Maris has no background service. For unattended use of a Windows PC it must start at sign-in.

The complete list is in the [CHANGELOG](CHANGELOG.md) and the [release scope review](docs/release-scope-review.md).

## Install

Until Maris 2.1 is released, the latest download is **Pastey 2.0.0** from [Releases](https://github.com/xpan0988/Maris/releases/latest). It contains the features marked Released.

| Platform | File | Notes |
|---|---|---|
| macOS, Apple Silicon | `pastey_2.0.0_aarch64.dmg` | Tested on current macOS. There is no Intel build. |
| Windows 11 x64 | `pastey_2.0.0_x64-setup.exe` | Installs for the current user. Used in physical testing. |
| Windows 11 x64 | `pastey_2.0.0_x64_en-US.msi` | Installs for all users. Not used in physical testing. |

From Maris 2.1 the files are named `maris_<version>_*`. The builds are not code-signed or notarized: see [getting started](docs/guides/getting-started.md#install) for opening them on macOS and Windows.

- [Getting started](docs/guides/getting-started.md): install, pair two devices, run an agent.
- [Upgrading from Pastey](docs/guides/upgrading-from-pastey.md): Maris keeps Pastey's data, pairings and Full Access grants.

## Documentation

- **Guides:** [getting started](docs/guides/getting-started.md), [Continue with… and Sources](docs/guides/continue-with.md), [working across devices](docs/guides/across-devices.md), [upgrading from Pastey](docs/guides/upgrading-from-pastey.md)
- **Concepts:** [Agent Continuity](docs/concepts/agent-continuity.md), [security model](docs/security-model.md)
- **Architecture:** [how Maris works](docs/architecture.md), [native agents (Layer 5)](docs/layers/layer-5-agent.md), [Bridges](docs/layers/layer-4-bridge.md) and [connectivity](docs/layers/layer-4-connectivity.md), [reference](docs/reference.md)
- **Status and evidence:** [validation and release](docs/development.md), [feature inventory](docs/feature-inventory.md), [release scope review](docs/release-scope-review.md), [CHANGELOG](CHANGELOG.md)
- **Design records:** [research](docs/research/README.md)
- [Documentation index](docs/README.md)

## From Pastey to Maris

Maris began in May 2026 as **Pastey**: encrypted pasting and file transfer between your own devices on a LAN. Each step since kept the same principles (your devices, explicit authority, nothing hidden or rerun) and widened what they govern:

- **Pastey 1.x (May–August 2026):** encrypted rooms for text, files and images; Burn; a transfer engine for large files; device diagnostics. Version 1.9 added the first Agent Bridge.
- **Pastey 2.0 (October 2026):** native Codex runs on another of your devices, admitted by that device's Accept or Full Access; Bridges across the internet; workspace movement with exact Return.
- **Collaboration, retired before release (December 2026):** Maris built and measured agent-to-agent collaboration. The evidence favoured independent work with direct access to earlier sessions, so it was replaced by Runs, Places and Sources ([continuity redesign](docs/research/continuity-redesign.md)).
- **Maris (December 2026):** renamed for what the product became: continuity of agent work across providers, sessions, workspaces and devices.

The name comes from the Maris Piper potato, and is Latin for "of the sea". The internal codename `pastey` remains in identifiers, data folders and protocol names, so data and pairings carry over and Maris stays compatible with Pastey 2.0 devices ([why](docs/architecture.md#product-name-and-internal-codename)).

## Development

```bash
npm install
npm run tauri:dev
```

Build with `npm run build` or `npm run tauri:build`. Release builds, the validation stack, deterministic two-Host tests and the physical acceptance checklists are in [development](docs/development.md). See [CONTRIBUTING](CONTRIBUTING.md) and, for security issues, [SECURITY](SECURITY.md).

## License

Maris's own code does not yet have an open-source license; until one is added, all rights are reserved. Third-party code that Maris contains keeps its own license: see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
