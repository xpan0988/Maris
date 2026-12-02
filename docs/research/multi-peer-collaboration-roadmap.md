# Multi-peer Bridge, then M4 and R5 over it: minimal roadmap (2026-12-01)

Stages L and C are implemented. Production multi-peer admission is disabled and physical-device acceptance is pending. Stage P remains a proposal. Source baseline `17f0d59`.

This roadmap reconciles the two Remote Office proposals:
- `remote-office.md`: a two-Host protocol with fences, origin sequences, application acknowledgements, artifact exchange and source release holds;
- `remote-office-independent-review.md` (revision 2): a collaboration over a mesh of pairwise Bridges.

It keeps only unfinished work inside the existing architecture, in the direction now decided:
1. finish the multi-peer Bridge that `63ad29d` designed;
2. then extend M4 (`ea4972c`) and R5 (`540486f`) over it.

The collaboration addresses **one Bridge and the peers in it**. It never manages separate Bridges. "Remote Office" names no component.

## 1. Unfinished work, and what is out

| Intention | Stated in | What the code lacks |
|---|---|---|
| A Bridge with several accepted peers | `63ad29d` (`bridge_peers` keyed `(room_id, peer_session_id)`; routing to selected peer, selected peers or broadcast); Layer 4 "adding a Host to an existing Bridge" listed as not implemented | `bridge_peer_pins` has `room_id` as its primary key, so authenticated pairing (`332c8cb`) pins one peer per Bridge. Authority, purge and recovery assume Bridge = one peer |
| A collaboration spans members' paired devices; one pool, one Journal | `2dda51d`; M4 design | `CollaborationRecordV1.link: Option`; `MemberV1.remote: bool` |
| Pre-plan covers every member | R5; "Pre-plan stays Maris's core" | Refused for a linked collaboration; plan entries device-private and refused on the wire |
| No member turn before release | R2 | The invited copy is created `released: true` |

**Out of this roadmap:**
- Artifact exchange, workspace handoff and the X4 release gate. The workspace-release obligation (`unattended-collaboration.md`, X4) is a separate item, outside this roadmap. This roadmap moves no folder and no file, so none of them is reachable from it. The X4 gate stays the precondition for any future handoff.
- Paired-device notification (R6).
- Pairing across the internet.
- Cross-device attestation.

