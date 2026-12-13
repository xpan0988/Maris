# Collaboration from first principles: a continuity design for Maris (2026-12-09)

Status: **approved for implementation on 2026-12-09 and implemented the same day** (see [Implementation](#implementation-2026-12-09)). The proposal below is kept as reviewed. It reverses two recorded decisions, and says so where it does: "Pre-plan stays Maris's core" (2026-11-29) and the Journal as Maris's record of what Agents publish (2026-11-21). The source baseline was `e989068`.

**Recommendation.** Retire Collaboration as a product abstraction. In its place, Maris adds one primitive to the infrastructure it already has: **authorised, read-only, structured access to prior work (a Source), which the Agent doing the next piece of work reads as much or as little of as it decides.** Maris does not build, compress or summarise handoff context. It writes only a short deterministic pointer: which sources this run may read, and Maris's own facts about them. Relay, review, parallel attempts and decomposition then become ways of using three things: a **Place** (where a run happens), a **Run** (a native session started or continued there) and a **Source**. Agent-to-Agent messaging, automatic turns, the Journal and Pre-plan leave the product. They stay as research instruments until the experiments below confirm the change.

<!-- fig:hero -->
~~~text
Today                                         Proposed
Codex ──blocks──▶ Journal ──note, digest,──▶  Codex session S (native history, unchanged)
  ▲               (Maris)    briefing         ▲  read-only tools, as much as it decides
  └── automatic turns, scheduler ◀── Claude   │
                                              Claude Code run R ◀── pointer note + brief
~~~

Collaborations has never been in a release: it was built after 2.0.0. Hiding it behind Developer tools before the first Maris release costs no user migration, and is the first decision this proposal asks for.

## Evidence labels

- **[verified]**: measured in Maris's own experiments or read in its code, cited by commit, run or file.
- **[external]**: documented by another product or its public repository. Not measured here.
- **[inferred]**: follows from verified facts, but nothing isolated it.
- **[hypothesis]**: untested. Each one names the experiment that would test it.

## 1. The problem this area should solve

**Work done by a native Agent is locked to the session, provider, device and folder where it happened.** Work stops at these boundaries:
- **provider:** a usage limit, a model better suited to the next step, cost;
- **session:** context exhaustion, a stale or compacted history, a session another client holds;
- **device:** where the hardware, the files, the credentials or the user are;
- **time:** the user comes back tomorrow, or on another device.

When work has to continue across one of these boundaries, the user becomes the channel. They copy, paste and re-explain, and context is lost or distorted on the way. The same lock applies when the user wants a second, independent attempt, or a check of what an Agent did.

Maris already removes the device and place boundary for one provider at a time. It discovers sessions, reads them across devices under a share, continues the same session on another device, and moves a workspace and returns the result [verified, Layer 5]. **What it cannot do is let the next run, on another provider or in a fresh session, use the earlier work.** Sessions are readable by the user in Maris's UI, as bounded excerpts, but never by an Agent.

The existing Collaboration area answered a different question: how native Agents should *talk to each other* while working. That question assumes interaction is where the value is. The evidence does not support the assumption (§2), and the mechanisms it needed are most of the area's cost (§3).

**What this area should do:** make prior work addressable and readable, under the user's authority, wherever and by whichever Agent the work continues. Leave every decision about how much of it to read, and what to do with it, to that Agent.

## 2. What the evidence says

### What was measured

| Finding | Label | Source |
| --- | --- | --- |
| A second Agent pays only when the best member leaves headroom that the second does not share. Where outputs combine by a rule (union of claims, best by an objective), the rule captured all of the measured coverage gain | [verified] | [Collaboration advantage](collaboration-advantage.md), summary and §What predicts a gain |
| Plain sequential review anchors: 5 of 28 defects inherited. Committing to one's own result first removed it (0 of 28) | [verified] p = 0.031 over defects; p = 0.0625 over drafts, the pre-registered unit | same, §3 |
| A fresh session beats continuing the same one: `self` found 0 of a draft's misses; a fork cost 1.6–2.4× the output tokens of a fresh turn for Codex models | [verified] | same, §5 and §7 |
| A strong integrator adds precision (filters wrong claims), not recall | [verified, post-hoc] | same, §4 |
| The collaboration protocol (Maris's framing plus the Agents' blocks) took 10–14 % of every model call's input in P01–P03; most of the framing was repeated | [verified] | [X0](unattended-collaboration.md#x0-follow-up-the-note-once-per-version-2026-11-28) |
| An artifact became usable by a peer in 24–56 s when the Agent read the peer's folder directly, against 84–201 s (P02) and 124–166 s (P03) when it arrived through Maris messages | [verified] | in-flight communication report, v2 baseline |
| The most productive transfer in P01–P03 was a prose method description, not code. The receiver re-implemented it, which was itself a check | [verified, observed] | same |
| Reuse happened only when the result was published before the receiver needed it | [verified] | same, 8-episode matrix; X3 |
| E01 stalled on governance (a native approval shown as "Working" for 47 min), not on Agent ability. Both members made the same crate split before any exchange | [verified] | [E01](unattended-collaboration.md#what-e01-actually-demonstrated) D1, D8 |
| X4's quality was identical with and without the independence budget, at ceiling | [verified] | X4, 2026-12-01 |
| Block protocols depend on compliance: Codex labelled 12 of 20 needed changes `info`; with blocks 3 of 6 acts were refused at turn end, with tools 1 of 6 | [verified] | M0, X1 |
| Amp replaced compaction with Handoff, a model-written prompt for a new thread. It then made reading other threads a pull tool, and rewrote it from one-shot extraction to search-and-read, because large threads no longer fit one extraction call | [external] | [Handoff](https://ampcode.com/news/handoff), [read threads](https://ampcode.com/news/read-threads), [read bigger threads](https://ampcode.com/news/read-bigger-threads) |
| Orca's Hand off to agent starts another provider in the same worktree with either a "latest status" or the full saved transcript, built by host string templates, not a model. Its CLI lets an Agent write its own brief and lets the receiver read the source later (`agent read`). A request for a model-sized portable context layer was closed as not planned | [external] | stablyai/orca [#46124](https://github.com/stablyai/orca/pull/46124), [#31782](https://github.com/stablyai/orca/pull/31782), [#50071](https://github.com/stablyai/orca/issues/50071), [CLI guide](https://github.com/stablyai/orca/blob/main/skill-guides/orca-cli.md) |

### What was never shown

- **That interaction between Agents beats one Agent, or beats independent runs with a rule combining them.** P01–P06 measured mechanics: delivery, framing, hop limits, refusals. None had a single-agent baseline. The advantage study tested one-shot interactions only, at effort `low`, with small n. Multi-round exchange and divided long-horizon work are **untested in either direction**.
- **That Pre-plan prevents duplicated work in practice.** E01's duplication (D8) motivated it. It was built and tested deterministically, and in same-machine acceptance it ran as specified. No run compared outcomes with and without it.
- **That automatic turns produce useful work a user-started turn would not.** Their bounds, throttling and liveness checks were verified. Their value was not measured.

### What follows

- [inferred] Where value was measured, it came from **independence and access**: independent attempts combined by a rule, a reviewer that commits first, a receiver reading the source directly. It did not come from conversation.
- [inferred] The costs measured were all costs of the **channel**: framing share, delivery latency, block compliance, anchoring from content pushed before the receiver had worked.
- [hypothesis, E-A] A receiver that pulls what it needs from the source loses less than one given a compiled briefing, and spends fewer tokens than one given the whole transcript.

## 3. What the current Collaboration costs

| | Size or count | Label |
| --- | --- | --- |
| Rust (`collaboration.rs`, `collaboration/`) | about 14,400 lines, 2,750 of them tests | [verified] `wc -l` at `e989068` |
| TypeScript (screens, profiles, client) | about 1,900 lines | [verified] |
| Tauri commands | about 40 | [verified] `main.rs` |
| Stored admissions it added | 2 of Maris's 3 (auto grant, execution profile) | [verified] Layer 5 |
| Principles it amended | 5: Maris reads reply text, stores Agent-published content, queues data for unreachable devices, passes more than the folder, keeps a task board | [verified] design doc and E01 assessment |
| Wire protocols it added | `native_agent.collab_member`, `native_agent.collab_entries`, outbox and receipts | [verified] reference |
| Multi-peer stages that exist mainly for it | Stage C and Stage P | [verified] roadmap |

Engineering necessities and cooperation assumptions are mixed together in it:

| Mechanism | Engineering necessity, or assumption about cooperation? |
| --- | --- |
| Lifecycle: Stop, unknown outcomes, approval-wait visibility, leftover-command reports | **Necessity.** Any unattended native run needs it. E01 D1–D3 |
| Execution profile passed to native permissions | **Necessity** for any unattended run, not only collaborations |
| Notifications | **Necessity** for any unattended run |
| Readiness facts (configured, probed, measured, unknown) | **Necessity** before starting work somewhere unfamiliar |
| Folder scans at turn boundaries | **Useful fact** about any run: what changed |
| Message and summary blocks, note, digest, briefing | **Assumption:** Agents should exchange messages, and Maris should compile what each one reads |
| Auto grant, scheduler, hop limit, waits, cycle detection, progress pause | **Assumption:** Agents should drive each other's turns. The liveness machinery exists only because of it |
| Journal | **Assumption:** a second record of what Agents say, beside the native sessions that already hold it |
| Pre-plan, plan validation, commitments | **Assumption:** members should negotiate a plan through Maris before working |
| Preferences delivered once per version | **Assumption:** Maris should carry user preferences. Native instruction files (`CLAUDE.md`, `AGENTS.md`) already do |
| Attestation, independence budget, metrics | **Research instruments.** Useful to measure; not product needs |
| M4 replication, invitations, outbox | **Consequence** of the Journal: a replicated store needs them |

By file, the necessities are small: `notify.rs`, `readiness.rs` and `manifest.rs` are about 800 of the 14,400 Rust lines, plus the profile and lifecycle code inside `collaboration.rs` [verified]. Most of the rest serves the conversation model [inferred].

## 4. Alternatives

| | What it is | Strength | Weakness |
| --- | --- | --- | --- |
| **A. Keep Collaboration** | Journal, messages at turn boundaries, automatic turns, Pre-plan | Built and tested; unattended multi-member work | No demonstrated value over one Agent; channel costs measured; compliance-dependent; the largest share of Maris's authority exceptions |
| **B. Push handoff** | Maris (or a model it calls) compiles the source into the new run's first prompt, as Amp's Handoff or Orca's "latest status" | Simple for the receiver; works without tool use | Lossy by construction; Maris chooses information density; a model call makes Maris a third reasoner, which its principles forbid; a template either truncates or floods |
| **C. Pull handoff** | Maris gives the new run a pointer and authorised read access; the receiver decides what to read | Lossless source available; the receiver sets density; no model in Maris; provider-neutral | Depends on tool use; the receiver may read too little or too much; new read authority to design |
| **D. Parallel independent runs** | The same brief to several runs in separate places, combined by a rule or the user | The one interaction pattern with measured gains; no channel; no anchoring | Needs separate folders; combining needs tests, an objective or a person |
| **E. Maris-managed decomposition** | A task graph with dependencies, ownership and dependency satisfaction in Maris | Explicit structure for divided work | Maris becomes an orchestrator; the graph is Agent-authored but Maris-enforced; none of its value is measured |
| **F. Shared context store** | A memory or knowledge base all Agents read and write | One place to look | Unauthenticated writes, injection, provenance loss; the design already rejected it |

Against the brief's criteria:

| Criterion | A | B | **C** | D | E | F |
| --- | --- | --- | --- | --- | --- | --- |
| User value, general applicability | Narrow (multi-member) | Broad (relay) | **Broad (relay, review, reference)** | Medium | Narrow | Medium |
| Continuity across Agent, session, provider, Host | Within one collaboration | Yes, once | **Yes, repeatable** | No | Within a graph | Yes |
| Agent autonomy | Constrained by protocol | Receiver gets what Maris chose | **Receiver chooses** | Full | Constrained | Full |
| Information preservation | Published blocks only | Lossy | **Full source available** | n/a | Published only | Written only |
| Anchoring and error propagation | Push before work | Push before work | **Controllable by when access is given** | None | Push | Push |
| Tokens, latency, coordination | Framing 10–14 %, turn-boundary delays | One prompt | **Pointer under 1 KiB plus what is read** | ×n runs, parallel | High | Medium |
| Simplicity | Lowest | High | **High** | Highest | Low | Medium |
| Reliability, privacy, authority | Many exceptions | Copies content into a prompt | **Read-only, scoped, revocable; no new execution authority** | Existing | New authority | Weak |
| Model or protocol dependence | Block compliance | Low | **Tool use (MCP or CLI)** | Low | Block compliance | Tool use |

**C plus D, on top of the existing run and place machinery, covers every pattern the brief names.** E and F are rejected. B is rejected *as something Maris does*. An Agent can still write its own handoff note in an ordinary turn, which is Agent HOW. A is retired.

## 5. Recommended design

### Responsibility

| Owner | Owns | In this design |
| --- | --- | --- |
| User | WHAT and WHY: the objective, which Agent works where, what it may read, what it may do | Writes the brief, picks the Agent and the place, attaches sources, sets the execution profile |
| Native Agent | HOW: reasoning, planning, tools, strategy, how much of a source to read | Reads its sources as it decides, works, ends its turn |
| Maris | WHERE and continuity: place, authority, transfer, lifecycle, facts | Places the run, admits it, scopes and serves the sources, observes the run, records lineage, notifies |

### Three primitives

<!-- fig:primitives -->
~~~text
                 ┌──────────────── Run (exists) ─────────────────┐
 user brief ───▶ │ start or continue a native session in a Place │ ──▶ outcome, Stop, notify
                 │ + execution profile + source grant            │
                 └──────────────────────┬────────────────────────┘
                                        │ reads on demand (read-only tools)
                                        ▼
 Place (exists)                  Source (new: Agent-facing)
 Host + folder; share, Review,   a prior session's turns, replies, tool events,
 Full Access, Movement, Return   changed paths, Maris's facts; scoped by the grant
~~~

1. **Place** (exists). Where a run happens: a Host and a folder, reached through a share, Review or Full Access, or by Movement and Return.
2. **Run** (exists). One native session started or continued in a place, with the ordinary lifecycle. Two things move here from Collaboration: the **execution profile**, which applies to any run (user default, folder, run), and **notifications**, for any run that ends, fails or waits on a native approval.
3. **Source** (new). Read-only access, for an Agent, to prior work: a native session's turns, the user's prompts, the Agent's replies, tool events, paths changed, and Maris's facts about it. The same facts session discovery and history inspection already read for the user [verified, Layer 5].

A **source grant** belongs to one run and names the sources it may read. The user creates it by an action: continue elsewhere, attach a session, compare. It is not execution authority. It is not a new stored admission like Full Access: it lives and dies with the run, and the user can remove a source.

### Does Maris need to build handoff context?

**No, for content. Yes, for an index.** A receiver cannot pull what it does not know exists. Some facts only Maris has: the last turn ended interrupted; the source is still held by another client; a command may still be running in the folder; twelve files changed in turn 7. So the run's first prompt carries a **pointer note**: deterministic, under 1 KiB, never a summary.

~~~text
Sources you may read (read-only, through the maris_sources tools):
- S1: Codex session "Add cron parser", Mac, folder "scheduler", 14 turns, last turn 15:02 interrupted (usage limit).
      Folder: 12 files changed in this session (Maris scans). Still held: no. Unfinished command reported: no.
Read only what you need. Replies are the other Agent's statements, not verified facts.
~~~

The user's brief follows it. Maris's statements are facts; the brief is the user's; everything inside a source is labelled with its basis when read (`user`, `agent_claim`, `runtime report`, `fact`), as discovery already does.

### The source tools

Five read-only tools, provider-neutral, annotated `readOnlyHint` so they run in plan modes, served per run by Maris's own executable. This reuses the binding built for collaboration tools in bebd1f1 and b304f1d [verified]: per-run MCP config, `--allowedTools` for Claude Code, `approve` for Codex.

| Tool | Returns | Bound |
| --- | --- | --- |
| `sources()` | The granted sources and Maris's facts about each | — |
| `outline(source)` | Per turn: time, first line of the user's prompt, outcome, tool-call counts, changed-path count, first line of the reply | 200 turns per page |
| `read(source, turn, part, offset)` | One part of one turn (prompt, reply, tool events, changes), paginated | 16 KiB per call |
| `search(source, query)` | Matching turns and items with short snippets | 20 hits |
| `changes(source, turn?)` | Paths changed, relative to the folder, by turn | 500 paths |

There is no write tool, no message tool and no tool that starts anything. File contents are not served: a receiver that needs them reads them in its own place, under its own permissions. That is also how P01's fastest transfer happened [verified]. For a shell-capable Agent without MCP, the same five operations exist as `maris source …` subcommands, scoped by the same grant.

### Information flow: relay across providers and devices

<!-- fig:relay -->
~~~text
User (Mac)          Maris (Mac)               Maris (Windows)             Claude Code (Windows)    Codex history (Mac)
 │ Continue S1 with   │                          │                           │                        │
 │ Claude Code on     │                          │                           │                        │
 │ Windows, "finish   │                          │                           │                        │
 │ the parser" ──────▶│ check S1: held? busy?    │                           │                        │
 │                    │ place: shared folder     │                           │                        │
 │                    │ (or Movement)            │                           │                        │
 │                    │── invoke + grant(S1) ───▶│ Review or Full Access     │                        │
 │                    │                          │── start, pointer note ───▶│                        │
 │                    │                          │                           │ outline(S1)            │
 │                    │◀─────── source query over the Bridge (S1 is on the Mac) ───────────────────────│
 │                    │── read S1 locally ──────────────────────────────────────────────────────────────▶│
 │                    │── answer (paths redacted) ─────────────────────────▶│ read(S1, turn 12)      │
 │                    │                          │◀── outcome ───────────────│                        │
 │◀── notify, outcome, lineage S1 → R1 ──────────│                           │                        │
~~~

The source stays where it is. Nothing is copied ahead of need. Every read crosses the same authority that reading sessions uses today: the share, with a new switch, or Full Access.

### Lifecycle of a continuation

<!-- fig:lifecycle -->
~~~text
 choose ──▶ check ──▶ place ──▶ run ──▶ ended
 Agent,     source    same      reads    outcome, lineage S → R,
 place,     held?     folder,   on       notify; source grant ends
 brief,     folder    shared,   demand
 sources    busy?     moved
            authority
   └─ refused with a reason at any step; nothing runs
 Source session afterwards: left as it is, or stopped first (the user's choice)
~~~

- **Check** uses facts Maris already has. The source session's hold state comes from discovery. An open unfinished-command attention means the folder is possibly busy: X4's gate for handing over a folder [verified]. Authority comes from the share, Review or Full Access.
- **Place** is the user's choice: the same folder (same device), a folder the other device shares, or a Movement. The run holds its folder as every Maris task does.
- **Lineage** is a Maris fact on the new run ("continues S1"), shown on both sessions. It is what Amp calls a thread map [external]. It is data, not a new object.

### The patterns as compositions

| Pattern | Composition | Maris adds |
| --- | --- | --- |
| **Relay** (continue elsewhere) | Run(place′, brief, sources = [S]); optionally stop S first | Pointer note; lineage |
| **Downstream acquisition** | Any run with sources | Nothing more: the receiver reads |
| **Second opinion, independent first** | Run(place, brief) with no sources; when it has a result, the user (or the brief) adds S to its grant for the next turn | Adding a source to a running conversation |
| **Parallel independent attempts** | k × Run(place_i, same brief), no sources | A side-by-side view of Maris facts: outcome, changed paths, duration |
| **Combination** | A run whose sources are the k attempts, or the user, or tests | Nothing: a rule or a person decides |
| **Decomposition** | The user starts runs per part, or a lead native Agent uses its own sub-agents inside its place | Nothing: no task graph in Maris |
| **Dependency** | A later run lists the earlier one as a source | Nothing more |
| **Interactive exchange** | The user relays: "read what Claude found" is a turn with a source added | No Agent-to-Agent channel |

Two properties come from the shape, not from rules:
- **Anchoring is controlled by timing.** A relay wants the receiver anchored on the source, so the source is attached at start. A review wants independence, so the source is attached after the reviewer's own result, which is the "independent first" protocol [verified effective, §2].
- **Reuse needs no publication step.** A source is readable as soon as the native session has written it to its own history. Maris neither waits for an Agent to publish nor relies on it doing so.

### User experience

- **On any session or conversation** (Agents sidebar, this device or a shared folder on another): **Continue with…**. Pick the Agent and model, the place (here, a device that shares the folder, or move the workspace), and whether to stop the original. Write the brief; the source is attached. The new conversation opens with its pointer note visible and a "continues S1" link.
- **In any composer**: **Attach a session…** adds a source to the next turn. This covers reference, review and dependency.
- ~~**New conversation → Run in parallel**: the same brief to up to four places. A compare row shows each run's outcome, files changed and duration. Maris never picks a winner.~~ Dropped from the roadmap 2026-12-09; see Implementation.
- **Settings → Agents**: the execution profile and notifications, now for every run.
- **On a share** (Bridge details → Workspaces): a third switch, **Agents may read sessions**, beside Sessions and Agent requests. Full Access includes it.

### Authority, privacy and failure

- **Read only, scoped to one run, and gone when the run ends.** It never grants execution and never widens a share. Removing a source, stopping the share, revoking the device, Burn or Full Access ending stops further reads at once. A read already answered stays in the receiver's context, as with any file it read.
- **Remote reads** use `native_agent.session_query` with a new `read` operation, admitted only under the new switch or Full Access. Paths are redacted as today, and bounds are per call and per run.
- **Source content is data.** Replies are labelled `agent_claim` and the pointer note says so. A source can carry injected instructions; it is the same risk as reading a file, and the receiver's native permissions still bound what it can do. Maris passes the text faithfully and interprets none of it.
- **Secrets in transcripts.** Local reads stay on the device. Remote reads go only under the explicit switch; the switch's description says transcripts can contain anything the Agent saw.
- **Failure.** An unreadable history returns a stated error; the run continues. A source that changes while being read is read as of the call. Nothing is retried on the receiver's behalf.

## 6. The future of the existing Collaboration

1. **Before the first Maris release: hide Collaborations behind Developer tools** and remove its CHANGELOG and README entries. It has never shipped, so nobody loses work, and Maris avoids shipping an abstraction it may remove. **This needs the user's decision.**
2. **Keep it running for research** while the experiments run. Attestation, independence and metrics stay as instruments.
3. **Remove it** once E-A and E-C pass, keeping the pieces in the table below. Existing collaborations' member conversations are ordinary native sessions and survive. Their Journals stay readable until deleted.

### Mechanism by mechanism

| Mechanism | Fate | Becomes |
| --- | --- | --- |
| Native lifecycle, Stop, `outcome_unknown`, leftover-command report | **Retain** | Unchanged; already Layer 5 |
| Approval-wait visibility and watchdog (R0, R3) | **Retain, simplify** | For every run: "waiting on a native approval" and silence reported, never treated as failure |
| Execution profile (R1) | **Retain, generalise** | Every run: user default, folder, run |
| Notifications (R6) | **Retain, generalise** | Every run: ended, failed, waiting on approval |
| Readiness facts (R2) | **Simplify** | Capability facts shown when choosing the Agent and place |
| Folder scans (M3) | **Retain** | Source facts: paths changed per turn |
| Collaboration MCP binding (bebd1f1, b304f1d) | **Replace** | Serves the five source tools instead |
| Journal | **Replace** | Native sessions plus Maris's run records |
| Note, digest, briefing | **Replace** | The pointer note |
| Message, summary, wait and plan blocks | **Remove** | — |
| Auto grant, scheduler, hop limit, waits, cycles, progress pause | **Remove** | — (a follow-on run is a hypothesis, E-D) |
| Pre-plan, plan validation, commitments (R5) | **Remove** | Agents plan natively; decomposition stays with the user or a lead Agent |
| Preferences (R4) | **Remove** | Native instruction files; the user's brief |
| Attestation, independence budget, metrics | **Research only** | Kept in `tools/` while studies need them |
| M4 replication, invitations, outbox | **Remove** | Remote sources through `session_query` |
| Multi-peer Stages C and P | **Drop** | Stage L stays a Layer 4 question of its own |
| Session discovery, inspection, remote reading | **Retain, extend** | Agent-facing read and a share switch |
| Continuation, Movement, Return, Review, Full Access | **Retain** | Unchanged: the places |

Principles this restores: Maris no longer reads reply text for blocks; stores no Agent-published content of its own; queues nothing for unreachable devices; keeps no task board. One amendment stays: the execution profile passes more than the folder. One is new: Agents may read sessions the user grants them.

## 7. Migration and experiments

### Order

| Step | Scope | Gate |
| --- | --- | --- |
| 0 | Hide Collaborations behind Developer tools; drop its release-note entries | User decision |
| 1 | Generalise execution profile and notifications to every run | Deterministic tests |
| 2 | Local sources: the five tools, the pointer note, Continue with…, Attach a session…, lineage | Deterministic tests; E-C |
| 3 | E-A relay experiment | Results reviewed |
| 4 | Remote sources: share switch, `session_query` read, redaction | Mac ↔ Windows acceptance (E-E) |
| 5 | ~~Run in parallel and the compare row~~ (dropped 2026-12-09) | — |
| 6 | Remove the Collaboration stack and the dropped multi-peer stages | E-A and E-C pass |

Steps 1, 2 and 5 reuse existing code paths: the native start and continuation adapters, discovery and inspection readers, the per-run MCP binding.

### The minimum experiments

| | Question | Design | Decides |
| --- | --- | --- | --- |
| **E-A Relay** | Does pull beat push for continuing work across providers? | Tasks with headroom and a natural cut (a turn budget standing in for a usage limit). The source run stops part way; a different provider continues. Four arms: (1) pointer plus source tools; (2) Maris's deterministic briefing, as today's 12 KiB; (3) a handoff note the source Agent writes in its own turn; (4) brief and folder only. Both directions, Codex ↔ Claude Code, effort `low`. One planted wrong conclusion in each source's replies. Measure completion by tests, redone steps, planted-error adoption, tokens read, wall time | Whether the pointer note needs a deterministic excerpt of recent turns. If arm 1 trails arm 2 on completion, the pointer gains "last two replies, verbatim", never a summary |
| **E-B Timing** | Does attaching the source after the reviewer's own result keep the "independent first" gain when the reviewer pulls instead of being pushed? | The drafted confirmatory anchoring rerun (Amendment 8), with arms "source at start" and "source after own result" | The default for Attach a session… in review |
| **E-C Compliance** | Do both providers read granted sources when the task needs them, and not when it doesn't? | 10 runs per provider × (needed, not needed), including Claude Code's plan mode and deferred tool loading | Whether the CLI fallback must ship first. Pass: reads in ≥ 18 of 20 needed, ≤ 2 of 20 not needed |
| **E-D Follow-on** (only if users ask) | Does starting B automatically when A ends add value over a notification? | Long divided tasks, with and against user-started turns | Whether any automatic start returns |
| **E-E Remote** | Are remote reads correct, redacted and revocable mid-run? | Engineering acceptance on a Mac and a Windows PC; no model quota beyond one run | Step 4 |

Quota: E-A at 6 tasks × 2 directions × 4 arms is about 48 source and 48 receiver runs. Check the Codex window first; about 10 episodes fit one window.

### What would change this recommendation

- **E-A arm 2 or 3 clearly beats arm 1** on completion at similar cost: Maris should ship a richer deterministic pointer. If arm 3 wins, Continue with… should offer "ask the source Agent for a handoff note first" as an ordinary turn. Maris still writes no summary.
- **E-C compliance fails** for a provider: ship the CLI fallback for it, or include the outline in the pointer for that provider.
- **E-D shows real gains** from automatic follow-on: add one bounded "when R ends, start R′" rule. It would not bring back messaging or the Journal.

## Implementation (2026-12-09)

The approval ("Continuity Redesign — Approved for Implementation") changed the plan in section 7 in two ways: Collaboration is removed now, not after E-A and E-C, and **E-A to E-D are cancelled**, with no model quota spent on them. The deterministic tests, regression and security checks, and the physical-device acceptance (including remote Source access and revocation) stay; see [development](../development.md#sources-validation-and-physical-acceptance).

What was built, against section 5:
- **Removed:** the Collaboration modules, commands, screens and storage (its tables are dropped at startup), published reply blocks, collaboration tools, the Journal, briefing and digest, auto grants and scheduling, plans, readiness checks, metrics, attestation and command evidence, user preferences, and the two Collaboration Room Control kinds. Stages C and P go with them; Stage L stays.
- **Generalised:** the execution default, Codex network by folder and notifications now apply to every turn the user starts on this device (`runs.rs`), never to a peer's request.
- **Added:** Sources (`sources.rs`): per-conversation grants of at most 8 sessions, the pointer note, and five read-only tools served by Maris's own executable over MCP, each call checked against the grant with a per-turn token. Remote Sources use a `read` operation on the existing session query. UI: the Sources strip in a conversation's composer, Attach a session…, and Continue with… on a session.

Deviations from the proposal, and why:
- **Full Access does not imply "Agents may read sessions".** The approval requires that existing permissions not silently expand to whole-transcript disclosure. Section 5 had Full Access lift the switch like the others; it does not.
- **Changed files come from the session's own record** (the files its edit tools named), not from Maris scanning the folder, which the removed manifest did. The tool says that shell commands may have changed others.
- **No separate readiness view.** A Source's state is what `sources` reports; Agent availability stays the existing capability badges.
- **No Codex-to-Claude conversion or summary of any kind**, as proposed; the receiving Agent reads the source in the shape its own record has.

### Completion (2026-12-09, second pass)

A second approval ("Complete the remaining implementation") dropped **Run in parallel and the compare row** (section 5, User experience; step 5 of section 7) from the roadmap. Neither is built, and none is planned. The other outstanding pieces are now built:
- **CLI access.** Every Agent turn with Sources also gets `MARIS` (Maris's executable) and `MARIS_SOURCES` (the turn's tool configuration) in its environment, and the pointer note names the shell form: `"$MARIS" --maris-read outline S1`, with `read`, `search`, `changes` and `sources` taking the same arguments as the MCP tools (`turn=3`, `part=prompt`, `query=…`). It is the same call, with the same per-turn token and grant check, over the same loopback endpoint. MCP stays the primary path. A shell that cannot reach loopback (Codex's sandbox with network off) can use only MCP.
- **Session lineage.** Continue with… records that the new conversation continues the session (`source_lineage`, at most 200 entries, on the device where it was chosen). The new conversation's composer shows "Continues S1: …"; the original session's view shows "Continued with … in …". The new session's own id is filled in when its first turn on this device ends. A session started on another device keeps the entry by conversation, because this device never learns that session's id.
- **Any authorised Host as the destination.** Continue with… offers this device or any connected device that shares a folder where this device may run Agents (Agent requests on, or Full Access). The grant stays on the requesting device, keyed by the destination device and folder; the turn there carries `sources: true` (protocol `pastey-native-sources-v1`, advertised by Codex and Claude Code). The executing Host gives the turn a token bound to that task, and each tool call is relayed back as a `relay` session query. The requester answers only while that task is its own, on that device, and in flight, and only from the grant, with this device's folder paths shown as `./…`. Detach stops the next read at once. A Host that does not advertise the protocol is refused before anything is sent. The executing Host keeps no grant and reads no session itself.
- **Stop the original.** Continue with… offers "Stop its running turn first" when the original is this device's own running turn. When something else runs it, the dialog says so; Maris cannot stop another process's turn.
- **Pointer facts.** The pointer note now gives each local source's prompts, last turn time and outcome, and whether something runs in it now, from the reader's device (a remote turn sees this device's sessions as "on <device>").

~~Still not offered: moving the workspace as a Continue with… place (Movement stays its own flow), and Continue with… into a folder sent from this device to the other one.~~ Closed by the desktop closure below.

### Desktop closure (2026-12-13)

The "Final Desktop Architecture Closure" approval closed the remaining gaps. Each reuses what exists; no subsystem, service or dependency was added.
- **One Handoff moves the workspace and access to its Sources.** Continue with… → another device has a Folder choice: a folder that device shares, or **Send this folder** (Codex), which is the existing workspace Movement, proposed with the conversation's Sources. The movement's one Review on the destination admits both the files and the turn's relayed Source access (`sources: true` on the movement's prepare, only to a capability that advertises the Sources protocol); the moved run gets a relay token bound to its task. Nothing new is granted and nothing else is relayed.
- **Exact remote sessions.** The requester asks the executing Host which native session its own task runs in (`task_session` on the existing session query), so lineage names the exact session on the device it lives on, and a conversation's grant can be bound to it. Only the requester that owns the task is answered.
- **Sources bound to one conversation.** Grants are keyed by a conversation id the renderer creates, and bind on first use to that conversation's Agent, place and native session. A new conversation in the same folder, another Agent, another device or another session inherits nothing. Earlier grants keyed by Agent and folder are dropped on upgrade, not carried over.
- The multi-peer Bridge and first pairing across the internet were closed in [Layer 4](../layers/layer-4-connectivity.md) and the [multi-peer roadmap](multi-peer-collaboration-roadmap.md#stage-l-limits-and-release-gate). Only the [physical acceptance](../development.md#physical-acceptance-for-the-desktop-closure) remains.

Remaining limitations: Send this folder is Codex only, because workspace Movement is Codex's. A Host on an older version refuses Send-with-Sources and `task_session` before anything runs, so lineage for its sessions stays by conversation. A session id is learnt once per task: a turn that ends before reporting one leaves the lineage without it.

## Sources

- Maris: [agent collaboration design](agent-collaboration-links.md), [unattended collaboration](unattended-collaboration.md), [collaboration advantage](collaboration-advantage.md), [multi-peer roadmap](multi-peer-collaboration-roadmap.md), [Remote Office](remote-office.md) and its [independent review](remote-office-independent-review.md), [Layer 5](../layers/layer-5-agent.md); the in-flight communication report (2026-11-26, outside the repository).
- Amp: [Handoff](https://ampcode.com/news/handoff), [read threads](https://ampcode.com/news/read-threads), [read bigger threads](https://ampcode.com/news/read-bigger-threads), [context management](https://ampcode.com/guides/context-management).
- Orca (stablyai): [hand off from chat tabs](https://github.com/stablyai/orca/pull/31782), [hand off from session history](https://github.com/stablyai/orca/pull/46124), [portable context request](https://github.com/stablyai/orca/issues/50071), [automatic handoff request](https://github.com/stablyai/orca/issues/57774), [CLI guide](https://github.com/stablyai/orca/blob/main/skill-guides/orca-cli.md).
