# Multi-peer Bridge, then M4 and R5 over it: minimal roadmap (2026-12-01)

> **Partly retired 2026-12-09.** Stage L (Multi-peer Bridge) is kept as independent infrastructure, with production admission still off until its physical checklist passes. Stages C and P and the M4/R5 work over them were for Collaboration and were removed with it under the [continuity redesign](continuity-redesign.md). The rest of this roadmap is kept unchanged as the historical record.

Stages L, C and P are implemented. Production multi-peer admission is disabled. A [same-machine two-instance run](#same-machine-two-instance-acceptance-2026-12-0304-first-segment) fixed four defects. **Desktop closure (2026-12-13):** Stage L's remaining implementation is done (per-device Room Control budgets, Review capacity and transfers; a remembered device admitted into an existing Bridge by signed invitation), and its [physical checklist](#physical-device-acceptance-for-stages-l-c-and-p) now holds only the Stage L items, the sole remaining gate. Original audit baseline `17f0d59`.

This roadmap reconciles the two Remote Office proposals:
- `remote-office.md`: a two-Host protocol with fences, origin sequences, application acknowledgements, artifact exchange and source release holds;
- `remote-office-independent-review.md` (revision 2): a collaboration over a mesh of pairwise Bridges.

It keeps only unfinished work inside the existing architecture, in the direction now decided:
1. finish the multi-peer Bridge that `63ad29d` designed;
2. then extend M4 (`ea4972c`) and R5 (`540486f`) over it.

The collaboration addresses **one Bridge and the peers in it**. It never manages separate Bridges. "Remote Office" names no component.

## 1. Original scope and exclusions

| Intention | Stated in | What the baseline lacked |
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
| `bridge_pairing_windows` (one open code per Bridge), the room server (one transport key per Bridge) | Shared by peers | Keep: bounds and liveness only, not authority |
| Room Control rate budgets and the 8-Review capacity | Per Bridge at L0 | **Per device since 2026-12-13**: one device's burst or queued Reviews never starve another's |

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

- **Done 2026-12-13: a remembered device is added to an existing Bridge by signed invitation.** In Add a device, a nearby device this one paired with before is offered as **Add *name***. This device pins its remembered key in the Bridge (`PinModeV1::Add`, inheriting nothing), then sends it a known-device request signed with this device's identity key and bound to that Bridge (`KnownConnectProof.add_to`, its own transcript, so an invitation never verifies as a plain connect, nor as another Bridge's), carrying the Bridge's signed reconnect offer. The invited device, which must remember the inviter and must not hold that Bridge, completes the offer with its own key, exactly as a reconnect does, and pins only the inviter. An invitation not completed within 120 s is withdrawn (`withdraw_unjoined_bridge_peer_pin`). Behind the same gate (`add_known_device_to_bridge`). Test: `transfer::join_authentication::a_remembered_device_joins_an_existing_bridge_by_signed_invitation`.
- **Done 2026-12-13: per-device budgets.** Room Control rate windows (general and terminal) are kept per authenticated sender device (`source_device_ref`, bounded at 32 windows); the 8-Review capacity is per (Bridge, device) (`MAX_PENDING_REVIEWS_PER_PEER`). Tests: `room_control::tests` (peer-a/peer-b budgets), `native_agent::tests::review_capacity_is_per_device_of_a_bridge`.
- **Done 2026-12-13: transfers per device.** Every active file transfer records its authenticated peer HostRef; a departing device's transfers alone are cancelled (`transfer::cancel_peer_transfers`), before its runtime authority is purged. Test: `transfer::join_authentication::a_departing_device_ends_only_its_own_transfers`.
- Remaining by design: Bridge Plans, managed execution and Search require a single peer. Commands without a peer selection resolve a single route or refuse an ambiguous route. A device must pair directly with every device it reaches; nothing is relayed.
- Burn delivers a departure to connected peers on a best-effort basis. A peer that was offline keeps a disconnected copy until its user burns or repairs it; its pin of this device stays, but every request from that copy fails authentication against a burned Bridge.