[§6](#6-removed-from-both-proposals) lists every removed mechanism and why.

## 2. Stage L: finish the multi-peer Bridge (Layer 4, with its Layer 5 authority keys)

**Goal:** a Bridge holds up to six devices. Every pair of members is pinned to each other inside that one Bridge. Every authority a peer can earn is keyed by (Bridge, peer), never by the Bridge alone. Room Control stays selected-peer only: a sender that needs several peers sends one exact event to each, which `63ad29d` already requires of control events. There is no broadcast of control events.

### L0. Audit of single-peer fields and Bridge-keyed authority (2026-12-01)

Every place that assumes one peer per Bridge, at `17f0d59`. "Change" is what Stage L does; "keep" means it is already correct with several peers.

**Legacy single-peer endpoint (`rooms.peer_host`, `peer_port`, `peer_transport_public_key`, `peer_device_name`).**

| Where | What it does | Stage L |
|---|---|---|
| `storage::update_room_peer` → `sync_legacy_bridge_peer_endpoint` → `mark_legacy_bridge_peer_rows_replaced` | Every join and reconnect overwrites the one endpoint and marks **every** legacy-id row in `bridge_peers` stale. That includes other peers' rows: a second peer joining would cut the first off | Change: the joining peer's own row is upserted, keyed by its HostRef. Only that peer's earlier rows become stale. `rooms.peer_*` becomes a display mirror of the most recent peer |
| Callers of `update_room_peer`: `transfer::join_handler`, `commands.rs` code pairing (joiner) and known-device connect, `bridge_lifecycle::reconnect_room` (the rest are tests) | Record the peer that joined | Change: pass the peer's HostRef (all already know it) |
| `room_control.rs`: the three context and prepare functions and the receive handler each call `sync_legacy_bridge_peer_endpoint` before resolving | Refresh the mirror | Keep as a no-op for rows already current |
| `storage::remove_departed_bridge_peer` | Deletes **all** pins and carrier pins of the Bridge, then re-derives `rooms.peer_*` | Change: delete only the departed peer's pin and carrier pin |
| `transfer::send_room_item`, `send_room_file`, `legacy_peer_route` (3 callers), `link_benchmark` | Route ordinary data and transfer requests to `rooms.peer_*` | Keep with one peer. Multi-target data already resolves through `bridge_peers` (`send_room_item_to_bridge_peer_endpoint`). These legacy entry points refuse when the Bridge has more than one pinned peer, instead of picking one |
| `room_control::room_control_session_context` (default peer; 16 callers) | Resolves a route only when exactly one peer is routeable, otherwise `unsupported_selected_peers` | Keep: this is `63ad29d`'s rule ("multiple routeable peers require explicit selection"). It fails closed |
| `commands.rs` and `collaboration/remote.rs::device_label` (`peer_device_name`) | A label | Change: the label of the exact peer's row |

**Authority and state keyed by Bridge alone.**

| Where | Today | Stage L |
|---|---|---|
| `bridge_peer_pins` (primary key `room_id`); `bridge_peer_pin(paths, room)` with 14 callers (`bridge_auth` reconnect offer and join, `bridge_lifecycle` reconnect, `commands` fresh trust and Full Access view, `full_access.rs`, `storage::room_to_info`, `transfer`) | One peer | Change (L1) |
| `transfer::join_handler` → `commands::establish_fresh_peer_trust` | A pairing whose key is not *the* pin purges the whole Bridge | Change: compare with that HostRef's pin; purge only that peer |
| `transfer::join_handler` and liveness invalidation → `room_control::clear_room_control_state(room)` | Clear replay and rate state for the whole Bridge | Change: clear on the first join and when no peer remains connected only. Event ids are fresh UUIDs per event, so a new peer needs no cleared window |
| `native_agent.rs` `TaskOwnerV1::Bridge(bridge_id)`, `task_bridges`, `revoked_bridges`, `purge_bridge_authority`, `readmit_bridge_after_fresh_trust`; pending Reviews and movement bindings filtered by `bridge_id` | One owner per Bridge | Change (L3) |
| `commands::purge_bridge_runtime_authority(room)`: called by departure (`room_control.rs`), fresh trust, forgetting a device, Burn | Purges every peer's authority; departure also cancels every transfer of the Bridge | Change: per peer for the first three; whole Bridge for Burn only |
| `forget_known_device` → `end_bridge_peer_sessions(room)` | Ends every peer's session in each Bridge pinning the key | Change: that peer's sessions only |
| `authorized_search_folders.bridge_id` | Per Bridge | Change (L3) |
| `bridge_lifecycle::reconnect_preserved_bridges` | Skips a Bridge with **any** connected peer; reconnects the one pin; may rotate the room server | Change: each pinned peer without a connected row is reconnected. The room server rotates only while no peer is connected, because its transport key is shared by all peers |
| `bridge_auth::answer_reconnect_query`, `accept_reconnect_join` | Check *the* pin | Change: the pin of the requesting HostRef (the query already names it) |
| `full_access_grants`, `session_read_grants`, `NativeConversationOwnerV1::Peer`, `bridge_carrier_pins`, `is_current_peer_key` and `verify_peer_request` (match one connected row per transport key), liveness probes (per peer), Bridge Plan v2 participants, Developer Terminal grants | Already per peer | Keep |
| `bridge_pairing_windows` (one open code per Bridge), the room server (one transport key per Bridge), Room Control rate budgets and the 8-Review capacity (per Bridge) | Shared by peers | Keep: bounds and liveness only, not authority |

### Stage L implementation

| Area | Behavior |
|---|---|
| Membership and routing | Each device pins up to five peers in one Bridge. The pin migration preserves the existing HostRef and device key. A join or reconnect updates the exact peer row, and Room Control sends to one selected session. A host must pair directly with every device it reaches. Existing re-pairing still replaces the paired device. |
| Add a device | The invitation has its own wrapped code. Showing or renewing it preserves the local Bridge name, peer keys and sessions. It replaces the previous invitation, admits one device and expires after 15 minutes. Use New Bridge for the first pairing and Add a device for subsequent links. The new copy takes the code it joined with as its local label. |
| Native Agents and workspace authority | Tasks and durable task ownership are bound to the peer HostRef. Cancellation, status and reconciliation check the authenticated sender against that owner. Replay identities are scoped to the sender's session. Workspace shares, saved conversations, Full Access and resumable partials are scoped to the peer. Legacy task records with one provable peer persist that owner during startup recovery. |
| Search and the managed path | Existing Bridge Search folders are bound to the previous single peer. Search is suspended while several peers are paired, and a remaining peer can only regain access to its own folders. Bridge Plan and managed execution require one peer. Adding a device closes active Bridge-wide managed execution. |
| Lifecycle | Liveness, reconnect attempts and private-network addresses are tracked per peer. Reconnect proves the pinned device key and establishes a fresh session. A peer's restart leaves other connected sessions and the room-server key in place. Forget, departure and fresh trust end only the affected peer's authority when the Bridge retains other peers. Local Burn sends an authenticated departure to each connected peer and clears this device's copy. |
| UI | Bridge details shows each paired device's connection, fingerprint and Full Access. Private-network addresses and workspace shares name the selected device. Full Access consent checks the fingerprint shown in the dialog. Both Bridge details and Settings → Permissions can revoke a particular device's grant. |
| Production gate | `bridge_auth::ADDING_BRIDGE_DEVICES` is `false`. The add-device commands and invitations are disabled in production. `PASTEY_TEST_ADD_BRIDGE_DEVICES` enables the UI in Rust test binaries. |

### Stage L local acceptance

On 2026-12-02, the macOS run of `cargo test --locked --offline --manifest-path src-tauri/Cargo.toml --all-targets --all-features -- --test-threads=2` passed 1,108 unit tests and one integration test, with 45 ignored. The frontend build, 90 frontend integration tests and version check passed. All ten trio tests and the separate three-Host reconnect regression passed.

The reported Codex model-and-effort failure did not reproduce in three isolated runs or the final suite. Earlier runs exposed timing-sensitive failures in other Codex fixtures and a capability-discovery timeout in the Claude Code pair fixture. The pair fixture now directs its Codex capability probe to the fake app server. Validation consumed no provider quota.

- The existing pin table migrates with its row intact. The authenticated join handler admits a third device with a separate one-time code, keeps the earlier peer's session and data, and still supports replacing pairing.
- Three real Host runtimes on loopback exercise cancel and status isolation, Full Access admission and revocation, fresh trust, forget, departure and Burn. Two peers without direct pairing have no route to each other. The restart test drives liveness detection, signed discovery, and the production join handler with a new room-server key on the restarted device. It checks that the unaffected device keeps its session, task and Full Access.
- Chrome drove the built frontend through the three-Host Tauri IPC harness. It verified invitation creation and renewal, a stable Bridge name, two connected device rows, separate private-network addresses and workspace shares, and revocation of one Full Access grant while the other remained active. The harness used isolated local Host data and started no provider turns.
- The existing partial-batch receipt correction is included. The two-Host regression verifies that a refused collaboration entry is never shown as delivered.

### Stage L limits and release gate

- Add-device pairing uses a code. The existing signed known-device shortcut opens a new two-device Bridge. Admission of a remembered device directly into an existing Bridge by signed proof is pending.
- Bridge Plans and Search require a single peer. The Review capacity and Room Control rate budgets are shared across the Bridge. Commands without a peer selection resolve a single route or refuse an ambiguous route.
- Ordinary in-flight file transfers are still registered by Bridge. When one of several peers leaves, its old session can no longer authenticate transfer requests. The app relies on transfer failure to settle that peer's active files. Its resumable partials are purged by device key.
- Burn delivers a departure to connected peers on a best-effort basis. A peer that was offline can retain a disconnected copy until its user burns or repairs it.

Keep admission disabled until a physical-device run exercises this sequence with three supported desktop devices:

1. Pair A and B using the current production flow. Upgrade a copy with messages, a workspace share and Full Access. Verify the existing code label, history, pin, grant and reconnect on the upgraded two-device Bridge.
2. Use a test build with admission enabled. Show and renew an Add a device code on A, join C through New Bridge, then pair B and C directly from Bridge details. Check both sides of each link, wrong and spent code refusal, and the stable labels on the existing copies.
3. While A and B exchange clipboard items and have peer-owned work pending, restart C, sleep and wake it, and move it off and back onto the LAN. Check that C receives a fresh authenticated session and that A and B keep communicating with their previous session. Repeat on distinct configured private-network addresses and with the internet carrier enabled.
4. Give different workspace grants and Full Access to B and C. Check that each sees only its own permissions. Revoke, forget and re-pair C with a fresh key and check that B's active work and grants survive. Burn A and verify that B and C retain their direct link. Include an offline peer in a separate Burn check.
5. Repeat the ordinary two-device flow with production builds and an existing mixed-version pair. Keep the test data separate from users' saved Bridges and record platform, app build, transport path and outcome for each run.

## 3. Stage C: M4 over the multi-peer Bridge

### C0. A refused entry is never reported delivered (fixed 2026-12-01, before Stage L)

`receive_entries` kept the entries it accepted and refused the others one by one. `receive` still returned success, so the Room Control receipt said the batch was kept, and `delivered` marked **every** entry of the batch delivered, refused ones included.

The fix adds no sequencing:
- **The receipt tells the truth.** The receiver answers `acceptedForLocalInbox: false` when it refused any entry of the batch (`room_control::encrypted_receipt_response_kept`). The field already existed and was always `true`, so the wire shape is unchanged.
- **A new reading.** The sender reads that answer as `partly_kept`, a new `ControlDeliveryFailureV1` reading, which never counts as delivered.
- **Resent one by one.** `remote::sync` then sends that batch again one entry per event (`OutgoingV1::singles`, fresh request ids). Entries already stored are deduplicated by id and answer "kept". A single entry answered `false` is marked `OutboxV1::Refused`: it is not sent again, and an attention names it on the sender.
- **Older senders.** An older sender treats `false` as an unreadable receipt, so it keeps the batch pending instead of claiming delivery.

Test: `room_control::collaboration_pair_tests::a_refused_entry_in_a_batch_is_never_reported_delivered` (production router, two Hosts). The UI shows "Refused by <device>".

**Goal:** a collaboration spans one Bridge and the peers its members run on.

### C1. Record and members

A collaboration keeps one ID, one membership pool of up to six members, and one logical Journal. A linked record names its Bridge, its convener on a guest device, and participating peers by HostRef and device-key fingerprint. A remote member names its owning HostRef. Old M4 records and receipts load with the owner from their existing single-peer link.

The convener can invite a member on any pinned device of that Bridge. Inviting names the exact device and a folder it shares with the convener. Each guest still accepts or declines locally. The convener announces an accepted member's owner in its own Journal entry so other participants can recognize the owner's entries. A guest can withdraw its own membership. The convener can withdraw an invitation or remove a member.

### C2. Delivery and authorship

Each Host sends only its own Journal entries, in order to each destination, over the destination's authenticated Bridge session. Each entry has separate receipts for each peer. A missing direct pairing leaves that peer's receipt pending while other peers continue. Each send rechecks the destination's pin and pending membership or receipt before it sends. The convener publishes roster changes from its own Journal and never forwards another Host's entries.

The receiver checks the proven device key against the pin and collaboration link. Member entries must come from the member's owner. Goal, release and authoritative roster changes come from the convener. A retry counts as kept only when the entry's ID, author and content match the stored entry.

### C3. Ending per peer

A lost or changed pin removes that peer's members, Journal entries and pending deliveries. The surviving participants can continue. Loss of the convener's pin deletes the guest copy and asks its running turns to stop. The Journal remains sealed with the existing Bridge payload key while linked. Removing a peer rewrites the retained Journal and its record in one transaction.

Revoking the convener's workspace share pauses the affected local member. Other participants keep their own grants and local approval rules.

### C4. Release follows the convener

A newly accepted copy waits for the convener's authenticated release entry. The guest can approve a message before release. The local scheduler still needs both release and the local approval or grant before it can start the member's turn.

### C5. Wire guards

- A Journal entry can be up to 16 KiB in a 40 KiB batch. An entry that exceeds that limit settles as refused for each affected peer and is surfaced in the Journal.
- A multi-peer invitation includes the convener's HostRef and the participating devices' HostRefs and fingerprints. An older strict decoder refuses that invitation. The ordinary one-peer invitation retains its existing wire shape.

### Stage C acceptance

On 2026-12-02, the locked, offline macOS Rust suite passed 1,117 unit tests and one integration test, with 45 ignored. It included all seven three-Host scenarios and six two-Host regressions. The frontend build, 90 frontend integration tests and version check passed. Chrome against the three-Host Tauri IPC fixture verified that the convener could select and invite two devices from the same Bridge and that both guests joined the same collaboration and saw the release wait. Validation used no provider quota.

The loopback tests exercise the production Room Control router with three isolated Host runtimes. They verify the shared roster and distinct per-peer receipts, rejection of forged authorship, direct delivery after a missing pairing is added, invitation withdrawal, release after local approval, share revocation, peer departure and convener Burn. They also check the older invitation decoder, larger Journal entries and oversize refusal. The six existing pair tests cover compatible two-Host invitations, delivery and membership cleanup. A migration fixture checks existing M4 member ownership and receipts.

### Stage C limits

- A device needs a direct pairing with each other participant to receive its entries. Authorship and per-peer receipts do not provide a globally ordered Journal. Each Host orders the entries it keeps locally.
- Multi-peer participation requires Stage C on each device. A decoder from before Stage C can continue the ordinary pair flow. The guest release barrier requires the Stage C scheduler.
- Invitation declines waiting to send are process-local. A restart can lose an unsent decline.
- Physical three-device testing and native provider execution remain unverified. Release acceptance exercises the local scheduler decision with provider execution disabled. Linked Pre-plan remains unavailable.

## 4. Stage P: R5 over the multi-peer collaboration

**Goal:** the same Pre-plan lifecycle for every member. The convener is the only writer of the plan record, as it already is of roster and goal. It decides nothing technical.

### P1. Plan entries cross

- `read_wire_entry` accepts:
  - `plan_proposed` and `plan_adopted` only from the convener;
  - `plan_accepted` and `plan_progress` only from the member's own peer.
- A new unnumbered `plan_submitted { proposal }` is accepted only from the member's own peer.
- `device_private` no longer lists plan entries.

### P2. The convener applies remote acts with R5's existing code

R5's handler for a turn's plan act (`collaboration.rs`, the plan path around `plan_starts`, the proposal and acceptance handling and `adopt`) is factored to take `(alias, act)`:
- a local member's turn end calls it as today;
- an arriving `plan_submitted`, `plan_accepted` or `plan_progress` calls it on the convener.

Numbering, validation, stances, adoption, the planning budget's user adoption, dependent notices and independence agreement are unchanged.

**One idempotency guard:** `plan_proposed` records its source entry id, and a source already numbered is not numbered again. A resend after a crash cannot create a second revision.

### P3. Members' devices follow the convener

- On a non-convener device, a member's plan block becomes that member's own `plan_submitted`, `plan_accepted` or `plan_progress` entry. It is not processed locally.
- `phase` and `adopted` are set only from the convener's entries:
  - planning after a plan-first `released`;
  - implementing after `plan_adopted`;
  - planning again after a later `plan_proposed`.
- That device then runs its own members' planning turns in their native read-only modes and renders the plan section with the existing code.
- **Planning budgets** are counted and enforced by each device for its own members. No device implements before the convener's adoption, so a shared pause is not needed for safety.

### P4. Deliverables are checked where the folder is

- The owner's device checks a `done` artifact (`git cat-file -e`, or a file SHA-256 under the existing bounds) and records the result in its `plan_progress`.
- The convener reacts to that record.

### P5. Maris's plan messages reach remote members

- `pastey_message` stops skipping remote members. Its messages to them get status `Elsewhere`, as a user's message to a remote member does today.
- The member's device accepts `from: pastey` only from the convener, and starts the turn only under its own user's approval or grant.

### P6. Validation for remote owners

- An owner's ability to edit is known only on its own device. The convener reports it as not known for a remote owner, and raises no problem, as R2 already says of remote members.
- Claims of members on different peers never collide (different filesystems). Members on the same peer compare literally (the existing conservative rule for a member with no folder here).

### P6b. Replanning that changes ownership

**Requirement.** Asynchronous execution continues, but a revision that moves a task to another owner never authorizes a new start of that task while its previous owner's device may still start it under the earlier revision.

**Rule.**
- **Unchanged tasks keep running.** A task whose owner and path claims are the same in the old and new adopted revisions continues. Running turns are never stopped by a replan (R5 today).
- **Old revisions stop on arrival.** A device that applies a later `plan_proposed` enters planning, so its members start nothing new under the old revision (P3).
- **Each device reports what it applied.** When a device applies `plan_adopted rN`, it writes one fact, `plan_applied { revision }`. From then on its prompts present the new owners.
- **Reassigned tasks wait.** For each task whose owner (or any claimed path's owner) differs from the previous adopted revision, the convener holds its "may start now" notice to the new owner. It sends the notice only once the previous owner's device has written `plan_applied` for that revision.
- **On one device,** the previous owner's device is the convener itself, so nothing waits and single-device R5 is unchanged.

A running turn of the previous owner is not a new start and is not stopped. Its later reports are attributed to the revision it ran under.

**Acceptance (Stage P):**
- r1 gives t to B's member and r2 gives it to C's member.
- While B has not applied r2, C's member is not told t may start. Unchanged tasks on A proceed.
- Once B's `plan_applied r2` arrives, C's member is told.
- B never presents t to its member after applying r2.

### P7. Release

`release` stops refusing plan-first for a collaboration with peers.

### Stage P acceptance

All in `RuntimeTrioV1`, with fake harnesses, then once live:
- Members on A, B and C plan read-only, propose from B and C, accept by digest and converge. Every device records the same adopted revision, and no device starts an implementation turn before its copy holds `plan_adopted`.
- A wrong-digest acceptance is refused and told only to its author.
- A proposal reaching the convener after adoption sends every device back to planning when that entry arrives.
- A `plan_submitted` resent after a convener restart is numbered once.
- A member out of planning turns is paused on its device, and nothing is implemented anywhere.
- A `done` file deliverable on C is hashed on C, and B's dependent member is told it may start.
- `independent=` with the re-deriver on another peer: Maris's record of the original is withheld from it, and agreement is recorded.
- Claims with equal relative paths on different peers do not collide.
- The R5 single-device tests (`collaboration::tests`, `plan::tests`) pass unchanged.

**Live check:** three physical Hosts (macOS and Windows among them), with Codex and Claude Code at the lowest effort and bounded grants. Run plan-first to adoption and through one dependency, take one device offline and bring it back (outbox), and end with a departure.

## 5. Correctness requirements kept

| Requirement | Where |
|---|---|
| Every pin comes from a code or a known-device proof; no trust by introduction | L2 |
| No authority a peer earned reaches another peer of the same Bridge | L3 |
| Departure, forgetting a device and fresh trust affect exactly one peer; Burn affects all | L3, L4, C3 |
| An entry about a member is accepted only from that member's peer, proven in session; nothing is relayed | C2 |
| Roster, goal and plan record have one writer, the convener | C2, P1 |
| Every device holds the same adopted revision or none yet; none implements before holding it | P2, P3 |
| A revision is numbered once per proposal, across restarts | P2 |
| No member turn before release | C4 |
| A turn starts only on its own device, under that device's approval or grant | Unchanged (`Elsewhere`, M4) |
| Nothing reruns; the outbox resends data only | Unchanged |
| No entry is silently stuck | C5 |

## 6. Removed from both proposals

| Mechanism | Proposed in | Why removed |
|---|---|---|
| A mesh of separate pairwise Bridges managed by the collaboration | Claude rev. 2 | Replaced by Stage L. The collaboration sees one Bridge |
| Sealing per arrival Bridge | Claude rev. 2 | One Bridge, one payload key |
| Two-Host scope first, then a separate design for more | Codex | The Bridge becomes multi-peer in Stage L, so the collaboration needs no second design |
| Fences and two-phase adoption commit | Codex | Members on different peers work in different filesystems. A device acts only on the adopted revision it holds, and all of a device's members share one view. A lagging device can only continue under the previous adopted revision until the change arrives, which is R5's own stale-acceptance case on one device |
| Link incarnations, per-origin sequences, application acknowledgements, watermarks and gap re-requests | Codex | The outbox already sends in author order and stops at the first failure. The receipt is returned after storing. Entries are deduplicated by id. The one non-idempotent effect, numbering, gets P2's guard |
| Per-entry content digests and conflict detection | Codex | Entry ids are UUIDs written once by their author, and only the author's peer can send them |
| Segmented plan snapshots | Codex | A 16 KiB entry bound holds a 6 KiB plan block |
| Readiness and capability fact exchange | Both | R2 documents remote readiness as "joined". Its one plan effect is handled by P6 |
| Shared waits and cross-device cycle detection | Claude rev. 1 | R3 documents waits as device-local; a liveness feature |
| Artifact exchange, staged copies, private landing | Codex | Nothing in this roadmap moves bytes. Agents use their own channels, and Maris records digests |
| Durable source release holds | Codex | Reachable only with handoff or Movement of a member's folder, which this roadmap does not add. The X4 gate stays the precondition |
| Audience-aware projection for independence | Codex | The contract withholds Maris's own record of the deliverable, and that already holds. A member's own `done` text is its statement, like a message, which the contract does not hold |
| Phase check for turns the user types | Codex | A single-device R5 behaviour (the user's authority), unchanged by more devices |
| Per-entry settlement of refused entries; persisted declines; one end path | Codex | Visibility and robustness of M4 as it is, not requirements of more peers |
| Wire v2 with author sequence numbers; mesh-complete release gate; folderless invitation; `user` per device; per-device user adoption; attestation across devices | Claude rev. 1 | Already removed in rev. 2; decided otherwise or not needed for correctness |

## 7. Order and size

1. **Stage L** first: it changes authority keys, so it must land and pass the pair regressions before anything uses a third peer.
2. **Stage C** next: collaboration storage and wire. With two devices it behaves exactly as M4.
3. **Stage P** last: R5's handler refactor and the plan wire rules.

Each stage ends with its harness tests. Only Stage P has a live check, run once at the end.

Stage L touches:
- `storage.rs` (schema and migration);
- the pin callers listed in L1;
- `native_agent.rs` (owner, purge);
- `commands.rs` (purge split, fresh trust);
- `bridge_lifecycle.rs` (recovery per pin);
- the Bridge details UI (Add a device, per-peer pairing state).

Stages C and P stay inside `collaboration.rs`, `collaboration/remote.rs`, `collaboration/plan.rs` and the collaboration UI.
