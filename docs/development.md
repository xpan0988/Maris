# Development, validation, and release

This document describes how the current cross-device Agent execution substrate is built and validated. Architecture belongs in [architecture](architecture.md), native Agent and file contracts in [Layer 5](layers/layer-5-agent.md), and concrete identifiers/configuration in [reference](reference.md).

## Setup and builds

```bash
npm install
npm run tauri:dev
```

Use `npm run tauri:dev-fast` only for local transfer-throughput work. Build the frontend with `npm run build`, a desktop package with `npm run tauri:build`, and a checked package with `npm run build:checked`. Linux release hosts use `npm run build:checked:linux`. Windows release hosts use `npm run build:checked:windows`; it checks the version, builds the installers, and audits the bundle. Windows SemVer prereleases build NSIS; stable versions build NSIS and MSI.

## Validation stack

Run:

```bash
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo check --manifest-path src-tauri/Cargo.toml --bin pastey
cargo check --manifest-path src-tauri/Cargo.toml --bin pastey --profile dev-fast
cargo test --manifest-path src-tauri/Cargo.toml -- --nocapture
cargo check --manifest-path src-tauri/Cargo.toml --tests --target x86_64-pc-windows-gnu
npm run build
npm run test:frontend-integration
node scripts/run-layer4-validation-matrix.mjs
node scripts/run-transfer-planner-tests.mjs
npm run check:version
git diff --check
```

Some Rust tests bind local TCP ports and open a PTY; a sandboxed shell must allow both or those tests fail with `Operation not permitted`. The Windows cross-check requires the GNU target and MinGW toolchain. It proves compilation, not native Windows confinement, safe-open behavior, machine setup, packaging, or physical E2E.

## Transfer and Layer 4 validation

Transfer planner scenarios can also be replayed with:

```bash
node scripts/replay-transfer-planner-scenarios.mjs
```

The generated transfer fixture corpus is documented in [tests/fixtures/transfer-corpus/README.md](../tests/fixtures/transfer-corpus/README.md). Generated payloads are local-only and must not be committed.

For a single-machine dual-instance smoke, create/join a Bridge and exercise selected-peer ordinary data, Room Control, Search/Transfer Review & Run, disconnect/reconnect, and Burn.

The internet carrier's contract ([Connectivity](layers/layer-4-connectivity.md)) is tested in `connectivity::tests`: two real Hosts from the Room Control pair harness (production room routers on loopback) joined by the in-memory carrier, covering card validation and pinning, per-Bridge stream admission, reconnect and `/join` through the tunnel, a session surviving a carrier outage and a path change, a continuation running once across an outage, and revocation by Burn, forgetting a device and re-pairing; plus one test of real iroh QUIC on loopback with relays off (unpinned key refused, pinned key carries streams both ways). They bind loopback sockets:

```bash
cargo test --manifest-path src-tauri/Cargo.toml --bin pastey connectivity::
```

These automated checks run on Windows but do not exercise NAT traversal, relays or separate networks. For a physical regression check, pair the devices on the LAN, enable Across the internet on both, then put them on separate networks. Check the reported path, reconnect, run Codex remotely and verify the outcome after an outage without resending the turn. Use [net-probe](../tools/net-probe/README.md) to isolate the raw path from the Bridge.

The pairing and authenticated transfer regression suites also use loopback sockets:

```bash
cargo test --manifest-path src-tauri/Cargo.toml --bin pastey -- bridge_auth join_authentication discovery:: bridge_lifecycle:: storage::tests::a_pairing_code storage::tests::a_pinned_peer commands::tests::a_code_pairs
```

## Automated, local, and physical evidence

- The `remote_file_readiness_` tests check the requester’s stored vote over encrypted loopback for a missing root, an unavailable Transfer route and a ready destination. The route case adds a third Host reachable only by the requester.
- `legacy_execute_is_refused_on_the_request_channel_before_any_attempt` uses two current Host runtimes over encrypted loopback. It checks a v2 Execute review, the refusals of readiness and direct start, the recorded readiness reason and the absence of an attempt. Interoperation with a packaged Pastey 2.0 peer remains unverified.

