# Maris release scope review

For the first release named Maris (CHANGELOG “Unreleased”, after 2.0.0). Code at `02a000c`, 9 December 2026. Recommendations only; no product code was changed. Builds on [the feature inventory](feature-inventory.md).

**Not ready to tag: 9 release blockers, all physical checks or text corrections. No defect in product logic blocks the release, and the architecture and release scope stay as they are.**

Every gated, experimental, incomplete, unused and inconsistent item from the inventory is classified below (37 items), along with five issues this review found. Each item says whether it is a defect, an evidence gap, intentionally unsupported, a historical design decision or a research instrument.

| Category | Items | Meaning |
|---|---|---|
| Release Blocker | 9 | Must be resolved before tagging. Here that means a physical check that has not been run, or text that misstates consent, authority or what ships. None of the blockers is a defect in product logic. |
| Known Limitation | 7 | Ships as it is, on purpose or for lack of a platform. It is stated to users, and some need a wording fix. |
| Experimental | 5 | Opt-in, developer-only or research-only. Ships unadvertised and stays as it is. |
| Deferred | 7 | Intentionally unfinished. The code stays and the gate stays closed. It is not part of this release and not removed. |
| Dead Code Candidate | 9 | Nothing reaches it. Remove it after the release, or keep it for the reason given. Nothing is removed before tagging. |

## Updates since the review (9 December 2026)

The findings below are kept as reviewed at 02a000c. Since then the text corrections were made (fef3144), Collaboration was retired and replaced by Runs and Sources (see research/continuity-redesign.md), and the remaining code findings were resolved. What still blocks tagging is physical: B1's seven checks, B2 and the Sources acceptance, plus K4's Linux job if Linux is to ship.

