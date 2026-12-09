# Multi-device collaboration: what the original architecture left unfinished (independent review, 2026-12-01, revision 2)

> **Not pursued (2026-12-09).** The Collaboration Core this review assesses was retired by the [continuity redesign](continuity-redesign.md). Kept unchanged as the historical record.

> Superseded by [the multi-peer collaboration roadmap](multi-peer-collaboration-roadmap.md), which finishes the multi-peer Bridge first instead of a mesh of separate Bridges.

Status: design only. No product code changed, no model experiment run.

"Remote Office" is a metaphor for something the architecture already intended: **one collaboration, one membership pool and one Journal, with members on several paired devices.** This revision replaces a first draft of the same day. That draft designed a new architecture: wire v2, author sequence numbers, a mesh-completeness gate, folderless invitations, a new meaning for `user`, and readiness entries. Re-reading the history shows most of that is either already decided otherwise or not needed for correctness. [§6](#6-dropped-from-the-first-draft) lists what was dropped and why.

**Independence.**
- Derived from the source at `17f0d59`, the five commits named below, and the current contracts.
- `docs/research/remote-office.md` was not opened, and neither was the uncommitted diff of `unattended-collaboration.md`.
- One sentence summarising that proposal is visible in the working copy of `unattended-collaboration.md`, at the end of its X4 section. It was read in passing.

## 1. What the history intended

| Commit | Intention | Status today |
|---|---|---|
| `63ad29d` (2026-06-25): multi-peer Bridge routing | A Bridge is one session with **several** accepted peers. `bridge_peers` is keyed by `(room_id, peer_session_id)`. Ordinary data goes to selected peer, selected peers or broadcast. **Control events go to one selected peer**, and any fan-out needs a separate design | Routing is built for ordinary data. Admitting a third device into an existing Bridge is listed as not implemented (Layer 4 "Current limitations") |
| `332c8cb` (2026-10-15): authenticated pairing and reconnect | SPAKE2 code pairing; each side pins the other's device key; reconnect signed by the pinned key | Built. `bridge_peer_pins` has `room_id` as its **primary key**: one pinned peer per Bridge. In practice that makes every authenticated Bridge a pair |
| `2dda51d` (2026-11-18): collaboration design revised | Pairwise links rejected ("N members need up to N(N−1)/2 links; a new member means relinking; history is split per pair"). Instead: **one collaboration of members, one Journal**. Each Host writes only its own entries and publishes them to members' devices. A remote member is known by "that device's pinned key **and the Bridge id**". Burn ends "memberships on that Bridge". Handing over a file becomes "an ordinary, reviewed Transfer or Movement" | Membership pool and Journal built (M1–M3) |
| `ea4972c` (2026-11-21): M4 | The design's cross-device milestone, built as "a collaboration spans **at most one other device**, so every entry comes straight from the device that wrote it and nothing is relayed" (recorded as a *difference* from the design) | Built and pair-tested; not live on two physical devices |
| `540486f` (2026-11-25): R5 Pre-plan | Plan, converge, commit, implement. The assessment it implements already named the existing Transfer or Movement for artifact handoff across devices | Built on one device. `release` refuses plan-first with a link, and plan entries are refused on the wire ("plan first is refused for a linked one") |

Two things follow:
1. **The collaboration model is already N-device.** A member is (alias, device pin, Bridge id), and the Journal is one pool. Only M4's scoping cut it to one other device.
2. **The collaboration does not depend on the Bridge being multi-peer.** Because each remote member carries its own Bridge id and pin, the same collaboration works whether two remote members share one multi-peer Bridge (the `63ad29d` intention) or sit on separate paired Bridges (what `332c8cb` produces today). Finishing the collaboration does not require finishing the multi-peer Bridge, and it must not block it either.

## 2. Unfinished intentions

| # | Intention (where it was stated) | What is missing in code | Needed for multi-device collaboration? |
|---|---|---|---|
| U1 | A collaboration spans the paired devices its members are on (`2dda51d`; M4 design) | `CollaborationRecordV1.link: Option<BridgeLinkV1>`; `MemberV1.remote: bool` names no device; `EntryV1.outbox` is one state; sealing, `settle_links`, `purge_bridge`, `outgoing`/`delivered` assume one link (`collaboration/remote.rs`) | **Yes** |
| U2 | Pre-plan covers every member (R5; "Pre-plan stays Maris's core") | Refused across devices; plan entries device-private and refused on arrival; Maris's plan messages (`pastey_message`) skip remote members | **Yes** |
| U3 | No member turn before release (R2) | The invited copy is created with `released: true` (`remote.rs::answer_invitation`). A member there can run, once its own user approves, before the creating device has released anything | **Yes** (contract violation) |
| U4 | A third device in an existing Bridge (`63ad29d`) | Per-peer pins and admission of a third device | No: §1, point 2 |
| U5 | Paired-device notification (R6, "planned before E03") | A Room Control event | No: liveness of human attention, not correctness. The program channel covers it |
| U6 | Waits visible to the awaited member's device (R3 limit: "waits stay on this device") | `device_private` includes `Wait` | No: a documented limit. The waiter's own device still ends the wait when a message arrives |
| U7 | Artifact handoff through the existing reviewed Transfer or Movement (`2dda51d`, R5 assessment) | Nothing new: ordinary Bridge file send and Movement exist and stay user-initiated. X4's gate applies to Movement of a member's folder | No new mechanism. The X4 gate is a separate, already decided obligation |
| U8 | Remote facts in readiness (R2: "a member on the linked device is ready once it accepted") | Remote facts are not shared | No: a documented R2 choice. [§3.6](#36-plan-validation-for-remote-owners) covers its one effect on Pre-plan |

## 3. The minimum change

Six changes, all in `collaboration.rs` and `collaboration/remote.rs`. None touches Layer 4, an adapter, native admission, the act model, the bindings, grants, profiles or Stop.

### 3.1 Links: one per other device (U1)

- `link: Option<BridgeLinkV1>` becomes `links: Vec<BridgeLinkV1>`, at most `MAX_MEMBERS − 1`.
  - A link is keyed by `(bridge_id, peer_host_ref)`, not by `bridge_id` alone, so a future multi-peer Bridge (U4) fits without another change.
  - `home` moves from the link to the record, as `convener: Option<link key>` (absent on the creating device).
- `MemberV1.remote: bool` becomes `device: Option<link key>`, naming where the member runs.
- `outbox` becomes one state per link.
- `outgoing`, `delivered`, `settle_links`, `purge_bridge` and `pause_unshared` iterate over links. `invite_member` no longer refuses a second device.

**Why this is correctness, not convenience.** Without a member-to-device mapping, a device cannot check that an entry about member `m` came from `m`'s device. That is the authorship rule M4 already enforces (`store_peer_entry`). The rule just has to become "from the device of that member" rather than "from the other device".

### 3.2 Who delivers what: no relay

- Each device sends its own entries directly to every linked device, as `2dda51d` designed ("each Host writes only its own entries" and publishes them).
- Every entry is still accepted only from the session where its author device proved its pin.
- **No relay.** If devices B and C (both invited by A) are not paired with each other:
  - B links to C only if B already has a pinned Bridge to C's key. The invitation names each device's HostRef and fingerprint; that is the only addition to the invitation.
  - Otherwise C's members appear on B as "not reachable from this device". Messages between them are `undeliverable` with that reason, as an unknown recipient is today.
  - Nothing is relayed through A, and nothing is attributed to C that C did not send. Relaying would break `2dda51d`'s rule that an entry counts as a peer's only if it arrived on a session where that peer proved its pinned key.
- The roster and the plan record still reach B through A. They are A's own entries ([§3.4](#34-pre-plan-across-devices-u2)).

**Pairing cost.** Only devices whose members exchange messages need to be paired with each other. Nothing requires a full mesh. The design's rejected N(N−1)/2 was a cost of *collaboration links*. The membership pool and the Journal stay single; this is only the existing per-device pairing.

### 3.3 Sealing follows the arrival Bridge (U1)

M4 seals a linked record and its entries with the one link's Bridge key, so Burn erases them cryptographically. With several links:
- an entry written on device X is sealed with the key of the Bridge it arrived on;
- on an invited device, the record and its own entries are sealed with the convener link's key, as today;
- on the convener, its own record and entries are not sealed by any one Bridge, as today after a link ends.

This keeps the existing guarantee: Burn erases what that peer wrote, and nothing else.

### 3.4 Pre-plan across devices (U2)

**Correctness requirement.** Every device must agree on the phase and on which revision is adopted, and no member may implement before adoption (R5: "conflicting plans are never released").

**Mechanism.** The convener is the one place where R5's existing state machine runs. M4 already makes it the only writer of roster and goal; this makes it the only writer of the plan record. It decides nothing technical.

| Act | On the member's device | On the convener |
|---|---|---|
| A proposal | Recorded as the member's own act, unnumbered | R5's existing handler numbers it (`latest + 1`), validates it and writes `plan_proposed` |
| An acceptance | Recorded as `plan_accepted`, with the digest (`accept=rN@<digest>`) | Moves the member's stance; adopts on unanimity with no problem; writes `plan_adopted` |
| Progress (`done`, `blocked`) | The artifact is checked **there**, where the folder is (commit exists, or file SHA-256), and recorded as `plan_progress` | R5's existing reactions: dependents told they may start, independence agreement recorded |

What this needs:
- **One small refactor:** R5's act handler is called with `(alias, act)` instead of only from a local turn's end, so the convener applies a remote member's act exactly as a local one.
- **Wire:** `read_wire_entry` accepts plan entries:
  - `plan_proposed` and `plan_adopted` only from the convener;
  - `plan_accepted`, `plan_progress` and the unnumbered proposal only from the member's own device.

  They stop being `device_private`.
- **Phase on every device:** an invited device derives `phase` and `adopted` from the convener's entries:
  - planning after a plan-first release;
  - implementing after `plan_adopted`;
  - planning again after a later `plan_proposed`.

  It then runs its own members' planning turns in their native read-only modes and renders the plan section with the existing code.
- **Maris's plan messages** (commitments, "may start now", "not converged") to a remote member are written by the convener with status `Elsewhere`, as a user's message to a remote member is today. The member's device accepts `from: pastey` only from the convener, and starts the turn only under its own user's approval or grant.
- **Release:** `release` no longer refuses plan-first for a linked collaboration.

**Deliberately unchanged:**
- **Numbering.** One numberer means rN means the same everywhere. Acceptance by digest, built for exactly the cross-device case in `04ab7c7`, guards the remaining race.
- **A late stance change.** A member accepts r1, then proposes r2, and the convener adopts r1 before r2 arrives. This is the stale-acceptance case R5 already handles on one device (P03): r2 then reopens planning. No cross-device ordering mechanism is needed.
- **Planning budgets stay per device.** Each device counts its own members' planning turns (3 each), and pauses its own member when it runs out. No device implements without the convener's adoption, so a collaboration-wide pause is not needed for safety.
- **User adoption** of a problem-free revision stays the convener's user's action, as R5 has it. Every member's device still admits its own turns.

### 3.5 The readiness barrier on the invited device (U3)

- An invited copy is created with `released: false`.
- It becomes released when the convener's `released` user entry arrives. That entry already crosses the wire; today it has no effect there.
- If that entry carries plan-first, the copy enters planning.
- This is the only change R2 needs.

### 3.6 Plan validation for remote owners

R5's check "an owner whose profile cannot edit is not given file claims" needs that owner's profile, which lives on its device.
- **Minimum:** the convener reports the check as *not known* for a remote owner and raises no problem, as R2 already says of remote members ("its user there decides").
- **Path claims:** claims of members on different devices never collide (different filesystems). Claims of two members on the same remote device are compared literally, which is conservative, as `plan::claims_meet` already does for a member with no folder here.

### 3.7 Two guards that become reachable

- **Entry size.** A `plan_proposed` entry (a 6 KiB block, parsed into JSON, plus problems) can exceed the 8 KiB wire entry bound. `outgoing` then skips it silently and leaves it `Pending` forever.
  - Raise the bound to 12 KiB. That is still within the 40 KiB batch and the 64 KiB event.
  - Turn any oversized entry into an attention.
- **Version.** `CollabMemberPayloadV1` is `deny_unknown_fields`, so the devices list added to the invitation ([§3.2](#32-who-delivers-what-no-relay)) makes an older device refuse the invitation before acting. That is enough to keep an older device, which would ignore the plan entries, out of a multi-device collaboration. No new wire schema is needed.

## 4. Distributed correctness requirements

Each requirement and the change that satisfies it. Everything not listed here is UX or liveness, not correctness.

| Requirement | Satisfied by |
|---|---|
| An entry about member `m` is accepted only from `m`'s device, proven in that session, and never relayed | §3.1 member device; §3.2 |
| Roster, goal and plan record have exactly one writer | Convener ([§3.4](#34-pre-plan-across-devices-u2)); M4 already does this for roster and goal |
| Every device sees the same adopted revision, or none yet | One numberer and one adopter; acceptance by digest |
| No implementation turn before adoption, on any device | Phase derived from the convener's entries ([§3.4](#34-pre-plan-across-devices-u2)) |
| No member turn before release | [§3.5](#35-the-readiness-barrier-on-the-invited-device-u3) |
| A turn starts only on its own device, under that device's user's approval or grant | Unchanged: `Elsewhere` status, M4 authority |
| Burn, forgetting a device or re-pairing ends exactly that link and erases what arrived over it | §3.1 per-link ending; §3.3 sealing |
| Nothing reruns; the outbox resends data only | Unchanged |
| An entry is never silently stuck | [§3.7](#37-two-guards-that-become-reachable) |

## 5. Milestones and acceptance

**M4b: several devices** (U1, U3; §3.1–3.3, §3.5, §3.7).
- **Harness:** a three-Host harness over the production room router, beside `RuntimePairV1`.
- **Acceptance:**
  - A collaboration with a member on each of three devices. Every entry is stored once on each device it reached, and only from its author device.
  - An entry about C's member arriving from B is refused.
  - With B and C unpaired, messages between their members are `undeliverable` with that reason, and nothing passes through A.
  - Burn of A↔B removes B's members and entries on A and ends B's copy. C is unaffected.
  - Burn of B↔C removes only what each wrote on the other.
  - An invited member does not start before A releases, even with its user's approval.
  - An older device refuses the invitation.
  - All existing M4, Review, Full Access and remote-session pair tests pass unchanged.

**R5b: Pre-plan across devices** (U2; §3.4, §3.6).
- **Acceptance:**
  - Members on three devices plan read-only and converge on one digest, and every device records the same adopted revision.
  - No device starts an implementation turn before that.
  - An acceptance by a stale digest is refused and told only to its author.
  - A proposal arriving after adoption returns every device to planning.
  - A `done` file deliverable is hashed on its owner's device, and the dependent member on another device is told it may start.
  - Independence withholding holds for a re-deriver on another device.
  - A device whose member runs out of planning turns pauses that member, and nothing is implemented.

**Live check.** The M4 two-device steps already written in `agent-collaboration-links.md`, with a third device and plan-first, using Codex and Claude Code at the lowest effort.

## 6. Dropped from the first draft

| First-draft item | Why it is dropped |
|---|---|
| Mesh completeness as a release gate | Not needed for safety: an unreachable member's messages are `undeliverable` and visible; plans go through the convener |
| Wire v2 with author sequence numbers | The convener applies acts in arrival order, as one device applies turn ends. Per-author order is already FIFO through the outbox. The invitation's new field is the version gate |
| Adoption entries that cite acceptances, re-verified on every device | Defence in depth, not correctness. The convener is already the trusted writer of roster and goal, and a late stance is R5's existing stale-acceptance case |
| Invitation without a folder share | Reverses a decision the design made explicitly (`2dda51d`: Sessions and Agent requests on). The share's breadth is a remark, not a change |
| `user` scoped to the sender's device | M4 already decided: both devices show it, and each user marks it done for their own device |
| Readiness entries with facts and colocation | R2 documents remote readiness as "joined". The one Pre-plan effect is handled conservatively in §3.6 |
| Waits replicated, with cross-device cycle detection | R3 documents waits as device-local; liveness only |
| Per-device user adoption | R5's convener-side adoption keeps local authority, because every turn still needs its own device's admission |
| Cross-device attestation | Attestations are device-private by decision (LV, X4) |
| Internet rendezvous pairing | A Layer 4 limitation. Overlay or LAN first pairing works, and the carrier carries later sessions |
| A multi-peer Bridge | U4: an unfinished Layer 4 intention, independent of this work (§1, point 2) |

## 7. Left as they are, and stated

- **The X4 gate.** Moving a member's folder with an open "commands left running" attention must treat the folder as possibly busy. That belongs to Movement, which this work does not touch.
- **Paired-device notification (R6)** and **multi-peer Bridge admission (`63ad29d`)** remain unfinished intentions in their own layers.
- **The convener's availability.** It is needed for numbering and adoption while planning, as it already is for invitations and goal edits. Implementation continues without it, because progress and messages travel directly.
