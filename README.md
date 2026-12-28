# Maris

**Your agent hit its limit. Your work didn't.**

**GPT ↔ DeepSeek** · Continue a native session with another agent on this computer or a paired device.

GPT left a tide clock and its test unfinished. The user corrected the hours in chat. With **Continue with…**, DeepSeek read the correction, finished both files and tested all 24 hours. GPT then read DeepSeek’s review code and ran the tests again. Claude can take either role.

![Live Maris demo showing GPT handing a tide clock to DeepSeek and reviewing the result after the return handoff](docs/assets/maris-gpt-deepseek.gif)

[Try it from source](#development) · [Follow the handoff guide](docs/guides/continue-with.md) · [Install a release](#install)

## What you can do

| Capability | Status |
|---|---|
| **Continue with…** any session using another agent, here or on another of your devices. The new conversation records that it continues the earlier one. | Released locally · Preview across devices |
| **Sources.** Attach up to 8 earlier sessions to a conversation. Its agent reads them read-only and decides itself what to read and how much. Maris writes no summary. | Released locally · Preview across devices |
| **Work in another workspace or on another device.** Start or continue a native agent in a folder another device shares with you, after that device's Accept or under the Full Access its user gave you. | Released for Codex · Preview for remote DeepSeek and Claude |
| **Hand off a whole folder.** Send a workspace to another device, together with read access to the conversation's Sources; run there; bring the result back. The result is applied only if your copy is unchanged. | Released for Codex (without Sources) · Preview for DeepSeek, Claude and all movements with Sources |
| **Keep every run under control.** Follow progress, answer supported approvals, Stop, Reconcile an uncertain outcome, and get notified when a run needs you. | Released for Codex · Preview for remote DeepSeek and Claude |
| **Your phone as a Companion** to your own computers: see runs, answer approvals, keep work moving. | Preview for 2.1 handoffs · [iPhone and TestFlight checks](docs/development.md#companion-verification) |

## Native agents

Maris uses three independent native adapters. Each engine owns its credentials, tools and execution policy. The picker shows models reported by the engine on the device doing the work. Account access can still differ.

| Agent | Engine | Local and shared folders | Continue a native session | Send a folder |
|---|---|---|---|---|
| GPT | Codex | Released | Codex 0.163.0-alpha.10.2 or later | Released |
| DeepSeek | [DSH](https://github.com/deepseek-ai/deepseek-harness) | Released locally · Preview for shared and sent folders | 0.3.0-rc.2 or 0.3.0-rc.4 with ACP | Unavailable |
| Claude | Claude Code | Released locally · Preview for shared and sent folders | 2.1.317+ on macOS, 2.1.319+ on Windows | Unavailable |

Use **Continue with…** in any of the six directions. The receiving conversation gets a reference to the source. It can read specific turns on demand until you detach it. Maris generates no summary. See the [GPT ↔ DeepSeek demo](docs/guides/continue-with.md#gpt--deepseek-demo).

DSH uses its own ACP profile. Maris cannot review DSH interactive approval requests, so it declines them. Cross-process activity and per-turn file attribution are unavailable. [Release notes and acceptance scope](.github/release-notes/v2.2.0.md).

## Install

> **Maris 2.2.0** · Look for the files below on [GitHub Releases](https://github.com/xpan0988/Maris/releases/tag/v2.2.0). Review the [Preview scope](#status) before using cross-device features.

| Platform | File | Notes |
|---|---|---|
| macOS, Apple Silicon | `maris_2.2.0_aarch64.dmg` | There is no Intel build. |
| Windows 11 x64 | `maris_2.2.0_x64-setup.exe` | Installs for the current user. |
| Windows 11 x64 | `maris_2.2.0_x64_en-US.msi` | Installs for all users. |

From Maris 2.1 the files are named `maris_<version>_*`. Windows installers are unsigned. The replacement 2.2.0 Mac disk image and app are signed with Developer ID and notarized by Apple. See [installation instructions](docs/guides/getting-started.md#install).

- [Getting started](docs/guides/getting-started.md): install, pair two devices, run an agent.
- [Upgrading from Pastey](docs/guides/upgrading-from-pastey.md): Maris 2.1 is the minimum supported version on both devices. Earlier versions have no supported migration path.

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

## Why Maris

Work an AI agent does stays where it was done, locked in by four boundaries:

- **Provider.** You hit a usage limit, or another model suits the next step better.
- **Session.** The context is exhausted or compacted, or another client holds the session.
- **Device and workspace.** The files, hardware or credentials the next step needs are on another computer.
- **Time.** You come back tomorrow, on a different machine.

Crossing any of them today means copying, pasting and re-explaining, and context is lost on the way. Maris makes earlier work addressable and readable, under your authority, wherever and by whichever agent it continues.

## Product, architecture, vision

| Perspective | What it means |
|---|---|
| **Product: Agent Continuity Infrastructure** | Work continues across AI providers, agents, sessions, workspaces and devices. |
| **Architecture: a vendor-independent Agent Governance Plane** | Native agents keep their own capabilities. Maris governs where work runs and who may start it, moves resources, owns the task lifecycle and recovery, and coordinates continuity. |
| **Vision: Personal Distributed Intelligence Infrastructure** | The devices and compute you own, and the intelligence different vendors provide, organised into one governable distributed environment. This is a long-term direction, not a current feature. |

Maris is not a remote-execution tool, a multi-agent collaboration framework, or a client for any one AI vendor. Running an agent on another device is one way work continues; it is not the product.

## The governance plane

| The native agent owns | Maris owns |
|---|---|
| Its model, tools and reasoning | Where a run happens, and who may start it |
| Its own sandbox, approvals and questions (Maris can relay explicit one-time user decisions for supported requests) | Which earlier sessions a run may read, and revoking that access |
| Its session record and its interpretation of its input | Task ownership, Stop, and reconciliation of uncertain outcomes |
| What to read from a Source, and how much | Moving a workspace between devices and returning the result exactly |
| | Device pairing, identity and the connections between your devices |

**Local authority** means the device that runs the work decides:

- **A run requested over a Bridge waits for Accept on the device that runs it**, unless that device's user gave yours Full Access. Full Access works in one direction and ends with Revoke, Forget, re-pairing or Burn.
- **Reading sessions is a separate permission.** Another device's sessions are readable only where it shares the folder with *Agents may read sessions* on. Full Access does not include it, and Detach stops the next read.
- **Identity is cryptographic.** Devices pair once with a one-time code (the password of a SPAKE2 exchange), pin each other's identity key, and prove it on every reconnect. Addresses and names never count as identity.
- **Nothing reruns by itself.** A dropped connection never re-sends agent work, an uncertain outcome says so and offers Reconcile, and a returned result never overwrites a folder that changed in the meantime.
- **Burn** revokes everything a Bridge authorised.
- **Device connections.** No Maris account is required. Devices connect directly when possible, with encrypted transport via n0's public relays or your own relay as a fallback. Agents use their own providers and sign-ins.

See the [security model](docs/security-model.md) and [architecture](docs/architecture.md) for details.

## iOS Companion

On main, open **Settings → Devices & trust → Companions → Pair a phone…** on the computer. Compare the fingerprint before granting access. You can review requests, answer approvals and follow runs from your iPhone.

**Push is optional.** By default, enabling notifications routes them through the publisher's Google Cloud Run push relay to Apple Push Notification service (APNs). The relay sees the APNs token, environment, timing, message size and an opaque identifier for repeated notices. It cannot decrypt the notice, read your sessions or approve work. To self-host, [deploy the relay](tools/push-relay/README.md) with APNs credentials for your app, then choose **Notifications → Use another relay** and enter its HTTPS URL. See [push privacy and setup](docs/security-model.md#companion-push).

## Status

**Maris 2.1 is the compatibility baseline.** See the [release notes](.github/release-notes/v2.2.0.md) for upgrade instructions and verified scope.

**Released in Pastey 2.0.0 (October 2026):** pairing and authenticated reconnect; Bridges on the LAN and across the internet; Codex on another device with Accept, Full Access, Stop and Reconcile; workspace movement with Return and Apply; read-only views of another device's sessions.

**New in Maris 2.1** — Sources; Continue with… across agents and devices, with lineage; DeepSeek and Claude as native agents here and on a paired device; one handoff that moves a folder together with its Sources; first pairing across the internet; choosing the model and effort for a turn; resuming interrupted transfers; settings and notifications for the runs you start.

**Preview pending physical acceptance.** First pairing across the internet, cross-device Sources and Continue with…, remote DeepSeek and Claude, sending folders with Sources, Companion controls and push for these handoffs, and usage-limit reset reminders are still under test. The [release gate](docs/development.md#maris-21-release-gate) and [P1 hardware checklist](docs/development.md#p1-physical-acceptance) track separate requirements.

**Built but off in the product:** Bridges with more than two devices await physical acceptance.

**Companion is enabled on main.** On a real iPhone, pairing over a relayed link, Secure Enclave signing, Face ID approval and sandbox push delivery passed. TestFlight 0.1.0.2 received a production APNs notification. The simulator also showed Return and Apply with two test Hosts.

**Still pending on hardware** are end-to-end push through the default Cloud Run relay with TestFlight 0.1.0.3, Wi-Fi and cellular measurements, and a handoff through Return and Apply on two physical computers observed from the phone. See [Companion evidence](docs/development.md#companion-verification).

**Long-term vision, not implemented:** more native agents; agents choosing where work runs; headless Hosts; Linux as a supported platform; Personal Distributed Intelligence Infrastructure.

## Verification and known limitations

What was verified, and how, is recorded in [development](docs/development.md#automated-local-and-physical-evidence).

- **[Maris 2.2.0 installers](docs/development.md#maris-220-release-verification).** Verified all three published downloads and tested a clean install and upgrade from 2.1.0 on Apple Silicon. Windows installation remains unverified for 2.2.0.
- **Maris 2.2 desktop UI.** Two instances on one Mac verified DeepSeek ↔ Claude in shared and sent folders, including Stop and continuation in shared folders and Return and Apply for sent folders. Both CLIs used scripted offline responses.
- **Maris 2.1 on Windows 11.** EXE and MSI upgrades passed on isolated profiles. Two instances on one PC verified reconnect, transfer and Codex session continuity.
- **Mac ↔ Windows on a LAN.** Two physical devices running Maris 2.1 reconnected after a Mac app restart without pairing again. Share delivered text and a file in both directions with matching hashes.
- **Earlier packaged builds** on a Mac and a Windows PC verified a Bridge across separate networks, Codex on another device, identity and the secure session, Full Access including while Windows is locked, connection and agent recovery, workspace movement, Return and Apply.
- **Live desktop checks** on one Mac verified both directions of GPT ↔ DeepSeek through Continue with…, including on-demand reads and two recorded handoffs ([run evidence](artifacts/experiments/relay-live/README.md)).
- **Offline CLI checks** on one Mac used real Codex, DSH and Claude Code with scripted model responses. See the [desktop acceptance matrix](docs/development.md#desktop-acceptance-matrix).
- **Live CLI checks** on one Mac exercised handoffs in both directions with Codex and Claude Code ([results](docs/development.md#repeatable-continuity-comparison)).
- **Covered by deterministic tests, physical acceptance pending:** cross-device Sources and Continue with…, Claude Code on another device, sending a folder with its Sources, and first pairing across the internet. The checklists are in [development](docs/development.md#sources-validation-and-physical-acceptance) and the [release gate](docs/development.md#maris-21-release-gate).
- **Desktop acceptance pending:** relay-only Bridges, sleep and wake.

Known limitations:

- macOS (Apple Silicon) and Windows 11 x64 are the supported platforms. Linux is experimental and outside the supported release targets.
- A production Bridge connects two devices.
- Throughput across the internet is low in tests so far: about 0.4 MB/s over a phone hotspot, and about 1 MiB/s through n0's public relays.
- On desktop, sending a folder for DeepSeek or Claude needs a receiving build that advertises movement for that Agent. Each copy runs one turn. A second movement or Return that starts while one is still sending is refused, not queued.
- Workspace movement carries at most 1,024 regular files. Symlinks, special files, empty folders, executable modes, names that collide when case is ignored, and names that are not portable between macOS and Windows are refused before review.
- On Windows, a run notification needs a program you choose; there is no system notification.
- Maris has no background service. For unattended use on Windows, enable startup at sign-in.

The complete list is in the [CHANGELOG](CHANGELOG.md) and the [release scope review](docs/release-scope-review.md).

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

The name comes from the Maris Piper potato, and is Latin for "of the sea". The internal codename `pastey` remains in identifiers, data folders and protocol names, as an implementation detail ([why](docs/architecture.md#product-name-and-internal-codename)).

## Development

```bash
npm install
npm run tauri:dev
```

Build with `npm run build` or `npm run tauri:build`. Release builds, the validation stack, deterministic two-Host tests and the physical acceptance checklists are in [development](docs/development.md). See [CONTRIBUTING](CONTRIBUTING.md) and, for security issues, [SECURITY](SECURITY.md).

## License

Maris is licensed under Apache-2.0. Third-party code that Maris contains keeps its own license: see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