- Rust and TypeScript tests cover Bridge file plans, immutable correlation, whole-Plan readiness, replay, exact Transfer receipt, cancellation/revocation races, restart, and Burn.
- A local dual-instance run covers desktop wiring, current-session Room Control, ordinary Transfer, and protocol interaction on one machine. It does not prove independent physical Hosts, LAN failure behavior, or native Windows.
- Source-level Native Agent reliability and deterministic two-Host state validation are complete. The test-only pair harness uses two independent durable Host states; it does not exercise physical machines.
- **2.0.0 release evidence.** The release owner reported packaged Mac ↔ Windows runs covering a Bridge across separate networks (home Wi-Fi and phone hotspot), remote Windows Codex from the Mac, Host identity and the secure session, unattended Full Access, connection and Agent recovery, and Developer Mode recovery. The per-step records are not in the repository. A separate Mac → Windows run found and inspected a Codex Desktop thread, refused to continue it while held, and continued it in place once the Codex clients were closed.
- **Subsequent physical acceptance.** The maintainer confirmed end-to-end Native Workspace Movement, result Return and Apply, and Full Access while Windows is locked. There is no per-case record here to establish specific builds, directions, timings or failure-matrix results for those runs. Relay-only operation and sleep/wake are outside these recorded results.
- **Local Claude Code Conversation.** On macOS, signed-in Claude Code 2.1.317 passed new and follow-up turns, Stop, and cleanup after Maris was killed, through the production start method and the built lifeline. The tests did not drive the packaged UI or IPC. A separate headless probe exercised interruption and cleanup with a real tool call. On Windows 11 with 2.1.319, signed-in adapter runs covered a new conversation and its follow-up, Stop with a real tool process, and process cleanup after Maris was killed. A debug app run also exercised the local flow and untrusted-workspace refusal through the real WebView and IPC; the folder picker and interactive trust prompt were not driven there. A paired Mac's view of a Windows Host with Claude Code enabled was not run in that record; local-only advertisement and admission are covered by the automated checks and Core's no-peer-protocol rule.
- **Remote Claude Code (Mac → Windows).** Automated: the two-Host Room Control pair test (`windows_claude_code_runs_and_continues_for_the_mac_only_after_accept`, real room router on loopback, fixture Claude Code on the "Windows" Host) covers a new conversation and an existing-session continuation in a shared folder, each only after Accept and run once, Deny, a held session refused with nothing sent, and an unshared reference refused before Review; unit tests cover Full Access admission, share switches, marker, held/rival/concurrent-writer cases and option validation. Live on macOS with signed-in Claude Code 2.1.318 through the production lifecycle and lifeline: an existing session Maris did not create was continued in place with `--model haiku --effort low` (same session file, earlier context recalled, discovery then read `claude-haiku-5-5` / `low` where it read `claude-opus-5-5` / `medium` before), and a session held idle by another headless run was refused naming the holder with nothing written. The model and effort choice in an ordinary conversation (first turn and follow-ups) is covered by fixture tests and the two-Host test; its live check (`installed_claude_code_conversation_applies_a_chosen_model_and_effort_in_one_session`) has not passed yet: the installed CLI was signed out when it ran. Not yet run: any of this on Windows, signed in, and the packaged Mac ↔ Windows flow (see [Remote Claude Code physical acceptance](#remote-claude-code-physical-acceptance)).
- **Native model picker and Codex model control.** Automated: catalog parsing, bounds, path redaction and option checks (`model_catalog::tests`); a Codex conversation with a chosen model and effort in one thread, a follow-up without a choice, an unlisted model and an unsupported effort refused before `turn/start`, and an effort judged against the reopened thread's model after a restart (`a_codex_conversation_runs_a_chosen_model_and_effort_in_its_own_thread`, scripted app-server); the same for continuing an existing thread (`a_chosen_model_and_effort_reach_the_same_thread_only_when_codex_lists_them`); the v1/v2 inputs carrying a choice only when made, and every applying capability advertising `pastey-native-session-options-v1`; the remote `models` answer, refused without Agent requests, with no path or Claude Code account data in it (`a_hosts_models_go_only_to_a_device_that_may_run_agents_there`); and the frontend picker wiring and effort filtering (`tests/frontendIntegration.test.ts`). Live on macOS with Codex 0.163.0 (`installed_codex_lists_its_models_and_runs_a_chosen_one_in_one_thread`, production adapter, not the packaged UI): `model/list` read through Maris's reader; a conversation begun with `gpt-6-astra` / `low` recorded both in its thread; a follow-up without a choice kept them and its context; an unlisted model was refused with the thread unchanged; after a restart the same thread took `medium`. Live with Claude Code 2.1.318 (`installed_claude_code_lists_its_models_and_a_listed_one_runs`): the catalog was read with no session written. Its second half, running a listed entry as `--model`, could not run: the CLI reported itself signed out. Not yet run: the picker in the packaged app, any of this on Windows, and a remote Mac ↔ Windows model choice on real devices.
- **Windows Codex Stop.** Merged in `8b7288e`. The Windows fixture suite passed, and a signed-in adapter test with Codex 0.163.0 confirmed the sandboxed command was gone when Stop was reported and the next turn resumed the conversation. That record does not cover the packaged app, the bundled desktop Codex or the restricted-token sandbox.

## Native Agent focused validation

### Desktop acceptance matrix

**Maris 2.2.0 desktop, based on `54025df`.** Commits `bde9c7d` and `0996e63` add DSH and Claude Code movement. Keep remote DSH, remote Claude, cross-device Sources and movement with Sources in Preview. No second physical Host was available for this pass. The historical [2.1 LAN record](#maris-21-release-gate) and [earlier physical reports](#automated-local-and-physical-evidence) cover different builds. Companion is unchanged.

| Scenario | Implementation | Automated coverage | Installed CLI with scripted inference, one Mac | Physical devices | Prior live models | Remaining limit |
|---|---|---|---|---|---|---|
| Local execution | Codex, DSH, Claude Code | Native adapters, admission, folder occupancy, session readers | All three ran shell tools and continued. Claude Stop and DSH process loss recovered in the same session. DSH rejected stale selection and pending input. | Local Mac. No Windows CLI run this pass. | [Codex and Claude](#repeatable-continuity-comparison), [DSH and Codex](../artifacts/experiments/relay-live/README.md) | No new account, model quality or usage-limit checks |
| Local Handoff and Sources | All six directed pairs | Sources grants, lineage, MCP, Detach. Additional Claude transcript fixtures exercise the read service only. | DSH ↔ Claude and Codex ↔ DSH each read two original turns, applied a correction to two files, ran tests and repeated them in the same destination session. Original history unchanged. Read refused after Detach. | One Mac. No second machine needed. | GPT ↔ Claude [multi-file runs](../tools/native-session-handoff/repository-2026-12-22.csv) and GPT ↔ DeepSeek [desktop recording](../artifacts/experiments/relay-live/README.md) | No live-model DSH ↔ Claude claim |
| Bridge | Existing two-device pairing, authority, reconnect and Transfer | Layer 4, room control, join authentication, transfer and failure tests | Encrypted loopback in the runtime tests. Two Mac processes paired by code through the desktop UI, reconnected after restart and transferred workspaces. Bridge itself needs no CLI. | 2.1 Mac ↔ Windows LAN reconnect and bidirectional Share. Earlier packaged WAN, pairing, authorization and recovery reports. | Not required | First WAN pairing without prior LAN pairing, relay-only and sleep/wake remain open |
| Cross-device Handoff and Sources | Read-only local, shared and relayed Sources | `a_mac_turn_reads_a_windows_session_only_while_windows_lets_agents_read`, remote reader scope and revocation tests | DSH ↔ Claude via Continue with… in the desktop UI and in the runtime pair. Each receiving CLI read S1 through the requesting Host. Separate relay probes rejected an unrelated task and confirmed Detach before reattachment and Accept. | Pending | No physical cross-device model evidence for these routes | Same OS and temporary CLI stores. Separate-device share revocation during generation pending |
| Remote shared folder | Accept or Full Access, task status, Reconcile, Stop and continuation | Runtime pair and Full Access tests, including denial and reconnect | Both CLIs edited shared folders after UI Accept and resumed after UI Stop. Reconcile queried a completed task. Follow-up retained its session. Revoking Full Access interrupted a waiting turn. A new Accept resumed that session and reran checks. | Earlier remote Codex and locked Windows Full Access reports only | Earlier remote Codex report. No new model call. | No physical outage or Windows DSH/Claude recovery. Reconcile of a completed task does not simulate a lost receipt. |
| Workspace movement | Explicit desktop Agent, one fresh turn per copy, optional Sources, Return and unchanged-source Apply | `movement_binds_the_selected_conversation_adapter_and_rejects_substitution` plus [pair harness](#native-workspace-movement-regression-checks) for restart, conflict, retry and duplicate Apply | Both DSH and Claude passed desktop UI Review → Accept → Return → Apply. In the runtime pair both received encrypted copies with Sources, waited for Accept, rejected duplicate Accept, edited two files and returned them. Requester verified both files and its applied receipt. An accepted copy with untrusted Claude project settings failed before the turn. | Historical Codex movement, Return and Apply only | No new model check. Historical physical report lacks per-case model details. | Physical DSH/Claude Return and Apply pending. Conflict and duplicate Return use deterministic fixtures. |

**Desktop UI on one Mac, 28 December 2026.** Two separate app bundles ran the debug binary with the normal built React UI, separate app data, HOME, CLI histories and offline inference endpoints. macOS accessibility actions drove the actual controls and system folder picker. This run used no replacement page or direct IPC driver. A requested the work and B executed it in both Agent directions.

- A created a Bridge and B joined with its code. B verified A’s fingerprint and enabled only Sessions and Agent requests for SharedClaude and SharedDSH. Excerpts and remote Agent reads of those folders stayed off. The pair reconnected after both processes restarted. A request still awaiting Accept when the first test window ended left SharedDSH unchanged. A submitted a fresh request after restart.
- On A, DeepSeek and Claude each created a native session with a second-turn correction. For each origin, Continue with… selected the other Agent on B. The destination received S1 and a task without the correction. Both native histories recorded MCP reads, the correction and successful shell checks.
- Both shared folders passed Accept → PASS → Detach S1 → follow-up PASS → Stop during execution → Stopped → new Accept → PASS. Each folder’s native transcript contained the original request, follow-up and post-Stop check together. Full Access stayed off in this UI run. Its revocation was exercised separately below.
- Both Sent from this device runs passed Review → Approve and send → Accept → completed. Initially A showed “agent running” before Accept and retained future-tense Review text after Apply. After the display fix, both routes were repeated from pending files. A showed “Waiting for a result” while B still had Accept and Deny, then named the local folder where the result was applied. Independent checks found `sentinel violet` in both files and `TEST_OK` in all four folders, including both migration reruns. The frontend suite passed 93 tests and both frontend and desktop debug builds passed.

These observations cover the normal interface in a local debug build. Signed distribution packages, Windows and a second physical machine remain unverified in this run.

**Earlier two-process IPC check on one Mac, 28 December 2026.** At `c5add5d`, two debug Maris processes (PIDs 82535 and 82625) used separate temporary app data, HOME, CLI histories, workspaces and loopback Messages servers. A temporary WebView page drove the registered Tauri commands. A created a Bridge, B joined by code, trusted A and shared a folder. A requested all runs and B executed them. Both Agent directions passed in both locations, for four handoffs. DSH and Claude Code used the offline inference adapters described below.

- A created a native session with a second-turn correction. B read the two turns via S1 and ran the shell test. A separate conversation had no attached Sources. Detaching S1 left the original grant list empty.
- For each movement, A checked the target Agent and approved the proposal. B accepted the task. A observed completion and verified both returned files contained `sentinel violet`.
- For each shared folder run, A reconciled the completed task and continued the session. B revoked Full Access while a turn was waiting. A observed cancellation. B accepted a new prompt and the tests passed with the same destination session ID.

The run ended with `PASS pair` and exit code 0. This one-off check exercised desktop IPC across separate processes. It did not exercise the production UI, a Windows host, two physical machines or WAN. The repeatable runner below covers the same core workflows within one process.

**Local regression, 28 December 2026.** The final macOS four-thread Rust run passed 922 tests with zero failures and 47 ignored. The dedicated offline test passed separately in 84.49 seconds. The focused Native Agent run passed 340 tests with 18 ignored. The launch-argument integration test, Layer 4 validation matrix, 63 transfer planner tests, Rust formatting, frontend build and version consistency passed. Windows GNU `cargo check --tests` passed with 16 warnings, mostly unused test helpers. Vite warned about chunk size. Windows execution and CI were not run. The first full macOS suite exposed an assertion comparing a snapshot under `/var` to a root under `/private/var`. Canonicalizing both sides fixed the test without changing snapshot storage.

**Earlier component checks.** The frontend integration suite passed 93 tests, including the selected Agent in Review before a task status arrives and loss of the approval action when disconnected. A temporary headless Chrome harness rendered the production React components with mock IPC and controller callbacks. Both directions passed Continue with… → Windows → Sent from this device, including the source provider, target Agent, conversation ID and folder. Separate draft clicks verified Send → Review → Approve and send for DSH and Claude. These are component checks. Packaged Tauri interaction across two devices remains open.

**Reproduction.** From the repository root on macOS, build the frontend first. Install Codex and Claude Code on PATH and pass the absolute DSH path. The Rust build uses offline dependencies. The ignored test runs separately from the default suite.

```sh
npm run build
python3 -B scripts/test-dsh-offline.py "/Applications/DeepSeek Harness.app/Contents/Resources/runtime/cli/bin/dsh"
```

The [runner](../scripts/test-dsh-offline.py) launches [offline_native_handoff](../src-tauri/src/room_control/runtime_pair_tests/dsh_offline.rs) with a temporary HOME, a fresh configuration for each engine, an environment allowlist and disposable workspaces. The two Host runtimes have separate databases and share the test process's CLI homes. The second Host's name in the harness does not identify its OS. The real engines execute tools, persist native history and make MCP requests. Replies at the inference boundary are scripted.

- Codex CLI 0.170.0 uses a loopback Responses provider. Bundled DSH 0.3.0-rc.2 uses [its local stream hook](../scripts/dsh-offline.mjs) and native tool sandbox. The [2.1.0 checks](../.github/release-notes/v2.1.0.md) also covered rc.4 on the older routes.
- Claude Code 2.1.337 uses a dummy key and `ANTHROPIC_BASE_URL` for a [local Messages endpoint](../scripts/claude_offline.py). See Anthropic's [gateway guide](https://code.claude.com/docs/en/llm-gateway-protocol). The launcher limits Claude and its children to loopback and local sockets with macOS sandbox-exec. A test-only settings file allows the three exact fixture shell commands. No trust entry is created. A process-wide sandbox prevented DSH from installing its own sandbox, so the additional network policy applies to Claude alone.
- Keep the [adapter permission rules](layers/layer-5-agent.md#deepseek-harness) in force. No production permissions, paid inference, release or tag changes were needed.

### Focused Rust checks

The Native Agent path has focused Rust coverage in `native_agent`, `commands`, `room_control`, `transfer`, `storage`, and `host_runtime`. Run the available module tests with:

```bash
cargo test --manifest-path src-tauri/Cargo.toml native_agent -- --nocapture
```

These tests cover Host-native session reuse and terminal-success handling, capability-neutral adapter dispatch and opaque payload handling (including a test-only `fake.longjob.v1` adapter), immutable Local/Bridge task ownership and Bridge-bound cancellation, executor-side admission and one-shot Review for direct invocation and received workspaces, authenticated remote task correlation and cancellation, requester-reviewed workspace movement, transfer metadata validation and final-acknowledgement ambiguity, source ownership and revalidation, restart-safe recovery projection, monotonic lifecycle/replay handling, Bridge Burn authority purge, durable conflict retention, and exact current-session Room Control handling. `npm run test:frontend-integration` additionally checks that unresolved movement blocks a new run while Reconcile, Stop, and result-Return repair stay reachable, and that the executor Review banner offers only Accept or Deny over a projection without invocation input. They are local automated evidence, not physical multi-device proof.

Live tests against the Codex installed on this machine are ignored by default, because they need an installed, signed-in Codex and use the account's model quota. On a Mac with only the ChatGPT desktop app, they use its bundled Codex:

```bash
cargo test --manifest-path src-tauri/Cargo.toml --bin pastey installed_codex -- --ignored --nocapture
```

- `installed_codex_is_discovered_with_its_backend` reports which installation Maris selects.
- `installed_codex_runs_a_bridge_task_with_its_requesters_approval` runs a Bridge task from a verified requesting device under a read-only sandbox, so the write needs that requester's native approval through `submit_native_decision`.
- `installed_codex_modifies_a_disposable_original_workspace_and_reuses_its_session` runs two local turns in one session. It runs with `approval_policy="never"` and `sandbox_mode="workspace-write"`, because a local task's native approvals cannot be answered from Maris.

The last two pass their settings through Codex's own `-c` flag for that run only; the user's configuration is unchanged. They work in disposable folders.

Read-only session discovery has a live check against this Host's real Claude Code and Codex sessions. It defaults to this checkout as the workspace; set `PASTEY_SESSION_WORKSPACE` to another folder. It starts, resumes and changes nothing, and prints statuses and evidence with titles reduced to their length:

```bash
cargo test --manifest-path src-tauri/Cargo.toml --bin pastey installed_sessions_are_discovered_and_inspected_read_only -- --ignored --nocapture
```

Remote session reading has a deterministic two-Host check without sockets. In it, the Mac's query passes the Windows Host's Room Control validator, Windows resolves the Mac's permission from its own storage and answers from a real Claude Code store, and the answer passes the Mac's validator into its outstanding query. Run it with `cargo test --manifest-path src-tauri/Cargo.toml --bin pastey native_session_pair_tests`. It does not exercise the HTTP transport, a running app, or Windows.

Full Access has unit tests (`full_access`, `session_read_access`, the `full_access_*` and landing tests in `native_agent`, the Developer Terminal tests) and a two-Host check over the real room router and Room Control: the Mac opens a Windows folder by path and continues a Codex thread with no Review on Windows, a terminal opens without Accept, and revoking ends both. The terminal tests need a PTY, which a sandboxed shell may refuse:

```bash
cargo test --manifest-path src-tauri/Cargo.toml --bin pastey full_access
```

The automated pair uses neither a packaged app nor a native Windows session. For physical use and regression setup, see [Unattended Windows readiness](reference.md#unattended-windows-readiness).

### Timing-sensitive tests

The 2.1 freeze check observed three probes instead of two in `bridge_lifecycle::tests::a_lost_probe_does_not_make_a_connected_session_unavailable` in a six-thread run. The isolated rerun passed. The subsequent four-thread run passed 920 tests and one launch-argument integration test, with 47 ignored. Both supported DSH versions passed the separate offline runner. The retry policy and the assertion are unchanged.

If the Room Control burst test fails on its query/answer counts, rerun it alone on an idle machine. Its shared projection can unblock callers before the final answer reaches the requester, so a count mismatch at that instant does not by itself prove loss or replay.

```bash
cargo test --manifest-path src-tauri/Cargo.toml --bin pastey -- --exact room_control::runtime_pair_tests::a_burst_beyond_the_budget_is_refused_cleanly_and_recovers
```

Native Agent tests use shell-script fixtures in place of Codex. Unit tests give a fixture 1 s to acknowledge `turn/start` (installed Agents get 30 s); at 50 ms, a loaded machine turned ordinary acknowledgements into unknown outcomes. Fixtures that test a late acknowledgement answer after 1.5 s, so keep the bound below that. Do not time a whole turn or continuation in a test: assert the outcome, and time only the step in question, as `own_holds::tests::a_released_lock_left_behind_is_not_waited_out` does.

### Claude Code live validation

The separate Claude Code background-session continuation has a live check on macOS. It uses the installed, signed-in Claude Code and a little of its quota. In `src-tauri/target/claude-s2-live` it creates a fresh session, continues it through Maris's Native Agent lifecycle, and then shows that a session a foreground run holds is refused without anything being sent:

```bash
cargo test --manifest-path src-tauri/Cargo.toml --bin pastey installed_claude_code_continues_an_unheld_session_and_refuses_a_held_one -- --ignored --nocapture
```

Two more live checks kill a separate Maris process (this test binary) with SIGKILL while Claude Code runs a continuation. They then reopen its database:
- the task must read "outcome unknown" while it holds its folder and session, and then be observed to its real end;
- or, when stopped, it must be confirmed through Claude Code's registry.

Run them one at a time, from a clean environment: a shell inside a Claude Code session passes its host variables to every child `claude`.

```bash
env -i HOME="$HOME" USER="$USER" PATH="$PATH" TMPDIR="$TMPDIR" LANG=en_US.UTF-8 cargo test --manifest-path src-tauri/Cargo.toml --bin pastey installed_claude_code_ -- --ignored --nocapture --test-threads=1
```

That filter also selects the Claude Code Conversation checks, the headless existing-session check (an existing session continued in place with a chosen model and effort, then a held session refused) and the conversation options check (a conversation begun with a chosen model and continued with a chosen effort stays one session, read back through discovery). Before running it, build the real lifeline with `cargo build --manifest-path src-tauri/Cargo.toml --bin pastey`. The Conversation checks exercise:
- a conversation and a follow-up that remembers it;
- Stop during a turn;
- a Maris process killed with SIGKILL during a turn: Claude Code must end without anyone stopping it, and the restored task must never read failed.

They use disposable folders under `src-tauri/target/`. Open the checkout in Claude Code and grant its own workspace trust before running tests that write project settings.

On Windows, the Claude Code conversation adapter has its own suites. They run real Windows processes in the product's Job Object (a fixture `claude.cmd` with PowerShell `-p` runs, `ping`, `conhost`), and no Claude Code:

```powershell
cargo test --manifest-path src-tauri/Cargo.toml --bin pastey -- claude_code::job:: conversation::windows_tests --test-threads=4
```

For the Windows live checks, use a fresh PowerShell outside any Claude Code session. Install the standalone CLI (2.1.319 or later), sign in, and check `claude --version` and `claude auth status`. Run from a disposable checkout trusted by Claude Code. The live checks use the account's model quota. The Stop and crash tests grant only `Bash(ping:*)` in their disposable folders' own Claude Code settings so they can observe a real tool process.

```powershell
cargo test --manifest-path src-tauri/Cargo.toml --bin pastey installed_claude_code_conversation_ -- --ignored --nocapture --test-threads=1
cargo test --manifest-path src-tauri/Cargo.toml --bin pastey windows_stop_tests
cargo test --manifest-path src-tauri/Cargo.toml --bin pastey installed_codex_stop_ends_the_command_the_turn_ran -- --ignored --nocapture
```

The last two commands check Windows Codex Stop. The ignored Codex test requires a signed-in Codex installation with its Windows sandbox set up. For isolated diagnosis use the [Codex Stop probe](../tools/codex-stop-probe/README.md).

### Remote Claude Code physical acceptance

The Windows preflight found Claude Code 2.1.319 signed out. The fixture checks cover both authentication states. Live acceptance remains pending. Run on the Windows Host first, in a fresh PowerShell outside any Claude Code session, signed in with 2.1.319 or later, from a checkout Claude Code trusts:

```powershell
cargo test --manifest-path src-tauri/Cargo.toml --bin pastey -- claude_code::job:: conversation::windows_tests --test-threads=4
cargo test --manifest-path src-tauri/Cargo.toml --bin pastey installed_claude_code_conversation_ -- --ignored --nocapture --test-threads=1
```

The headless existing-session check (`installed_claude_code_continues_an_existing_session_in_place_with_a_chosen_model`) uses the Unix lifeline and runs on macOS; on Windows the same path is exercised by the packaged flow below. Then, packaged, Mac (no Claude Code installed) and Windows paired:

1. Windows: Bridge details → Workspaces → share a disposable, Claude-trusted folder with Sessions and Agent requests on.
2. Mac: Agents → Windows → that folder → New conversation → Claude Code; send a prompt. Windows: Accept. Expect one run, the reply on the Mac, and the session listed under that folder.
3. Mac: open an existing session there (one made with `claude` on Windows, then closed); expand "Model and effort", choose a model alias and `low`; send. Windows: Accept. Expect the same session id afterwards (Details → Ids), its context used, and the session strip showing the chosen model and `low`.
4. Open that session in the Claude desktop app or `claude --resume` on Windows, leave it idle; continue it from the Mac. Expect "An interactive Claude Code session … has this session open", nothing written.
5. Deny one request; grant Full Access and repeat step 2 without Accept; revoke and check the next request waits again.
6. Stop a long turn from the Mac (expect "Stopped" only once the Job Object is empty); disconnect the network during a turn and reconnect (expect Reconcile, no second turn); Burn the Bridge during a turn.
7. Kill Maris on Windows during a turn and restart it: expect "outcome unknown", then the observed end; nothing re-sent.

Record versions, steps and outcomes only; omit session ids, paths and transcript content.

### Sources validation and physical acceptance

Automated (deterministic, no model, no installed Agent needed): `cargo test --bin pastey sources::` covers reading a Claude Code transcript turn by turn without side chains, each tool's answers and bounds (outline pages, paged reads cut between characters, search limits, changes relative to the folder, no other tool), path redaction, the pointer note (names only, no content, no paths), grants (per conversation id, at most 8, bound on first use to that conversation's Agent, place and native session and never inherited by another conversation, durable across a restart, only folders the user may name, Detach one or all at once, a token that ends with its task), Bridge purge detaching remote Sources, and the MCP stdio server (`initialize`, five tools with `readOnlyHint`, errors). `native_agent::sessions::remote::` covers the Host side of a remote Source read: answered only with "Agents may read sessions" on, refused with Sessions alone, for another folder, or once the share no longer lists it; not found for a session outside the folder; no path in the answer; only the four reading tools. The adapter tests (`a_runs_source_tools_reach_the_app_server…`, `a_runs_source_tools_reach_claude_code…`) check the exact Codex overrides and Claude Code arguments. `session_read_access::` covers the new switch, which Full Access does not imply. The shell form (`a_shell_call_names_the_same_tool_and_arguments`, `the_tools_give_an_agents_shell_the_same_calls`) parses `--maris-read` the same as MCP and sets `MARIS`/`MARIS_SOURCES`; lineage (`continue_with_records_lineage…`) is durable, bounded and named on the first turn end; a relayed turn's token and record end with its task (`a_relayed_turns_token…`); and the relay query (`a_relayed_read_names_only_a_tool_and_its_task`) names only a tool, its arguments (`toolInput` on the wire) and a task. Two real Hosts over the pair harness (`room_control::runtime_pair_tests::`): `a_turn_on_windows_reads_a_mac_session_only_through_the_macs_grant` runs a Windows Claude Code turn with a Mac Source (waits in Review; relayed reads with Mac paths as `./…`; an unknown task refused; Detach stops reads; the token ends with the task; lineage recorded), and `a_mac_turn_reads_a_windows_session_only_while_windows_lets_agents_read` covers the remote `read` operation and the switch.

The [live local GPT ↔ DeepSeek handoff](../artifacts/experiments/relay-live/README.md) passed on one Mac. Its last step verified Detach in the UI. Post-revocation reads were tested separately with offline fixtures. The remaining physical checks below need paired Mac and Windows machines with the relevant engines signed in. Keep each turn small.

1. **Local Source.** Run the [GPT ↔ DeepSeek demo](guides/continue-with.md#gpt--deepseek-demo) on one device. Repeat the Source reads in both directions between Claude and each of GPT and DeepSeek. The Agent calls the tools (visible in its activity), and its answer reflects the session. The first turn carries the note; a second turn with the same Sources does not.
2. **Detach.** Detach the Source while a conversation is idle, then ask again: the tools refuse (`No sessions are attached…`). Detach during a running turn: the next tool call is refused.
3. **Remote Source.** On Windows, share a folder with Sessions and **Agents may read sessions** on. On the Mac, open a Windows session in that folder, choose **Continue with…**, and ask about it. The answer contains no Windows path.
4. **Remote revocation.** Turn the switch off on Windows (then, separately, stop sharing the folder, let the share expire, revoke the device, and Burn the Bridge): the Mac's next tool call is refused, and after Burn the remote Source is gone from the conversation.
5. **Full Access does not imply it.** With Full Access and the switch off, Continue with… is disabled and a stored remote Source is refused.
6. **Notifications.** With Maris in the background, a finished, failed, and approval-waiting run each notify once; with Maris in front, none does.
7. **Continue on another device.** On the Mac, open a Mac session and choose **Continue with… → Windows**, a folder Windows shares with Agent requests on, and GPT. Repeat with DeepSeek and Claude where installed. Windows shows it in Review; Accept. The Windows Agent's answer reflects the Mac session, its activity shows the `maris` tools, and nothing it shows contains a Mac path. Detach S1 on the Mac during the turn: the next call is refused. The new conversation shows "Continues S1"; the Mac session shows "Continued with … on Windows". A Windows Maris without this version refuses before sending.
8. **Shell form.** With a Claude Code turn whose permission rules allow Bash, ask it to run `"$MARIS" --maris-read outline S1`: it prints the outline. With Codex's sandbox and network off, the shell call fails (loopback is blocked) and the MCP tools still work.
9. **Stop the original.** While a Maris turn runs in a session, Continue with… → "Stop its running turn first" stops it before the new conversation opens.

### Companion verification

Companions are enabled on main. The [device test record](research/mobile-product-definition.md#11-implementation-status) distinguishes these paths.

| Environment | Observed | Limits |
|---|---|---|
| iPhone 15 Pro, 18–19 December | Pairing with a test Host via an iroh relay, Secure Enclave key creation, Face ID refusal and approval, relocking after five minutes away. A sandbox APNs notice arrived through a tunnel to a local push relay and the extension decrypted it. | Camera-based QR pairing and Wi-Fi versus cellular measurements remain open. |
| TestFlight 0.1.0.2, 19 December | The installed build registered for production APNs and received a notification. | The default Cloud Run service passed startup and malformed-request checks. End-to-end delivery through it with 0.1.0.3 is still pending. |
| iOS simulator, two Host runtimes on one Mac | The phone showed Return on the executor and an applied receipt on the source. | The fixture did not edit files. Repeat with real work on two physical computers and an iPhone, including the notification cases below. |

### Continuity acceptance evidence (2026-12-21)

These are engineering checks. The benefit column describes steps the implementation can save over working directly in separate native clients. It is not a measured time or quality improvement.

| Need and previous gap | Change and user journey | Benefit over manual work | Evidence and limits |
|---|---|---|---|
| R1. Phone Continue with listed only local targets | Open the source session, find shared folders, choose target and Agent, check S1 and send. Original session identity stays in the Host lineage. | Avoid copying a transcript or guessing the originating folder. | Real local Claude Code 2.1.337 and Codex 0.170.0 both called MCP and returned the other session’s synthetic token through the Host test. iOS simulator exercised Continue with in both directions using fixture sessions and showed S1 before the next turn. Physical cross-device runs outstanding. No quota or context attribution from generic failures. |
| R2. Phone source list was local and unfiltered | Search by title or Agent, inspect location and attach or remove. Bound session detail also allows revocation. Remote selection requires both session and Agent reading permission. | Give narrow read access without re-explaining all prior work. | Sources tests cover bounds, revocation, persistence and lineage. Dual Host fixtures exercise relay. Native session continuation itself does not automatically install new tools. |
| R3. Missing wait and denial feedback | On Mac enable Bash reviews, start a local Maris Claude conversation, open Needs you and decide once. Inspect native waits in the session. | Handle eligible prompts without returning to the desk. | Real command hook received a printf request and returned no decision. Claude recorded denial. Socket fixtures cover both decisions, digest, expiry and replay. A simulated Codex denial produced a decline at the Host and a separate receipt even when the Agent then said Done. Human approval from iPhone unverified. External, background and other tool requests stay native. |
| R4. Attached sessions appeared idle | Open session history to refresh observation. Registry waitingFor supplies recognized reasons. Continue only after native occupancy checks, or use a Source. | Inspect without a second writer. | Session fixtures cover held, missing and running states. Discovery lists metadata, reading requires access, observation needs native facts, control requires task ownership, resumption requires a fresh marker and provider checks. No general external completion notifications. |
| R5. Phone handoff always sent a null conversation | Select an optional session in the folder. Review destination and read access, approve, inspect recovery and retry Return. A changed original calls for desktop comparison. | Send files and a reference in one review. | Both phone movement variants reached executor Review over loopback. A two-Host test now requires a verified requester, a single Codex fixture turn and decision, a second transfer and Completed movement on the source. Return packages the private snapshot by its own file identities. Pre-fix records revalidate against the retained content before retry. Separate tests cover conflicts, exact retry and crash recovery. Only the source reports appliedHere after a confirmed commit. XCUITest on iOS 27.2 observed the execution Host reporting Return. Opening Finished on the source Host showed the applied receipt. Host logs recorded two different transfer landings and one fixture turn. The fixture did not edit files. Changed-file Apply is covered by the native pair harness. No physical Return or Apply verified. |
| R6. End items had no action and Stop could miss a busy receiver | Tap end item for result, keep observing pending Stop, use Reconcile for lost outcomes. Only explicit pre-action rate refusal retries cancellation. | Check known state without resubmitting work. | 196 native tests passed. An intermittent remote Stop failure reproduced before the change and passed again even before the fix. Subsequent focused runs passed. Cause not proven. Simulator Stop confirmed a fixture interruption. A separate timing-sensitive cancellation test now waits for the fixture to receive initialize before checking occupancy during cancellation. |
| R7. No startup or sleep controls | Opt into login startup or idle prevention independently. Paired transport reconnects in foreground. Unlock to sync when required. | Fewer manual restarts and connection attempts. | macOS temporary marker and caffeinate lifecycle test. Simulator observed an unreachable test Host and reconnected to both live Hosts after app relaunch with unlock required. No logout, sleep or physical link test. Windows HKCU Run and per-thread execution state, Linux XDG autostart and logind idle inhibitor. Platform modules cross-checked with cargo check for x86_64 Windows MSVC and Linux musl. OS behavior pending. |
| R8. One Host at a time | Open Computers after unlocking Hosts. Read grouped work, select a Host task or open its review list. Disconnected Hosts retain last overview counts and time in memory. | Check several computers without repeated navigation. | Simulator paired both ends of a loopback Bridge. Same-name Hosts have distinct suffixes. Verified Queued, Needs you, Running now and navigation to the requesting Host. Unseen results only, no persistent activity archive. |
| R9. Task screen omitted output | Choose folder, Agent, model and effort. Read escaped returned text, open the matching listed session, or use Share. Check transfer state and Files or Inbox location. | Avoid manually finding the reply or transferring files through another service. | Phone core and Host fixtures exercise tasks and bidirectional files. Simulator started a fixture Codex turn, opened its session, sent another turn and denied a tool request. Sent text and confirmed the clipboard receipt. The 13-byte text file matched in simulator Documents and the return showed the Inbox receipt. A PNG selected through Files matched byte for byte in both simulator Documents and the Host Inbox. The clipboard was a fixture. Camera and photo library conversion remain untested. This simulator run did not exercise physical hardware or production push. |

The final macOS desktop suite ran with `cargo test --manifest-path src-tauri/Cargo.toml --offline --locked --bin pastey -- --test-threads=6`. It passed 909 tests with 44 ignored and no failures. The 11 focused Companion dispatch tests passed separately. The ignored live CLI experiments and XCUITest journeys above used separate runs. Mobile type checking, Vite and the iOS simulator archive passed. Both Host runtimes ran on one Mac. Windows and Linux checks compiled the platform modules only.

Physical acceptance supplements the desktop checks below. Use a Mac with this build, a second paired computer, signed-in native clients, a passcode-protected iPhone, disposable folders and two networks. Record versions, observed states, elapsed seconds and checksums. Use a production-signed app and configured APNs only for the final notification check.

1. Enable login startup, log out and back in and check one Host. Toggle it off and repeat. With idle prevention enabled start overlapping turns, inspect pmset -g assertions on macOS, powercfg /requests on Windows or systemd-inhibit --list on a Linux desktop with logind, stop one and finish the other. The last assertion must disappear. Verify Windows HKCU Run Maris.Host or the Linux XDG autostart entry is removed on opt-out. Manual sleep must remain possible.
2. Pair both Hosts. Start a harmless Bash request requiring approval twice. Personally deny the first and approve the second. Confirm the exact displayed command, one effect only, correct refusal and no effect from stale decisions. Cancel a third while waiting. Check an external Claude dialogue and an occupied Codex thread remain under native control.
3. Start separate tasks, leave one waiting and finish the other. Verify owner, workspace, results and navigation. Disconnect one Host while operating the other. Check last-known time, reconnect, unlock and compare state without duplicate execution. Restart a Host mid-turn. Unknown work must remain unknown until evidence arrives.
4. Repeat handoff with a Source. Change an original after transfer. Confirm preservation of both versions. Interrupt Return and verify retry does not rerun the Agent. Send a file and photo both ways, verify hashes where no photo conversion occurs, interrupt a transfer and check failure and destination messages.
5. Background the phone. Verify approval, native wait, completion, failure and unknown notifications via production Push. Open each on the correct Host, then resolve it elsewhere and verify stale taps offer no action.

### Repeatable continuity comparison

Use a disposable empty folder with no personal data. Build the desktop binary with `cargo build --locked --bin pastey` in src-tauri. Create one ordinary Claude session and one Codex thread in that folder, each replying with a different random test word. Keep the expected words outside the directory. Set MARIS_TEST_FOLDER to its absolute path, MARIS_TEST_CLAUDE and MARIS_TEST_CODEX to the respective native identifiers, and MARIS_CLAUDE_TOKEN and MARIS_CODEX_TOKEN to the respective synthetic words. These are test answers, never credentials. Run `cargo test --locked --bin pastey live_cross_provider_sources -- --ignored --nocapture`. It calls Continue with, prepares the scoped MCP configuration, checks a tool call and the final answer in both directions and ends each grant. Uses the signed-in subscriptions. This exercises the Host and installed CLIs directly. It measures neither UI performance nor real task quality.

**Single-machine retrieval pilot, 2026-12-21.** Codex CLI 0.170.0 and Claude Code 2.1.337, default models and effort. Use the same command above with MARIS_AB_TRANSCRIPTS set to a directory containing files named codex and claude_code. For this mode replace the token tasks with the following prompt in each fresh native session. Save only its user and assistant messages in the matching file as a JSON array of role/content objects. Omit the test token variables.

> Fictional arithmetic puzzle, completely invented. A toy owl first wanted 4 blue marbles but changed its mind. Final order 7 green marbles and 2 gold stars. Code word LIME. Restate the final order and code word only. No tools.

Each receiver starts four fresh processes in ABBA order with separate working directories. A gets Continue with and MCP. B gets a pre-extracted native message pair and a local read tool. Both must return the final color, marble count, star count, total and code. The test removes MARIS variables from the child. It checks a provider tool event and exact answer ignoring case. One source per direction is reused, so repeated measurements can benefit from caches.

| Receiver | Arm | CLI ms | Input | Cache read | Cache creation | Output |
|---|---|---:|---:|---:|---:|---:|
| Codex | A | 12325 | 77435 | 65178 | — | 101 |
| Codex | B | 11558 | 51125 | 39170 | — | 62 |
| Codex | B | 8923 | 51118 | 25472 | — | 59 |
| Codex | A | 14323 | 77495 | 65161 | — | 96 |
| Claude | A | 6147 | 8 | 61849 | 16869 | 239 |
| Claude | B | 5148 | 4 | 34952 | 15584 | 229 |
| Claude | B | 4886 | 4 | 34919 | 15546 | 230 |
| Claude | A | 5708 | 8 | 61544 | 16585 | 226 |

In this strict rerun each destination used one matching tool call per trial. Both arms returned all five fields in all four attempts, with no extra prompts allowed and no observed substitutions of superseded values. A averaged 3.084 s longer for Codex and 0.911 s longer for Claude. Native counters show more input for A. Codex includes cached input in input, Claude reports its cache reads and writes separately. The earlier matched pilot also passed 8/8 with A slower in both directions. The first unmatched tool configuration is excluded. Timing starts at CLI spawn, excluding setup, finding or extracting transcripts, user interaction and transfer. No inference about human speed, recovery or complex edits follows from this short task.

**Interrupted retrieval pilot.** Add `MARIS_AB_RECOVERY=1` to the same disposable puzzle setup. One A then one B per direction. The test ends only its own CLI child after observing the code word in a tool result. It waits for unsuccessful exit, then starts one fresh CLI with the same prompt, directory and access. It does not interrupt a user's session. Never point the experiment at private transcripts.

| Receiver | Arm | Until interrupted (ms) | Fresh CLI to correct answer (ms) | Input | Cache read | Cache creation | Output |
|---|---|---:|---:|---:|---:|---:|---:|
| Codex | A | 10747 | 15178 | 77412 | 59892 | — | 101 |
| Codex | B | 6358 | 13057 | 51112 | 33917 | — | 59 |
| Claude | A | 4671 | 4837 | 8 | 61767 | 16828 | 252 |
| Claude | B | 2491 | 5084 | 4 | 37397 | 13117 | 234 |

All four recovered with one additional launch and one matching tool call. Usage is for the completed attempt only. Each arm retained its original access, so this isolates rereading cost. There were no edits to lose. Fixed order and a single pair per direction cannot establish a speed advantage. Manual reauthorization, operator time, extra explanations and recovery of partially edited work still need the operator study below.

**Mid-edit SQL comparison (Unix, opt-in).** From the repository root with both CLIs signed in, use only the generated disposable fixture. This consumes subscription usage. The native sessions remain in the local CLI histories.

```sh
export MARIS_LIBRARY_FIXTURE="$(mktemp -d)"
python3 -B -m unittest discover -s tools/native-session-handoff
for provider in codex claude_code; do
  python3 tools/native-session-handoff/compare.py seed "$MARIS_LIBRARY_FIXTURE" "$provider"
done
cargo build --manifest-path src-tauri/Cargo.toml --locked --bin pastey
MARIS_TRIAL=base MARIS_ORDER=AB cargo test --manifest-path src-tauri/Cargo.toml --locked --bin pastey live_library_handoff -- --ignored --nocapture
```

Keep the fixture unchanged for the next build. Rebuild pastey and repeat the last line with a new alphanumeric label and BA order. Each source writes two revisions through the harness with two batches of 370 historical records, then accepts accounting rules and a superseding correction before pausing. Each recipient gets the same current SQL within its pair. A uses a real Continue with grant and B gets eight messages verified against native history. The harness writes each returned SQL statement, grades it on eight in-memory databases, then resumes the same receiver for a priority column. A gets a fresh grant token on resume. No generated code runs outside the restricted SQL checks. No automatic retries or corrections. A pause here is intentional, separate from the killed-process pilot. The comparison excludes human effort and direct editor behavior. Use stdout JSON for each step, including any failed cases. Total input includes cache reads and creation. Only Codex resume counts are differenced.

**Native retest, 2026-12-22.** Same CLI versions and defaults as the puzzle pilot, one Mac, signed-in CLIs, local Host, no phone or UI. [Per-step measurements](../tools/native-session-handoff/continuity-2026-12-22.csv) include cache counters and output. Order is per receiver and build. Totals count all reported input across requests including cache hits, so they measure repeated processing, not peak context, fresh tokens or price. CLI elapsed time excludes source creation, extraction, grant setup, grading and human actions.

Short task, two fresh sessions per cell in ABBA order. All 24 exact answers passed across three builds. Each entry gives mean milliseconds / total input tokens.

| Receiver | Original A | Original B | Discovery changes A | Discovery changes B | Final A | Final B |
|---|---:|---:|---:|---:|---:|---:|
| Codex | 13234.5 / 77453 | 10414.5 / 51097.5 | 13131 / 77406 | 9153 / 51088 | 10156 / 51486 | 10119.5 / 51108.5 |
| Claude Code | 5958 / 77988 | 4885.5 / 50390.5 | 4428.5 / 52035.5 | 4990 / 50388.5 | 3936.5 / 52059.5 | 4946 / 50489.5 |

One successful MCP call concealed an extra model request. In the two original Codex A runs, the native records showed a standalone tool lookup followed by a separate read. One run accumulated 25611, 51448 and 77460 input tokens. Local B required just two requests. Example signatures alone left both lookups intact. After the optional Codex batching hint both A runs used two requests. In Claude A, both baseline runs had one ToolSearch and all four subsequent runs had zero after the two common tools requested upfront loading. These behaviors remain client choices. The small residual input gap includes access instructions and tool definitions. Timing also varies with network, caching and output length.

Long task, 59645 Claude and 59704 Codex message characters respectively. Each cell sums receiver time in milliseconds / total input for the pending edit and its follow-up. Each trial starts from the same frozen second revision for its source. Each of the twelve trials passed eight checks twice. No clarifications were allowed. An initial harness attempt put Claude resume arguments after the end of options and failed the identity check. That incomplete block was excluded and the entire baseline rerun before runtime changes.

| Receiver | Build and order | A | B |
|---|---|---:|---:|
| Codex | baseline-AB | 33870 / 177287 | 28776 / 107170 |
| Codex | final-BA | 25062 / 79128 | 40197 / 105727 |
| Codex | final-AB | 25961 / 79118 | 28201 / 105712 |
| Claude Code | baseline-AB | 19420 / 231823 | 18326 / 203715 |
| Claude Code | final-BA | 12928 / 80242 | 26109 / 303607 |
| Claude Code | final-AB | 15462 / 80503 | 28801 / 346045 |

All four final A trials used one outline call and no further retrieval on the second turn. In the two final Codex pairs, A averaged 79123 total input tokens against 105719.5 for B, yet input minus cache reads was higher for A (22768.5 versus 13556). Claude input minus cache reads including cache creation averaged 17848.5 versus 48787.

The original A runs fetched large import batches through full turn reads. A bounded multiline outline now exposes the short corrections and the starts of the longer prompts when requested. It contains transcript prefixes, with no generated summary. The agents can still request more. These samples test a narrow distribution of tasks where important rules occur near the start of long messages. They do not establish benefits for every history. Repeated fixtures, CLI cache state and variable network latency limit timing comparisons. Input totals alone cannot establish billing savings. The human study below remains separate.

**Direct repository edits, 2026-12-22.** The [runner](../tools/native-session-handoff/repository.py) extracts the real comparison tool and its tests at `4f800d4` into disposable Git repositories. Each native source directly implements a metrics module with tests, then integrates it into the existing tool and updates its tests. The two subsequent messages contain 920 synthetic log records. Each has a correction in its middle and another at its end. The source pauses before implementation. Four file hashes must match across receivers for that source. A uses Continue with, B gets the same eight messages matched against native history. Neither gets a summary. The receiver implements the pending release, then resumes to add a row count. Each step requires changed production and test files and observed successful unittest output. The external oracle checks both public functions on eight inputs per step, including superseded thresholds, excluded rows, per-row caps and empty input.

Opt in on a Mac with the same signed-in CLIs and build as above. This consumes subscription quota. It permits direct workspace edits and test execution in disposable copies. Use only the provided fixture. No customer data, paid API keys or production checkout as the fixture. Keep logs outside the individual checkouts.

```sh
export MARIS_LIBRARY_FIXTURE="$(mktemp -d)"
runner=tools/native-session-handoff/repository.py
for provider in codex claude_code; do
  python3 -B "$runner" seed "$MARIS_LIBRARY_FIXTURE" "$provider"
done
# For each build use a new label and preserve the original source directories.
MARIS_TRIAL=base MARIS_ORDER=AB cargo test --manifest-path src-tauri/Cargo.toml --locked --bin pastey live_repository_handoff -- --ignored --nocapture > "$MARIS_LIBRARY_FIXTURE/base.log" 2>&1
# Rebuild after changing Sources. Use the same fixture.
MARIS_TRIAL=post MARIS_ORDER=BA cargo test --manifest-path src-tauri/Cargo.toml --locked --bin pastey live_repository_handoff -- --ignored --nocapture > "$MARIS_LIBRARY_FIXTURE/post.log" 2>&1
python3 -B "$runner" export "$MARIS_LIBRARY_FIXTURE" base post
python3 -B "$runner" probe "$MARIS_LIBRARY_FIXTURE"
```

[Per-step results](../tools/native-session-handoff/repository-2026-12-22.csv) include tool result lengths in characters of the CLI representation, which can differ from what the model sees. Each Codex input/cache pair is one native request, reconciled to CLI totals. All times are CLI elapsed milliseconds summed over two receiver steps. Uncached means total input less cache reads, including Claude cache creation. No human retrieval time is included.

| Receiver | Version | Arm | ms | Input | Uncached | Output |
|---|---|---|---:|---:|---:|---:|
| codex | base | A | 62408 | 237376 | 23895 | 1850 |
| codex | base | B | 58947 | 270514 | 18420 | 1499 |
| claude_code | base | A | 41692 | 579850 | 62661 | 4212 |
| claude_code | base | B | 46312 | 493757 | 53104 | 4945 |
| codex | post | B | 67447 | 288710 | 30757 | 1592 |
| codex | post | A | 51873 | 168496 | 29642 | 1338 |
| claude_code | post | B | 51570 | 502281 | 51123 | 5061 |
| claude_code | post | A | 45834 | 380480 | 45156 | 4538 |

All 256 checks passed across 16 receiver steps. Native records confirmed retrieval in all eight sessions. The agents changed multiple files and ran tests in each step. Independent final-tree reruns passed 77 tests across the eight copies. The initial 768-character previews omitted all four corrections. Both receivers retrieved both long prompts and recovered them. After the outline change, Codex used only the outline and Claude used the outline, two searches and one full prompt. The benefit here was less retrieval, with no difference in correctness. Claude A took longer than its own baseline. One pair per version per direction does not establish general latency or cost savings.

Same Mac, Codex 0.170.0 and Claude Code 2.1.337. A first BA attempt stopped during manual Codex editing with an explicit native usage-limit error. Its partial changes were excluded. After a gap of about 14 hours, the entire BA block was run in fresh copies after rechecking the source hashes and native histories. The retest used the outline change at `6614d13`. The subsequent Unicode search offset fix was tested separately. The single project slice, synthetic logs, fixed correction positions, CLI cache variation and absence of a human operator limit generalization.

On the baseline Codex pair, the first request used 25794/8448 input/cache for A and 25622/13696 for B. Of the 5475 extra uncached tokens in A, 5248 came from lower first-request cache reuse, 172 from extra first-request input and 55 from later requests. On the BA retest both first requests had zero cache hits. Later requests used 3848 uncached tokens for A versus 5135 for B. In the earlier SQL retests the same first-request split accounts for most of the mean gap (9472 fewer cache reads for A versus a 9212.5 token uncached gap).

The no-tool probe used one empty working directory, no source grant, a fixed read-only prompt and fresh Codex processes. The only configuration change was adding the Maris server. In ABBA order the four input/cache pairs were 25297/13696, 25290/8448, 25290/13696 and 25297/8448. All returned OK without tool calls. Both configurations saw both cache levels. The measured registration difference was seven input tokens with no pointer. Provider cache policy and timing remain uncontrolled. These runs do not show a fixed cache penalty for registering Maris.

For the product comparison, prepare two equivalent copies of each task with different identifiers and values. Include one superseded instruction, one accepted design decision, one unfinished edit and one known failing check. Freeze the starting tree, native history, rubric and hidden checks before assignment. Pair trials by operator, source provider, destination provider and model, effort, machine, network and starting history size. Alternate AB and BA across operators and use fresh destination sessions. Never expose a previous trial's answers. Run both directions and record same-machine and two-machine trials separately.

- A uses Continue with and lets the receiving Agent choose its reads. B finds the original native transcript manually and gives the receiving Agent read access or a copy without Maris. Give both the identical next task, with no injected summary. Count permission steps and transfer time in both arms.
- Start timing when the operator learns the previous turn ended. Record active seconds to the first accepted follow-up, elapsed seconds to a verified result, and count each extra explanatory message. Capture input, cached input and output separately from native usage events. Record unavailable counters as missing. Never add cached tokens twice.
- Blind the reviewer to the arm. Score each required behavior by a frozen test, record checks passed over total and separately count omitted constraints, contradictory assumptions and incorrect edits. Interrupt one matched trial per arm after the first read. Measure recovery seconds, extra actions, reruns and lost changes through verified recovery.
- Keep one row per trial with pair ID, order, arm, versions, direction, operator, conditions, measurements above and failure reason. Report paired differences and ranges, completion proportions and missing counts, including failures. A faster handoff with worse correctness is a tradeoff. No measured advantage is claimed until these trials run.

### Physical acceptance for the desktop closure

Everything in the desktop closure (2026-12-13) is implemented and covered by deterministic tests; only these physical checks remain. Use a Mac and a Windows PC (a third desktop device for E), each with this build, isolated test data, and signed-in Codex and Claude Code where a step runs a turn. Keep turns small. For each step record the build, OS versions, network (same LAN, two networks, relay or direct as Settings shows), expected and observed result; omit session ids, paths and transcript content. A step fails if anything other than what is written happens, including an extra prompt or a missing refusal.

Automated coverage to run first: `cargo test --bin pastey` (outside the sandbox: the pair and loopback tests bind local sockets) and `npm run test:frontend-integration`. The tests named below are the deterministic counterpart of each step.

**A. First pairing across the internet** (`connectivity::tests::a_first_pairing_across_the_internet…`, `…a_carried_pairing_is_completed_only_through_its_own_carrier_keys`)
1. Put the Mac and the PC on networks with nothing in common: home Wi-Fi and a phone hotspot, no Tailscale or WireGuard running. Turn on Settings → Connect across the internet on both.
2. On the Mac, New Bridge → Create Bridge. In its network panel choose **Pair across the internet…**; copy the ticket. Send the ticket and the code to the PC by a message.
3. On the PC, New Bridge → Join with a code, tick "on another network", paste the ticket, type the code, Join. Expected: the Bridge opens on both, both show it connected across the internet (direct or relay), and a clipboard item and a small file cross both ways.
4. Repeat with a wrong code (refused, nothing pinned; the Mac's code still works), with the ticket after the code was used (refused: the window is closed), with internet connectivity off on the PC (refused, saying to turn it on), and with the ticket edited by one character (refused as not a ticket).
5. Quit and reopen both; the Bridge reconnects across the internet with no code.
6. Optional, if available: a network where only the relay works (UDP blocked on one side). Pairing still completes, through the relay.

**B. One Handoff moves the workspace and access to its Sources** (`native_agent::tests::a_moved_workspaces_run_takes_the_source_tools_bound_to_its_task`, `…a_proposed_movement_carries_sources_only_when_marked_before_approval`)
1. On the Mac, open a DeepSeek session (S1) in a Mac folder. Choose **Continue with… → Windows**, **Send this folder** and GPT (Codex). Expected: Windows shows one Review for the movement; Accept.
2. The Windows Agent runs in the moved copy and answers a question about S1 by calling the `maris` tools; its output contains no Mac path. Detach S1 on the Mac during a turn: the next call is refused.
3. Repeat with one DSH or Claude destination on a compatible receiving build. Confirm one execution and both returned edits on the requester. Verify a changed source retains the result for review.
4. Repeat against a build without the selected capability’s movement support. The proposal must fail before workspace transfer.

**C. Exact native sessions across devices** (`room_control::runtime_pair_tests::a_turn_on_windows_reads_a_mac_session_only_through_the_macs_grant`, `native_agent::sessions::remote::tests::a_task_session_query_names_only_its_task…`)
1. From the Mac, start a Claude Code conversation on Windows (and separately a Codex one). After its first reply, the conversation shows the exact Windows session; the lineage line under the new conversation names it ("Continues S1 · on Windows"), and the Mac's S1 shows "Continued with … on Windows".
2. On Windows, confirm the same session id in Claude Code's (Codex's) own session list. On a third device paired with Windows only, the Mac's task's session is not reported.

**D. Sources bound to one conversation and session** (`sources::tests::a_grant_belongs_to_one_conversation_its_agent_place_and_session`, `…a_grant_keyed_by_agent_and_folder_is_dropped_not_inherited`)
1. Attach S1 to conversation X (Codex, folder F). Start a new conversation Y with Codex in the same folder F: Y has no Sources, and its Agent's `maris` tools say no sessions are attached.
2. In X, run a turn, then Detach all and attach S1 again: X still runs only in its own session; resuming another session into X is refused.
3. Upgrade test: on a copy whose Sources were attached with an older build, after the upgrade those grants are gone (shown empty), never applied to another conversation.

**E. Multi-peer Bridge.** Run the Stage L items of the [multi-peer checklist](research/multi-peer-collaboration-roadmap.md#physical-device-acceptance-for-stages-l-c-and-p) with a development build whose `bridge_auth::ADDING_BRIDGE_DEVICES` is `true`. Production builds keep it `false` until every L item passes; then flip it in one reviewed change that cites the evidence.

### Native Workspace Movement regression checks

The test-only `native_agent::tests::pair_harness` scenarios use Requester Host A and Executor Host B with separate `AppPaths`, SQLite databases, and `NativeAgentServiceV1` instances, each independently restarted from durable state. Two compositions share it. The Codex workspace-movement pair uses a deterministic fake Codex app-server that writes app-server launches and native turns to external ledgers. The capability pair registers only the test-only `fake.longjob.v1` adapter, with Codex absent, to prove the lifecycle is capability-neutral. Executor admission scenarios in both show that a direct remote invocation or a landed workspace waits for executor Review without any adapter `prepare`/`start` or app-server launch. The fixture controls delivery and fault timing while exercising production state, movement, regular-file-set package/materialization, task, reconciliation, Return, apply, cancellation, and Burn code; it does not implement another Native Agent state machine. Run it with `cargo test --manifest-path src-tauri/Cargo.toml --bin pastey native_agent::tests::pair_harness`. It gives deterministic evidence for authority, task ownership, executor admission and Review, movement, restart, reconciliation, exact Return and retry, conflict retention, apply idempotence, cancellation, Burn, late completion/observer behavior, and Agent-at-most-once. It does not prove APFS ↔ NTFS behavior, real macOS/Windows process lifecycle, installed and authenticated Codex, real app-server behavior, LAN/socket interruption and reconnect, sleep/wake, firewall/platform behavior, or packaged release UX. Use physical hosts to exercise those boundaries.

For a packaged regression run on two devices, use disposable folders. Verify secure pairing and reconnect, requester movement approval, executor Accept and Deny, encrypted outbound transfer, one Codex turn, exact result Return and Apply, and conflict retention when the source changes. Exercise a network drop or restart and verify recovery does not run a second turn. Verify that Burn cuts off Bridge authority. To check Full Access while locked, grant it on Windows, lock with Win+L while Maris is running, and from the Mac start Codex and open a Developer Terminal without an Accept on Windows. Verify revocation prevents later requests from starting without Accept. Record only non-secret evidence; omit credentials, native session ids, private paths, grants, and raw Agent or terminal content.

## Windows crash diagnosis

Check the Application event log for `pastey.exe` (Application Error 1000 or Windows Error Reporting 1001), and note the faulting module and exception code. For WebView crashes look for `msedgewebview2.exe`. The app log records bounded panic details, unclean exit on next launch and Native Agent steps by task id. Do not share WER dumps.

```powershell
Get-WinEvent -FilterHashtable @{LogName='Application'; Id=1000,1001; StartTime=(Get-Date).AddDays(-7)} | Where-Object { $_.Message -match 'pastey|msedgewebview2' }
Get-Content "$env:LOCALAPPDATA\pastey\logs\pastey.log" -Tail 300
```

## Developer Terminal physical checks

On macOS and Windows in both controller/Host directions, verify prompt/VT rendering, focus/cursor, Unicode, `cd`/location/list commands, Backspace/Delete/arrows/Home/End/Tab/Ctrl+C/Ctrl+D/Ctrl+L, resize, long output, explicit close, disconnect, reconnect requiring new admission, Burn, and transfer contention. Stress rapid typing, held keys, Backspace, bounded paste, and cancellation while output is active. This checklist remains unclaimed until performed on physical devices.

## Release

`src-tauri/Cargo.toml` is the authoritative packaged app version. Release with:

```bash
npm run release:version -- "$VERSION" "$TITLE" --dry-run
npm run release:version -- "$VERSION" "$TITLE"
git push --atomic origin main "refs/tags/v$VERSION"
```

Set `VERSION` to the next unused version without a leading v and `TITLE` to its release title. Maris 2.1 established the minimum supported baseline. [Maris 2.2](../.github/release-notes/v2.2.0.md) adds desktop folder handoff for DeepSeek and Claude in Preview. Keep capabilities with outstanding physical acceptance clearly identified in the README and release notes. The script requires an unused version with greater SemVer precedence than the packaged version. Prereleases sort below the corresponding stable version; build metadata does not change precedence. It rejects malformed versions before editing files and refuses a dirty worktree unless `--allow-dirty` is explicit.

The command runs `cargo fmt --check` before writing any version files. It then updates `src-tauri/Cargo.toml`, `package.json`, `package-lock.json`, `src-tauri/tauri.conf.json`, and `src-tauri/Cargo.lock` to the exact version. It archives the current `## Unreleased` CHANGELOG body under the new version and date, leaving a clean section for later beta fixes. When `docs/release-notes/` exists, it also writes a short note for that version. It runs `cargo check` and the `check:version` script directly with Node, stages only release files, commits `chore(release): v<version>`, and creates annotated tag `v<version>`. The dry run previews these actions without writes. The command never pushes automatically.

The macOS job runs the release tooling tests before building. Run `node --test tests/releaseTooling.test.mjs` and `actionlint .github/workflows/release.yml` locally. The tests use temporary fixtures for version synchronization, required platforms, missing and empty installers, stale versions and the optional Linux pair. They simulate formatting and version-check failures before staging. Bash (Git Bash on Windows) captures stable and prerelease CLI arguments with a shell function in place of `gh`. Neither command creates a tag or publishes. The version dry run lists the planned edits and checks without executing those checks.

A version tag starts independent builds on `macos-26` (Apple Silicon), Windows and Linux x86_64. Windows also compiles its test targets. The Mac build stages an app archive for a separate signing job. Windows and Linux stage normalized installers. Linux may fail without blocking the supported platforms.

Only the downstream `publish` job can write a Release. It waits for both the build matrix and macOS signing, checks the tag against the packaged version and validates every downloaded installer with `scripts/check-release-assets.mjs`. A stable tag requires a DMG, NSIS and MSI. A prerelease requires a DMG and NSIS and is never marked latest. If present, Linux artifacts must include both AppImage and deb. Missing, empty, unexpected or incorrectly versioned assets stop publication.

One [GitHub CLI release command](https://cli.github.com/manual/gh_release_create) verifies the tag and uploads the installers to a draft before publication. Inspect any leftover draft after an interrupted upload before retrying. When present, `.github/release-notes/<tag>.md` supplies the release body. Windows installers are unsigned. Only describe a macOS build as signed and notarized after verifying both steps for that artifact.

Verify the hosted runner and upload results separately on an authorized tag run. Local checks cannot establish them.

### macOS signing and notarization

The [Release workflow](../.github/workflows/release.yml) requires Developer ID for new tag builds. The [signing script](../scripts/sign-macos.sh) signs the app with Hardened Runtime and a secure timestamp, submits a ZIP to Apple, staples the accepted ticket to the app, then builds and signs the DMG. The DMG gets its own submission and ticket. Both stages require signature verification, the configured Team ID, ticket validation and Gatekeeper approval. Only the verified DMG enters the installer set. A failed signing job blocks publication. The app and DMG each have a 150-minute wait limit within a 330-minute signing job. If a wait times out, check Apple’s submission history before retrying. Apple can finish after the runner exits.

**One-time setup.** The [Apple Developer Account Holder](https://developer.apple.com/help/account/certificates/create-developer-id-certificates/) creates a Developer ID Application identity via Xcode → Settings → Apple Accounts → team → Manage Certificates. Confirm that the certificate has a private key. If another person holds that role, they can issue the certificate against a signing request generated on the signing Mac. Keep the private key on that Mac. For hosted signing, export only this identity to a password-protected PKCS#12 file outside the repository.

**Local check.** Set `APPLE_TEAM_ID` to the ten-character team identifier and `APPLE_ID` to the authorized Apple Account email in the shell. Store an [app-specific password](https://support.apple.com/en-us/102654) at the interactive prompt. The script selects exactly one valid matching Developer ID Application identity from the local keychain.

```bash
xcrun notarytool store-credentials Maris-notary --apple-id "$APPLE_ID" --team-id "$APPLE_TEAM_ID"
npm run tauri -- build --bundles app
node scripts/check-build-size.mjs
APPLE_TEAM_ID="$APPLE_TEAM_ID" bash scripts/sign-macos.sh
```

Use the DMG under `src-tauri/target/release/bundle/dmg` only after the script succeeds. The original app in `bundle/macos` remains the build input. A normal local `npm run build:checked` creates a development package and can overwrite the DMG. For a rejected submission, use the logged submission ID with `xcrun notarytool log ID --keychain-profile Maris-notary`.

**GitHub Actions.** Restrict the `macos-release` environment to branch `main` and tags `v*`. Restrict who can change release code and create release tags. A workflow running against an allowed ref can use these credentials. Use an environment reviewer where appropriate. Keep signing material out of source control, logs and chat.

| Environment setting | Value |
|---|---|
| Variable `APPLE_TEAM_ID` | Team identifier matching the certificate |
| Secret `APPLE_CERTIFICATE` | Base64 of the password-protected Developer ID Application .p12 including its private key |
| Secret `APPLE_CERTIFICATE_PASSWORD` | Export password for that .p12 |
| Secret `APPLE_ID` | Apple Account email authorized to notarize for the team |
| Secret `APPLE_PASSWORD` | Dedicated app-specific password for notarization |

On a trusted Mac with an authenticated GitHub CLI, pipe the file directly into the environment secret using `base64 -i "$P12_PATH" | gh secret set APPLE_CERTIFICATE --env macos-release --repo xpan0988/Maris`. Enter the other secrets with the environment settings UI or the hidden prompts of `gh secret set`. The signing job uses a fresh hosted Mac, imports the identity into a temporary keychain and puts it first in the user search list for signing. On exit it restores the search list and deletes the temporary keychain. Build and test jobs receive no Apple credentials.

Run **Actions → Release → Run workflow → main** to test without publishing. This builds only the Mac app and produces `installers-macOS` after verification. Before claiming a signed release, check both Apple submission results, the stapled tickets and the actual release download. The local release tooling tests use simulated signing and notarization commands.

### Maris 2.2.0 release verification

[Release v2.2.0](https://github.com/xpan0988/Maris/releases/tag/v2.2.0) at `3ff24e4` was published as Latest on 28 December 2026 in Sydney (27 December UTC). [GitHub Actions run 52186955010](https://github.com/xpan0988/Maris/actions/runs/52186955010) passed macOS, Windows and publication. Experimental Linux failed during verification and produced no package. All three public downloads matched the sizes and SHA-256 digests reported by GitHub.

| Published installer | Bytes | SHA-256 |
|---|---:|---|
| `maris_2.2.0_aarch64.dmg` | 7,115,070 | `64cfa923c509e15926a54170632cc1db45ba669098b67aecc120956af4104f9b` |
| `maris_2.2.0_x64-setup.exe` | 5,473,235 | `a3ebea67006bdc46612bee0dff4325ff8c2d712585d34e6592811e6e92fcde3d` |
| `maris_2.2.0_x64_en-US.msi` | 7,311,360 | `7a08cbdb4f912702d909a5210e0a8a273a2c8450d0cee483457530fdb95da06d` |

The local checked build and the downloaded Apple Silicon DMG each passed image verification, clean startup and a 2.1.0 profile upgrade on macOS. Each upgrade retained the device ID, application key and shortcut. SQLite integrity passed and the clean installation had a distinct identity. The downloaded app replaced 2.1.0 in Applications and passed a separate startup check. All launches used isolated data. Existing personal histories and production pairings were outside these checks.

On 29 December 2026 (KST), the Mac download replaced the original ad hoc DMG (6,848,972 bytes, SHA-256 `06af7224ced5bbcf13f24f1f4a34b5e8dee3cd904454a4b1a688d075fc569530`). The [manual signing run](https://github.com/xpan0988/Maris/actions/runs/52398396621) used `e5a7f99` with unchanged product sources from the release tag. Apple accepted both the app (`35514437-0c45-4f4a-afd4-01dc1b24d2a2`) and DMG (`98f3a534-da95-4352-beee-3d84d365cd86`). The public download matched the verified Actions artifact byte for byte. The image checksum, both strict signatures, stapled tickets and Gatekeeper assessments passed on macOS.

The signed app started with a clean profile and with isolated profiles created by the original 2.1.0 and 2.2.0 packages. SQLite integrity passed in each case. Both upgrades retained the device ID, application key and shortcut. These checks used a separate copy and left the installed app in Applications untouched.

The tag and Windows assets are unchanged. Windows EXE and MSI downloads were verified without running them. The Windows installation tests below apply to 2.1.0.

Release history of the pipeline: beta.1 uploaded only its macOS DMG; beta.2 uploaded the DMG and the Windows NSIS installer. The Linux job has failed in its Rust check or test step on every release run since 1.9.1, so no Linux package has been published since then.

Run the validation stack and packaged physical smoke appropriate to the release claim. Report the checks actually run for that release separately from earlier results.

### Maris 2.1 release gate

**Maris 2.1 is the compatibility baseline.** Future releases must preserve backward compatibility with 2.1. Earlier releases are unsupported. Upgrades from Pastey, cross-version pairing with Pastey and attribution of legacy threads are outside the release gate. Keep the shared-folder safeguards. Earlier installer results below are historical evidence only.

| Area | Status |
| --- | --- |
| Desktop P0-5 | Windows installer and local checks passed. Two physical 2.1 devices verified LAN reconnect and bidirectional Share. Mac duplicate launch was refused. Codex CLI and desktop app-server attribution passed on both platforms. |
| P1 scope | Keep the [pending capabilities](#p1-physical-acceptance) in Preview in both README and release notes. Complete hardware and live-account checks before promoting them. Keep multi-peer Bridge disabled. |
| Release operation | After acceptance, run the version command on a clean checkout. The hosted workflow must build matching Apple Silicon DMG, Windows NSIS and MSI assets and pass the asset check. Linux is optional. The version command creates a commit and tag. Pushing that tag starts publication. |

**2026-12-27 · Local release decision.** Ready to cut 2.1.0 with the Preview scope above. The tested source is `cffd951` with documentation changes only. The isolated Mac build produced a 6,934,400-byte Apple Silicon DMG (SHA-256 `4ce3488aee6dba7a762c611d54e2cd65a30dc1c90b047a12c8521f9951923f1d`). Local candidates are evidence only. Publish the artifacts produced and checked by the tag workflow.

**Mac Codex attribution.** With a fresh temporary home and no inherited originator override, a probe used the Maris 2.1.0 initialization and thread-start requests against Codex CLI 0.170.0. The CLI and the desktop-bundled app-server 0.180.0-alpha.5.1 both read the same new thread with one completed turn and originator `Maris`. The response came from a loopback fixture. This was an API check. The two earlier live demo threads recorded `Codex Desktop` under the development launch environment. The probe did not relabel them or inspect the desktop sidebar.

**2026-12-27 · Physical Mac and Windows LAN, Maris 2.1, partial.** The Mac ran a 2.1.0 build from an isolated export of `cffd951`. The two test identities shared a subnet through the Mac's bridge interface. The Mac received Windows beacons. After two unclean exits, the original temporary Bridge reconnected without re-pairing at 01:46:23 and 01:48:50 UTC. A duplicate Mac launch reported `data_folder_in_use` on stderr and preserved the first process's marker and connection. This check occurred between transfers. Windows recorded the old peer session invalidation at 01:48:50 UTC and showed Connected at 01:48:52. Share delivered READY and ACK messages in both directions.

The Mac sent a generated 8,400,953-byte file. Windows reported one copy with the matching SHA-256 and returned it once at 01:51:39 UTC. The Mac received one separate inbox copy, byte-identical to the original (SHA-256 `6fb658f6d9a3a8178738baa26e15d973972fc257fe1d5e11ba6b86bfd99a09d5`). The temporary Mac profile had no Full Access grants or Agent conversations. During this run the Mac's default data, log and WebKit fingerprints stayed unchanged. The macOS preferences plist changed and contained file chooser settings. This run covered LAN Share and reconnect only.

The earlier Windows attempts (approximately 17:36–17:40 UTC on December 26) did not overlap the Mac default instance's 16:22:08–16:22:14 UTC run. The earlier target identity was never confirmed. The new test used a separate pairing and does not establish the cause of the previous timeouts.

**2026-12-27 · Windows release preflight after `febe0ca`.** The following local candidate includes two path display fixes. Activity now hides directories for rooted, drive-relative and parent-traversing paths outside a workspace. Source excerpts remove a verbatim Windows workspace prefix before replacing its shorter form. The Windows P0-5 decision above refers to the earlier two-instance run.

| Unsigned 2.1.0 candidate | Bytes | SHA-256 |
| --- | ---: | --- |
| `maris_2.1.0_x64-setup.exe` | 5,607,847 | `9b623357d1cb9436a25b6ddc814811ac1634eac0bba7cda6d41f2bab7c0cd6a0` |
| `maris_2.1.0_x64_en-US.msi` | 7,503,872 | `92f57992fd4e649ffd855baf6575851a942ff43ae12ece28e35275bbaaa83c19` |

- **Packaging.** An isolated 2.1.0 copy passed `npm ci`, `npm run build:checked:windows`, normalization and locked MSVC test compilation. The MSI retained the upgrade code and five legacy cleanup entries. Its extracted executable started twice on a fresh profile with a stable device ID and a valid SQLite database. Default profile, log and WebView fingerprints were unchanged. The installer upgrade cases below were not repeated with these bytes.
- **Regression work.** The first four-thread Rust run had 24 failures. All 24 and a new activity path regression passed on focused rerun. Windows fixtures now close SQLite handles before cleanup, respect read-only file sharing, avoid testing grants inside protected AppData, use native paths and Git Bash, and probe Claude authentication independently of the installed account. Two timing-sensitive Codex cases passed in isolation without changes to the timeouts. The complete four-thread rerun passed 826 Rust unit tests and one launch-argument integration test with zero failures and 37 ignored. Formatting, the default build check and the dev-fast check passed.
- **Local checks.** Desktop and Companion web builds and TypeScript checks passed. Frontend integration passed 92 tests and the transfer planner passed 63 tests. Six planner scenarios replayed. The Layer 4 matrix passed with `RUST_TEST_THREADS=1` after a parallel run observed three probes instead of two in `a_session_that_never_proves_itself_stays_unavailable`. Retry policy and assertions are unchanged. This PC used native MSVC. The separate GNU target and MinGW were unavailable.
- **Release tooling.** All 14 tests passed on Windows, including the two previously skipped cases. Actionlint 1.7.12 passed. Windows could not spawn the npm shim directly (`ENOENT`), so the release script now invokes the version checker with Node. A rehearsal in a separate export ran formatting, version edits, Cargo check and version consistency with simulated Git responses, stopping before staging. Tag metadata classified 2.1.0 as stable. The real asset check rejected the Windows-only set because the macOS DMG was absent. No tag or hosted workflow was started.

**2026-12-27 · Maris 2.1.0 on Windows 11 Pro x64 (10.0.26300), final two-instance checks.** Both roles ran on the same PC with disposable identities. These results cover the Windows simulation only.

- **Reconnect.** Two independent test processes used the production discovery packet handler on an ephemeral loopback UDP port. Files coordinated timing and supplied the port. Pair and reconnect messages traveled over UDP. Both signed HTTP joins succeeded. The receiving Host observed the same logical peer with a different transport key and received exactly one byte-identical 8,400,953-byte file. After Burn the live listener returned no valid reconnect offer.
- **Outage.** In a separate run, `wan_long_outage_fails_cleanly_and_the_bridge_reconnects` interrupted a 16 MiB transfer with a 45-second outage. The prior session was invalidated. The first check 0.05 s after simulated recovery found both directions connected. A new 1 MiB transfer arrived intact exactly once.
- **Desktop attribution.** The Codex desktop application's history API listed all three sampled Maris thread IDs (one local and two remote). Each was readable and matched a local index record with originator `Maris`. For the local thread the Maris conversation record, rollout metadata, CLI and desktop app-server agreed on the ID. Both providers returned the raw originator `Maris` and Maris classified the thread as its own. This verifies application data through the desktop API. No visual check of the sidebar was performed.
- **Release checks.** The versioned build passed formatting, locked test compilation, version consistency, bundle and size checks. All 92 frontend integration tests passed. Release tooling passed 12 tests with two Unix-only skips. The 2.1.0 version command was dry-run only in the source checkout. No release tag was created.

**2026-12-27 · Maris 2.1.0 on Windows 11 Pro x64 (10.0.26300), paired profile and Codex checks.** These checks used the fixed MSI candidate below and separate test builds of the same revision. All active tests used isolated data.

- **Existing pairing.** On a copy of the paired profile, Maris added five tables and preserved the existing rows and configuration. Initialization was stable on a second run. The original signing key produced a locally verified proof. The Bridge pin matched the trusted device. This profile had no Full Access grant or native conversation to resume. The original profile, logs and WebView files matched their pre-test fingerprints.
- **Populated test profile.** The installed MSI build retained the device identity, Bridge, peer pin, trust record, Full Access grant, conversation and envelope. Authorization required fresh proof. Maris resumed the existing real Codex thread and recalled the prior turn. It also started a distinct thread. The CLI and the desktop application's bundled app-server agreed on thread IDs and originators, including `Maris` for the new thread. Maris classified both as its own. The desktop UI was not inspected. The test process cleared inherited Codex thread and originator overrides and selected a supported model after the configured default was rejected.
- **Two Maris Hosts on one Windows PC.** Independent processes reconnected after transport key rotation and delivered one 8,400,953-byte file. Burn blocked reconnect. The test exchanged discovery messages through files and used loopback for transport. In a separate runtime pair, real Codex waited for Accept, continued the conversation under Full Access after a server restart and reported cancellation on both sides after Stop. Handoff waited for a separate Codex file approval. Approving only the expected one-file diff allowed Return and Apply to complete. Burn removed the test grant and blocked the next capability request.
- **Physical peer still unverified.** Two 120-second runs of the MSI payload each attempted reconnect eight times without a new peer session. Route checks received no signed LAN offer. The internet carrier initialized but the peer connection timed out. The cause remains undetermined. Remote recognition of the existing identity and end-to-end LAN and internet checks on distinct devices remain open.

**2026-12-27 · Windows 11 Pro x64 (10.0.26300), retest with local fixes on 28fb246, partial.** A separate 2.1.0 copy passed `npm run build:checked:windows`. Both unsigned installers were normalized and their hashes rechecked. These builds supersede the baseline below.

| Installer | Bytes | SHA-256 |
| --- | ---: | --- |
| `maris_2.1.0_x64-setup.exe` | 5,608,413 | `18df96b7e3ddb663d047e2fa007c455c8c778fdd3ee1009995c948c5a5fbe993` |
| `maris_2.1.0_x64_en-US.msi` | 7,503,872 | `9e36fbc43b48a55d555948db078305cef0b333530cf0c96385e2444d450289ee` |

- **MSI.** The WiX fragment targets the official 2.0.0 x64 product code. It reads the registered install location before removal. Upgrades from both Program Files and a custom path with spaces removed all three old links, left only Maris registered and installed two valid launch shortcuts. An unrelated file in the custom directory survived. A fresh install skipped the cleanup component. An already upgraded machine with only stale links does not trigger this rule.
- **Profile and lifecycle.** The MSI itself preserved the isolated database byte for byte. First launch added ten tables with no changes to existing rows. SQLite integrity, configuration and device ID checks passed. NSIS side-by-side installation, both refusal dialogs and restart after silent Pastey removal passed again. MSI duplicate launch and restart also passed. All test installations were removed. The original profile, logs and WebView content fingerprints were unchanged. Both upgrade profiles were unpaired.
- **Product defects.** Windows created the private conflict tree from a canonical base but compared it with an ordinary path on receipt storage. The corrected check requires a direct private container and its `tree` directory. Retention, recovery across restarts, discard and Burn tests passed. A Windows upload could queue the whole request before cancellation. Binary and JSON requests now supply 64 KiB slices with the original content length. Both passed the slow-reader cancellation test and six additional repeats. Cancellation cannot recall data already buffered.
- **Test issues.** Windows Codex fixtures now use Git for Windows at `%ProgramFiles%\Git` to run their shell scripts. The capture failure fixture creates an empty directory because executable bits do not exercise the same rejection on NTFS. The Claude tests now check the 2.1 conversation protocols and a Codex-only projection. Expiry tests advance the observation time to avoid short-uptime underflow. The emulated WAN expiry test originally cut the path before either chunk arrived. With the outage triggered by receiver progress it passed, including reconnect and full resend.
- **Checks.** Rust formatting and locked Windows test compilation passed. The targeted Rust run passed 137 tests (725 filtered out), with the ignored WAN expiry scenario run separately. Release tooling passed 12 tests with two Unix-only skips after making two assertions tolerate CRLF. The paired and cross-device gates listed below remain open.

**2026-12-27 · Windows baseline before fixes.** A separate export of `28fb246` with the five package version files synchronized to 2.1.0 passed `npm ci`, `npm run build:checked:windows` and `cargo check --locked --tests --manifest-path src-tauri/Cargo.toml`. The host used Node 24.15.0, npm 11.12.1, Rust 1.95.0 MSVC, MSVC 14.44.35207, SDK 10.0.26100.0 and WebView2 159.0.4402.78. Both official Pastey 2.0.0 x64 installers matched their release SHA-256. The unsigned local candidates were normalized and verified.

| Installer | Bytes | SHA-256 |
| --- | ---: | --- |
| `maris_2.1.0_x64-setup.exe` | 5,607,428 | `ae9ba57a091c0d50ac2eb65d5504417088bb22831188be77ecb8294fb3ae61a5` |
| `maris_2.1.0_x64_en-US.msi` | 7,499,776 | `526fbc1b0aa6188e8eb32c5deafc52635e80d7c9834d5a370cc4eb90be844785` |

Each run used a disposable unpaired profile via `PASTEY_APP_DATA_DIR` and a separate `WEBVIEW2_USER_DATA_FOLDER`. The default app data, logs and WebView file contents matched their pre-test fingerprints after cleanup. All test installs were removed.

- **NSIS.** Pastey installed into a test directory to avoid existing logs. Maris installed beside it at `%LOCALAPPDATA%\Maris`. Two uninstall entries and separate desktop and Start menu shortcuts pointed to the respective installs. After silent Pastey removal without data deletion, Maris restarted with the same configuration and device ID. No Startup shortcut was present. The Settings UI, default Pastey install path, login startup and reboot remain unverified. NSIS left remembered install paths that MSI reused. These test values were cleared before testing clean MSI upgrades.
- **MSI, reproduced twice.** Windows Installer detected the previous product under the expected upgrade code. Only Maris 2.1.0 remained registered. The old executable was removed and the new shortcuts targeted `%ProgramFiles%\Maris\pastey.exe`. **Three stale links remained** on the public desktop, in the Pastey Start menu folder and at `%ProgramFiles%\pastey\Uninstall pastey.lnk`. The old MSI conditions `RemoveShortcuts` on `Installed AND NOT UPGRADINGPRODUCTCODE`. Both upgrade logs showed that action skipped. Reinstalling and removing the old MSI after removing Maris cleared the links. On the repeat run the installer left the isolated database byte-identical. Maris startup added ten tables, preserved all existing table rows and the configuration including device ID, and passed SQLite integrity checking.
- **Mutual exclusion.** Windows UI Automation matched the running Pastey 2.0.0 warning on NSIS and the second Maris warning on both formats. After dismissal the second process exited with code 0. The first process stayed alive. Its marker, receive placeholder, database and configuration were unchanged. The live log changed. Relaunch after terminating the test process succeeded. Live transfers remain untested.
- **Regression evidence.** Six single-instance tests and the Codex origin classification test passed. The local index had Pastey threads only. Release tooling had two CRLF-sensitive failures and passed on an LF export (12 passed, two Unix-only skips). Of 109 selected Full Access, legacy task, pair harness, reconnect and join tests, 78 passed and 28 reported Codex launch failures with test fixtures. Three transfer failures repeated serially. The cancellation test counted 4,194,553 bytes on the socket including HTTP overhead against a 4,194,304-byte body. Both partial-expiry tests passed with the same binary after 30 minutes of uptime. Their fixtures use `Instant::checked_sub` with a 30-minute interval. A native probe returned `None` before that threshold and `Some` afterward. Ten peer capability tests passed. Two Windows Claude tests expected no Claude advertisement but observed the conversation capability. Reconcile those expectations with 2.1 and verify 2.0 refusal on devices.

At baseline, paired upgrade, signing key and grant retention, reconnect, LAN and internet interoperability, live Agent and transfer checks, and CLI/desktop thread matching were still open. See the later Windows results above.

**2026-12-27 · macOS 27.2.1 (26B131), Apple Silicon, partial.** The official Pastey 2.0.0 arm64 DMG matched the release SHA-256. A separate source copy versioned 2.1.0 passed `npm run build:checked`. The local `Maris_2.1.0_aarch64.dmg` passed image verification and its executable matched the build. Both bundles use `dev.localfirst.pastey` and `pastey`. The tests ran the extracted apps from a temporary Applications directory with isolated data and outbound traffic limited to loopback.

- Starting Maris beside Pastey gave `legacy_pastey_running` on stderr. The marker and a receive placeholder survived. After terminating Pastey, Maris started with the same byte-identical configuration including device ID. The database changed on startup. The profile had no signing key, paired peer or Full Access grant.
- A second Maris gave `data_folder_in_use` on stderr. The marker, receive placeholder, database and configuration were unchanged. Maris restarted after termination with a stale marker. Neither dialog was visually verified. Live transfers, paired upgrade, grant retention and two-device interoperability remain open.
- The local Codex index contained both originators and the Rust classification test passed. The indexed rollout files were unavailable for matching. The later isolated Mac attribution result is recorded above.
- During window inspection macOS opened an additional Maris on the default profile. It exited after six seconds. Database, WebKit and log fingerprints changed. The lifecycle log showed no pairing, permission or session action. No before-and-after row comparison was available. Exclude that launch from upgrade evidence.

**Earlier packaging evidence** (one Mac, Apple Silicon): the freeze check with `npm run build:checked` produced `Maris.app` (12 MB) and `Maris_2.0.0_aarch64.dmg` (6.6 MB); release normalization maps the DMG to `maris_2.0.0_aarch64.dmg`. The app's `Info.plist` has name Maris, identifier `dev.localfirst.pastey` and executable `pastey`; the DMG holds `Maris.app` and an Applications link. With `HOME` pointed at an empty folder, a pre-rename build (`5eb4a1a`) created its data there, then the built `Maris.app` started on it: the same data folder (`Library/Application Support/dev.localfirst.pastey`) and log folder (`…/pastey/logs`), the same `device_id` in its beacon, and `config.json` and the whole database unchanged byte for byte. `Maris.app` also opened the existing WebView storage of identifier `dev.localfirst.pastey`. The device signing key is created only when pairing or a device screen first asks for it, so this never-paired test device had none and the signing key's survival was not observed; its loading code is unchanged. Windows and Linux were not built.

### P1 physical acceptance

Keep these results separate from P0-5. Mark pending capabilities as Preview in the README and release notes. Record which checks passed on which devices before removing that label.

- [ ] Exercise [desktop checks A–D](#physical-acceptance-for-the-desktop-closure) on separate computers. Include first internet pairing, workspace transfer with Sources, exact native IDs, isolation after upgrade and relaunch. Keep multi-peer Bridge disabled.
- [ ] Complete [remote Claude](#remote-claude-code-physical-acceptance) and [Sources](#sources-validation-and-physical-acceptance) with the installed engines. Check remote DeepSeek on a shared folder, approval refusal, revocation during a turn, Stop, disconnect, Reconcile and recovery without duplicate execution.
- [ ] Verify the [Companion](#companion-verification) on a physical iPhone with two computers. Include access limits, notifications through the current production push path, Return and Apply.
- [ ] Observe a real account usage stop and, where the engine reports a reset, the same-session reminder on wake or reopen. Check that no prompt is sent automatically. Current quota evidence uses fixtures.

## Repository hygiene

Preserve unrelated worktree changes. Review `git status --short`, `git diff --check`, and the exact staged diff. Do not commit generated fixtures, build output, credentials, or temporary audit notes. Use ProGraph for navigation, then source/compiler/tests for authority. Update the canonical document that owns a topic instead of adding another status narrative; keep release history in [CHANGELOG](../CHANGELOG.md).
