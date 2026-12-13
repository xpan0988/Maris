# Maris on a phone: product definition (2026-12-14, revised)

Status: **approved direction, revised after review. Design and research only; nothing is implemented.** Source baseline `1150323`. The direction and its refinements are in [§0](#0-decisions-recorded). This document supersedes the mobile design written inside experiment E01 (`artifacts/experiments/2026-11-25-mobile-support/`, branch `exp/mobile-claude`, never merged), which [§4](#4-roles-considered) reviews.

**Definition.** The phone is the **Companion**: the user who owns a Host, present through another device. The principle is **equal visibility, reduced control scope**:
- **Equal visibility.** On each Host the user grants it, the phone sees what that Host's own UI shows its user: conversations, runs, approvals, incoming requests, Sources, Handoffs and movements, devices and their permissions.
- **Reduced control scope.** It controls less, and less deeply. It keeps work moving: it answers approvals, stops runs and continues conversations. It also directs work between Hosts: Continue with…, Handoff and workspace movement. It never changes who may do what.
- **Hosts execute.** Every action is a local-user command that the Host runs for its own user, under a grant given at that Host. The phone runs no Agents and carries no workspace. Nothing authoritative is kept on it.

The person authenticates once per app session, with Face ID or the platform's equivalent. Every request is authenticated cryptographically. A fresh confirmation is asked only for the few actions that send a folder to another machine or admit another device's work. Push notifications are a core capability, and no centrally operated service is mandatory.

<!-- fig:summary -->
~~~text
        Mac (Host)                                 Windows (Host)
  runs · approvals · Sources · shares        runs · approvals · Sources · shares
            ▲   ▲                                        ▲   ▲
   companion│   │ push (encrypted wake,         companion│   │ push
   link     │   │ via an optional relay)        link     │   │
            └───┼────────────────┬───────────────────────┘   │
                └────────────────┼───────────────────────────┘
                                 │
                         Phone = Companion
     sees as you see at each Host · acts within an app session (Face ID once)
     directs Continue with… / Handoff / movement: the Hosts execute them
~~~

## Evidence labels

- **[repo]**: Maris code and docs at `1150323`, named by file or document.
- **[E01]**: the 2026-11-25 mobile-support experiment package.
- **[platform]**: platform documentation or vendor statements read on 2026-12-14. Sources are listed at the end.
- **[to verify]**: a platform fact that would change the design if it were wrong, and that has not yet been checked on a device. Phase 0 ([§8](#8-roadmap)) settles these.
- **[judgement]**: a product decision argued here, not measured.

## 0. Decisions recorded

On 2026-12-14 the user approved the Companion model with these refinements. Each is folded into the sections named.

| # | Decision | Where it lands |
|---|---|---|
| D1 | **Equal visibility, reduced control scope.** The phone is the user's mobile control surface, not only a monitor or an approval tool | §5 principles; §6.1 shows everything the Host shows its user; §6.2 limits control |
| D2 | **Keep Handoff, Sources, session continuation, and starting workspace movement between desktop Hosts.** The phone directs these and the Hosts execute them | §6.2; §7.1 allow-list; phases 3–4 |
| D3 | **Authenticate the person once per app session** with Face ID or the platform's equivalent, not on every ordinary action. Keep request authentication (cryptographic) separate from user authentication (repeated) | §7.2, which replaces the per-action presence proof of the first draft |
| D4 | **Preserve** Host-side authority, explicit grants, revocation, state validation and the native Agent security boundaries | §7.1 invariants; §7.4 |
| D5 | **Push notifications are core**, and no centrally operated service is mandatory | §7.5; push moves into phase 2 |
| D6 | **The client core is transport-agnostic.** iroh is the current carrier implementation, and the Companion architecture does not depend on it | §7.3, §7.6 |
| D7 | **Skip the two-week demand experiment** (M-E1). Spend the time on technical feasibility and on building the product | §8: phase 0 is feasibility spikes |
| — | The other architectural recommendations of the first draft stand: the Companion grant, the companion link, the attention projection, client-core extraction, the Tauri 2 shell with its own UI entry, iOS first, and the desktop prerequisites | Unchanged in substance |

The brief also said not to add unnecessary subsystems and not to redesign the desktop. Every desktop change below is therefore an addition beside existing code: a service that calls the existing commands, a grant store, a projection and a push sender. The one restructuring is the client-core extraction, a refactor with no change in behaviour (§7.6).

## 1. What Maris is, as far as a phone is concerned

| Fact | Consequence for a phone | Label |
|---|---|---|
| Maris's primary product is native Agents (Codex, Claude Code) running on the Host whose installation, sign-in and folders they use. Maris owns WHERE and authority; the Agent owns HOW | No Agent runs on a phone, and iOS does not let an app start child processes. The phone has no execution to offer. Its value is visibility and direction | [repo] architecture.md |
| A remote run is admitted only by the executing Host's **Accept** (executor Review: process-local, two-minute expiry) or by **Full Access** that Host's user gave the requesting device | When the user is away, nobody is at the Host to Accept. A phone that directs work between Hosts must be able to answer that Review as the Host's user, or the work waits | [repo] Layer 5 → Direct remote invocation |
| Every native task has one immutable owner: **Local**, or the Bridge it was created on. A Local task's approvals are answered only by `respond_local_native_decision`, a local command no peer reaches. A Bridge can stop only its own tasks | The commonest case, a run started at the desk, cannot be approved, stopped or continued from any other device today | [repo] Layer 5 → Native approval requests |
| Full Access lets a device start runs in any folder by path and open a Developer Terminal, with the rights of the Maris process. It never answers native approvals | It is too broad for a phone, and it still does not reach Local runs | [repo] Layer 5 → Full Access |
| The execution profile applies only to Locally owned conversations | Runs started from the phone should be Local, so they get the user's profile | [repo] Layer 5, runs.rs |
| **Continue with…** (`continue_session_with`) opens a new conversation with a session attached as a Source, in a folder on this device or in one a connected device shares for Agent requests. **Handoff** sends a folder to another device's Codex with the conversation's Sources (`propose_…_workspace_movement`, then the requester's movement approval `approve_…_workspace_movement`). That approval covers sending, the remote run, Return and applying the result to an unchanged source. The executing Host still admits the run by Accept or Full Access | Each of these is a local-user command on the Host that holds the material, with an admission step on the receiving Host. A phone can direct them by asking each Host in turn, without carrying any of the material | [repo] Layer 5 → Sources, explicit movement; commands.rs |
| Sources are a per-conversation grant of up to 8 sessions (`attach_conversation_source`, `detach_conversation_source`), read through read-only MCP tools on the Host | Attaching and detaching are local-user commands with a clear scope | [repo] Layer 5 → Sources |
| Notifications exist for the runs this user started: finished, failed, outcome unknown, commands left running, waiting for approval (`NeedsYouV1`). They go to a local OS notification, or to a program the user chose. There is no Maris cloud | The event model a phone needs already exists on the Host | [repo] runs/notify.rs |
| Connectivity sits behind Maris's own `Carrier` / `CarrierLink` / `InboundSink` traits. iroh is one implementation (`iroh_carrier.rs`), and tests use an in-memory one. First pairing across the internet uses a `maris-pair:` ticket plus the 8-digit code | The client core can depend on the trait rather than on iroh (D6). The ticket plus code fits in a QR code | [repo] Layer 4 connectivity |
| Liveness probes every 2 s (LAN) or 5 s (tunnel). Reconnect is symmetric, and each side runs a room server. Nothing is queued for an unreachable device | A suspended phone would look like a failing peer, so the link must be client-role (§7.3). Actions are never queued | [repo] Layer 4 Bridge, connectivity |
| There is no start-at-sign-in setting and no Headless Host. The Host must be on, awake and running Maris | The phone's value depends on the desktop being reachable, and it must say so honestly when it is not | [repo] feature-inventory |
| The Rust crate is one binary of about 160,000 lines | Compiling the whole Host for a phone, as E01 tried, is the wrong approach. A small client core is needed (§7.6) | [repo] `wc -l` |
| The user decided on 2026-11-25 that "local-first does not mean local-only": optional channels, mobile push included, are allowed if they carry no authority and keep content local unless permitted | Push can be core (D5) as long as it decides nothing and carries no content in the clear | [repo] unattended-collaboration.md Decision 2 |

## 2. What a user needs away from their computer

Maris's users start long native Agent runs on a Mac or a PC and then leave. Away from the computer the need is not to do the work but to **know where it stands, keep it moving, and send it where it can continue** [judgement]. E01 showed the cost of being away: a run waited 47 minutes on an approval nobody saw [E01].

| # | Job | What it means on the phone |
|---|---|---|
| 1 | **Know** | Has it finished, failed, or is it waiting for me, and on which Host? Told even when the app is closed (push) |
| 2 | **Decide** | Approve once or deny the exact command or file change; Stop a run that is going wrong; answer another device's request to run here |
| 3 | **See** | Everything the Host shows me about my work: conversation history, what changed, Sources, where each piece of work is, and which device may do what |
| 4 | **Steer** | Send the next message, pick a model, continue a discovered session, attach or detach a Source |
| 5 | **Direct** | Move work to where it can continue: Continue with… another Agent or Host when one hits a usage limit; hand a folder to another Host's Agent |
| 6 | **Start** | Begin a conversation in a folder the Host already knows |
| 7 | **Hand over material** | A photo, a screenshot, a link or text from the phone into a Host's Inbox |

What the phone does **not** do, and why:
- **Run Agents.** No native Agent runs there.
- **Change who may do what.** Pairing desktops, sharing folders, giving or taking Full Access, execution profiles, Burn and settings are rare, consequential, and belong at the Host whose authority they change. The phone **shows** all of them (D1) but changes none of them.
- **Reach new places.** No path entry and no new folders. The phone works only in the Places the Hosts already have.
- **Developer Terminal.** A terminal does not fit a phone screen, and an arbitrary shell is the opposite of reduced control.

## 3. Mobile constraints and what each one decides

| Constraint | What it means | Design consequence |
|---|---|---|
| **Foreground only** | iOS suspends an app soon after it leaves the screen. There is no general background execution [platform: Apple DTS] | The phone dials out when opened, reads the current state, acts, and lets go. "Phone not open" is the normal state for a Host, not a failing peer |
| **Connectivity** | Cellular, changing Wi-Fi, captive portals. Inbound connections to a phone are impractical | Only the phone dials. The internet carrier is the usual path, with the LAN as an optimisation. Payloads are small (state, text, decisions, manifests) |
| **Authority** | A phone is lost or stolen more often than a desktop | The phone is never a principal of its own. It acts as the Host's user under a grant given at the Host. The person is authenticated per app session, every request is authenticated cryptographically, and a fresh confirmation is asked for the few actions that widen what crosses between machines (§7.2) |
| **Session continuity** | Any action can be cut off mid-flight | The Host is the only source of truth. Every action names the state version it was taken against and carries an attempt id. An uncertain outcome is resolved by reading again, never by resending |
| **Background operation** | None that can be relied on | Work the phone directs runs entirely on the Hosts. Once the phone has started it, the phone's absence changes nothing |
| **Notifications** | A closed app can be reached only through APNs (iOS) or FCM / UnifiedPush (Android). Sending through APNs needs the app publisher's credentials, which cannot be shipped inside a desktop app [platform] | Push is a Host → relay → platform path with end-to-end encrypted payloads. The relay is a small open-source, stateless forwarder that decides nothing. The product never requires one (§7.5) |
| **Screen and input** | Small screen, touch, dictation, interruptions | Equal visibility does not mean the desktop's density. Attention comes first, then one object per screen, with drill-down for detail |

## 4. Roles considered

| Role | Verdict |
|---|---|
| **A. Independent Host** (the phone offers capabilities to Agents elsewhere) | **No.** It has no native Agent, cannot serve requests while suspended, and sensors would raise privacy questions no user has asked. Getting a photo to a Host is better as job 7, started by the user |
| **B. Peer requester** (another Bridge device, E01's design) | **No.** It needs an Accept nobody is there to give, or Full Access, which is too broad for a phone. It cannot reach Local runs at all |
| **C. Remote UI in a browser** | **No.** It cannot reach a desktop across NATs without a server, needs a second protocol implementation, and has no hardware-bound key Maris controls |
| **D. Notification channel only** | **No as a product; kept as a fallback.** The user's own notify program with deep links remains a way to be told without any Maris relay (§7.5) |
| **E. Companion** | **Approved.** The phone is the Host's user, present elsewhere. It reuses Local ownership and the existing local commands, so nothing in native execution, Room Control authority or Full Access changes |

## 5. Product definition

**Maris on a phone is the Companion: your mobile control surface for your own Hosts. You see what you would see at each Host, keep work moving, and send it where it can continue. The Hosts do the work.**

Principles:
1. **Equal visibility.** Whatever a Host's UI shows its own user, the phone can show, with the same rules: another device's sessions only as that device shares them, and untrusted text rendered safely. The phone shows no more than the Host would.
2. **Reduced control scope.** The phone acts only through a fixed allow-list of the Host's existing local-user commands (§7.1). It never changes trust, sharing, grants, execution profiles or settings, never opens a terminal, and never reaches a folder the Host does not already offer.
3. **The phone directs; the Hosts execute.** A cross-Host operation is started by asking the Host that holds the material, and admitted by the Host that will run it. The phone carries no workspace and no Agent content between Hosts. Once started, the work does not depend on the phone.
4. **The Host decides.** Each Host checks its grant, the app session, the state version and, where required, a fresh confirmation, then runs exactly what its own UI would have run. Existing boundaries apply unchanged: ownership, admission, approval digests, writer locks, exclusivity and the execution profile.
5. **Authenticate the person per session and the request every time.** Face ID once opens an app session. Every request is authenticated by the link and the session. Step-up is kept for actions that widen what crosses between machines.
6. **Nothing authoritative on the phone.** No state of record, no queue of actions, and a labelled, encrypted cache. Losing the phone loses no work, and revocation at any Host ends its reach there.
7. **Honest about reachability.** "Mac: not reachable, last seen 14:02" is a correct answer. A Host that cannot be reached is never shown as idle or done.

## 6. Functional scope

### 6.1 Visibility: what the phone shows (D1)

Everything here is read through the Host and shown as the Host shows it. No user confirmation is needed beyond the app session.

| Area | Shown on the phone |
|---|---|
| **Needs you**, across all Hosts | Pending approvals; incoming requests waiting for this Host's Accept (executor Reviews and received movements); finished, failed and outcome-unknown runs; commands left running; Reconcile and Return states |
| Conversations and runs on the Host | List, full history paged from the Host, task states with the honest codes ("Stop requested · not confirmed"), and what changed |
| Remote work | Tasks this Host requested on other devices, and tasks other devices run on this Host, as the Host sees them |
| Sessions | Codex threads and Claude Code sessions discovered on the Host, with writer state; sessions on other devices only as shared with this Host |
| Sources and lineage | Each conversation's Sources; "Continues S1" and "Continued with … in …" |
| Handoffs and workspace movements | State, Return, applied or retained-on-conflict result |
| Devices and permissions | Bridges and their connection and path; shares and their switches; Full Access given and received; trusted devices; Companions; open Developer Terminals (who and since when, never their screen) |
| Host configuration | Execution profile, Codex network folders, Across the internet, notification settings, Agents and models available |
| Inbox and transfers | List and state. Opening a file on the phone comes in phase 5 |
| Managed Plans | Status only |

### 6.2 Control: what the phone may do (D1, D2)

Legend: **Include**: in the core product. **Adapt**: reshaped for the phone. **Exclude**: not on the phone. **Later**: after the core. "Step-up" means a fresh platform authentication for that action (§7.2).

| Capability | Phone | Notes |
|---|---|---|
| Approve once / Deny a native approval | **Include** | Local tasks through `respond_local_native_decision`; the Host's own remote tasks through `respond_remote_native_decision`. Bound to the review digest, and the phone shows the full content (at most 10 KiB). Approve once only. The grant can require step-up for approvals (§7.2) |
| Stop, Reconcile, Retry result Return | **Include** | The same commands and codes. Discard result is excluded, because it destroys a retained result |
| Continue a conversation; model and effort for the next turn | **Include** | `start_local_turn`: Local ownership and the user's execution profile |
| New conversation | **Adapt**: in the Host's existing Places only | No folder picker and no path |
| Continue a discovered session (Codex thread, Claude Code session) on the Host | **Include** | `continue_native_session`, with the same marker check ("the session still ends where you saw it") and the same writer-lock rules |
| Attach or detach Sources | **Include** | Attach chooses among sessions the Host can already read: its own, or ones shared with "Agents may read sessions" |
| **Continue with…** on the same Host | **Include** | `continue_session_with` with a Place on that Host |
| **Continue with…** in a folder another device shares with this Host | **Include** (directed) | Host A asks Host B as today. B admits it by Full Access, or by its Accept, which the phone can give as B's Companion with step-up (next row) |
| **Answer an incoming request on a Host** (executor Review, received movement) | **Include**: Accept with step-up; Deny without | It runs `accept_native_invocation_review` / `deny_native_invocation_review` as that Host's user. The phone shows the requesting device, the capability and the Host's shared folder. Reviews expire after two minutes and are process-local, so this works best when the phone itself directed the request |
| **Handoff** and **workspace movement** between Hosts | **Include** (directed), step-up | The phone picks a Place on the source Host and a target Host's Agent. The source Host runs `propose_…_workspace_movement`; the phone shows the movement's Review (the file summary the desktop shows) and the user approves with step-up (`approve_…_workspace_movement`). The target Host admits it by Full Access or by the phone's Accept as its Companion. The phone never carries the folder |
| Sessions on other devices | **Include**, read and Continue with…, through the Host | As the Host sees them |
| Give up this phone's grant | **Include** | "Remove from this phone" |
| Send text, photos and files to a Host's Inbox; open a file from a Host's Inbox | **Later** (phase 5) | Bounded size, sent only over a live link, never queued |
| Actions that only narrow authority: revoke a device's Full Access, close a Developer Terminal another device opened | **Later** | Useful when a laptop is lost. They narrow authority and never widen it, so their only risk is denial of service. Each needs step-up |
| Pair desktops, share folders, give Full Access, trust, Burn, execution profile, settings | **Exclude** | Visible (§6.1), changed only at the Host |
| Developer Terminal | **Exclude** | Visible as a fact only |
| Path entry, new Places, Find file | **Exclude** | The phone never widens where Agents run or what is searched |
| Managed Plan Review and approval | **Exclude** | Not the primary product path |
| Full Access to or from a phone | **Exclude** | The Companion grant replaces it, with less reach |

## 7. Architectural implications

Five things are new: the **Companion grant**, **app-session authentication**, the **companion link**, the **attention projection**, and the **push path** (a sender on the Host, plus a relay that is optional and replaceable). Everything else is reused. No new owner type, task kind, execution path or admission principal is added.

### 7.1 Authority: the Companion grant

**What it is.** A durable record on a Host, created only by that Host's local command after informed consent: *"This phone may see your work on this computer and act as you, within the listed actions, while you are signed in to the app on it."* It names one paired phone by its device key, its pinned HostRef and its registered **Companion key** (§7.2).

**Lifecycle.** It is modelled on Full Access (`full_access_grants`, `FULL_ACCESS_IS_ACTIVE`):
- it is given only by `grant_companion` at the Host. No Room Control event reaches it, and a test asserts that `room_control.rs` names none of its mutators;
- it is active only while unrevoked, with the device trusted with exactly that key, and the link live, unburned and pinned to that key;
- it ends on Revoke at the Host, when the device is forgotten, when another key is paired, on Burn of the companion link, or when the phone gives it up. Revocation is stored first and also ends the phone's app sessions at that Host. Runs are not stopped: they are the user's own Local runs or ordinary admitted tasks;
- options chosen at grant time: require step-up for approvals (default off), and lapse after N days unused (default off).

**What it allows: a fixed allow-list of existing local-user commands, never a general proxy.**

| Class | Commands | User authentication |
|---|---|---|
| See | The attention projection (new, §7.4), plus the read commands behind §6.1 | App session |
| Act | `respond_local_native_decision`; `respond_remote_native_decision` for this Host's own tasks; `cancel_native_agent_task`; `reconcile_remote_native_agent_task`; `retry_native_agent_workspace_result_return`; `start_local_turn` in existing Places; `continue_native_session`; `continue_session_with`; `attach_conversation_source`, `detach_conversation_source`; `deny_native_invocation_review`; give up the grant | App session (approvals: step-up if the grant says so) |
| Direct | `accept_native_invocation_review` (including received movements); `propose_remote_native_codex_workspace_movement` and `approve_remote_native_codex_workspace_movement`, with a **Place id** that the Host resolves to its own path | App session **and step-up** |

The companion service calls the same functions the Tauri commands call. Where a desktop command takes a path, the service accepts only a Place id from the Host's own list and resolves it there. This is how "no path entry" is enforced, and it needs no change to the command.

**What it never allows:** Developer Terminal; a folder by path or a new Place; Full Access, share, trust, pairing, execution-profile, network or settings changes; Discard result; managed Plans; anything not on the list.

**Ownership.** A run the phone starts is **Local** on that Host, exactly as if typed there. A run the phone directs onto another Host is owned by the requesting Host's Bridge on the executing Host, as today. The Host records "from <phone>" as display provenance, never as owner or authority.

**Invariants kept:** Bridge membership is never execution authority, and pairing a phone grants nothing until `grant_companion`. There is one immutable owner per task. Maris never answers a native approval by itself. Connectivity and push infrastructure decide nothing. Full Access is unchanged and is never implied by a Companion grant.

**Invariants amended**, stated plainly:
1. *"`respond_local_native_decision` is never reachable from a peer"* becomes *"…except from a Companion this Host's user granted, within an app session the Host accepted"*. The same applies to every other command on the allow-list.
2. *Executor Review is answered "by a person at the Host"* becomes *"by this Host's user, at the Host or through a Companion they granted, with step-up for Accept"*. Accept stays one-shot and is bound to the exact binding and expiry, as today.

### 7.2 Authentication: app session, request, step-up (D3)

Three things are kept separate:

| Layer | Proves | When | How |
|---|---|---|---|
| **Request authentication** | This request comes from the granted phone, in this link session, unreplayed and unmodified | Every request | The link's session keys and encrypted, replay-protected envelope (the existing Room Control rules), the phone's device-identity proof per session (as `native_agent.device_identity`), plus an attempt id and a state version per action |
| **App session** (user authentication) | The person unlocked the Companion recently | Once per app session | Face ID / Touch ID / Optic ID or the device passcode on iOS (LocalAuthentication), BiometricPrompt on Android. This unlocks the hardware-bound **Companion key** (P-256, non-exportable, Secure Enclave or StrongBox, access policy "user presence"). The app makes an ephemeral session key and the Companion key signs a **session certificate**: `{phone device key, ephemeral public key, issued, not_after}` |
| **Step-up** | The person confirmed this exact action now | Only the Direct class, and approvals if the grant requires it | A new platform prompt. The Companion key signs `{grant id, HostRef, session pair, command, argument digest, state version, Host nonce, time}`. One prompt may sign the matched pair in a directed operation (the movement approval on the source Host and the Accept on the target Host), shown together |

How the app session works:
- **Opening.** When the app opens, or after it locked, the user authenticates once. The phone then presents the certificate to each Host it connects to, and proves the ephemeral key by signing that link's session pair and a Host nonce. The Host checks the certificate against the grant's registered Companion key and admits requests on that link until the certificate expires.
- **Ending.** The phone ends the session (discarding the ephemeral key) after the app has been in the background for more than 5 minutes, on device lock, on "Lock" in the app, or when `not_after` passes. The Host enforces `not_after` itself (default 12 hours) and drops sessions on Revoke. The phone can therefore end a session early, and the Host bounds it whatever the phone does.
- **What it covers.** Within a session, everything in See and Act runs without prompting. This is D3: ordinary use is not interrupted.
- **What the Host cannot know.** The Host cannot see biometrics. It trusts that the Companion key's access policy requires user presence, which the phone set when it made the key. Key attestation (Android key attestation, Apple App Attest) could prove the key is hardware-bound. It is listed as Later, because the threat it addresses (a modified app on a phone the user owns) is outside the Companion's purpose.

Why step-up applies to the Direct class only [judgement]: those actions widen what crosses between machines. A folder leaves one Host, or another device's request is admitted to run. Approvals are bounded already (Approve once, exact digest, the execution profile's sandbox), and they are the commonest action, so prompting on each would undo D3. A user who wants a prompt on every approval can turn on the grant option.

### 7.3 Connectivity and the companion link (D6)

The link reuses the parts that work: SPAKE2 pairing by code, pinned device and carrier keys, signed reconnect, the encrypted Room Control envelope with its replay and rate limits, and the Bridge's Burn and revocation lifecycle. Storage can model it as a Bridge of kind `companion`. It differs where a phone differs:

| | Desktop Bridge | Companion link |
|---|---|---|
| Who dials | Both sides; each runs a room server | **Only the phone.** Nothing listens on the phone |
| Liveness | Probes every 2 s / 5 s | Kept alive while the app is in the foreground. Absence is normal ("Phone: not open"), and the Host never reconnects |
| Host → phone events | Room Control POST to the peer's room server | A stream the phone holds open on its own connection while in the foreground |
| Path | LAN preferred, carrier optional | Any `Carrier` that reaches the Host. Today that is iroh (direct or relay), or the LAN or overlay when present |
| Pairing | Code, or ticket plus code | The Host shows a QR code of the ticket plus code; only the phone scans |
| On the desktop | A Bridge in the sidebar | Settings → Devices & trust → **Companions**: the phone, its grant and options, last used, Revoke |
| Several Hosts | One pairing per Bridge | One link per Host. The phone combines them itself and never relays between Hosts |

**Transport-agnostic.** The companion protocol is defined above the existing `Carrier` contract: an ordered, reliable byte stream to a named key, with no authority. The client core depends on the trait, not on iroh. iroh is the first implementation (direct QUIC with relay fallback, with Swift and Kotlin support upstream [platform]). A LAN or overlay stream is a second, and the in-memory carrier is used for tests. Replacing iroh means a new carrier implementation and a new name in carrier cards. Nothing in the Companion design changes.

### 7.4 State and continuity

- **The attention projection** (new, on the Host). A bounded, versioned list of what needs the user now, derived from state the Host already keeps: pending reviews; executor Reviews and received movements waiting for Accept; failed and outcome-unknown tasks; commands left running; Return and conflict states; finished runs not yet seen. Each item has a stable id, a kind, an Agent, a Place name, a time and a state version. It uses the `NeedsYouV1` vocabulary plus `request` for incoming Reviews. It is *current state*, so an item answered at the desk disappears on the phone.
- **"Seen".** A finished item leaves the list once opened on any device. This is a small per-Host fact, not a queue.
- **Versioned actions.** Every Act or Direct request names the state version it was taken against. The Host refuses it if the state moved (the review answered, the session gained a turn, the run ended, the Review expired), and the phone refreshes. This generalises the existing "the session must still end where you saw it" rule.
- **Ambiguity.** Each request has an attempt id. If the link drops before the answer, the phone shows "sent, outcome not known" and reads again on reconnect. It never resends or queues, as in [Layer 4](../layers/layer-4-connectivity.md#decisions).
- **Directed operations.** A Handoff or movement is a sequence the phone drives across two Hosts: propose on A, approve on A, Accept on B, unless B has given A Full Access. Each step is an ordinary state on its Host, so if the phone goes away in the middle, nothing is half-authorised. The movement waits in its existing state on A, or as a pending Review on B that expires as today, and the phone resumes from what it reads. After admission, the Hosts run Return and apply as today, without the phone.
- **Cache.** The last projection and the objects opened are kept encrypted at rest under a platform-keystore key, labelled with their time, and cleared when the grant ends or the Host is removed.

### 7.5 Notifications (D5)

**Source.** The Host's existing notify events (`NeedsYouV1`), plus `request` for incoming Reviews, which expire in two minutes and so need prompt delivery. A notification is sent only for an item the phone has not seen, with a collapse id per item and a rate limit per Host.

**Path.** Host → push relay → APNs / FCM → phone:
- **Payload.** `{send capability, ciphertext}`. The ciphertext is the kind, Agent, Place name, Host and item id, encrypted under a **notification key** the phone gave the Host through the encrypted link at grant time. A notification service extension (iOS) or the app's messaging service (Android) decrypts it on the phone and shows "Codex waits for your approval in scheduler · Mac". Content details (the command text, a reply) stay off by default, as on the desktop.
- **Relay.** A small, stateless open-source service. The send capability is the phone's push token sealed under the relay's key, which the phone obtained when it registered and handed to the Host. The relay unseals it, forwards, and keeps nothing. It sees tokens, timing and volume; it never sees content, and it decides nothing. A notification carries no authority: acting always means opening the app and acting within an app session.

**No mandatory central service.** The platforms set what is possible here, and this design is explicit about it:
- An App Store build can be woken only through APNs with the publisher's key [platform]. For the official iOS app, the Maris project therefore operates a default relay. It is replaceable by anyone who builds their own app with their own key, and it is never required:
  - the app works fully without push, refreshing whenever it opens;
  - the Host's existing **notify program** remains an independent channel, for example a self-hosted ntfy. The Host adds a `maris://host/<id>/item/<id>` link to its payload, so that tapping the notification opens the Companion at that item.
- On Android, **UnifiedPush** lets the user's own distributor (such as ntfy) deliver directly, with no Maris relay. FCM through the relay is the default for users without one.
- Push is off until the user turns it on during pairing, and it can be turned off for each Host.

**Later.** Approve once and Deny buttons on the notification itself, under `authenticationRequired`. They are best-effort: they need an unlocked device, handlers may not run after a force-quit, and network calls from notification handlers are reported unreliable [platform]. A Live Activity for a running turn, and a widget for Needs you.

### 7.6 Code structure

- **Client core (`maris-link`, working name).** A workspace crate holding pairing (SPAKE2, offers, `/join` proofs), device identity, the Room Control envelope (crypto, replay, bounds), the `Carrier` trait with its iroh and in-memory implementations behind features, the companion request and response types, and session-certificate verification. The desktop depends on it too, so the protocol has one implementation. Extraction is a refactor with no change in behaviour, checked by the existing desktop suite.
- **Host side** (additions only):
  - a companion service in `HostRuntime` that admits link requests through the allow-list and calls the existing functions;
  - the grant store, the consent dialog and the Companions section;
  - the attention projection;
  - app-session and step-up verification;
  - the push sender, and the deep link in the notify payload.
- **Desktop prerequisites**, small and useful on their own: start Maris at sign-in, and keep the Host awake while a run is active or waiting (a macOS power assertion, Windows `SetThreadExecutionState`), as a setting.
- **Phone shell: Tauri 2 mobile with its own UI entry.** It reuses the React pieces that fit (Markdown renderer, conversation thread, design tokens) and has its own screens. Native pieces are small plugins: keystore and Companion key, LocalAuthentication / BiometricPrompt, QR scanning, push token, the notification service extension and, later, a share extension. Tauri's push plugins are community-maintained, not official [platform]. If phase 0 shows that Tauri cannot host the app extensions, the client core's request and response boundary is exposed through UniFFI to a native Swift or Kotlin shell. The architecture does not change, only the shell.
- **Relay.** A separate small binary in the repository (`tools/push-relay` or similar), with no shared state and no dependency on the Host crate.

### 7.7 Security and privacy

| Threat | Mitigation |
|---|---|
| Lost phone, locked | The app session ends on device lock. The Companion key needs user presence. The cache is keystore-encrypted |
| Stolen phone, unlocked, with an app session open | The holder can See and Act until the session ends: 5 minutes in the background, device lock, or the Host's 12-hour limit. Direct actions still need step-up. Approve once only. The execution profile's sandbox stays the boundary. Revoke at any Host ends it there at once. This is the accepted cost of D3, kept small by short session limits |
| Lost phone while the user cannot reach a Host | No new app session can be opened without user presence. Optional lapse after N days unused. Revocation needs the Host, which is a stated limit |
| A peer tries to act as the Companion | The grant names the phone's device key, the pinned link and the Companion key. Room Control cannot create or change a grant. Session certificates verify only against the registered key |
| Replayed or stale action | Envelope replay protection, attempt ids, state versions, Host nonces in step-up signatures, review digests and Review expiry |
| A directed operation hijacked mid-way | Each step is an ordinary admitted state on its Host, bound to its own session and digest. Step-up shows the source Place, the target Host and Agent, and the file summary together |
| A compromised relay or carrier relay | It sees tokens, keys, timing and volume, never content, and it cannot act. The payloads are end-to-end encrypted. Users can avoid the relay (UnifiedPush, the notify program, no push) |
| Agent output as an attack on the user | The desktop's untrusted-text rules: sanitized Markdown, no HTML or fetched images, and faithful rendering of approval content |
| Scope creep toward parity of control | The allow-list is closed in code, with a test that every companion route maps to a listed command, and §6.2's exclusions |

## 8. Roadmap

Each phase ends in something that can be used, with an exit criterion. iOS comes first: its limits are the stricter ones, and the project's own devices include an iPhone. Android follows the core.

| Phase | Goal | Scope | Exit criterion |
|---|---|---|---|
| **0. Feasibility** (time-boxed, about 3 weeks; spike code outside the product tree) | Retire the platform unknowns that would change the design | **S1 carrier:** the Rust client with iroh inside a Tauri iOS app; cold dial to the first authenticated response on LTE, direct and relayed, 20 runs; recovery after background and foreground. **S2 authentication:** a Secure Enclave P-256 key with user presence from a Tauri plugin; a session certificate verified by a Rust Host; step-up signing two payloads under one prompt. **S3 push:** a prototype relay to APNs; a notification service extension in a Tauri iOS project decrypting the payload; Host event to Lock Screen latency. **S4 shell:** TestFlight build with the extension targets and the Local Network text | A go / no-go note for each spike, with measurements. The shell decision (Tauri or a native shell around the client core) is recorded |
| **1. Client core and Host side** | One protocol implementation, and the Host ready for a Companion | Extract `maris-link` (transport-agnostic, iroh as one carrier). Companion link, grant store, consent, Companions section, app-session and step-up verification, attention projection, allow-list. Start at sign-in; stay awake | The desktop suite passes unchanged. A headless test client over the in-memory carrier pairs, opens an app session, reads the projection, and is refused after Revoke, after `not_after`, and for an unlisted command |
| **2. See and be told** (iOS) | Jobs 1 and 3: equal visibility, and push | The app: QR pairing, Face ID app session, Needs you across Hosts, conversations, tasks, reviews, Sources and lineage, movements, devices and permissions, Host configuration, all read-only. The push sender and relay, the notification extension, deep links in the notify payload | On an iPhone on cellular with a Mac and a Windows PC: an approval wait at the Mac reaches the locked phone; opening shows the current state within 5 s; the relay's logs show no content |
| **3. Act** | Jobs 2, 4 and 6 on one Host | Approve once / Deny, Stop, Reconcile, Retry Return; continue a conversation; new conversation in a Place; model and effort; continue discovered sessions; attach and detach Sources; Continue with… on the same Host. Versioned actions and "outcome not known" | Physical acceptance: approve a Codex command and deny a file change on a Local run at the Mac; Stop on Windows; continue a Claude Code session and finish at the desk; refusals for a stale version, an expired session and after Revoke |
| **4. Direct across Hosts** | Job 5 | Continue with… into a folder another Host shares; Handoff and workspace movement from a Place; Accept or Deny incoming requests; step-up, one prompt for a matched pair | With nobody at either desk and no Full Access: Codex on the Mac hits a usage limit, and from the phone the work continues with Claude Code on Windows; a Mac folder is handed to Windows Codex, then returned and applied |
| **5. Android and hand over** | Second platform; job 7 | The Android app (StrongBox, BiometricPrompt, FCM through the relay or UnifiedPush without it); share sheet → Send to <Host>; open a file from a Host's Inbox | Phase 2–4 acceptance repeated on Android; a 20 MB photo reaches the Mac's Inbox over the relay with a matching digest |
| **Later** | Convenience and hardening | Actions on notifications; Live Activity; widget; iPad layout; narrowing-only actions (revoke a device's Full Access, close another device's terminal); key attestation | Each when it is wanted |

**Not on the roadmap:** the phone as a Host; Agent-initiated phone capabilities; a terminal; Full Access for phones; changing shares, trust, grants, profiles or settings from the phone; managed Plans; path entry; offline action queues; content in notifications by default.

## 9. Open decisions

The direction is settled (§0). These details remain, each with a recommended default:

1. **App-session limits.** The session ends after 5 minutes in the background or at device lock; the Host enforces a 12-hour maximum. Recommended as stated.
2. **The step-up set.** The Direct class only (Accept of another device's request, Handoff and movement approval), with a per-grant option for approvals. Recommended as stated.
3. **The default push relay.** The project operates one for official builds (required by APNs for an App Store app), published as open source and replaceable, with UnifiedPush and the notify program as relay-free alternatives. Recommended. The alternative is no default relay on iOS, which in practice means no push for most iOS users.
4. **Companion Accept of incoming requests** (invariant amendment 2 in §7.1). Recommended, because without it directing work between Hosts needs Full Access, which a phone is meant to avoid.
5. **Shell.** Tauri 2 mobile unless phase 0 shows it cannot host the extensions; then a native shell around the client core.

## 10. Risks and things to verify

| Risk or unknown | Why it matters | How to settle it |
|---|---|---|
| iroh cold dial on iOS over cellular | "Open → current state in 5 s" depends on it | S1 [to verify] |
| Secure Enclave keys with user presence, session certificates and two-payload step-up from Tauri | App-session and step-up authentication depend on them | S2 [to verify] |
| Tauri and iOS app extensions (notification service extension, share extension) | Encrypted push and job 7 need code outside the webview | S3, S4; otherwise a native shell (§7.6) [to verify] |
| Executor Review expires in 2 minutes | An incoming request may expire before the user sees the push | It works best when the phone directed the request and is open. Otherwise Full Access between the desktops remains the unattended path. The two minutes are kept, not lengthened (D4) |
| An unlocked phone with an open session | The accepted cost of D3 | Short session limits, step-up for Direct, Approve once only, revocation at any Host |
| The Host is asleep or Maris is not running | The commonest real failure | Start at sign-in and stay awake (phase 1); honest status |
| Operating the default relay | A service with credentials and uptime and privacy obligations | Stateless, content-free, open source, replaceable; the product works without it |
| Pressure toward parity of control | Equal visibility invites requests for equal control | The closed allow-list, D1, and §6.2's exclusions |
| App Store review of a QUIC peer-to-peer app | Distribution | TestFlight in phase 0 (S4) [to verify] |

## Sources

- Maris repository at `1150323`: [architecture](../architecture.md), [Layer 4 Bridge](../layers/layer-4-bridge.md), [Layer 4 connectivity](../layers/layer-4-connectivity.md), [Layer 5](../layers/layer-5-agent.md), [UX and information architecture](../ux-information-architecture.md), [continuity redesign](continuity-redesign.md), [unattended collaboration (decisions of 2026-11-25)](unattended-collaboration.md), [feature inventory](../feature-inventory.md), `src-tauri/src/commands.rs`, `src-tauri/src/runs/notify.rs`, `src-tauri/Cargo.toml`.
- E01 evidence package: `artifacts/experiments/2026-11-25-mobile-support/` (`outcome.md`, and `docs/research/mobile-support.md` inside `raw/worktrees/claude/untracked.tgz`).
- iroh mobile support: [Iroh language support](https://iroh.computer/blog/iroh-language-support), [Iroh 1.0](https://iroh.computer/blog/v1), [What is iroh](https://docs.iroh.computer/what-is-iroh).
- Tauri push plugins (community): [tauri-plugin-mobile-push](https://github.com/yanqianglu/tauri-plugin-mobile-push), [tauri-plugin-remote-push](https://docs.rs/crate/tauri-plugin-remote-push/latest), [tauri-plugin-notifications](https://github.com/Choochmeque/tauri-plugin-notifications).
- iOS notification actions and background limits: [UNNotificationActionOptions.authenticationRequired](https://developer.apple.com/documentation/usernotifications/unnotificationactionoptions), [Apple forums: background task after a notification](https://developer.apple.com/forums/thread/708298), [Apple forums: network calls from notification handling](https://developer.apple.com/forums/thread/704459).