| # | Item | Now |
|---|---|---|
| New blocker | Sources physical acceptance | Must. Local and remote Source reads, Detach, remote revocation (switch off, share stopped or expired, device revoked, Burn), Full Access not implying the switch, and notifications, on a paired Mac and Windows PC. Checklist in development.md → Sources validation and physical acceptance. Deterministic tests pass. |
| B1 | Rename release gate not run | The release-note text in release-utils.mjs (gate item 6) now names Maris, and the app's Releases link points at the Maris repository. The seven physical checks remain. |
| B2 | Remote Claude Code and Windows continuation not accepted | Unchanged: physical. |
| B3, B4, B6–B9, K3, K6 | Text corrections | Done in fef3144. |
| B5 | Release notes and README omit Collaborations | Superseded. The CHANGELOG and README now describe Sources and the run settings instead; Collaborations no longer ship. |
| K4 | Linux CI job fails | Unchanged. The job's Rust test step fails on every tag since 1.9.1; its log needs repository admin rights to read, and no Linux machine was available. The macOS and Windows jobs pass. Two timing-sensitive Native Agent tests were fixed (below), which may be among its failures. |
| X3, X4, X5 | Collaboration tools, attestation, metrics | Removed with Collaboration. The commands, the MCP tools and the experiment hooks are gone; the experiment records are kept. |
| D2 | Collaboration across a multi-peer Bridge (Stages C and P) | Removed. Stage L (D1) stays deferred and gated, as before. |
| C1 | Components nothing renders | Removed: CodeDisplay, TrayStatus, OperationTimeline. |
| C2 | Unreachable command and wrapper pairs | Removed from main.rs, commands.rs, tauri.ts and ui_bridge.rs, with what only they used (write_temp_file in storage, a capture helper, the direct-transfer request type). The direct-transfer revision builder stays for tests of the v1 protocol that still accepts such revisions. |
| C3 | Peer link benchmark command | Removed, with the unused outer benchmark function. Test connection's diagnostics path is unchanged. |
| C4 | Display-identity pairing commands | Removed. The readers stay, so rows from older versions still show; the writers remain only as test fixtures. |
| C5 | Modules reached only from tests | Removed with their tests: lib/agentBridge, bridgeDetailPolling, bridgeIdentity, and controlWindowRuntime.test.ts, which no runner included and which imported functions that no longer exist. The Layer 4 runner and its matrix test were updated. |
| C6 | Natural-v1 proposal library | Removed: nothing called it, and the backend's v1 Plan path (Find file) does not use it. The Natural-v2 test still refuses a v1-shaped plan. |
| C7 | ?view= deep link | Removed; nothing wrote it. |
| C8 | Unread setting auto_burn_after_download | Removed from the app's settings. config.json still writes it as false, because Pastey 2.0 requires the field. |
| C9 | Empty local folders | Left as they are: untracked and local, not part of the repository. |
| Found later | Dead Rust code and compiler warnings | The unwired bounded-process runner and Seatbelt profile in host_process.rs (only sandbox-exec's identity and command remain), fields nothing read, and test-only helpers outside cfg(test). cargo check --all-targets now reports no warnings. |
| Found later | Timing-sensitive tests | an_unavailable_conversation_is_never_replaced_by_a_new_one failed under load because tests gave Codex fixtures 50 ms to acknowledge turn/start; it is now 1 s (the product's stays 30 s), and the late-acknowledgement fixtures answer after 1.5 s. The continuation test's 4 s total moved to a direct test of the lock wait. Both pass 128 and 32 parallel runs. |
| Found later | Layer 4 matrix test | It looked for prepare_bridge_departure_delivery, renamed to prepare_bridge_departure_deliveries for Stage L; it failed at HEAD and now passes. |
| Not problems | ui_bridge.rs mentions every command | Moved to src-tauri/src/ui_bridge.rs; the note still holds. |

## Corrections before release

| # | Item | Priority | Action |
|---|---|---|---|
| B1 | Rename release gate not run | Must | Run the seven checks and record the results, as the gate requires. Change the release-note text in release-utils.mjs (gate item 6). |
| B2 | Remote Claude Code and Windows continuation not accepted | Must | Run the seven-step packaged Mac ↔ Windows flow in development.md. If it cannot run before the tag, mark these two entries as preview in the CHANGELOG. Keep the feature in scope. |
| B3 | Full Access consent names only Codex | Must | Text only: say “run Codex or Claude Code” (or “run Agents”) and “Agent tasks” in each of those places. |
| B4 | Settings → Agents says Claude Code is “This device only” | Must | Text only: “Here, or for a paired device in a folder you share, after your Accept or under its Full Access.” |
| B5 | Release notes and README omit Collaborations | Must | Add Unreleased entries for Collaborations: what it is, the automatic-turn limits, execution profiles, Codex network per folder, notifications, and a collaboration across one other paired device. Add the fixes since 27 Nov and a short README paragraph. Say that collaborations across several devices are not in this release. |
| B6 | architecture.md: Claude Code local only | Must | Align the paragraph with Layer 5 → Claude Code conversations. |
| B7 | architecture.md: model and effort “never set” | Must | Say that Maris passes a choice the user makes for the next turn through the Agent's own interface and never stores it. Fix the link. |
| B8 | layer-4-bridge.md: adding a device “not implemented” | Must | Say “built behind a disabled admission gate; a production Bridge holds one other device”, and link the multi-peer roadmap. |
| B9 | layer-4-connectivity.md: relay transfers “not resumable” | Must | Delete “and are not resumable” and point to Layer 1 → Resuming. |
| K3 | No local OS notification on Windows | Should | Before release: on Windows, disable that checkbox and say “macOS and Linux only; use a program on Windows”. Building Windows toasts is later work. |
| K6 | A Bridge holds one other device; pairing a different one replaces it | Should | Before release: relabel it “Show a code for a different device” and the summary “Pair again or replace the device”, so it is not confused with the gated Add a device. |

## Release Blocker

Must be resolved before tagging. Here that means a physical check that has not been run, or text that misstates consent, authority or what ships. None of the blockers is a defect in product logic.

| # | Item | Nature | Finding | Recommendation |
|---|---|---|---|---|
| B1 | Rename release gate not run | Evidence gap | development.md lists seven physical checks for the first Maris release and records none: macOS upgrade, Windows .exe and .msi upgrades, compatibility with Pastey 2.0 devices both ways on the LAN and the internet, Codex originator, release pipeline naming, and refusing to start beside Pastey. Upgrades also run two startup migrations, the per-peer pin table from Stage L and the per-Bridge payload keys. Unit tests cover them, but they have not been checked on a device. The beta release-note text in scripts/release-utils.mjs still says Pastey 2.0. | Run the seven checks and record the results, as the gate requires. Change the release-note text in release-utils.mjs (gate item 6). |
| B2 | Remote Claude Code and Windows continuation not accepted | Evidence gap | CHANGELOG lists “Claude Code on another device” under Added and Windows session continuation under Changed. development.md → Remote Claude Code physical acceptance is “Not yet recorded”. A signed-in Windows continuation run is not recorded, and the live check of model and effort in a Claude Code conversation has not passed (the CLI was signed out). Automated two-Host tests pass. | Run the seven-step packaged Mac ↔ Windows flow in development.md. If it cannot run before the tag, mark these two entries as preview in the CHANGELOG. Keep the feature in scope. |
| B3 | Full Access consent names only Codex | Implementation or text defect | The consent, status and revoke text in FullAccessSettings.tsx (lines 91, 100, 109, 117, 165 and 222) says the other device can “run Codex” and that revoking stops “Codex tasks”. In the code, Full Access also admits remote Claude Code runs and continuations (native_agent/admission.rs; test a_bridge_peer_may_ask_and_waits_for_review_unless_it_holds_full_access), and revoking stops every task the grant admitted (revoke_full_access). The user consents to less than the grant allows. | Text only: say “run Codex or Claude Code” (or “run Agents”) and “Agent tasks” in each of those places. |
| B4 | Settings → Agents says Claude Code is “This device only” | Implementation or text defect | The Claude Code row in AgentSettings (SettingsScreens.tsx) ends with “This device only.” Another device can run or continue Claude Code here, in a folder you share, after your Accept or under Full Access. That is the release's headline addition. | Text only: “Here, or for a paired device in a folder you share, after your Accept or under its Full Access.” |
| B5 | Release notes and README omit Collaborations | Implementation or text defect | The CHANGELOG’s Unreleased section was last edited on 27 Nov (861f299). It has no entry for Collaborations (M1 to M4 and R0 to R6, built 20 Nov to 4 Dec), although Collaborations is ungated in the sidebar and so ships. Also missing are its execution-profile default, Codex network per folder and notifications in Settings → Agents, Inbox sender names (e09f459), and the replaced-session fix (644bc87). The README never mentions Collaborations. | Add Unreleased entries for Collaborations: what it is, the automatic-turn limits, execution profiles, Codex network per folder, notifications, and a collaboration across one other paired device. Add the fixes since 27 Nov and a short README paragraph. Say that collaborations across several devices are not in this release. |
| B6 | architecture.md: Claude Code local only | Implementation or text defect | “Current product boundary” says Claude Code conversations use local execution only and expose no Bridge protocol. Remote runs and continuation exist (start_remote_native_claude_code_task), and the README, the UX doc and Layer 5 say so. | Align the paragraph with Layer 5 → Claude Code conversations. |
| B7 | architecture.md: model and effort “never set” | Implementation or text defect | “Native Host capabilities” says Maris shows the model and effort read only and never sets them. The per-turn picker (AgentTurnOptions.tsx) passes a user's choice to the Agent for one turn. The link target #native-model-configuration-read-only no longer exists. | Say that Maris passes a choice the user makes for the next turn through the Agent's own interface and never stores it. Fix the link. |
| B8 | layer-4-bridge.md: adding a device “not implemented” | Implementation or text defect | Says adding a Host to an existing Bridge is not implemented and that Devices has no add action. Stage L implements it, and production turns it off (ADDING_BRIDGE_DEVICES = false). This is accurate for users but wrong for maintainers. | Say “built behind a disabled admission gate; a production Bridge holds one other device”, and link the multi-peer roadmap. |
| B9 | layer-4-connectivity.md: relay transfers “not resumable” | Implementation or text defect | The Limitations section says large transfers over a relay are not resumable. Layer 1 resume works on every path, and the CHANGELOG announces it. | Delete “and are not resumable” and point to Layer 1 → Resuming. |

## Known Limitation

Ships as it is, on purpose or for lack of a platform. It is stated to users, and some need a wording fix.

| # | Item | Nature | Finding | Recommendation |
|---|---|---|---|---|
| K1 | Internet carrier off by default; first pairing needs the LAN or an overlay | Intentionally unsupported | Across the internet is a device-wide opt-in. Pairing across the internet would need a rendezvous design that does not exist yet. | Keep. Already stated in the README and the connectivity doc. |
| K2 | Contained managed process depends on platform | Intentionally unsupported | macOS only after the sandbox-exec probe passes; Windows through the Codex-derived backend after Host setup; none on Linux. It fails closed and never runs unsandboxed. | Keep. Already in the architecture platform table. |
| K3 | No local OS notification on Windows | Implementation or text defect | notify.rs implements macOS and Linux only. Settings → Agents still shows “Show a notification on this device”, on by default, on Windows, where every notification records “a local notification could not be shown”. The program option works on all platforms. | Before release: on Windows, disable that checkbox and say “macOS and Linux only; use a program on Windows”. Building Windows toasts is later work. |
| K4 | Linux is not a supported release platform | Intentionally unsupported | Unix code paths and a Linux bundle script exist, but the Linux CI job has failed on every release since 1.9.1. Release scope is macOS Apple Silicon and Windows 11 x64. | Keep out of scope. Gate item 6 already says Linux ships only if its job passes. Marking the job non-blocking is optional. |
| K5 | Managed Workers have no network | Intentionally unsupported | The Host network broker exists as its own authority domain, and Workers get no network tool or task egress. This is a deliberate boundary. | Keep. Already stated in Layer 5. |
| K6 | A Bridge holds one other device; pairing a different one replaces it | Intentionally unsupported | With multi-peer off, Bridge details offers “Pair again or pair another device” and a button “Pair another device…”. Pairing a different device purges the shares and tasks the old one had. The copy above explains this, but “another” reads as adding a device. The ellipsis also promises a dialog that never appears. | Before release: relabel it “Show a code for a different device” and the summary “Pair again or replace the device”, so it is not confused with the gated Add a device. |
| K7 | One workspace movement or Return at a time | Intentionally unsupported | A second movement or Return that starts while one is still sending is refused, because the whole transfer window budget is reserved. Stated in the README and Layer 3. | Keep as stated. |

## Experimental

Opt-in, developer-only or research-only. Ships unadvertised and stays as it is.

| # | Item | Nature | Finding | Recommendation |
|---|---|---|---|---|
| X1 | BBRv3 congestion control | Intentionally unsupported | Labelled experimental, available only with Developer tools, and measured only in emulation. | Keep as is. |
| X2 | Fixed transfer grouping and transfer window override | Intentionally unsupported | Developer settings that take effect only with Developer tools. Dynamic grouping and the automatic window are the defaults. | Keep as is. |
| X3 | Collaboration tools over MCP | Research instrument | set_collaboration_tools has no UI. The experiment scripts (X1, X4) turn it on through the IPC dev bridge, and reference.md documents it. Off by default. | Keep the command; it is in use. Leave it out of the release notes, or mention it as experimental. |
| X4 | Attestation of published values | Research instrument | set_collaboration_attestation is command only, off by default, device-private, and used by experiment X3/X4 runs. | Keep, as for X3. |
| X5 | Collaboration Journal metrics | Research instrument | get_collaboration_metrics is command only. It produces the experiments' measurements. | Keep, as for X3. |

## Deferred

Intentionally unfinished. The code stays and the gate stays closed. It is not part of this release and not removed.

| # | Item | Nature | Finding | Recommendation |
|---|---|---|---|---|
| D1 | Multi-peer Bridge (Stage L), with Add a device and Send to several devices | Historical design decision | Implemented and tested in two- and three-instance runs on one machine. A decision on 1 Dec 2026 keeps production admission off until the three-device physical checklist passes; none of its items is checked. | Keep ADDING_BRIDGE_DEVICES = false for this release. Do not remove the code. |
| D2 | Collaboration across a multi-peer Bridge (Stages C and P) | Historical design decision | One roster and Journal, and Pre-plan across several peers. Unreachable while D1 stays gated. | Defer with D1. |
| D3 | A remembered device admitted straight into an existing Bridge | Historical design decision | Listed as pending in the Stage L limits; a known device's signed shortcut opens a new two-device Bridge instead. | Defer with D1. |
| D4 | Drafting a managed Plan from the UI | Intentionally unsupported | The Layer 5 matrix lists Draft discovery and origination, reviewed topology and result projection as unavailable. compose_native_v2_plan has no UI caller; the Device Check self-test composes a Plan internally. | Keep the command as the managed path's API. Not a release item. |
| D5 | Natural-v2 proposals | Intentionally unsupported | compose_natural_v2_candidate, its wrapper composeNaturalV2Candidate and naturalV2Plan.ts are built and tested. They produce proposals only and are unreachable until a provider or PM presentation exists. | Keep. Not a release item. |
| D6 | Capability acquisition confirmation | Intentionally unsupported | A foundation only, by design: it confirms an intent and installs nothing. The command and wrapper have no UI caller, and the frontend integration test asserts its contract. | Keep. |
| D7 | Generic remote capability start | Intentionally unsupported | start_remote_native_capability_task is the capability-neutral entry point that the architecture requires. The app calls the Codex and Claude Code variants instead. | Keep as API. |

## Dead Code Candidate

Nothing reaches it. Remove it after the release, or keep it for the reason given. Nothing is removed before tagging.

| # | Item | Nature | Finding | Recommendation |
|---|---|---|---|---|
| C1 | Components nothing renders | Historical design decision | components/CodeDisplay.tsx and TrayStatus.tsx (from the May 2026 MVP) and OperationTimeline.tsx (July 2026). The 2.0 workspace UI replaced them. | Remove after the release. |
| C2 | Unreachable command and wrapper pairs | Implementation or text defect | create_direct_file_transfer_bridge_plan, refresh_selected_peer_capabilities, get_room_control_session_context and write_temp_file, with their wrappers. Outside main.rs, the only reference is the dev bridge's mirrored handler list in collaboration/ui_bridge.rs. delete_temp_file is still used. | Remove after the release, from main.rs, tauri.ts and ui_bridge.rs together. |
| C3 | Peer link benchmark command | Historical design decision | The run_peer_link_benchmark command has no caller; Test connection goes through run_bridge_device_diagnostics. The inner run_peer_link_benchmark_for_endpoint is still used. | Remove the command only. |
| C4 | Display-identity pairing commands | Historical design decision | pair_bridge_peer, revoke_bridge_peer_pairing and mark_bridge_peer_pairing_rotation_required are the only writers of bridge_durable_identities. Authenticated SPAKE2 pins replaced them; Layer 4 calls that table display metadata only. | Remove the three commands after the release. Keep the readers, so rows from older versions still show. |
| C5 | Modules reached only from tests | Historical design decision | lib/agentBridge/index.ts, lib/agentBridge/bridgeDetailPolling.ts and lib/bridgeIdentity.ts. tests/layer4ValidationMatrix.test.ts requires the bridgeDetailPolling test to stay in its runner. | Remove together with their tests and the matrix assertion, after the release. |
| C6 | Natural-v1 proposal library | Historical design decision | lib/ai/index.ts and naturalV1Plan.ts are reachable only from tests. Layer 5 says Natural-v1 “remains intact for the v1 compatibility path”. | Keep until v1 is retired by an explicit decision. |
| C7 | ?view= deep link | Implementation or text defect | WorkspaceV2 reads ?view= at start, but nothing in the app, tray or tools writes it, and its list leaves out Collaborations and Settings → This device. | Low priority: remove it, or add the two routes if a tool will use it. |
| C8 | Unread setting auto_burn_after_download | Historical design decision | Removed from view because the Host never reads it; the stored value is kept. | Keep, so stored configurations still load. Remove only with a config migration. |
| C9 | Empty local folders | Historical design decision | legacy/microduck-gate-b and native/microduck (holding only .claude) exist on disk but are not tracked by git. | Delete locally if unwanted. No repository change. |

## Not problems

| Looks like | Why it is fine |
|---|---|
| collaboration/ui_bridge.rs mentions every command | It mirrors the app's whole handler list for the browser dev bridge. That is not use, and not a reason to keep a command. |
| Internal names still say pastey | Deliberate: protocol ids, data paths and the bundle id stay pastey for compatibility with Pastey 2.0 (architecture.md). |
| Collaboration tools, attestation and metrics have no UI | They are research instruments that the experiment scripts drive through IPC (X3 to X5). |
| The managed Plan path has no drafting screen | Recorded as intentionally unavailable in the Layer 5 capability matrix (D4). |
| Multi-peer code ships turned off | A recorded decision (1 Dec 2026) pending a physical checklist. Leaving it gated is the scope (D1). |

## Method

Each item was checked again in the code. Callers were traced across `src`, `src-tauri`, `tests`, `tools`, `scripts` and the experiment records in `artifacts/experiments`. The gate constants, config defaults and platform `cfg` branches were read. User-visible text was compared with the backend's actual authority. The release gate and acceptance records were taken from `docs/development.md`, and release-note coverage was compared with the commits since the CHANGELOG was last edited.
