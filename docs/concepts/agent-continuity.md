# Agent Continuity

Maris is described at three levels. Each says what it is, and none of them is the same as the code that currently implements it.

| Level | Statement | Status |
|---|---|---|
| **Product** | **Agent Continuity Infrastructure.** Work continues across AI providers, agents, sessions, workspaces and devices. | Partly released; mostly on main (below) |
| **Architecture** | **A vendor-independent Agent Governance Plane.** Native agents keep their own capabilities; Maris governs where work runs and who may start it, moves resources, owns the task lifecycle and recovery, and coordinates continuity. | Implemented for two native agents |
| **Vision** | **Personal Distributed Intelligence Infrastructure.** The devices and compute a person owns, and the intelligence different vendors provide, organised into one governable distributed environment. | Long-term direction; not implemented |

Maris is not a remote-execution tool, a multi-agent collaboration framework, or a client for one AI vendor. Running an agent on another device, letting one agent read another's work, and the phone Companion are capabilities built on continuity, not definitions of it.

## The problem

Work a native agent does is locked to the session, provider, device and folder where it happened ([continuity redesign §1](../research/continuity-redesign.md#1-the-problem-this-area-should-solve)):

- **provider:** a usage limit, a model better suited to the next step, cost;
- **session:** context exhaustion, a stale or compacted history, a session another client holds;
- **device and workspace:** where the hardware, files, credentials or the user are;
- **time:** the user comes back tomorrow, or on another device.

When work has to cross one of these boundaries, the user becomes the channel: they copy, paste and re-explain, and context is lost or distorted on the way. The same lock applies when the user wants a second, independent attempt, or a check of what an agent did.

## What continuity means in Maris

Continuity is **making prior work addressable and readable, under the user's authority, wherever and by whichever agent the work continues**, and leaving every decision about how much of it to use to that agent.

Three concepts carry it ([reference](../reference.md#runs-and-sources-facts)):

- A **Place** is a folder where an agent runs: on this device, or one another device shares.
- A **Run** is a turn the user starts there, in the agent's own native session.
- A **Source** is an earlier session the user attached to a conversation so its agent may read it.

Two user-facing actions build on them: **Continue with…** (continue a session with any authorised agent, in any authorised Place, recording lineage) and **Attach a session…** (add a Source to a conversation). See the [guide](../guides/continue-with.md).

## Pull-based continuity: the current core design

Maris gives the next agent a short pointer and authorised, read-only tools over the earlier session. The agent pulls what it needs. Maris does not:

- compile, compress or summarise a handoff;
- call a model of its own (that would make Maris a third reasoner);
- relay messages between agents, schedule their turns or coordinate them;
- convert one agent's record into another's format.

### Why pull-based

The decision was made on evidence from Maris's own experiments, recorded in [collaboration advantage](../research/collaboration-advantage.md) and [continuity redesign §2](../research/continuity-redesign.md#2-what-the-evidence-says):

- Where value was measured, it came from **independence and access**: independent attempts combined by a rule, a reviewer that commits to its own result first, a receiver reading the source directly. It did not come from conversation between agents.
- The costs measured were costs of the **channel**: protocol framing took 10–14% of every model call's input, delivery through Maris messages was slower than reading the source directly, and block protocols depended on agent compliance.
- Sequential review anchored: 5 of 28 defects were inherited when a reviewer saw the earlier result first, and 0 of 28 when it committed first.

These findings are bounded: small samples, one-shot interactions, and multi-round exchange untested in either direction. That is why the design leaves the decision of what to read to the receiving agent instead of fixing a handoff format.

### Design, not definition

Pull-based continuity is how Maris implements continuity today. It is not the product: if evidence later favours another mechanism for some case, the product stays Agent Continuity and the mechanism changes. The same applies to Codex, DSH and Claude Code: they are the native agents supported today, behind a capability-neutral adapter boundary.

## What the governance plane adds

Continuity across providers and devices is only useful if it is trustworthy. The governance plane makes it so ([architecture](../architecture.md), [security model](../security-model.md)):

- **Native capabilities are preserved.** The agent owns its model, tools, reasoning, sandbox, approvals and session record. Maris never answers an agent's approval.
- **Local authority.** The device that runs work decides, by Accept or by the Full Access its user gave. Reading sessions is a separate permission that nothing else implies.
- **Explicit resource movement.** A workspace crosses devices only through a reviewed movement, and its result returns exactly, never overwriting a folder that changed.
- **Lifecycle and recovery.** Every task has one owner. Uncertain outcomes are never reported as success, and nothing reruns by itself.

## Where it stands

| | Status |
|---|---|
| Codex on another device, workspace movement, read-only views of another device's sessions | Released (Pastey 2.0.0) |
| Sources, Continue with… across agents and devices, lineage, DeepSeek and Claude as native agents, one handoff that moves a folder with its Sources | On main: deterministic tests pass; [physical acceptance](../development.md#sources-validation-and-physical-acceptance) pending; planned for Maris 2.1 |
| Bridges with more than two devices | Built, off in the product |
| Host grants and the iOS Companion | Enabled on main · [iPhone and TestFlight checks](../development.md#companion-verification) |
| More native agents; agents choosing where work runs; headless Hosts; Personal Distributed Intelligence Infrastructure | Long-term vision |

## History

Continuity is where Maris arrived, not where it started. Pastey (May 2026) moved encrypted text and files between a person's own devices. Pastey 2.0 (October 2026) ran a native agent on another of those devices under that device's authority. Between them, Maris built agent-to-agent Collaboration, measured it, and retired it before release (December 2026) in favour of Runs, Places and Sources. The principles held throughout: your own devices, explicit authority given where the work runs, no hidden movement, and no outcome claimed that was not observed. See the [README](../../README.md#from-pastey-to-maris) and the [CHANGELOG](../../CHANGELOG.md).
