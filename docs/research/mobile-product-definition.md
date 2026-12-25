> The managed execution design has been superseded by [native Agents and file plans](../layers/layer-5-agent.md#plan-v1-and-v2).

# Maris on a phone: product definition (2026-12-14, revised)

Status: **approved (2026-12-14); implementation started.** What exists so far is in [§11](#11-implementation-status). Source baseline `1150323`. The direction and its refinements are in [§0](#0-decisions-recorded). This document supersedes the mobile design written inside experiment E01 (`artifacts/experiments/2026-11-25-mobile-support/`, branch `exp/mobile-claude`, never merged), which [§4](#4-roles-considered) reviews.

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
| D8 | **The Companion may answer incoming requests** on behalf of the Host's authorised user, with every existing admission and authority check kept | §6.2; §7.1 amendment 2 |
| D9 | **Additional biometric confirmation is configurable**, not mandatory for routine authorised operations | §7.2: a per-grant policy by class; by default only Direct asks, and Direct can be switched off too |
| D10 | **Keep the lifetime of a pending decision apart from the lifetime of credentials**, and revalidate all relevant state and authority before execution. Review the two-minute wait in the light of mobile notifications | §7.4 → Lifetimes. The executor Review now waits 15 minutes (it was 2); Accept already revalidates everything when it runs |
| D11 | **File, image and clipboard sharing are first-class** on the phone, not deferred | §6.2; phase 2 |
| D12 | **Proceed with feasibility validation and implementation**; development order and remaining decisions are left to judgement | §8, §9, §11 |
| — | The other architectural recommendations of the first draft stand: the Companion grant, the companion link, the attention projection, client-core extraction, the Tauri 2 shell with its own UI entry, iOS first, and the desktop prerequisites | Unchanged in substance |

The brief also said not to add unnecessary subsystems and not to redesign the desktop. Every desktop change below is therefore an addition beside existing code: a service that calls the existing commands, a grant store, a projection and a push sender. The one restructuring is the client-core extraction, a refactor with no change in behaviour (§7.6).

## 1. What Maris is, as far as a phone is concerned

| Fact | Consequence for a phone | Label |
|---|---|---|
| Maris's primary product is native Agents (Codex, Claude Code) running on the Host whose installation, sign-in and folders they use. Maris owns WHERE and authority; the Agent owns HOW | No Agent runs on a phone, and iOS does not let an app start child processes. The phone has no execution to offer. Its value is visibility and direction | [repo] architecture.md |
| A remote run is admitted only by the executing Host's **Accept** (executor Review: process-local; it waits 15 minutes, 2 before D10) or by **Full Access** that Host's user gave the requesting device | When the user is away, nobody is at the Host to Accept. A phone that directs work between Hosts must be able to answer that Review as the Host's user, or the work waits | [repo] Layer 5 → Direct remote invocation |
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
| Shared items and transfers | Items shared between the phone and the Host in either direction, with their state; the Host's Inbox |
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
| **Answer an incoming request on a Host** (executor Review, received movement) | **Include** (D8): Accept, with step-up unless the grant turns it off; Deny | It runs `accept_native_invocation_review` / `deny_native_invocation_review` as that Host's user. The phone shows the requesting device, the capability and the Host's shared folder. A Review waits 15 minutes (D10), and Accept revalidates the session binding, Bridge, ownership, capability, share and any received workspace when it runs |
| **Handoff** and **workspace movement** between Hosts | **Include** (directed), step-up | The phone picks a Place on the source Host and a target Host's Agent. The source Host runs `propose_…_workspace_movement`; the phone shows the movement's Review (the file summary the desktop shows) and the user approves with step-up (`approve_…_workspace_movement`). The target Host admits it by Full Access or by the phone's Accept as its Companion. The phone never carries the folder |
| Sessions on other devices | **Include**, read and Continue with…, through the Host | As the Host sees them |
| Give up this phone's grant | **Include** | "Remove from this phone" |
| **Share text, images and files**, phone → Host | **Include** (D11) | From the app or the system share sheet ("Send to <Host>"). Lands in the Host's Companion thread and Inbox as a Bridge item does today; text and images can also go straight to the Host's clipboard. Sent only over a live link, bounded by the transfer path's limits, never queued on the phone |
| **Clipboard**, both ways | **Include** (D11) | "Send clipboard to <Host>" on the phone; on the desktop, "Send to <phone>" beside the existing Share actions. The phone writes its clipboard only while open and only when the user taps the item (iOS allows nothing else) |
| **Receive from the Host**, Host → phone | **Include** (D11) | The Host keeps the item in the Companion's thread until the phone fetches it, like any stored Bridge item; a push says it is there. The phone opens, saves or shares it. Nothing is pushed to a closed phone |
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
| **Request authentication** | This request comes from the granted phone, in this link session, unreplayed and unmodified | Every request | The link's encrypted, replay-protected session and the phone's device-identity proof on it, **and** an Ed25519 signature by the app-session key over the link session, the attempt id (never accepted twice), the state version, the exact command and any step-up. The second part keeps request authentication independent of the carrier |
| **App session** (user authentication) | The person unlocked the Companion recently | Once per app session | Face ID / Touch ID / Optic ID or the device passcode on iOS (LocalAuthentication), BiometricPrompt on Android. This unlocks the hardware-bound **Companion key** (P-256, non-exportable, Secure Enclave or StrongBox, access policy "user presence"). The app makes an ephemeral session key and the Companion key signs a **session certificate**: `{phone device key, ephemeral public key, issued, not_after}` |
| **Step-up** | The person confirmed this exact action now | The classes the grant's policy names (D9). Default: Direct only. Any class but See can be switched on, and Direct can be switched off, at the Host | A new platform prompt. The Companion key signs `{grant id, HostRef, session pair, command, argument digest, state version, Host nonce, time}`. One prompt may sign the matched pair in a directed operation (the movement approval on the source Host and the Accept on the target Host), shown together |

How the app session works:
- **Opening.** When the app opens, or after it locked, the user authenticates once. The phone then presents the certificate to each Host it connects to, and proves the ephemeral key by signing that link's session pair and a Host nonce. The Host checks the certificate against the grant's registered Companion key and admits requests on that link until the certificate expires.
- **Ending.** The phone ends the session (discarding the ephemeral key) after the app has been in the background for more than 5 minutes, on device lock, on "Lock" in the app, or when `not_after` passes. The Host enforces `not_after` itself (default 12 hours) and drops sessions on Revoke. The phone can therefore end a session early, and the Host bounds it whatever the phone does.
- **What it covers.** Within a session, everything the policy does not name runs without prompting: by default See, Share, Decide and Act. This is D3 and D9: routine use is not interrupted.
- **What the Host cannot know.** The Host cannot see biometrics. It trusts that the Companion key's access policy requires user presence, which the phone set when it made the key. Key attestation (Android key attestation, Apple App Attest) could prove the key is hardware-bound. It is listed as Later, because the threat it addresses (a modified app on a phone the user owns) is outside the Companion's purpose.

Why the default asks only for Direct [judgement]: those actions widen what crosses between machines. A folder leaves one Host, or another device's request is admitted to run. Approvals are bounded already (Approve once, exact digest, the execution profile's sandbox), and they are the commonest action, so prompting on each would undo D3. The policy is the Host user's choice per grant (classes Share, Decide, Act, Direct), changed only at the Host, and read again for every request.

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
- **Lifetimes (D10).** Three lifetimes are kept apart, and none extends another:
  - *A pending decision* lives as long as the Host's own state says: a native approval 30 minutes, an executor Review 15 minutes (bounded by the Bridge's expiry and ended by the loss of its session), a movement in its existing states. A Companion's app session ending, or the phone going away, does not end it; it waits for the user at the desk or on the phone.
  - *A credential* lives as long as its own rule: an app session until the phone locks it or the Host's 12-hour bound, a step-up nonce 2 minutes and once, a step-up signature 60 seconds, a request's attempt id once.
  - *Execution* revalidates everything at the moment it acts: the grant (read again from storage: unrevoked, not lapsed, the same grant), the app session, the request signature and attempt id, the step-up where asked, the state version, and then the command's own checks (the review still pending with that digest; the Review's exact session binding, Bridge, ownership, capability and share; the session still ending where the user saw it). A decision taken in time on a credential that has since ended is refused; a valid credential never revives an expired decision.