See the [consolidated physical-device checklist](#physical-device-acceptance-for-stages-l-c-and-p) for the release gate.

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
- Physical three-device testing and native provider execution remain unverified. Release acceptance exercises the local scheduler decision with provider execution disabled.

## 4. Stage P: R5 over the multi-peer collaboration

**Goal:** the same Pre-plan lifecycle for every member. The convener is the only writer of the plan record, as it already is of roster and goal. It decides nothing technical.

### P1–P3. Plan authority, revisions and delivery

The convener numbers proposals and records adoption in the existing Journal. A guest submits its member's proposal to the convener. The numbered entry stores the submission ID, so a retry after restart cannot create another revision. A valid proposal is the proposer's stance. Across Hosts, every other acceptance must name the latest revision and its exact digest. A rejected acceptance is shown only to the author. The convener can adopt a structurally valid latest proposal explicitly.

An invited copy's scheduler waits for the convener's release. Explicit turns started from an ordinary conversation before plan-first release retain their existing local behavior. A plan-first release enters Planning, a later proposal returns the copy to Planning, and only an authenticated adoption enters Implementing. Each Host enforces its planning budget and uses the read-only mode of its local provider while Planning. A pause stays on the Host where the budget ran out. Existing local Pre-plan records, including numbered acceptances without digests, retain their behavior. An existing linked collaboration can still release directly into implementation.

Maris sends plan notices only to the member's owning device. The recipient uses its own approval or automatic grant. A notice from an older phase or revision is retired locally. Pending starts are checked against the current round and local authority before the native turn starts. An old linked client must be upgraded for a plan-first release.

### P4–P6. Progress, dependencies and independence

A report names the adoption under which its turn started. The Host that ran the member checks the relative file SHA-256 or commit in that member's own workspace. The convener uses the owner's Journal report to notify dependents when their prerequisites are reported done. As in local R5, an unverified deliverable remains an attributed claim and the user is told when dependents proceed on that claim. An older report can carry forward only while the assignment remains unchanged. A reassigned task needs a progress report from its new owner.

Maris withholds its progress and deliverable record for an original task from an active independent re-deriver in prompts and the collaboration tool view. After both owners report done, the convener publishes its digest comparison. The convener counts contacts it observed locally. For a remote recipient it points to that Host's message-delivery record.

The convener validates task structure and any known local editing restrictions. Remote execution capabilities stay unknown on that device. Equal relative claims on different Hosts are valid. Claims of different owners on the same remote Host are compared conservatively.

### P6b. Ownership changes

Adoption lists reassignments that must wait. A guest records one `plan_applied` fact after applying the convener's adoption. The convener releases a held task only after every previous Host that could still start it has reported applying that revision. If a Host misses several revisions, the next adoption still accounts for its eligible old assignments. Running turns continue and report against their original revision. Unchanged, ready work can proceed. A member whose only available assignments are held can take local read-only turns to discuss the plan.

A disconnected previous owner can keep a reassignment pending, even after its pin is removed. A hold controls Maris's commitments and start notices, and the local profile when no other task is ready. Running native turns retain their execution profile. File transfer and per-task filesystem permissions are outside this stage.

### Stage P deterministic acceptance

On 2026-12-02 the locked, offline macOS Rust regression passed 1,120 unit tests and one integration test, with 45 ignored. After restoring the existing release write order for local R5 and ordinary linked M4, the final collaboration rerun passed 103 tests with four ignored, including all three Stage P loopback tests. The frontend production build, 90 frontend integration tests and version check passed. These checks used deterministic fixtures and consumed no provider quota.

- Three isolated Host runtimes use the production Room Control router on loopback. Tests cover guest proposals from B and C, digest-bound convergence, local approvals, private stale or wrong-digest refusals, a forged revision refusal, local planning budgets, and replay of the same submission across a convener restart.
- The reassignment test took B off A's route while C and A adopted twice. Unrelated work on A proceeded. C could not start its held work until B applied the current adoption. B's already-running turn reported under its original revision after reconnect.
- A recorded the SHA-256 of C's local result file and the presence of a commit checked in C's repository. B received its dependency notice and completed an independent re-derivation. Its prompt and tool view withheld the original progress and digest until then. The convener recorded the agreement, and equal relative claims on B and C validated.

An adopted plan and each member's progress still use Stage C's direct, per-peer delivery. A missing direct pairing can delay another guest's progress view. Verified facts do not move artifacts. A disconnection can leave copies at different revisions temporarily. Previously released local Pre-plan collaborations stay local. Set up the linked membership before the first plan-first release. The linked Preparing screen keeps direct implementation as its default.

### Same-machine two-instance acceptance (2026-12-03/04, first segment)

This run used two copies of the debug app on one Mac (macOS 26.5, Apple M5). Each copy had its own data folder, identity, bundle id, HOME and CODEX_HOME. They ran over the LAN address of that one machine. Codex was a deterministic fake app server with scripted replies. No provider quota was used. Production data and single-instance protection were untouched. Multi-peer admission stayed off, because a two-device Bridge does not need it. **This is not physical-device acceptance:** the checklist below stays open.

Four defects were found and fixed, each with a regression test:

| Commit | Defect |
|---|---|
| `a5b89f3` | Any relaunch after receiving a file failed in setup with "invalid nonce size". The per-Bridge key migration tried to unwrap the empty key of a received file. |
| `24b8a49` | A Pre-plan guest paused as "did not converge" when its member's last budgeted turn was the acceptance that converged. The convener had adopted the plan. |
| `644bc87` | Every launch revived the original session row that a reconnect had replaced. The Bridge was then titled "3 devices" for one paired device until the peer returned. |
| `70f71b2` | An open Bridge details panel showed the peer as disconnected after it reconnected. |

After the fixes, Rust passed 1,123 tests with 45 ignored. The frontend build and 90 integration tests passed.

| Area | Result | What was seen |
|---|---|---|
| Discovery, code pairing, wrong-code refusal | Passed | The two copies found each other. A wrong code was refused with a message. |
| Device identity | Passed | Each side's fingerprint matched the other's Settings → This device page, and it stayed the same across restarts. |
| Reconnect after quit and relaunch | Passed | Each relaunch reconnected without user action. History and the received file were kept. Collaboration entries had no duplicate ids. Before `a5b89f3`, B could not restart after receiving a file. |
| Text both ways, 3 MiB file | Passed | The received file had the same SHA-256 as the original. |
| Workspace share and trust | Passed | The other device sees the share name but not its path. |
| Remote Native Agent | Passed | A request waits for Accept. Deny runs nothing. Stop sends `turn/interrupt`. |
| Full Access grant and revoke | Passed | Turns start at once while it is on. Revoke needs a confirmation, after which requests wait for Accept again. The share stays. |
| Invite, accept, release | Passed | The guest waits for the convener's release. |
| Pre-plan proposal, digest and refusal | Passed | The guest submits and the convener numbers the revision. A wrong digest is refused only to its author. Planning turns run read-only. A later proposal returns both copies to Planning. |
| Planning budget on the guest | Passed after `24b8a49` | Before the fix, the guest falsely paused. |
| Adoption, progress and dependencies | Passed | The file artifact's SHA-256 and the commit artifact were both checked on the Host that ran the member. The dependency notice reached its owner. Done tasks carried forward to r2. |
| Reassignment with the previous owner offline (two-Host form) | Passed | The convener's user adopted r3 while B was offline. t-c showed "waiting for the previous owner's device". After B relaunched: "Maris-B applied plan r3", then "Reassignment cleared", then "Ready: t-c". |
| Share revocation pauses only its member | Passed | beta paused at the next scheduler pass, not at the moment of the click. An approval given while it was paused started no turn. alpha on A was unaffected. |
| Forget, then fresh-code re-pair | Passed | Forget required a code to reconnect. The convener ended the collaboration link with a notice. The new code paired, and a spent code was refused. The refusal message is generic: "The other device did not answer". |
| Workspace-release safety | Passed | The member folders hashed the same before and after revocation, Forget and re-pair. Nothing was moved. |

### Same-machine three-instance acceptance (2026-12-04, second segment)

Three copies (A, B, C) ran with the same isolation as above. A, B and C used a development build with admission enabled, except where the production bundle was used on purpose. A fifth defect was found and fixed:

| Commit | Defect |
|---|---|
| this commit | In a Bridge of three, trusting a device saved it under the name of the device paired last. C trusted A's correct fingerprint, but saved it as "Maris-B". The paired-device list prefers that label. The name now comes from that device's own session row (`storage::bridge_peer_device_name`). |

| Area | Result | What was seen |
|---|---|---|
| Live check of `644bc87` | Passed | B relaunched alone after a reconnect. It showed "Maris-A · Not reachable" with one disconnected row; the older rows stayed stale. |
| Live check of `70f71b2` | Passed | With B's Bridge details open, A's row went from "Member · disconnected" to "Connected now" without reopening. When C joined, the open panel also changed to three devices. |
| Production build refuses a third device | Passed | Dev A opened an Add a device code. A was then relaunched on the production bundle with the same data. C entered the valid, unexpired code: "No device on this network answered for that code". A kept one pin, and C had no Bridge. The production details show no Add a device section. Control: A was relaunched on the dev build and C joined with the same code. |
| Add a device, then a direct B–C pairing | Passed | B showed a code and C entered it in its own details. All three saw the other two connected. |
| Per-device trust and shares | Passed after this fix | B shared AcceptB with A only. C trusted A after a fingerprint match and shared AcceptC with A. Each share lists only its own device. |
| Convener end | Passed | Ending the earlier collaboration on A turned its members into ordinary conversations. A's folder could then join a new collaboration. |
| Three-Host Collaboration and Pre-plan | Unverified | Not reached. Background Maris windows do not paint dialogs: their entry animation stalls while the window is covered. Full-screen control kept losing the front to another app. |
| Burn with a connected peer and with the peer offline | Unverified | Not reached in this segment. |
| Workspace release with a command left running | Unverified | The fake Codex can now leave a detached `sleep` reported as started and never finished (the `bg` flag). It has not been run in the app. |

### Same-machine three-instance acceptance (2026-12-04, third segment)

This segment resumed from `d05beb6` with the same copies, isolation and fake Codex. A, B and C ran a development build with admission enabled. The gate was set only for that build and restored afterwards. No passed scenario was repeated and no provider quota was used. Two more defects were found and fixed:

| Commit | Defect |
|---|---|
| `c97a4a9` | When a linked device refused a collaboration invitation, the convener resent it forever without telling anyone, and every later entry for that device waited behind it. The receiver's `collaboration_refused` 409 had no entry in the delivery table, so the sender read it as a replay. The refusal is now classified as Refused. The convener is told once, the invitation is still offered (the refusal can pass), and it no longer holds back later deliveries. The trigger was B, which still had a guest copy that kept AcceptB's conversation in another collaboration. |
| `e09f459` | In a Bridge of three, the Inbox labelled every received item with the Bridge's peer name, which is the device paired last. B showed A's items as "From Maris-C". Each received item now records the device whose authenticated session delivered it: the logical host ref and that device's own name, for texts and for files. Items from before this change keep both columns empty. The Inbox names only their Bridge and never infers a sender from the legacy peer name. |

| Area | Result | What was seen |
|---|---|---|
| Device-name fix (`d05beb6`) in the app | Passed | C's trusted row for A's fingerprint was labelled "Maris-B" before the fix. After re-trusting on the fixed build it is "Maris-A". The Bridge-level name stays the last-paired device, as designed. |
| Three-Host Collaboration and Pre-plan | Passed after `c97a4a9` | B left its stale guest copy. B and C then accepted A's trio-plan invitations, and A started it with Plan together first. Each planning turn ran read-only (`readOnly`, no network). Gamma proposed r1 (digest `90f674b5ff4a`). Beta's acceptance with digest `000000000000` was refused only on B: "r1's content is 90f674b5ff4a, not 000000000000". C's Journal shows beta's turn with no refusal. Beta and alpha then accepted with the right digest. "Shared plan r1" was adopted on all three Hosts, and each guest got a local approval prompt. Beta's entries reached C marked "on Maris-B", with no relay through A. |
| Workspace release with a real background command | Passed | Alpha's first implementation turn (not read-only) started a real detached `sleep 1800` in AcceptA and reported it as never finished. A showed: "alpha's turn ended with 1 command its harness never reported finished: `sleep 1800`… Maris does not stop processes". The next turn started in the same folder while the process kept running. File hashes and git HEADs of all three folders matched the earlier snapshot. The process was stopped by hand afterwards. |
| Inbox sender (`e09f459`) in the app | Passed | On the rebuilt dev bundle, the schema migration added the sender columns, and B's two older items kept no sender. A text from A and a text from C showed on B as "From Maris-A · Bridge 6569 5374" and "From Maris-C · Bridge 6569 5374". The older items show "From Bridge 6569 5374". |
| Burn with one peer connected and one offline | Passed | C was quit, then A burned the Bridge while B was connected. A kept no Bridge and no Inbox items. A's trio-plan kept only alpha. B marked A's sessions stale, and the convener's Burn removed B's guest collaboration copy. B's Bridge stayed, with C as its peer. Relaunched C reconnected to B directly. A stayed "reconnecting" with no session, and C kept its guest copy of trio-plan, which it can leave. A text from C reached B, recorded as from Maris-C. |

Final regression on `e09f459`, run locally on macOS: 1,127 Rust unit tests and one integration test passed, with 45 ignored. The version check, the frontend build and 91 frontend integration tests also passed.

Finding, not changed: a guest that is offline when the convener burns keeps its collaboration copy, because the burn notice reaches only connected devices. This matches the two-device Bridge, where an offline peer keeps a disconnected copy.

Still outstanding beyond this run:

- Windows and mixed-version pairs.
- Every three-Host item on separate physical machines.
- Real sleep and wake, and LAN moves.
- The internet carrier and private-network addresses.
- Claude Code and real providers.
- Separate physical machines.

### Physical-device acceptance for Stages L, C and P

**Revised 2026-12-13: only the Stage L items are the gate.** Stages C and P were removed with Collaboration; their items below are kept struck through as the historical record. The exact procedure, with the build, environment and evidence to capture, is in [development](../development.md#physical-acceptance-for-the-desktop-closure). When every L item passes, set `bridge_auth::ADDING_BRIDGE_DEVICES` to `true` in one reviewed change with the evidence.

Use three supported desktop devices, with macOS and Windows represented, isolated data and matching builds for the three-Host checks. Use a development build with admission enabled for those checks (a build with `ADDING_BRIDGE_DEVICES = true`, never shipped). Capture the build, OS, transport, peer identities, expected result and observed result for each item. Production admission stays disabled while this list is open.

- [ ] **L · Upgrade and production pair.** Pair A and B through the ordinary flow. Upgrade a copy with history, a workspace share and Full Access. Verify the labels, history, pinned identities, permissions and reconnect. Repeat the ordinary flow with a mixed-version pair and confirm that production builds do not admit a third device.
- [ ] **L · Pair and reconnect.** Show and renew A's Add a device code, join C, then pair B and C directly. Verify stable existing labels and refusal of invalid, expired and spent codes. Restart C, sleep and wake it, and move it off and back onto the LAN while A and B exchange clipboard items and have work pending. Verify C's fresh authenticated session and continuity between A and B. Repeat using configured private-network addresses and the internet carrier where supported.
- [ ] **L · Isolate authority.** Give B and C different workspace shares and Full Access grants. Confirm that revoking one leaves the other grant and its work active. Exercise forget, departure and fresh-key re-pair per peer. Exercise Burn with connected peers and separately with a peer offline. Verify that the surviving direct link between B and C remains usable.
- [ ] **L · Remembered device.** With C paired with A before (any earlier Bridge), choose **Add C** in A's Add a device. Verify C joins A's existing Bridge without a code or prompt, A's other device keeps its session and grants, C starts with none, and an invitation C cannot complete (C quit) is withdrawn from A after two minutes.
- [ ] **L · Per-device limits.** While B sends a burst of clipboard items and keeps 8 Reviews pending on A, verify C's items and a ninth Review from C are still accepted, and a transfer from C continues when B departs mid-transfer of its own.
- ~~**C · Invite, release and deliver.** Invite B and C from the same collaboration and accept locally. Check invitation withdrawal and decline. Verify one roster and Journal ID, a local approval that waits for convener release, and a separate receipt for each destination. Take B offline while sending entries, then reconnect and verify each entry appears once. Delay B–C pairing in a separate pass and confirm their direct delivery starts once paired.~~ *(retired with Collaboration)*
- ~~**C · Revoke and end.** Revoke one guest's workspace share and check that it alone pauses. Remove or disconnect one guest, confirm the other can continue, and exercise convener end. Verify the unaffected Bridge link and grants separately from the collaboration state.~~ *(retired with Collaboration)*
- ~~**P · Plan and adopt.** On a fresh linked collaboration select Plan together first. Use deterministic Codex and Claude Code harnesses to verify each native read-only profile, the local approval or grant boundary, the same digest and adoption on all three Hosts, and refusal of a stale or wrong-digest acceptance only to its author. Verify the local planning pause and that a guest cannot adopt on behalf of the convener.~~ *(retired with Collaboration)*
- ~~**P · Verify and reassign.** Check C's file digest and a local git commit, B's dependency notice, and a B–C independent re-derivation. Disconnect the previous owner before reassigning its work. Verify unrelated work continues, the new owner sees a hold, and reconnect clears it only after the applied adoption. Keep an old turn running to verify its report still names its starting revision. End with a guest departure.~~ *(retired with Collaboration)*

## 5. Correctness requirements kept

| Requirement | Where |
|---|---|
| Every pin comes from a code or a known-device proof; no trust by introduction | L2 |
| No authority a peer earned reaches another peer of the same Bridge | L3 |
| Departure, forgetting a device and fresh trust affect exactly one peer; Burn affects all | L3, L4, C3 |
| An entry about a member is accepted only from that member's peer, proven in session; nothing is relayed | C2 |
| Roster, goal and plan record have one writer, the convener | C2, P1 |
| Each device implements under an adoption from the convener; copies can lag while disconnected | P2, P3 |
| A revision is numbered once per proposal, across restarts | P2 |
| No scheduled member turn before release | C4 |
| A turn starts only on its own device, under that device's approval or grant | M4 and P3 |
| Nothing reruns; the outbox resends data only | Unchanged |
| No entry is silently stuck | C5 |

## 6. Removed from both proposals

| Mechanism | Proposed in | Why removed |
|---|---|---|
| A mesh of separate pairwise Bridges managed by the collaboration | Claude rev. 2 | Replaced by Stage L. The collaboration sees one Bridge |
| Sealing per arrival Bridge | Claude rev. 2 | One Bridge, one payload key |
| Two-Host scope first, then a separate design for more | Codex | The Bridge becomes multi-peer in Stage L, so the collaboration needs no second design |
| Two-phase adoption commit | Codex | Adoption has one writer. P6b waits for the previous owner only when a task is reassigned |
| Link incarnations, per-origin sequences, general application acknowledgements, watermarks and gap re-requests | Codex | The outbox already sends in author order and stops at the first failure. The receipt is returned after storing. Entries are deduplicated by id. The one non-idempotent effect, numbering, gets P2's guard |
| Per-entry content digests and conflict detection | Codex | Entry ids are UUIDs written once by their author, and only the author's peer can send them |
| Segmented plan snapshots | Codex | A 16 KiB entry bound holds a 6 KiB plan block |
| Readiness and capability fact exchange | Both | The convener sees whether a remote member joined. The guest retains its execution checks and approval |
| Shared waits and cross-device cycle detection | Claude rev. 1 | R3 documents waits as device-local; a liveness feature |
| Artifact exchange, staged copies, private landing | Codex | Nothing in this roadmap moves bytes. Agents use their own channels, and Maris records digests |
| Durable source release holds | Codex | Reachable only with handoff or Movement of a member's folder, which this roadmap does not add. The X4 gate stays the precondition |
| A separate independence data path | Codex | The existing R5 prompt and tool views withhold Maris's deliverable record from the independent member |
| Phase checks for ordinary local turns | Codex | Local R5 keeps its existing user-started behavior. A linked Pre-plan member uses its current round in both collaboration-aware start paths |
| Per-entry settlement of refused entries; persisted declines; one end path | Codex | Visibility and robustness of M4 as it is, not requirements of more peers |
| Wire v2 with author sequence numbers; mesh-complete release gate; folderless invitation; `user` per device; per-device user adoption; attestation across devices | Claude rev. 1 | Already removed in rev. 2; decided otherwise or not needed for correctness |

## 7. Order and size

1. **Stage L** first: it changes authority keys, so it must land and pass the pair regressions before anything uses a third peer.
2. **Stage C** next: collaboration storage and wire. With two devices it behaves exactly as M4.
3. **Stage P** last: R5's handler refactor and the plan wire rules.

Each stage ends with its harness tests. Physical-device acceptance covers the three stages together.

Stage L touches:
- `storage.rs` (schema and migration);
- the pin callers listed in L1;
- `native_agent.rs` (owner, purge);
- `commands.rs` (purge split, fresh trust);
- `bridge_lifecycle.rs` (recovery per pin);
- the Bridge details UI (Add a device, per-peer pairing state).

Stages C and P stay inside `collaboration.rs`, `collaboration/remote.rs`, `collaboration/plan.rs` and the collaboration UI.
