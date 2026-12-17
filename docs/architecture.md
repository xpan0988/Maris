# Maris architecture

Maris is described at three levels:

| Level | Statement | Status |
| --- | --- | --- |
| Product | **Agent Continuity Infrastructure**: work continues across AI providers, agents, sessions, workspaces and devices. | Partly released (Pastey 2.0.0); mostly on main, planned for Maris 2.1 |
| Architecture | **A vendor-independent Agent Governance Plane**: native agents keep their own capabilities; Maris governs execution placement and authority, moves resources, owns the task lifecycle and recovery, and coordinates continuity. | Implemented for Codex and Claude Code |
| Vision | **Personal Distributed Intelligence Infrastructure**: a person's devices, compute and the intelligence different vendors provide, organised into one governable distributed environment. | Long-term direction; not implemented |

This document describes the architecture. Maris is not a remote-execution tool, a multi-agent collaboration framework, or a client for one AI vendor; running an agent on another Host is one way work continues. See [Agent Continuity](concepts/agent-continuity.md) for the product, and [Design direction](#design-direction-general-capability-agents) for the vision's architectural form.

Maris has a capability-neutral Native Agent path for Codex and Claude Code (on this Host, or for a paired Host in a folder it shares), Runs, Places and Sources over it. Bridge traffic can use the LAN, an overlay address or the optional internet carrier (direct P2P with relay fallback). Source code, validators and tests are authoritative. See [development](development.md#automated-local-and-physical-evidence) for physical acceptance and its limits.

## The governance plane

The architecture is read top-down in three planes. Each rests on the one below; the native agents sit beside them, called and never reimplemented.

```text
┌──────────────────────────────────────────────────────────────────┐
│ Continuity         Places · Runs · Sources · Continue with… ·    │  Layer 5 (Runs, Places, Sources)
│                    lineage · Handoff                             │
├──────────────────────────────────────────────────────────────────┤
│ Governance & state executor admission (Accept / Full Access) ·   │  Layer 5 admission and lifecycle,
│                    share switches · Source grants · execution    │  Layer 3 capacity
│                    profiles · task ownership · Stop · Reconcile ·│
│                    at-most-once · exact Return / Apply · Burn    │
├──────────────────────────────────────────────────────────────────┤
│ Device             pairing and identity · Bridges (LAN, overlay, │  Layers 4, 2 and 1
│ infrastructure     internet) · encrypted transfer · movement     │
└──────────────────────────────────────────────────────────────────┘
        ▲ invokes, never reimplements
  Native agents (Codex, Claude Code today): model, tools, reasoning,
  sandbox, their own approvals, their own session records
```

- **Continuity** makes prior work addressable and readable under the user's authority, wherever and by whichever agent it continues. Its current core design is pull-based: the next agent reads the earlier session through read-only tools and decides how much to read; Maris writes no summary, calls no model and relays no messages ([Runs, Places and Sources](layers/layer-5-agent.md#current-capability-matrix), [continuity redesign](research/continuity-redesign.md)). Pull-based continuity is the implementation, not the product definition.
- **Governance and state** decide where work runs and who may start it, keep one owner per task, and recover without rerunning anything ([invariants](#architecture-invariants)).
- **Device infrastructure** connects a person's own devices and moves resources only when capability and resource placement differ ([system and dependency direction](#system-and-dependency-direction)).

## Design principles

These principles held from Pastey to Maris and each is enforced in code ([invariants](#architecture-invariants)):

1. **The native capability owns HOW.** Maris never reimplements an agent, answers its approvals, interprets its input or output, or substitutes its own reasoning.
2. **Local authority.** The Host that runs work, and its user, decide whether it runs: by Accept each time, or by Full Access that user gave exactly one device. Reading another Host's sessions is a separate grant that nothing else implies.
3. **Communication and observation are not authority.** Bridge membership, an authenticated session, connectivity and capability observations never grant execution.
4. **Movement is explicit.** Resources cross Hosts only through a reviewed movement, and results return exactly, never overwriting a changed source.
5. **Nothing is claimed that was not observed.** An unknown outcome is never success, restart never reruns native work, and Burn cuts authority even when cleanup cannot be proven.
6. **Maris is not a third reasoner.** It provides access and facts; it does not summarise, brief, schedule or coordinate agents.
7. **Evidence bounds claims.** Product and documentation claims are limited to what tests and physical acceptance have shown ([development](development.md#automated-local-and-physical-evidence)).

## Design direction: general-capability Agents

The vision, Personal Distributed Intelligence Infrastructure, is expressed architecturally in terms of Hosts, capabilities and Agents. A Host is a device and execution locality; a capability is an ability that Host exposes; and an Agent is an intelligence or execution participant that makes or proposes task decisions over capabilities and resources. A general-capability Agent is not architecturally confined to one Host, tool, provider, model, capability family, or local execution environment. Hosts expose capabilities and resources, Agents reason over them, and Maris makes authorized decisions executable across devices. This is a design direction: Maris does not integrate arbitrary Agents or capabilities today, and observation never selects a Host or grants execution.

## Product name and internal codename

The product was renamed from Pastey to Maris without changing behavior. Only names a person sees changed: the app and installer names, the window and tray, screens and user-facing errors, the documentation, the text Agents read, and the client name Codex records. Internally the codename is still `pastey`. Protocol constants (ALPN, key-derivation and authentication labels, schema and media-type names, request headers, capability ids, the `Pastey Shared` location value), the bundle identifier `dev.localfirst.pastey`, data, log and temporary paths, browser storage keys, environment variables, command-line arguments, Tauri events, and the npm package, Cargo crate and executable names all keep it, so a Maris device keeps its data and stays compatible with devices running Pastey 2.0. Unify the names only in a major version that changes the protocol anyway, together with a data migration.

## Agent execution across Hosts

An Agent or product flow can identify the capability a task needs, select its owning Host, and place execution there. If the necessary resources are already on that Host, the capability works locally. If capability and resource placement differ, Maris can authorize explicit movement, execute on the selected Host, then handle result continuation or consequences. Factual capability observations inform selection but never grant it.

## System and dependency direction

| Layer | Responsibility |
| --- | --- |
| 1 — Secure transfer substrate | Encrypted byte movement when cross-Host placement requires it; framing, integrity, acknowledgement, and finalization. |
| 2 — Host and capability observation | Factual device, link, liveness, bounded capability observations, and the read-only Bridge NodeList projection. |
| 3 — Execution and transfer orchestration | Ordinary queues and shared Rust transfer-capacity admission; no Agent-level Host or capability reasoning. |
| 4 — Cross-device session and control fabric | Current-session Bridge membership, routes, encrypted control delivery, replay, reconnect, departure, and Burn boundaries; beneath them, the paths a session runs on (LAN, overlay, internet carrier). |
| 5 — Agent execution | Native capability invocation, executor admission, session access, workspace movement, result handling and recovery. |

Dependencies point downward. Layer 5 decides semantic eligibility before Layer 3 admits transfer capacity; Layer 4 supplies a current authenticated route; Layer 1 moves bytes when required. A lower layer never creates, approves, repairs, or advances a Plan. Layer 2 facts and Layer 4 delivery are observations, not authority. Transfer is supporting infrastructure for the difference between capability placement and resource placement.

## Native Host capabilities

A mature runtime is a Host capability. Codex and Claude Code use the Native
Agent lifecycle.
The boundary is deliberately small:

```text
The native capability owns HOW: its provider or runtime, native session,
interpretation of its own input, tools, reasoning, execution,
capability-specific safety, and native outcome.

Maris owns WHERE and authority: discovery, Host and session identity,
routing, executor admission, task ownership, lifecycle observation,
cancellation, Burn, reconciliation, cross-Host movement, and durable outer
facts.
```

Maris can detect/observe a native Agent, qualify only enough to use its native
interface, open or resume its Host-private session, send a task, observe its
bounded lifecycle/result, and cancel where that interface supports it. It does
not broker the Agent provider or authentication, translate native tools into
effects, control its tool or shell strategy, recreate its sandbox, inspect its
reasoning/process topology, or require ordinary Host-local tasks to pass through
Scratch, GST, or ManagedObject. It shows the model and reasoning effort an
Agent reports through its own interfaces. It keeps no model setting of its
own: a model or effort the user chooses for the next turn is passed through
the Agent's own interface for that turn and never stored
([Layer 5](layers/layer-5-agent.md#native-model-configuration)).

By default a selected Agent works directly in the explicitly selected original
workspace on its Host. A Host-private native session is associated with Host +
Agent + workspace so related tasks preserve the Agent's native context while an
unrelated workspace is never silently reused. Native session identifiers and
internal conversation mechanics are not Plan semantics.

Inside Maris the native lifecycle is capability-neutral. A capability plugs in
as an adapter registered under its capability ID; the adapter owns its input,
start, stop, and terminal output, while Core owns task identity, ownership,
admission, status, cancellation, reconciliation, restart recovery, Bridge
authority, and the durable envelope. Invocation input and output are opaque,
bounded capability-owned payloads: Core carries, persists, compares, and
digests them but never interprets them, and adapters receive no peer, session,
Bridge, or Review context.

Three different facts are kept apart. Bridge membership and the authenticated
current session prove who is talking. Capability availability proves this Host
can run the capability. Neither proves that a peer may make this Host run it:
that is native executor admission, which Core decides before any adapter sees
the input. It is separate from the managed Plan path's attempt-bound Host
admission. A local invocation is admitted at once; every remote invocation,
including a workspace that arrived through an approved movement, waits for a
one-shot, process-local Accept/Deny executor Review on the executing Host,
unless that Host's user gave the requesting device Full Access (below). Every task
also has one immutable owner—Local or the Bridge it was created on—so no other
principal can adopt, cancel, or detach it, and Burn selects exactly its
Bridge's tasks.

For an existing workspace already on the selected connected Host, the direct
remote path is an authenticated Room Control invocation with exact Host,
capability, opaque input (for Codex, its workspace and task), task
correlation, executor Review, bounded status propagation, replay rejection,
and cancellation. It reuses the Host's native session service without moving files:

```text
authenticated current Bridge session
  → capability observation (a fact, not permission)
  → native_agent.invoke over Room Control
  → executor Review on the executing Host
  → Accept → adapter prepare/start
```

Managed resources and Transfer are introduced only when a workspace or result
must cross a Host boundary. For a local workspace selected with a remote native
Agent, Maris creates one requester movement Review that says it will send the
workspace, ask the Agent Host to run the task, and return the result.
Requester movement approval covers that outbound Transfer, the request for the
remote task, the return Transfer, and unchanged-source apply; it is never
execution authority. The executing Host's executor Review still Accepts or
Denies the landed workspace before its capability starts:

```text
movement proposal → requester approval
  → workspace_prepare → encrypted Transfer → materialization
  → executor Review → Accept → adapter prepare/start
  → result → Return → source apply or conflict retention
```

The source
is captured as an exact `RegularFileSet` baseline at approval; package framing,
encrypted transport, and landing reuse the ordinary managed-object Transfer
seams. The Agent sees only the Host-private task workspace on its Host.

The return is scanned because it must cross Hosts. Maris revalidates the
approved source immediately before its bounded staged apply. If it changed,
Maris retains the exact returned workspace under Host-private conflict storage
and enters consequence recovery without overwriting the source. The native
task remains `Completed` if its execution completed; movement completion and
result apply remain separate facts. Cross-Host movement is rejected before
requester movement approval when the selected workspace cannot be represented
faithfully (including symlink/reparse or special entries, empty directories,
executable modes, invalid portable selectors, or bounded-manifest violations).
Failed, cancelled, interrupted, lost, malformed, mismatched, or otherwise
ambiguous Agent outcomes never establish Agent completion; an uncertain Return
or apply never establishes movement completion.

Codex terminal success is intentionally narrow: the exact native
`turn/completed` notification must name the requested thread and turn, carry
`status: completed`, and have no error. `failed`, `interrupted`, cancellation,
and any malformed or mismatched terminal notification stay non-DONE.

## Architecture invariants

- Bridge membership and an authenticated current session are communication
  authority, never execution authority.
- A capability observation, including availability and protocol
  compatibility, is never invocation permission.
- Remote native capability execution requires native executor admission: a
  local invocation is admitted at once; a remote one waits for the executing
  Host's executor Review, or is admitted at once under the Full Access that
  Host's own user gave exactly the requesting device, proven in that session.
- Full Access is directional, durable until revoked, and created only by a
  local command of the controlled Host's user after informed consent. It
  replaces each Accept and nothing else: it never answers a native
  capability's own approvals, runs a capability local to its Host, admits a
  managed Plan, or raises the Maris process's own rights, which everything
  it starts inherits. Revoking it refuses new requests at once, closes the
  terminals it opened and asks the tasks it admitted to stop, without
  claiming a stop it cannot confirm.
- An adapter prepares or starts an invocation only after Core has admitted it.
- Requester movement approval and executor execution approval are distinct;
  neither substitutes for the other.
- Every native task has one immutable owner, Local or the Bridge it was
  created on. Remote cancellation is bound to that owner, and Burn revokes
  exactly the authority its Bridge owns.
- Core does not interpret native capability input or output.
- The native capability owns HOW. A robot, VLA, or vendor device runtime is
  treated the same way: Maris owns discovery, authority, routing, and
  lifecycle, while the native or vendor runtime owns control loops, motion,
  device safety, and HOW.
- An unknown outcome is never promoted to success, and restart never reruns
  native work.
- Connectivity is not authority. The internet carrier, its relays and its
  address lookup only move a Bridge session's encrypted bytes to a carrier
  key pinned through that session; a path change or carrier loss is a
  transport event that never admits, resends or reruns anything
  ([Connectivity](layers/layer-4-connectivity.md)).

## Host and capability observations

Layer 2's `BridgeNodeListProjectionV1` displays durable Host membership once per `HostRef` and only matching current-session capability/link observations. It is environment fact display, not a route resolver or source of readiness/authorization: all execution paths still revalidate through the existing Layer 4 Host resolver and Core-owned admission/completion chain.

A current-session Room Control capability query may ask an exact remote Host for a bounded, deduplicated list from the global fixed-probe request vocabulary: `runtime.python`, `runtime.node`, `runtime.git`, `runtime.rust_cargo`, `runtime.docker`, `runtime.ffmpeg`, `runtime.cuda`, `runtime.powershell`, `runtime.zsh`, and `runtime.bash`. The requester platform does not narrow that vocabulary. The receiving Host validates each ID and alone maps it to a platform-local fixed probe. A successful fixed probe is `Available`; a failed fixed probe is `Unavailable` (`system_probe_unavailable`); a globally recognized request with no local fixed implementation is `Unsupported` (`system_probe_unsupported`); and no current observation remains unknown. A caller cannot send an executable path, command, arguments, shell text, or installation instruction. These are current-session NodeList facts only; they do not select a Host, repair topology, bind a process, or grant execution authority.

The low-friction Capability Acquisition confirmation foundation is also implemented, but generic capability acquisition/install behavior is not. An acquisition request binds one generic bounded semantic ID to an exact durable `HostRef` and renderer-safe display facts; valid intents include `runtime.java`, `tool.cmake`, `sdk.android`, and `model.whisper` even though they are outside the fixed-probe request vocabulary. The confirmation result is only `Confirmed` or `Cancelled`. It creates no installer behavior, probe, process binding, execution authority, Plan/topology mutation, Host selection, or Developer Mode change. Any future Host-side acquisition flow must reuse the existing Host probe → capability projection → NodeList/Settings refresh path; confirmation itself changes none of those facts.

## HostRuntime and the multi-Host model

`HostRuntime` is the UI-independent Host service owner. It owns Host identity, current session resolution, managed-object bindings, Plan stores, admission, native-v2 coordination, lifecycle revocation, and Developer Terminal state. Tauri is the desktop invoke/event/task adapter; extracting `HostRuntime` did not create a Headless Host. Layer 4 alone resolves a durable remote `HostRef` to exactly one live current Bridge session: it filters historical lifecycle rows, proves the exact transport key, validates current Room Control/server state, and returns an opaque session carrying the resulting `HostSessionBinding`. Orchestration and acceptance harnesses do not inspect Bridge persistence or probe routes themselves.

`HostRef` is Maris's durable logical Host identity, and `PlanParticipantRef` names a role within one immutable Plan. Local execution freshness is a `LocalRuntimeRef` bound only to the current durable Host and process generation; it has no peer, route, session, or session-pair fields. `HostSessionBinding` is reserved for a remote Host's exact current Layer 4 Bridge/session route. These identities are not interchangeable:

- a participant must resolve to the authored `HostRef`;
- admission and later results must carry the same immutable Plan/revision/approval/attempt and the appropriate current freshness proof;
- a reconnect or replacement remote session invalidates its `HostSessionBinding`, while a local runtime restart invalidates its `LocalRuntimeRef`;
- temporary disconnect retains Bridge membership but revokes active managed authority;
- explicit departure removes only the authenticated departing peer; Burn performs local destructive cleanup and revocation.

For remote execution, the full directional binding and its `binding_ref` remain Host-private authority. Cross-side lifecycle messages correlate the two remote views through a symmetric `session_pair_ref` derived from the exact Bridge and sorted Host/session endpoints. That correlation excludes routes, is non-authoritative, and is accepted only after the receiving Host revalidates its own complete current binding. Local execution fabricates neither value.

## Developer Mode

Developer Mode is a human-controlled Host capability above Layer 4.

The product embeds Developer Mode as an alternate central workspace inside the selected Bridge; it is not a standalone route. This visual placement preserves the current Bridge/sidebar/device context but does not merge authority domains. The target Host can observe an authenticated pending admission before entering Developer Mode, while Accept or Deny still requires an explicit Host-local interaction and the existing receiver-side Developer Mode UI authority.

```text
human controller enters Developer Mode
  → chooses one current Bridge Host
  → remote human explicitly accepts (or the Host's Full Access for that device admits it)
  → Host creates and consumes one process-local DeveloperTerminalGrant
  → typed encrypted terminal frames use the exact current session
  → Host-owned PTY/ConPTY shell
```

The grant is bound to the controller and target Developer Host identities, exact terminal/session binding, Bridge, terminal session, expiry, and one PTY start. A route is necessary but insufficient. The requester cannot choose executable, argv, cwd, environment, or privilege escalation. Unix uses a Host-selected allowed shell in a real PTY; Windows uses PowerShell through ConPTY.

When the target Host's user gave the controlling device **Full Access** ([Layer 5](layers/layer-5-agent.md#full-access)) and that device proved its identity in exactly the session the request arrived on, the target admits the pending request itself, without a Host-local interaction, and creates the same one-use `DeveloperTerminalGrant` (checked again just before the PTY starts; any failure leaves the request pending for Accept). Everything else is unchanged: the grant's binding, 30-minute lifetime, one PTY start, revocation events, and the Host-selected shell. The target's Bridge view shows such a terminal with **Close terminal**, and revoking Full Access closes it; the controller is told `host_closed`. The shell has exactly the Maris process's rights: Full Access never raises them, but if Maris itself runs as administrator, so does the shell, and the consent dialog says so first.

Terminal messages use the authenticated encrypted Room Control transport but a distinct `developer_terminal` protocol branch. They do not enter ordinary Bridge item history. Wrong, stale, replayed, out-of-order, oversized, or late frames fail closed. Current bounds and protocol names live in [reference](reference.md).

Close/exit, disconnect, explicit departure, session replacement, Burn, shutdown, and restart revoke the process-local UI session, grant, binding, and PTY. Reconnect requires new admission: a human Accept, or the Host's Full Access for that device. A terminal grant cannot authorize a file plan or a native run.

## Platform availability

| Capability | macOS | Linux | Windows |
| --- | --- | --- | --- |
| Search/Transfer safe identity and encrypted transfer | Implemented | Implemented where the desktop product is supported | Implemented; cross-compiled checks do not replace native proof |
| Claude Code Conversation (local, or from a Bridge peer in a shared folder) | 2.1.317 or later, under a lifeline | Unix lifeline implemented; outside the supported release scope | 2.1.319 or later, in a Job Object |
| Claude Code session continuation | `claude --bg --resume`; contained headless `-p --resume` when a model or effort is chosen | As macOS; outside the supported release scope | Contained headless `-p --resume` only (`--bg` not measured there); signed-in Windows run of this path not yet recorded |
| Developer Terminal | Native PTY | Native PTY path | ConPTY/PowerShell |

## Current product boundary

The primary product path is Native mature Agents. Codex supports local execution, authenticated direct invocation in an existing workspace on the other Host, and reviewed workspace movement when the workspace must cross Hosts. The executing Host admits a remote run through its own Accept or an active Full Access grant. [Claude Code conversations](layers/layer-5-agent.md#claude-code-conversations) use the same task lifecycle, locally or for a paired device in a folder the executing Host shares, under the same Accept or Full Access; a folder sent from another device runs Codex, not Claude Code. The movement path uses encrypted outbound and return Transfer, captures and revalidates the source baseline, preserves a returned result for durable conflict recovery instead of overwriting a changed source, and treats cancellation, stale or replaced sessions, malformed messages, and ambiguous outcomes as non-completion.

The associated product presentation exposes native-Agent capability state, task lifecycle, remote invocation, requester movement review and approval, the executing Host's Agent-request Accept/Deny banner, Full Access (given and revoked only on the controlled Host, after a consent dialog), bounded movement status, and Bridge-scoped reopening of unresolved durable work with Reconcile, Stop, conflict, and result-Return repair actions. Receipt-ambiguous outbound movement retains source ownership and never triggers automatic workspace resend or Agent rerun.

## Native Agent reliability

Transient session loss invalidates Bridge transport authority but preserves Host-local Codex sessions and live observers; a still-observed turn continues locally. An unproved native turn remains reconciliation-required and source-owning. A completed native turn remains `Completed` through result capture, Return, conflict-retention, apply, or abandonment failures; only its consequence state changes. An exact durable snapshot may retry Return without another Agent turn. The apply journal claims completion only for a proven original or exact-result workspace and leaves unexpected state untouched. Burn removes Bridge authority even when safe filesystem repair is unprovable; uncertain trees may remain as orphan residue without blocking startup. Physical acceptance covers Native Workspace Movement, Return and Apply, and Full Access while Windows is locked. The [validation evidence](development.md#automated-local-and-physical-evidence) lists the boundaries of those results.

See [Layer 5](layers/layer-5-agent.md) for native Agent and file contracts, [development](development.md) for runnable validation, and [reference](reference.md) for concrete identifiers and bounds.