- **Directed operations.** A Handoff or movement is a sequence the phone drives across two Hosts: propose on A, approve on A, Accept on B, unless B has given A Full Access. Each step is an ordinary state on its Host, so if the phone goes away in the middle, nothing is half-authorised. The movement waits in its existing state on A, or as a pending Review on B (15 minutes), and the phone resumes from what it reads. After admission, the Hosts run Return and apply as today, without the phone.
- **Cache.** The last projection and the objects opened are kept encrypted at rest under a platform-keystore key, labelled with their time, and cleared when the grant ends or the Host is removed.

### 7.5 Notifications (D5)

**Source.** The Host's existing notify events (`NeedsYouV1`), plus `request` for incoming Reviews, which wait 15 minutes and so need prompt delivery, and `shared` for items the Host sent to the phone. A notification is sent only for an item the phone has not seen, with a collapse id per item and a rate limit per Host.

**Path.** Host → push relay → APNs / FCM → phone:
- **Payload.** `{send capability, collapse ID, ciphertext}`. The ciphertext is the kind, Agent, Place name, Host and item id, encrypted under a **notification key** the phone gave the Host through the encrypted link when push is configured. A notification service extension (iOS) or the app's messaging service (Android) decrypts it on the phone and shows "Codex waits for your approval in scheduler · Mac". Content details (the command text, a reply) stay off by default, as on the desktop.
- **Relay.** A small, stateless open-source service. The send capability is the phone's push token sealed under the relay's key, which the phone obtained when it registered and handed to the Host. The relay unseals it, forwards, and keeps nothing. It sees tokens, timing and volume; it never sees content, and it decides nothing. A notification carries no authority: acting always means opening the app and acting within an app session.

**No mandatory central service.** The platforms set what is possible here, and this design is explicit about it:
- An App Store build can be woken only through APNs with the publisher's key [platform]. For the official iOS app, the Maris project therefore operates a default relay. It is replaceable by anyone who builds their own app with their own key, and it is never required:
  - the app works fully without push, refreshing whenever it opens;
  - the Host's existing **notify program** remains an independent channel, for example a self-hosted ntfy. The Host adds a `maris://host/<id>/item/<id>` link to its payload, so that tapping the notification opens the Companion at that item.
- In the proposed Android design, **UnifiedPush** lets the user's own distributor (such as ntfy) deliver directly, with no Maris relay. FCM through the relay is the default for users without one.
- Push is opt-in under **Notifications**. See [relay visibility and configuration](../security-model.md#companion-push).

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
- **Phone shell: Tauri 2 mobile with its own UI entry.** It reuses the React pieces that fit (Markdown renderer, conversation thread, design tokens) and has its own screens. Native pieces are small plugins: keystore and Companion key, LocalAuthentication / BiometricPrompt, QR scanning, push token, the notification service extension and a share extension. Tauri's push plugins are community-maintained, not official [platform]. If phase 0 shows that Tauri cannot host the app extensions, the client core's request and response boundary is exposed through UniFFI to a native Swift or Kotlin shell. The architecture does not change, only the shell.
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
| **2. See, share and be told** (iOS) | Jobs 1, 3 and 7: equal visibility, sharing, push | The app: QR pairing, Face ID app session, Needs you across Hosts, conversations, tasks, reviews, Sources and lineage, movements, devices and permissions, Host configuration, read-only. Sharing both ways: text, images, files, clipboard, and the share sheet. The push sender and relay, the notification extension, deep links in the notify payload | On an iPhone on cellular with a Mac and a Windows PC: an approval wait at the Mac reaches the locked phone; opening shows the current state within 5 s; a 20 MB photo reaches the Mac with a matching digest; text sent from the Mac is copied on the phone; the relay's logs show no content |
| **3. Act** | Jobs 2, 4 and 6 on one Host | Approve once / Deny, Stop, Reconcile, Retry Return; continue a conversation; new conversation in a Place; model and effort; continue discovered sessions; attach and detach Sources; Continue with… on the same Host. Versioned actions and "outcome not known" | Physical acceptance: approve a Codex command and deny a file change on a Local run at the Mac; Stop on Windows; continue a Claude Code session and finish at the desk; refusals for a stale version, an expired session and after Revoke |
| **4. Direct across Hosts** | Job 5 | Continue with… into a folder another Host shares; Handoff and workspace movement from a Place; Accept or Deny incoming requests; step-up, one prompt for a matched pair | With nobody at either desk and no Full Access: Codex on the Mac hits a usage limit, and from the phone the work continues with Claude Code on Windows; a Mac folder is handed to Windows Codex, then returned and applied |
| **5. Android** | Second platform | The Android app (StrongBox, BiometricPrompt, FCM through the relay or UnifiedPush without it) | Phase 2–4 acceptance repeated on Android |
| **Later** | Convenience and hardening | Actions on notifications; Live Activity; widget; iPad layout; narrowing-only actions (revoke a device's Full Access, close another device's terminal); key attestation | Each when it is wanted |

**Not on the roadmap:** the phone as a Host; Agent-initiated phone capabilities; a terminal; Full Access for phones; changing shares, trust, grants, profiles or settings from the phone; managed Plans; path entry; offline action queues; content in notifications by default.

## 9. Decisions taken

D12 leaves the remaining decisions to judgement. Taken on 2026-12-14:

1. **App-session limits.** The phone ends a session after 5 minutes in the background, at device lock or on Lock; the Host enforces at most 12 hours from issue (`MAX_SESSION_SECONDS`).
2. **Step-up policy.** Per grant, by class; default Direct only (D9). The Host reads it again for every request.
3. **Default push relay.** The project operates one for official builds, because APNs requires the publisher's key for an App Store app. It is open source, stateless and replaceable; UnifiedPush, the notify program and no push at all remain.
4. **Companion Accept of incoming requests.** Allowed (D8), with step-up by default.
5. **Executor Review wait.** 15 minutes (D10), for desktop and phone alike, with Accept's revalidation unchanged.
6. **Development order.** The protocol and the Host side first, because they need no phone and fix the contract the app is built against; then the link; then the app as soon as Xcode is available (§11).
7. **Shell.** Tauri 2 mobile unless the phase 0 spikes show it cannot host the extensions; then a native shell around the same Rust core.

## 10. Risks and things to verify

| Risk or unknown | Why it matters | How to settle it |
|---|---|---|
| iroh cold dial on iOS over cellular | "Open → current state in 5 s" depends on it | S1 [to verify] |
| Secure Enclave keys with user presence, session certificates and two-payload step-up from Tauri | App-session and step-up authentication depend on them | S2. The signature format is verified (§11); the user-presence prompt and Tauri plugin are [to verify] |
| Tauri and iOS app extensions (notification service extension, share extension) | Encrypted push and job 7 need code outside the webview | S3, S4; otherwise a native shell (§7.6) [to verify] |
| A pending request expires before the user sees the push | The work waits for nothing | The executor Review now waits 15 minutes (D10). Beyond that, the requester asks again, or Full Access between the desktops remains the unattended path |
| An unlocked phone with an open session | The accepted cost of D3 | Short session limits, step-up for Direct, Approve once only, revocation at any Host |
| The Host is asleep or Maris is not running | The commonest real failure | Start at sign-in and stay awake (phase 1); honest status |
| Operating the default relay | A service with credentials and uptime and privacy obligations | Stateless, content-free, open source, replaceable; the product works without it |
| Pressure toward parity of control | Equal visibility invites requests for equal control | The closed allow-list, D1, and §6.2's exclusions |
| App Store review of a QUIC peer-to-peer app | Distribution | TestFlight verified with 0.1.0.2. Public App Store review remains separate. |

## 11. Implementation status

Implementation notes from 18 December onward. See [Companion verification](../development.md#companion-verification) for device and simulator coverage.

**Feasibility**
- **Signature interoperability (S2, part).** A P-256 key created in the Secure Enclave with CryptoKit on an Apple-silicon Mac signed a message, and `ring` (already Maris's crypto library) verified the DER signature against the key's X9.63 form. The recorded vector is a test in the protocol crate (`a_secure_enclave_signature_verifies`). The macOS sandbox Claude Code runs commands in hides the Secure Enclave, so this ran outside it.
- **The shared protocol runs on iOS.** With Xcode 27.2 (iOS SDK 27.2), `maris-companion` and `maris-link` build for `aarch64-apple-ios` and `aarch64-apple-ios-sim`, and their test binaries pass inside the iOS 27.2 simulator (iPhone 18 Pro), run with `xcrun simctl spawn`: 11 and 9 tests.
- **S1, iroh from an iOS build: passes in the simulator.** `tools/companion-ios-probe` builds iroh 1.3 (the desktop's version and features) for the simulator and dials a Mac listener, each run with a fresh endpoint (a cold start). Starting from the relay only (the listener's id and relay URL, as a ticket gives them), 20 dials connected in 1.1–2.5 s and echoed within 1.5–3.0 s; 16 moved to a direct path (RTT 0.3–3.5 ms) and 4 stayed relayed (RTT 0.6–1.2 s, through the US-west relay). With direct addresses known, 20 dials echoed in 12–122 ms, all direct. The simulator shares the Mac's network stack, so these are near-loopback figures: a phone on Wi-Fi and on cellular is still to be measured.
- **The shell: Tauri 2 on iOS works.** `mobile/` is the Companion's own Tauri app (its own UI entry, not the desktop's screens). `tauri ios init` and `tauri ios build --target aarch64-sim` produce `Maris.app`, which installs and starts in the simulator, renders its React UI and calls the shared Rust core (it signs a request with a fresh app-session key and checks the default step-up policy). This settles the §7.6 shell choice in favour of Tauri.
- **Still needs hardware, and blocks nothing above:** Wi-Fi and cellular measurements. The Secure Enclave key behind Face ID (S2) and APNs delivery through the relay to the extension (S3) were checked on an iPhone on 2026-12-18. TestFlight (S4) and production APNs were checked on 2026-12-19: build 0.1.0.2, installed from TestFlight, registered with the relay for production (`sandbox=false`); a request made as the phone left was sent to api.push.apple.com 5 seconds later and reached the iPhone.

**Built**
- **`src-tauri/crates/maris-companion`**, the transport-agnostic protocol both sides share: the Companion key (P-256, X9.63, DER signatures); enrollment proof; the session certificate, its per-link proof, and the Host's 12-hour bound; signed requests with attempt id and state version; step-up over the exact action with a Host nonce; the closed allow-list (`CompanionCommandV1`) with its classes, sharing included; the step-up policy (default Direct only). Pure verification with no state and no transport.
- **`src-tauri/src/companion.rs`**, the Host side: the `companion_grants` table (one active grant per phone, revoked first, never implying Full Access); enrollment received over a link and held for consent; `grant` (local, consent and fingerprint required), `revoke`, step-up policy, optional lapse; app sessions opened with a one-shot nonce; `authorize`, which re-reads the grant and re-checks the session, signature, attempt id and step-up for every request. 9 tests. It is not yet reachable: nothing calls it until the companion link exists.
- **`src-tauri/crates/maris-link`**, the Bridge link protocol a joining device needs, moved out of the desktop so the phone uses the same code: SPAKE2 pairing (the joiner's side, and the digests, tags and keys both sides compute), reconnect to a pinned device, the `/join` messages, Bridge transcript signing, carrier cards, pairing tickets and tunnel headers. The desktop re-exports it; the Host's side (offers, pins, windows) stays in `bridge_auth.rs` and `connectivity.rs`. Each moved function was compared with its original and is unchanged apart from its boundaries (a `TranscriptSigner` in place of `DeviceIdentity`, a `LinkError`, the known carriers as an argument). 9 tests, which take the Host's part through the same helpers. The carrier traits stay in the desktop for now: the phone will reach iroh through the same `CarrierCardV1`, and moving `Carrier` needs its error type changed across every implementation, which is better done with the companion link that first needs it.
- **The companion link** (`maris_companion::link`, `src-tauri/src/companion/link.rs`). Only the phone dials: one stream to the Host's carrier key under a new tunnel kind, `Companion`. First time, the Host shows a ticket and an 8-digit code (`open_companion_pairing`; one window, 10 minutes, 20 answers, one phone); after that, a reconnect that only the phone's pinned device key completes. Both are the Bridge's own SPAKE2 and signed-reconnect proofs, now with the Host's checks in `maris-link` too (`host_pair_offer`, `verify_pair_join`, `sign_reconnect_offer`, `verify_reconnect_join`), so the desktop Bridge and the link run the same code. Each proof is bound to a room id no Bridge uses and to both carrier keys. Both ends name the link session from the join digest, and the stream then carries enrollment, the app session, step-up nonces and requests, each answered by `CompanionService`, which re-checks the grant, the session and the request every time. A paired phone is pinned in `companion_devices` (pairing grants nothing; pairing again or Forget revokes the grants of the key it replaces) and admitted at the carrier only by its key. The phone's side is a client with no I/O in the shared crate. One judgement differs from §7.3: the link is not stored as a Bridge of kind `companion`. A phone has no room server and no liveness probes, so its own small table is simpler than carrying the Bridge lifecycle. Tests: 4 end to end over the in-memory carrier (pair, enroll, grant, unlock, request once; a wrong code pairs nothing; only the paired phone and key come back; Forget ends the link and the grant), and 4 for the phone's client, which also pass in the iOS simulator.
- **The dispatcher and the attention list** (`src-tauri/src/companion/dispatch.rs`, `attention.rs`). An authorised request runs as the existing command it names, called as the desktop calls it: `AcceptRequest` through `accept_native_invocation_review_for` (D8: the phone answers another device's request, and the Review's session, Bridge, ownership, capability and share are checked again there), `DenyRequest`, `DecideNative` (`submit_local_native_decision`), `Stop` (`cancel_task`), plus `Attention`, `TaskStatus` and `HostStatus`. Each Decide, Act and Direct request must name the state version it was taken against: for a task, its lifecycle and pending native requests (streamed output does not move it, so Stop stays possible); for a Review, its binding and expiry. A moved version is refused and the phone reads again. The attention list is derived on each read, never queued: requests waiting for Accept (with their 15-minute expiry) and local runs waiting for a native approval, each with its state version, under one list version. While an app session is open, the Host sends `attention_changed` on the link when that version moves (checked every 2 seconds). The other commands on the allow-list are refused as not yet available. Tested on a real pair of Hosts: the Mac asks Windows to continue a shared thread, and Windows's Companion reads the request from Attention, is refused with a stale or missing version, then accepts with the one it read; Codex runs once, the item leaves the list, and a second Accept is refused.
- **Places, and what the phone sees** (`src-tauri/src/places.rs`, `src-tauri/src/companion/see.rs`). The "Host's own list" of Places that §7.1 assumes did not exist: the desk kept its recent folders in the window's local storage. The Host now keeps them (`places` table, the 8 most recently used, each with a stable id; `list_places`, `remember_place`), the desk reads and writes them there, and moves its old list over once. A Place is never authority: a phone can only name one, and whatever runs in it goes through its own command. The See commands answer from the desk's own reads: `ListPlaces`; `ListSessions` (session discovery in one Place or all, each session with its Place id, plus the desk's runs still going; a Place discovery refuses, such as one too broad, is listed with why); `SessionHistory` (the session as the desk shows it, recent history and whether that is all, status and evidence, plus its lineage and the Sources of conversations whose turns ran in it); `ListMovements` (each Bridge's recovery card); `DevicesAndPermissions` (Bridges with their devices, shares and switches, Full Access both ways and open Developer Terminals, never their screen; trusted devices; Companions); `HostConfiguration` (execution profile, Codex network folders, Across the internet, notifications, Agents and models). Reads leave out what would let the phone do more: never a pairing or add-device code, ticket or QR code, and never a notification program's arguments (only its name). The allow-list's See commands changed to match what the desk shows (`ListConversations`, `ConversationHistory` and `ListSources` became `ListPlaces`, `ListSessions { place_id }` and `SessionHistory { place_id, agent, session_id }`): the Host has no conversation list of its own, a conversation is an Agent's session in a Place, and the desk shows its recent history, not pages. Each call on the link now runs on a blocking thread, since some reads open the Agents' session files. Tests: on a real pair of Hosts, an existing Claude Code session in a shared folder is listed under its Place and read with its history; an unknown Place and an unknown Agent are refused; the devices read carries no code or ticket; and Places keep their ids and the 8 most recent.
- **Finished runs and "seen", and the phone's Act commands** (`src-tauri/src/runs.rs`, `src-tauri/src/companion/attention.rs`, `act.rs`). A local run that ends finished, failed or with its outcome unknown while Maris is not in front now waits in the attention list, newest first, after requests and approvals. Each item carries when the run ended, the commands it left running and its task version. "Seen" is a small fact kept in memory beside the run (the 20 most recent). After a restart the Host no longer knows the task, and its notification went out when it ended. A run is seen when it ends while Maris is in front, when the desk reads its status while in front, or when the phone opens it (`TaskStatus`); it then leaves the list on every device, and the list's version moves. The Act commands that keep the user's own work moving are wired, each through the command the desk calls, after the version the phone read is checked again:
  - `SendTurn` and `NewConversation` (`start_local_turn`, with the Agent's own model and effort; `conversation_id` names the conversation whose Sources ride on the turn) name a Place. Its version covers its folder and the turn running there, and the Place becomes the most recently used, as at the desk.
  - `ContinueSession` (`continue_native_session`, now shared with the desk as `continue_native_session_for`) names a session by Place, Agent and id. Its version covers where the session ends and whether it can be continued, and the marker passed on is the one in the snapshot the version was checked against.
  - `AttachSource`, `DetachSource` and `ContinueWith` (`attach_conversation_source`, `detach_conversation_source`, `continue_session_with`) name a conversation by the id its view made, and a session on this Host by Place. Their version covers the conversation's Sources. A new See read, `ConversationSources`, returns them with the session the conversation continues.

  The See reads now carry these versions (each Place, each listed session, a session's history, and each conversation in it). The allow-list changed to match: the turn commands name a Place and an Agent instead of a conversation, and `ContinueSession`, `AttachSource` and `ContinueWith` take a `SessionRefV1` (Place, Agent, session id) in place of a `session_ref` string and `expected_marker`. Tests: on a real pair of Hosts with the Claude Code fixture, a run ended while Maris was away waits in Attention until the phone opens it and then leaves it. A turn with no version or a stale Place version runs nothing; with the version read, a new conversation runs. The existing session is continued in place with the chosen effort, and a second continue on the same version is refused because the session moved. Attach, a stale attach, Detach, and Continue with… are checked, the last with its lineage worded as at the desk and its first turn run. Unit tests cover seen, focus and the bound.
- **Movements, recovery and giving up a grant from the phone** (`src-tauri/src/companion/movement.rs`). The phone can now do the rest of what the desk does with workspace movements and recovery. Each command goes through the desk's own command, and the phone names the Bridge it saw.
  - `ProposeMovement` sends a Place's folder to a device of a Bridge for Codex to run `task` there. It names the Place's version, and nothing moves until it is approved.
  - `ApproveMovement` approves exactly the movement the phone was shown (its version is the movement's status). It runs over the Bridge's current session with that device; the desk passes the one it shows. Codex still runs there only after that device's own user accepts.
  - `Reconcile` asks the device a task ran on what became of it, and `RetryReturn` delivers a movement's result again. Both act only on the task or movement on the Bridge's recovery card, as the phone read it (the card's version, now in `ListMovements`).
  - `GiveUpGrant` revokes the phone's own grant and ends its app session at once; the phone stays paired. It needs no state version, since it can only take authority away.

  These desk commands are async because they reach the other device. They were split into functions the phone shares with the desk (`…_for`), and a Companion call, already on a blocking thread, waits for them. The four commands now name their Bridge (`bridge_id`); they did not before. Tests:
  - On a real pair of Hosts, the Mac's Companion proposes moving a Place to Windows; a stale version is refused. It approves with the version it was shown, and the movement goes to `agent_running` while Windows shows its own Accept, with Codex not yet run. A second Approve on the same version is refused.
  - Once the Mac loses track of the task, it is on the card: Reconcile reaches Windows for that task only. Retry is refused for another movement and, with nothing to deliver yet, by the desk's own command.
  - Over the link, a phone gives up its grant: nothing more is answered, and it stays paired.
- **Work on another device from the phone** (`src-tauri/src/companion/shared.rs`, `act.rs`). A place is now named one of two ways, never by path: a Place of this Host, or a folder a device of one of its Bridges shares with it (`PlaceRefV1::Here { place_id }` or `Shared { bridge_id, host_ref, scope_ref }`). A session is named by its place, Agent and id (`SessionRefV1`). This Host asks that device exactly as the desk does: the remote session query, the remote turn, the remote continue and the remote cancel, now shared with the desk as `…_for`. That device answers only within what it shares with this one, and its own Review or Full Access admits every run.
  - **See:** `SharedWith { bridge_id, host_ref }` returns that device's shares, each with its version (the share as that device states it), and its sessions there, each with its version (where it ends, whether it can be continued). `SessionHistory` takes a `SessionRefV1` and returns a shared session's snapshot with its lineage here.
  - **Act:** `SendTurn`, `NewConversation` and `ContinueWith` take a place of either kind, and `ContinueSession` and `AttachSource` take a session of either kind. Each is checked against the version the phone read, which this Host reads again from that device. A remote Source carries that device's name and the share, as the desk attaches it. Continue with… on another device is worded as at the desk.
  - **Remote work:** `ListSessions` adds `remoteRuns`, the runs this Host asked other devices for that are still going, each with its Bridge, device and task version. When such a run ends, this Host's turn listener hears it (newly from `record_remote_status`, once, on the change out of queued or running). It waits in the attention list like a local end, with `onHostRef` naming the device, and leaves it when opened. The desk sends no new notification for it. `Stop` on such a run goes through the desk's remote cancel, which tells that device; before, it would only have been marked here.

  The allow-list changed again for this: the turn commands, `ContinueWith`, `SessionHistory` and `SessionRefV1` take `PlaceRefV1`. A path is not a field, and an extra field is refused. Tests: on a real pair of Hosts, the Mac's Companion reads what Windows shares and its sessions there. It then:
  - starts a Claude Code conversation in that folder, refused with a stale share version. Nothing runs before Windows's Accept, the run is listed as remote work, its end waits in the Mac's Attention naming Windows, and opening it clears it;
  - continues an existing session there with the chosen effort, refused with a stale version and refused again once the session moved;
  - attaches that session as a remote Source, and continues it on Windows with the desk's wording;
  - stops a queued run there: Windows stops asking its user, and nothing runs. The protocol crate checks the place's wire form.
- **Approvals of runs on other devices** (`respond_remote_native_decision`, the last Act command on the allow-list). When the Agent in a run this Host asked another device for waits for approval, the attention list shows an `approval` item with `onHostRef` naming that device. `DecideNative` on such a run is checked against the task's version here, and then sent through the desk's remote decision (now shared as `respond_remote_native_decision_for`). That device checks it again (same Bridge, review still pending, same content, the choice offered) before its Agent sees it. Delivery is not application, so the answer is the task's status here. Test, on a real pair of Hosts: Codex on Windows, in a run the Mac's phone started in Windows's shared folder, asks to run `make`. The Mac's Attention shows the approval naming Windows. An answer with a stale version is refused and nothing reaches Codex. With the version it read, the approval reaches Codex once, the run finishes, and the approval leaves Attention. Two things in §7.1 stay off the list as it says: opening another device's folder by path (`open_remote_folder`), and Discard result.
- **Sharing on the link** (`src-tauri/src/companion/items.rs`; D11). Every command on the allow-list now runs as what it names, so the "not available yet" answer is gone.
  - **From the phone.** `ShareText` lands at once. It goes onto this computer's clipboard when asked, through the desk's own clipboard (a new `write_clipboard` on the Host's event sink). `ShareFile` announces a file's name, type, size and blake3 digest, all signed with the request, and the Host answers with a transfer id. The bytes then follow as `Upload` frames on the same link: 128 KiB each, base64, in order. A repeated chunk is acknowledged and ignored. The file lands in the Inbox folder, as a received Bridge file does, only once every byte arrived and matches the signed digest. Otherwise nothing lands, and the part file is deleted. Files hold 1 byte to 256 MB.
  - **For the phone.** At the desk, Settings → Companions → **Send…** holds text, or a copy of a file, for one phone. `ListShared` lists the phone's items both ways under one version. While an app session is open, the Host sends `shared_changed` on the link when that version moves. Nothing is pushed into a closed phone. `FetchShared` returns the text, or opens a download whose bytes the phone reads with `Download` frames. A held item is marked opened once the phone has all of it.
  - **Limits.** A transfer id is good only on the link session that opened it, only while its app session is open, at most 4 at once, and it is dropped after 10 quiet minutes or when the link closes. The upload and download frames are not signed requests: they ride the authenticated link, and the signed digest binds the content. Text and held files are this Host's: text is sealed with the master key, and a held file is a copy in app data until removed. Forgetting a phone drops what waited for it; what it sent stays.
  - **Desk.** The Inbox shows what phones sent, "From <phone>", beside Bridge items.
  - **Images onto the clipboard.** A file sent with "copy to clipboard" goes there too once it landed whole, if it is a PNG or JPEG of at most 16,384 pixels a side: decoded with the `image` crate (already built for the clipboard; JPEG added) and written as pixels. Any other file lands in the Inbox only, and the answer (`copied`, `copyProblem`) says so. Test, on the in-memory carrier: a PNG lands and reaches the clipboard at its size; a file that is no image lands and says why it was not copied.
  - **Tests.** A phone and a Host on the in-memory carrier, with the shared client:
    - text lands and reaches the clipboard;
    - a 300,001-byte file is refused for an unknown transfer and for a chunk out of order, then lands byte for byte in the Inbox folder; its transfer ends;
    - a file whose bytes do not match the signed digest lands nothing;
    - the desk holds text and a file, and the phone is told, lists both, fetches the text and reads the file back byte for byte; both are marked opened;
    - forgetting the phone drops the held items and keeps what it sent.

    The protocol crate checks the chunk bounds and the wire form (16 tests, also in the iOS simulator).
- **Push: the Host's sender and the relay** (`src-tauri/crates/maris-companion/src/push.rs`, `src-tauri/src/companion/push.rs`, `tools/push-relay`; D5).
  - **Protocol.** The phone turns push on or off for each Host with `SetPush { push }` (class Act, no state version). `PushTargetV1` holds three things:
    - the relay's address, which must be `https://`, or `http://` only to the Host's own machine;
    - the send capability, which is opaque to the Host;
    - a 32-byte notification key for this Host, kept sealed with the master key.

    A notice (`PushNoticeV1`: kind, Agent, Place name, Host, item id, time; never content) is sealed under that key with ChaCha20-Poly1305 by `seal_notice` and opened on the phone by `open_notice`. The phone's notification extension will use the same code. Its deep link is `maris://host/<HostRef>/item/<collapse id>`. It names the item by its collapse id, a stable hash, so no internal id leaves the Host; the app finds the attention item with that collapse id.
  - **Host sender.** Every 3 seconds the sender looks for what is new to tell a closed phone:
    - each item that newly appears in the attention list (`request`, `approval`, `finished`, `failed`, `unknown`, including those of runs on other devices);
    - each item newly held for that phone (`shared`).

    Each item is told once, with its collapse id. Nothing is sent while the phone has an app session open, because the link tells it then. What waited when push was turned on, or when the Host started, is not sent; nor is anything to a lapsed or revoked grant. At most 6 notices go out a minute; the rest go the next minute. A relay answering `gone` ends the target. The desk shows "notifications through <relay>" on the phone's row, with **Turn off notifications**; the phone can turn them on again. The notify program's payload now carries the same deep link, with or without details, and still no internal id.
  - **Relay** (`tools/push-relay`). A separate binary. It depends on the protocol crate only, not the Host. `POST /v1/register` seals an APNs token under the relay's secret into a send capability. `POST /v1/send` opens it, and sends APNs an alert with `mutable-content`, the collapse id and a 30-minute expiry. The alert's text is "Something needs you in Maris." until the extension replaces it, and it carries the sealed notice. APNs authentication uses an ES256 provider token from the publisher's .p8 key, renewed every 50 minutes, over HTTP/2. APNs `410` and `BadDeviceToken` are answered `gone`. Bodies are capped at 8 KiB and notices at 2 KiB. The relay logs status lines only. A `--log-only` mode delivers nothing, for trying a Host without Apple keys.
  - **Tests.**
    - The protocol crate: a notice opens only with its key and intact, and reads as one line; target validation; stable collapse ids; deep links carry no internal id. 20 tests.
    - The Host, against a relay on this machine: an insecure target is refused. Nothing is sent while the app is open, nor what waited. A new shared item is sent once, sealed, with its collapse id. A burst is held to six a minute and the rest go a minute later. `gone` ends the target, and Revoke leaves nothing to send to.
    - The relay: a registered phone is reached with its capability, and the notice is forwarded unread. A capability from another secret, a tampered one, malformed or oversized bodies, and an extra field are refused. `gone` is passed on. The APNs request carries the right endpoint, headers and payload, and a provider token that verifies against the key, kept 50 minutes and then made again.
    - The binary was also run in log-only mode with `curl`; its log shows no token, capability or content.
  - **Not verified:** delivery through real APNs. That needs the Apple Developer Program key and an iPhone.
- **The phone's core and the first iOS app** (`src-tauri/crates/maris-phone`, `mobile/`).
  - **`maris-phone`** is what the iOS and Android apps share, built on the protocol crates.
    - Keys: the phone's device identity, its carrier key and its HostRef, derived as a desktop derives its own. A `CompanionKey` trait stands for the hardware key; `SoftwareCompanionKey` stands in for it in tests and the simulator, and says so.
    - The link: pair with the ticket and code, or reconnect on the pinned key. One task reads the Host's frames, gives each reply to its call and passes each event on. When the link ends every waiting call fails; nothing is sent again by itself.
    - The app session: enroll; open the session with a certificate the Companion key signs; sign each request with a fresh attempt id and the state version shown. Where the Host's policy asks, the action is confirmed with the Companion key over a one-shot nonce. Files move both ways in 128 KiB chunks, checked against their digest.
    - The iroh dialer (feature `iroh`): dial only, accept nothing, through n0's relays or the user's own.
    - It builds for `aarch64-apple-ios-sim`. Its tests pass on macOS and inside the simulator.
  - **`OpenSession` now answers the grant id and the step-up policy** (`SessionOpenedV1`), so the phone can sign a step-up and knows when to ask for Face ID.
  - **The app** (`mobile/`, Tauri 2):
    - Screens: Computers; Pair (ticket and code, showing the fingerprint to compare); for each computer, Unlock, Needs you (an approval opens its exact content, with Approve once and Deny), and Share (send text, open what the desk sent).
    - Behaviour: in the background the phone closes its links; back within 5 minutes it opens the Hosts that were unlocked again without asking, later the next unlock asks (below). The Host's events refresh the screens.
    - Storage and keys: at first, keys and paired Hosts were kept in the app's data folder, and a software Companion key stood in for Face ID. The keys have since moved to the Keychain and the Companion key to the Secure Enclave (below).
    - Fixes needed to run on iOS 27:
      - **Scene life cycle.** UIKit stops an app built with the iOS 27 SDK that does not adopt the UIScene life cycle. `Info.ios.plist` declares tao's scene delegate, with multiple scenes allowed, because tao attaches its window to a scene only then.
      - **Linking.** iroh needs SystemConfiguration and libresolv linked.
  - **Tests.**
    - The phone core against this Host's production link handler:
      - on the in-memory carrier, covering pair, not granted, enroll, grant, unlock, read, confirm (unconfirmed, confirmed, a stranger's key), share text and a file, be told and fetch text and a file, reconnect, and another phone's keys refused;
      - on the production iroh carrier between two endpoints on this machine: pair, enroll, unlock, and come back.
    - The app itself in the simulator, against a Host (`a_host_for_the_simulator`, an ignored test that serves one over iroh on loopback). The user's steps were driven in the UI: pair with the ticket and code, then Unlock. The Host showed the fingerprint the phone showed, and the harness granted it as the desk's user would. "Hello from the desk" was fetched, the phone's text reached the Host, and the pairing survived a restart.
- **The app, finished on the simulator** (`mobile/`, `mobile/native`, `mobile/src-tauri/gen/apple/MarisNotices`).
  - **Native pieces.** A small Tauri plugin of the app's own (`tauri-plugin-maris-native`, Swift on iOS). Only the app's Rust calls it; the page only listens for a tapped notification.
  - **Scanning.** Pair scans the desk's QR code with the camera. Where there is no camera (the simulator), it reads the code from a photo the user picks. A scan carries the pairing code, so the phone pairs as soon as it reads it (`maris_phone::link::parse_scan`). A pasted ticket without the code shows the code field; pasted with it, it pairs like a scan.
  - **Conversations.** For each computer: its sessions by Place, a session's recent history, the next turn in it, a new conversation with an Agent in a Place, and a run's status with **Stop**. Each sends the version it read, as §11 above describes for the Host.
  - **Direct actions.** Accept or Deny another device's request, and Approve once or Deny an Agent's approval, showing its exact content. Where the Host's policy asks, the Companion key confirms the action over the Host's nonce: on a phone, that is the Face ID prompt. A run's screen offers its approval only when the Host's attention list carries it for this phone. A run another device asked for is decided by that device (D8), so the screen says it waits for that device.
  - **Push in the app.** Settings → Notifications asks iOS for permission, gets the APNs token, and registers it with a relay the user names, which answers a send capability. The app then makes a notification key for each Host and tells it `SetPush` at its next unlock. It tells each Host once, so a target the desk turned off stays off until the phone turns notifications on again, or pairs with that Host again. **Turn off** clears the target on each Host it told. The keys are kept in the App Group folder the extension shares.
  - **The notification service extension** (`MarisNotices`). It opens the sealed notice with CryptoKit's ChaCha20-Poly1305, under the key of the Host the notice names. Its title is the computer's name and its body the notice's line, worded as `PushNoticeV1::line` words it. A notice it cannot open keeps the relay's text, which says nothing.
  - **Into the app.** A tapped notification, or a `maris://host/<HostRef>/item/<collapse id>` link, opens that computer. Once it is unlocked, the app opens the request or approval whose collapse id matches; for an item that is gone, it returns to the computer's home and says "That is no longer waiting here." Links work while the app runs (tao's `Opened` event) and on a cold start. tao drops a cold start's link, so the plugin wraps tao's `application:configurationForConnectingSceneSession:options:` to keep it.
  - **Checked in the simulator,** against a working Host (`a_working_host_for_the_simulator`) and the relay in log-only mode:
    - a picked photo of the QR code read into the ticket;
    - sessions and a session's history;
    - a request from the other device accepted: Codex started its turn there, and the run's screen showed it waiting for approval. Approving it was refused, rightly, since the other device started it; this showed the run screen offering it, now fixed;
    - notifications turned on, and the Host told on unlock, with the key in the App Group folder;
    - with the app closed, a new request made the Host send a 428-byte sealed notice to the relay;
    - a notification shown while the app was open, and opened by a tap, both with the app running and from a cold start;
    - a link opened with the app running and from a cold start, and a link to an item that is gone.
  - **What the simulator cannot show:**
    - **No APNs token.** The simulator's push daemon never answers without Apple's service, so registration is checked with a stand-in token. The app gives up after 30 seconds and says so.
    - **The extension does not run** for `xcrun simctl push`. Its code was checked on macOS instead: a notice sealed by the Rust protocol opened to "Codex waits for your approval in scheduler · Studio Mac", and a wrong key opened nothing.
    - So the tap tests carried the Host and item fields that the extension adds.
  - **Driven in the simulator since:**
    - A run this Host accepted for another device shows under Running now ("Asked by …"), its screen says the asking device approves, and Stop ends it. `ListSessions` now also answers `hostedRuns`: each Queued or Running run this Host accepted for another device, with that device, its Place and Agent, and its state version. Test: Windows's phone sees and stops a run the Mac asked for, and no approval answer reaches Codex.
    - A Claude Code next turn with no options completes. The harness's Claude Code fixture now speaks the background protocol too (`--bg --resume`), as a continue on macOS uses it; test: an existing session with no options continues in the background.
    - A Codex run the phone starts in a second Place (the harness now has `Scratch`) while another run holds the first. That run reached the installed Codex (below), so it showed the phone's side only.
    - Approve once on a run the phone started: a new Codex conversation waits for the phone's approval of `make`, Approve once reaches Codex, and the run finishes.
    - Fetching from the desk: the harness's `send` control makes the desk hold a file or text for the phone. The phone, open, is told at once; a PNG is saved in Documents byte for byte, shown, and marked Opened on both sides; text is shown in place.
    - Running now names the asking device as the desk does ("Asked by mac" in the harness), an ended run leaves it, and a run's screen says why it ended.
    - A photo from the phone's library, with "Also copy it there": it lands in the Inbox and on the clipboard, and the phone says so.

    A run's screen names why it ended ("It was stopped before it finished.") instead of the Host's code. A folder still held by another run is refused as "Another Agent run still holds this folder or session. Wait for it to end, or stop it first."
  - **Fixed on the way:**
    - The Host learned a remote run's session before its lineage, so a second reader could return a session with no lineage; it now reads both under one lock and records the lineage before returning (this made a pair test fail now and then).
    - A new Codex conversation, and a received workspace's task, launched `codex` by name rather than the adapter's executable. The product is unchanged (it is `codex`), but a test that set a fixture reached the installed Codex instead: once, in the simulator harness, it ran `ls -1Ap` in the harness's empty Scratch folder.
    - The simulator harness did not start the runs listener the app starts, so an ended run stayed under Running now there.
    - The phone named a device "another device" whenever that device was not a live, pinned peer, as in the harness. It now takes the desk's own name for it (`paired_device_label`, which also reads the stored endpoints); the hosted-run test checks the name.
    - A Claude Code run was labelled "Claude Code session"; like a Codex run, it is now labelled by its folder ("Claude Code in PasteySessionTest").
    - Session lists took 20–30 s in the harness: its Codex fixture answered only fixed request ids, so each history read (`thread/list`, `thread/turns/list`, `thread/items/list`, `config/read`) waited out its timeout. The fixture answers them by method now and the list comes back in under a second. A real Codex answers these, so the product was not slowed.
  - **Fetching a file from the desk** keeps it in the app's Documents folder, which Files shows under On My iPhone › Maris, with a picture of it when it is a small image.
- **The Keychain and the Companion key** (`mobile/native`, `mobile/src-tauri/src/phone.rs`, `maris-phone` `keys.rs`).
  - **Secrets in the Keychain.** The phone's keys, the relay's send capability and each Host's notification key are Keychain items on this device only, never in a backup or iCloud, readable once the phone was first unlocked after a restart. The notification keys are in the App Group's access group; the notification extension reads them there, and falls back to the old file. Files an earlier build kept move into the Keychain when the app starts, and are deleted once the Keychain holds them. The paired Hosts (names, pinned keys, addresses) stay in the app's data folder.
  - **The Companion key in the Secure Enclave.** P-256, made on first use, usable only after Face ID, Touch ID or the passcode (`userPresence`), and only while a passcode is set (`WhenPasscodeSetThisDeviceOnly`). The signature is DER over SHA-256, the format the protocol crate already verifies (S2's vector).
  - **When the phone asks** (`Presence` in the phone core):
    - Opening the app session: asked once. The same presence (one `LAContext`) opens the session with every computer until the app locks, so unlocking a second computer does not ask again.
    - Pairing: asked before the pairing starts, because a pairing code is good once and a Face ID declined after the code exchange would need a new code. The enrollment's signature uses that presence, so pairing and the first unlock need one Face ID.
    - A step-up: asked each time, even within an open session.
    - The app session ends (lock, or 5 minutes in the background) and with it the presence.
    - A declined prompt is its own error (`phone_presence`), shown as "Cancelled.", and the action can be tried again. A key that fails is a `phone_key` error.
  - **Where there is no Secure Enclave** (the simulator), a software key in the Keychain stands in. The phone still asks for Face ID or the passcode before it signs, when it can, and shows "Simulator key: not in the Secure Enclave". The iOS 27 simulator says it has a Secure Enclave but makes no key in it, so the simulator build always uses the software key.
  - **No passcode.** An iPhone without a passcode cannot hold the key. The app still opens and says "Set a passcode on this iPhone: Maris keeps its key behind it", and makes the key the next time it is needed.
  - **Driven in the simulator** (simulated Face ID):
    - An install from before moved its files into the Keychain and kept its key (8975-6eec-5ecc-bdb1-aa03), its notifications and its computers.
    - Pair asked first; a cancelled prompt said "Cancelled." and left the code unused. Matching it paired, and Unlock then opened without asking again.
    - Accept, a step-up, asked again within the open session. A face that did not match, then Cancel, left the request waiting with "Cancelled."; a matching one accepted it and Codex ran to Done.
    - After a relaunch, Unlock asked once and reconnected with the phone's keys from the Keychain.
    - After more than 5 minutes in the background, the app had locked on its return, and Unlock asked again.
  - **Fixed on the way:**
    - The app ended its sessions after 5 minutes in the background with a timer, but iOS suspends an app in the background, so the timer could never run. On its return the app now checks how long it was away.
    - The first build with the Keychain stopped at launch: the simulator reported a Secure Enclave and then made no key in it. That is what showed that a phone with no passcode would stop the same way, now handled as above.
  - **On an iPhone 15 Pro (iOS 26.6.1), 2026-12-18**, paired with the test Host over iroh's public relay (`MARIS_SIM_REACH=network`): the Companion key was made in the Secure Enclave (no software-key note); pairing asked for Face ID before it started; Unlock did not ask again (a signature with the `LAContext` already evaluated); Accept asked afresh, a declined prompt left the request waiting, and after a match the Host verified the signature and Codex ran the turn.
  - **Push on the same iPhone, 2026-12-18** (S3), through `tools/push-relay` on the Mac behind a Cloudflare quick tunnel (https) with the team's APNs key, sandbox environment: the phone registered over https and told the Host; with the app closed, the Host stopped counting the session open about a minute later (the link timing out), recorded what already waited without sending it, and sent the next request. APNs accepted it, the extension read the notification keys from the Keychain and showed the opened notice, and the request it named was approved from the phone.
  - **Leaving the app closes the links** (found on the iPhone: with the app suspended, the Host counted the session open until the link timed out, about a minute, and sent no notification meanwhile). The native plugin tells the app's Rust when iOS moves the app to the background or back (`nextLifecycle`, from `didEnterBackground` / `willEnterForeground`, so not the Face ID prompt or a sheet, which only make the app inactive). In the background the phone closes every link and remembers which Hosts were unlocked; back within `AWAY_LOCK` (5 minutes, wall clock) it opens them again on the app session's presence, without asking, showing "Reconnecting…" meanwhile; later it ends the presence and the next Unlock asks. This replaces the page's own timer, so the rule has one owner. In the simulator: the Host saw the phone leave within a second and back within a second, a request made while away was pushed about 5 seconds later, and after more than 5 minutes away the app came back locked and Unlock asked for Face ID.
  - **What waits while the app is open counts as told.** With the links closing at once, a request made in the second the phone left was never pushed: the sender's first look after the phone left only recorded what waited, and the request was already there. The sender now records what waits on every look while the phone has an app session open (the link tells it then), and the first look after leaving tells what is new; `a_closed_phone_is_told_once_per_item_through_its_relay` covers an item that comes as the phone leaves.
  - **Pairing by the QR code alone, 2026-12-19,** in the simulator against the harness, which also writes `scan.txt` (what the desk's QR code carries): a picked photo of that QR code paired the app and the Host granted it, with no code typed; a pasted ticket without the code showed the code field, and with it pasted the code field went away and Pair paired. Tests: `a_scan_carries_the_code_after_the_ticket_and_a_pasted_ticket_carries_none` (`maris-link`), and the phone core now pairs from the scan text (`the_phone_core_pairs_enrolls_and_works_with_a_real_host`). The camera on the iPhone is still to try.
  - **On the iPhone, 2026-12-19**, against the network harness over n0's relay, pushing through `tools/push-relay` behind a new quick tunnel (the old one was gone after the Mac changed networks, so the Host's sends failed until then): a request made in the second the phone left was sent to APNs 7 seconds later and arrived; back within 5 minutes the app showed the Hosts unlocked again without Face ID; after more than 5 minutes away it came back locked and Unlock asked for Face ID.
  - **The rest of the desk's commands on the phone, 2026-12-19** (`mobile/src/work.tsx`, `words.ts`). The app had screens only for what needs you, sessions and sharing. It now uses the commands above:
    - **A session.** The next turn and a new conversation can pick the model and effort the Agent lists (the computer's configuration, read once per computer while the app runs). **Continue with…** starts a conversation with another Agent, in any Place, that may read the session; the new conversation shows the sessions it may read, and more can be added or removed before it starts.
    - **This computer and its devices.** Its status; each Bridge and its devices, with what each device shares with this computer; trusted devices; phones; and how runs start (each Agent once, internet access, notifications, Codex's network folders).
    - **Handoffs and recovery.** The recovery cards, with Reconcile, Retry the return (only where the desk offers it) and Open the run. **Hand off a folder…** takes a Place, a paired device and a task, shows the Host's plan and sends it on Approve. Handoffs underway show under Running now.
    - **Forget this computer** asks twice. Unlocked, it gives up the grant first; if the computer cannot be told, it offers to forget it here only. Locked, it forgets it here and says the computer still lists the phone.
  - **Changes on the Host this needed.**
    - A phone's calls are answered side by side, four at a time, each reply naming its call (`serve_calls`). One at a time, the configuration read, which starts each Agent to list its models (up to 30 seconds each), held the status and device reads behind it.
    - `SharedWith` answers an empty list when that device grants this Host nothing, instead of refusing.
    - An empty folder is refused as "The folder has no files." (`capture_regular_file_set_identity`), at the desk too.
  - **Checked in the simulator against the harness**, which now pins the Mac and Windows as each other's Bridge peers and puts a file in the shared folder: the configuration's Agents and models; Continue with… from a Claude Code session into a Codex conversation that may read it (the Host's turn carried the Source); the Mac as a paired device, sharing nothing back; a handoff of the shared folder to the Mac, proposed and approved with Face ID, the folder sent, and the run listed as Codex on the Mac, queued until the Mac's user accepts (the harness does not accept there, so the return was not seen from the phone); and both Forgets. The phone's TypeScript checks strict; the Host's companion and file-identity tests pass.
  - **Ready for App Store Connect:**
    - A privacy manifest (`maris-companion-app_iOS/PrivacyInfo.xcprivacy`): no tracking, no data collected, and the one required-reason API the app's binary imports, file timestamps (`stat`, `fstat`, `lstat`, `fstatat`; reason C617.1, files in the app's own containers). The extension imports none.
    - The Rust library (`Externals/…/libapp.a`, 570 MB in a debug build) was copied into the app as a resource as well as linked, because `project.yml` lists `Externals` as a source; it is excluded now, and the bundle no longer carries it.
    - A release build needs rustup's `llvm-tools` component: Xcode 27's SwiftPM keeps the Swift packages' `@_cdecl` exports local, and swift-rs makes them global again with its `llvm-objcopy`. Without it the link fails on `_register_plugin` and the like; after installing it, clear the cached Swift builds once (`cargo clean --release --target aarch64-apple-ios -p tauri -p tauri-plugin-maris-native`).
    - The Companion uses tauri 2.13.1 (tao 0.38), ahead of the desktop's 2.11: tao 0.35's scene configuration callback dropped the configuration it returned, which a release build's optimised autorelease handshake freed before UIKit read it, so the first TestFlight build (0.1.0) crashed at launch in `_connectUISceneFromFBSScene` while debug builds ran. tao 0.38 returns it autoreleased. The repository's npm CLI (2.11.3) builds it; its version check only informs.
    - `npm run tauri -- ios build --export-method app-store-connect` from `mobile/` then makes an 8 MB package (`gen/apple/build/arm64/Maris.ipa`) signed with the team's Apple Distribution certificate, with `aps-environment` production. Each upload needs a higher `--build-number` (0.1.0.3, with the default relay, is the third). `xcodebuild -exportArchive` with an export options plist whose `destination` is `upload` sends the archive with Xcode's signed-in account. In App Store Connect the build goes to the internal group "Internal"; the export compliance answers given for it: standard encryption algorithms beyond the operating system's, not distributed in France.
- **The desk: Settings → Devices & trust → Companions** (`src-tauri/src/companion/local.rs`, `CompanionsSettings.tsx`). The local commands (`list_companions`, `open_companion_pairing`, `close_companion_pairing`, `grant_companion`, `revoke_companion`, `set_companion_step_up_policy`, `forget_companion_phone`) are the only way a grant is made, changed or ended. **Pair a phone…** shows a QR code that carries the ticket and the 8-digit code (`maris_link::wire::encode_scan`, the code after a `#`; SVG drawn on the Host with the `qrcode` crate, SVG only): a scan pairs, with nothing typed. Since the QR code now admits the pairing, the card says to show it only to the intended phone; it sits on the screen that already showed the code, so no one sees more than before, and the desk still adds the phone only after the fingerprint is compared. The code is shown below it for a ticket copied as text (**Copy ticket** copies the ticket alone). A paired phone is listed as Connected; once it asks, a Review opens the consent dialog. It says what the phone can and cannot do and shows its Companion key fingerprint to compare. It also offers the Face ID choices (Direct on by default) and an optional lapse after 7, 30 or 90 days unused. Add stays disabled until the fingerprint is confirmed and consent ticked. Each phone then shows Signed in, when added and last used, and what asks for Face ID, with **Face ID…**, **Revoke…** (stays paired) and **Forget…** (must pair again). The section asks every 2 seconds while open. **On in the product** (`COMPANIONS = true`) since the phone app runs. It was off until then, as adding Bridge devices was, since nothing could pair. Tests: the desk flow end to end on the in-memory carrier (show the code, the phone pairs and asks, a wrong fingerprint or no consent adds nothing, add, signed in, Face ID, Revoke, Forget), the QR code at the longest ticket a phone accepts, no code shown without internet connectivity, and the consent dialog's disabled Add. Checked in a browser against a real Host with the test phone through the UI bridge (`companions_over_a_browser_bridge`).
- **`mobile/`**, the Companion app (Tauri 2, iOS project generated under `mobile/src-tauri/gen/apple`): `npm run tauri -- ios build --target aarch64-sim --build-number 2 --archive-only --ci` from `mobile/`. Use Xcode's default simulator signing. The unsigned build aborted during startup in this test. Install the fresh archive with `xcrun simctl install booted src-tauri/gen/apple/build/maris-companion-app_iOS.xcarchive/Products/Applications/Maris.app`. Match the build number to the checkout.
  - **The Xcode project.** It comes from `gen/apple/project.yml`, which also declares the extension and both targets' entitlements (push, the App Group). `xcodegen generate` rewrites the app's `Info.plist` without its scene manifest, so restore that file after running it.
  - **A Host to pair with.** On this Mac, run `MARIS_SIM_HOST=<dir> cargo test --bin pastey -- --ignored --nocapture a_working_host_for_the_simulator`. It writes the ticket and code to `<dir>/pairing.txt`, grants the first phone, and has work to show. `touch <dir>/request` makes the other device ask; `ask` makes subsequent fixture Codex turns wait for approval. The `send` control makes the desk hold the file the control names for the phone, or a line of text when it is empty; `stop` ends it. `a_host_for_the_simulator` is the bare Host.
  - **Both ends on one simulator.** Set `MARIS_SIM_DUAL=1` alongside `MARIS_SIM_HOST` with a fresh private directory. Leave network mode off. Pair the Windows fixture using `scan.txt`, wait for `granted.txt`, then unlock. Repeat with `mac/scan.txt` and `mac/granted.txt`. On the Mac side open Handoffs and recovery, send MacSample to Windows, and return to Computers. Check Queued on Mac and open the request on Windows. Accept there. If using the ask control, verify Windows cannot decide the tool request and open the Mac approval through Needs you. Confirm a single answer in `answers.txt`. Check the two distinct successful transfer landings and inspect Handoffs and recovery on each Host. An Agent reply alone cannot prove Apply. Forget both test Hosts and use `touch <dir>/stop`. Never publish tickets or raw test logs.
  - **Push.** Run `tools/push-relay serve --log-only` on 127.0.0.1 and turn notifications on in the app with that address.
  - **On an iPhone.** Set `MARIS_SIM_REACH=network` so the Host runs the desktop's carrier (iroh's public relays and its LAN addresses). Build with `npm run tauri -- ios build --debug --target aarch64` (the team is `bundle.iOS.developmentTeam`; `project.yml` sets it on the extension too, since Tauri sets it only on the app), then `xcrun devicectl device install app --device <udid> src-tauri/gen/apple/build/arm64/Maris.ipa`. The phone reaches a push relay only over https.
- **`tools/push-relay`**, the push relay (above): `new-secret`, then `serve` with the APNs key or `--log-only`.
- **The default relay** (D3), 2026-12-19: `https://maris-push-relay-582672403005.us-central1.run.app`, the same relay on Google Cloud Run, in the publisher's project, within the free tier (us-central1, scales to zero, at most 2 instances). `tools/push-relay/deploy/cloud-run.sh setup <key.p8>` enables the services and puts the relay's secret (made once, kept) and the APNs key in Secret Manager, readable only by the service's account; `deploy` builds the image from the relay and the two protocol crates with Cloud Build and rolls it out, the secrets mounted as files. Cloud Run restarts it and keeps its logs; the relay now stops cleanly on SIGTERM. The app's Notifications screen turns on through this relay with one tap, and **Use another relay** still takes any https address. Checked: the service started, read the key, and answered malformed registrations and sends with 422.
- **`tools/companion-ios-probe`**, the S1 probe: `listen` on the Mac, `dial <id> <relay|-> [addrs] [--runs N] [--relay-only]` from the simulator, CSV out.
- **Executor Review wait 2 → 15 minutes** (`INVOCATION_REVIEW_TTL_SECONDS`), with the Layer 5 doc and the changelog updated.

**Next, in order**
1. The probe on Wi-Fi and cellular, with an iPhone.
2. Push through the default relay, end to end on an iPhone from TestFlight 0.1.0.3, and a handoff's return seen from the phone, both with real work between two computers.

## Sources

- Maris repository at `1150323`: [architecture](../architecture.md), [Layer 4 Bridge](../layers/layer-4-bridge.md), [Layer 4 connectivity](../layers/layer-4-connectivity.md), [Layer 5](../layers/layer-5-agent.md), [UX and information architecture](../ux-information-architecture.md), [continuity redesign](continuity-redesign.md), [unattended collaboration (decisions of 2026-11-25)](unattended-collaboration.md), [feature inventory](../feature-inventory.md), `src-tauri/src/commands.rs`, `src-tauri/src/runs/notify.rs`, `src-tauri/Cargo.toml`.
- E01 evidence package: `artifacts/experiments/2026-11-25-mobile-support/` (`outcome.md`, and `docs/research/mobile-support.md` inside `raw/worktrees/claude/untracked.tgz`).
- iroh mobile support: [Iroh language support](https://iroh.computer/blog/iroh-language-support), [Iroh 1.0](https://iroh.computer/blog/v1), [What is iroh](https://docs.iroh.computer/what-is-iroh).
- Tauri push plugins (community): [tauri-plugin-mobile-push](https://github.com/yanqianglu/tauri-plugin-mobile-push), [tauri-plugin-remote-push](https://docs.rs/crate/tauri-plugin-remote-push/latest), [tauri-plugin-notifications](https://github.com/Choochmeque/tauri-plugin-notifications).
- iOS notification actions and background limits: [UNNotificationActionOptions.authenticationRequired](https://developer.apple.com/documentation/usernotifications/unnotificationactionoptions), [Apple forums: background task after a notification](https://developer.apple.com/forums/thread/708298), [Apple forums: network calls from notification handling](https://developer.apple.com/forums/thread/704459).
