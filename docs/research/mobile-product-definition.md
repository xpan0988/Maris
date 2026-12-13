# Maris on a phone: product definition (2026-12-14)

Status: **proposal for review. Design and research only; nothing is implemented.** Source baseline `1150323`. It supersedes the mobile design written inside experiment E01 (`artifacts/experiments/2026-11-25-mobile-support/`, branch `exp/mobile-claude`, never merged), which it reviews in [§4](#4-roles-considered).

**Recommendation.** A phone should not be a Host, and it should not be a peer device of its own. It should be the **Companion**: the user who owns a Host, present through another device. It sees what needs them on every Host they own. It answers approvals, stops runs and sends the next message, and each of those actions runs on the Host as that Host's own local user. One new grant makes this possible, given at the Host and proved per action by a hardware key that needs the user's biometrics. It reuses the existing Local ownership, approval, Stop and conversation paths, so the native Agent lifecycle, Room Control authority, Full Access and Sources stay as they are. The phone runs no Agents, shares no folders, opens no terminals and keeps nothing authoritative.

<!-- fig:summary -->
~~~text
         Mac (Host)                         Windows (Host)
  runs · approvals · conversations   runs · approvals · conversations
              ▲                                   ▲
              │ companion link (dials out,        │
              │ carrier-first, foreground)        │
              └──────────────┬────────────────────┘
                             │
                     Phone = Companion
          Needs you (all Hosts) · read · decide · steer
          every action executed by the Host as its local user,
          proved by a biometric-bound hardware key
~~~

## Evidence labels

- **[repo]**: Maris code and docs at `1150323`, named by file or document.
- **[E01]**: the 2026-11-25 mobile-support experiment package.
- **[platform]**: platform documentation or vendor statements read on 2026-12-14. Sources are listed at the end.
- **[to verify]**: a platform fact that would change the design if it were wrong, and that has not been checked on a device.
- **[judgement]**: a product decision argued here, not measured.

## 1. What Maris is, as far as a phone is concerned

These facts constrain any mobile role:

| Fact | Consequence for a phone | Label |
|---|---|---|
| Maris's primary product is native Agents (Codex, Claude Code) running on the Host whose installation, sign-in and folder they use. Maris owns WHERE and authority; the Agent owns HOW | Neither Agent has a mobile runtime, and iOS does not let an app start child processes. A phone has no Agent capability to offer | [repo] architecture.md |
| A remote run is admitted only by the executing Host's **Accept**, given by a person at that Host, or by **Full Access** that Host's user gave the requesting device | When the user is away, nobody is at the Host to Accept. A phone that is just another requester is useless without Full Access | [repo] Layer 5 → Full Access |
| Every native task has one immutable owner: **Local** (started on the Host by its user) or the Bridge it was created on. Approvals of a Local task are answered only by `respond_local_native_decision`, a local command no peer reaches. Remote Stop is bound to the owner | A run the user started at their desk, which is the commonest case, cannot be approved, stopped or continued by any other device today | [repo] Layer 5 → Native approval requests; architecture invariants |
| Full Access lets a device start runs in any folder by path and open a Developer Terminal, with the rights of the Maris process. It never answers native approvals | It is too broad for a device that is easy to lose, and it still does not reach Local runs | [repo] Layer 5 → Full Access |
| The execution profile (permission mode, sandbox, network) applies only to Locally owned conversations; a peer can never set it | A run that should be unattended needs to be Local to get the user's profile | [repo] Layer 5, runs.rs |
| Notifications exist for the runs this user started: finished, failed, outcome unknown, commands left running, waiting for approval. Two channels: a local OS notification, and **a program the user chose**, which gets only "something needs you" unless details are allowed. There is no Maris cloud | The event model a phone needs already exists. A user could route it to a phone today through ntfy, Pushover or similar | [repo] runs/notify.rs |
| The internet carrier (iroh: direct QUIC with relay fallback) carries a Bridge session between networks. It is off by default. First pairing across the internet uses a `maris-pair:` ticket plus the 8-digit code | A phone is usually on a cellular network, not the LAN. The carrier is the phone's normal path, and the ticket plus code fits naturally in a QR code | [repo] Layer 4 connectivity |
| Liveness probes every 2 s (LAN) or 5 s (tunnel), and a session ends after 3 or 4 failures. Reconnect is symmetric, and each side runs a room server | A suspended phone looks like a failing peer every few seconds. The symmetric model assumes both ends are always on | [repo] Layer 4 Bridge |
| No offline queues: a request to an unreachable device fails or stays receipt-ambiguous and is never resent | A phone must not queue actions for later delivery. That fits: its actions are only valid against the state it saw | [repo] Layer 4 connectivity |
| There is no Headless Host or start-at-sign-in setting. The Host must be on, awake, signed in and running Maris | A phone's value depends on the desktop being reachable. The phone must say so honestly when it is not | [repo] feature-inventory, reference → Unattended Windows readiness |
| The Rust crate is one binary of about 160,000 lines (`commands.rs` about 10,000, `native_agent.rs` about 19,000) | Compiling the whole Host for a phone, as both E01 branches tried, brings in PTYs, process backends and managed execution that a phone will never use | [repo] `wc -l` |
| Mobile devices, push wake-up and offline delivery are listed as out of scope. On 2026-11-25 the user decided that "local-first does not mean local-only": optional notification channels, including mobile push, are allowed if they carry no authority and keep sensitive content local unless the user permits it | Push is permitted as an optional, content-free wake channel. It must not become a dependency or an authority | [repo] Layer 4 connectivity; unattended-collaboration.md Decision 2 |

## 2. What a user needs away from their computer

Maris's users start long native Agent runs on a Mac or a PC and then leave: for a meeting, a commute, dinner, sleep. The continuity redesign named "the user comes back tomorrow, or on another device" as a boundary where work stops [repo, continuity-redesign §1]. E01 showed the cost: a run sat 47 minutes on an approval nobody saw [E01]. Away from the computer, the need is not to *do* the work but to **keep it moving and know where it stands**.

Ranked by value and frequency [judgement, reasoned from the run lifecycle above]:

| # | Job | Why it matters | Today |
|---|---|---|---|
| 1 | **Know**: has it finished, failed, or is it waiting for me? On which Host? | Without this, nothing else happens. Waiting runs waste wall-clock time; failed runs waste the user's next hour | Only while at the Host, or through a hand-configured notify program with no way to act |
| 2 | **Decide**: approve or deny the exact command or file change it is blocked on, or Stop a run that is going wrong | One tap can unblock hours of work, or prevent damage | Impossible for Local runs; for remote runs, only from the requesting desktop |
| 3 | **Read**: what did it say, what did it change, is it on track? | A decision needs context. The Agent's reply is Markdown text, which reads well on a phone | Only at a desktop |
| 4 | **Steer**: send the next message ("yes, option B", "now run the tests"), pick a model, or continue the session with another Agent when this one hits its usage limit | Most turns end with a question or a natural next step. Dictation makes a short reply easy on a phone | Only at a desktop |
| 5 | **Start**: begin a conversation in a known folder from an idea on the go | Useful but rarer; a good start often needs the desk | Only at a desktop |
| 6 | **Hand over material**: a photo of a whiteboard, a screenshot, a link or text, from phone to desktop | Pastey's original purpose; everyday value apart from Agents | Not possible: no phone app |

What a user does **not** need on a phone, and why:
- **Run Agents on the phone.** No native Agent runs there, and the files, tools and credentials are on the desktop.
- **Write or review code in depth.** A phone is good for a decision, poor for a diff of 40 files. Reading what changed is in scope; editing is not.
- **Administer trust.** Pairing desktops, sharing folders, granting Full Access, changing execution profiles and Burn are rare, consequential, and belong at the Host whose authority they change.
- **A terminal.** Developer Mode on a 6-inch screen is a poor tool, and better SSH clients exist.

## 3. Mobile constraints and what each one decides

| Constraint | What it means | Design consequence |
|---|---|---|
| **Foreground only** | iOS suspends an app soon after it leaves the screen. Sockets, listeners and timers stop. There is no general way to run code in the background, or to resume on a network request; silent push and `BGAppRefreshTask` are opportunistic [platform: Apple DTS] | The phone keeps no live session and serves nothing. It dials out when opened, reads the current state, acts, and lets go. The desktop treats "phone not open" as normal, not as a failing peer |
| **Connectivity** | The phone moves between cellular networks, Wi-Fi and captive portals. It is rarely on the Host's LAN when it matters. Inbound connections to a phone are impractical | The **internet carrier is the default path** and the LAN is an optimisation. Only the phone dials. Pairing by QR (ticket plus code) works across networks with no LAN step. Payloads are small (status, text, decisions), so relay throughput of about 1 MiB/s [repo] is enough |
| **Authority** | A phone is lost or stolen more often than a desktop. Its owner is usually the Host's owner, but the Host's user is the only authority Maris recognises over Local work | The phone is never a principal of its own. It is the **Host's user, present elsewhere**, under a grant given at the Host, with a hardware-bound, biometric-gated proof on every consequential action |
| **Session continuity** | Any action can be cut off mid-flight by a tunnel, an elevator or a dead battery | The Host is the only source of truth. The phone holds a cache clearly marked "as of 14:02". Every action is bound to the state version it was taken against and has an attempt id. An uncertain outcome is resolved by reading again, never by resending |
| **Background operation** | None that can be relied on | No background sync and no background actions in the first releases. When the app comes to the front it refreshes |
| **Notifications** | The only way to reach a closed app is APNs (iOS) or FCM / UnifiedPush (Android). Sending through APNs needs the app developer's Apple credentials, which cannot be shipped inside a desktop app [platform] | Three tiers (§7.5): the existing notify program first, with no new infrastructure; then an optional, self-hostable push gateway that carries only an encrypted wake hint. A notification never carries authority, and decision content never reaches a relay in the clear |
| **Screen and input** | Small screen, touch, dictation, interruptions | One task per screen: Needs you → item → decide. Markdown rendering, Copy, and history paged on demand. No dense inspector panels |

## 4. Roles considered

| Role | What it is | Verdict |
|---|---|---|
| **A. Independent Host** | The phone offers capabilities (camera, location, its files) that Agents on other Hosts invoke | **No, not now.** It has no native Agent to offer. A foreground-only device cannot serve unattended requests. Sensor and personal-data capabilities raise privacy questions no user has asked for. The valuable part, getting a photo or file to the desktop, is better as an action the user starts (job 6). Revisit only if Companion use shows a real demand for Agent-initiated phone capabilities |
| **B. Peer requester (controller)** | The phone is another Bridge device: it pairs, then requests runs under the executing Host's Accept or Full Access. This is E01's convergent design [E01] | **No.** Away from the desk nobody can Accept, so it works only with Full Access, which is too broad for a phone (terminal, any folder, the Maris process's rights). Even with Full Access it cannot approve, stop or continue the runs the user started at the desk, because those are Local. Each phone also becomes a Bridge in every desktop's sidebar, with Share and Agents tabs that mean nothing for a phone. It solves job 5 and fails jobs 1–4 |
| **C. Remote UI in a browser** | The desktop serves its screens; the phone opens them in a browser, possibly as a PWA | **No.** A browser cannot reach a desktop across NATs without a server. Pairing and the encrypted session would need a second implementation in JavaScript or WebAssembly. A browser has no hardware key with a user-presence policy that Maris controls. Web Push still needs a push server |
| **D. Notification channel only** | Push "needs you" to the phone through the existing notify program (ntfy, Pushover, a chat bot); act at the desk | **Keep it as tier 1, not as the product.** It costs nothing and exists today. But it solves only job 1, and a chat bot would route content and decisions through a third-party cloud, which the local-first decisions forbid |
| **E. Companion** (recommended) | The phone is the Host's own user, present elsewhere. The user grants it at the Host. Its actions run on that Host as local-user commands from a fixed allow-list, each consequential one proved by a biometric-bound key. It aggregates attention across all the user's Hosts | **Yes.** It serves jobs 1–6. It reuses Local ownership, `respond_local_native_decision`, Stop, `start_local_turn`, Sources and notifications as they are. It needs no change to native execution, Room Control authority or Full Access. It keeps the phone out of the Bridge model's always-on assumptions |

Why E01's two Agents both reached B [judgement]: they read the repository with no product brief and mapped "phone" onto the nearest existing concept, a device on a Bridge. The test that rules B out is the user's situation: when the phone matters, nobody is at the desk.

## 5. Product definition

**Maris on a phone is the Companion: your presence on your own Hosts while you are away from them.**

It lets you know what needs you across all of your Hosts, understand it, and keep the work moving: decide, stop, reply, continue. It does this with the authority you already have at each Host, granted to the phone once, and proved by your biometrics on each consequential action. The work, the Agents, the files and the authority stay on the Hosts. The phone holds a view of them.

Principles:
1. **The Host decides; the phone asks as you.** Every action is a request to the Host to run one of its own local-user commands. The Host checks the grant, the presence proof and the state version, then runs exactly what its own UI would have run.
2. **Attention first.** The first screen is what needs you, across Hosts, newest first. Browsing comes second.
3. **No new kinds of work.** The phone adds no capability, owner type, task kind or execution path. If the desktop cannot do it as its local user, the phone cannot do it.
4. **Nothing authoritative on the phone.** The phone keeps no task state of record, no queue of actions and no Agent content beyond a cache it marks as such. Losing the phone loses no work.
5. **Never change who may do what.** Grants, shares, trust, execution profiles, pairing and Burn are changed only at the Host they concern. The one exception is the phone giving up its own grant.
6. **Honest about reachability.** "Mac: not reachable, last seen 14:02 (asleep, or Maris is not running)" is a correct answer. The phone never implies that a Host it cannot reach is idle or done.

## 6. Functional scope

Legend: **Include**: as on the desktop, for the user's own work. **Adapt**: a reduced or reshaped form. **Exclude**: not on the phone. **Later**: in scope, after the core loop.

### Agents and runs

| Desktop capability | Phone | Notes |
|---|---|---|
| Notifications: finished, failed, outcome unknown, commands left running, waiting for approval | **Include**, as the **Needs you** list across Hosts, plus phone notifications (§7.5) | The list is the Host's notify events projected as current state, so an item disappears when it is resolved anywhere |
| Running and recent conversations on this device (Agents → This device) | **Include**, read | Conversation view with the same safe Markdown rules: no HTML, no fetched images, links copy instead of navigating. History paged from the Host (newest 40, then more on request) |
| Remote tasks this Host requested on another Host | **Include**, read, through the requesting Host | The phone sees them as that Host sees them. It does not contact the other Host |
| Native approval requests (command, file change) | **Include**: Approve once and Deny | Bound to the review's content digest, which the phone displays in full (each review is at most 10 KiB). For Local tasks the Host runs `respond_local_native_decision`; for its own remote tasks it runs `respond_remote_native_decision`. Both exist today. Needs a presence proof |
| Stop | **Include** | The same Stop and the same honest codes ("Stop requested · not confirmed"). Needs a presence proof |
| Reconcile, Retry result Return | **Adapt**: shown with the state; Reconcile included | Read-and-ask actions that never rerun anything. Retry Return included; Discard result excluded, because it destroys a retained result |
| Continue a conversation (the next message) | **Include** | Runs `start_local_turn` on the Host: Local ownership, the user's execution profile, Sources and notifications. Needs a presence proof. The composer's "why it cannot send" reasons appear unchanged |
| Model and effort for the next turn | **Include** | Choices come from the Host's Agent catalog. Nothing is stored, as on the desktop |
| New conversation | **Adapt**: only in folders the user already added on that Host (its Places) | No folder picker and no path entry. Choosing a place is not a phone task, and a phone must not widen where Agents run |
| Continue a discovered session (Codex thread, Claude Code session) on the Host | **Later** | Same rules as the desktop: writer lock, the entry you saw |
| Continue with… (another Agent or Place, with the session as Source) | **Later** | High value when Codex hits a usage limit. Places are limited to those the Host already offers: its own, or folders another device shares with it for Agent requests |
| Attach or detach Sources | **Later**, detach first | Attaching chooses what an Agent may read, which is a scope decision. Detaching only narrows. Both are local-user commands with a presence proof |
| Sessions on other devices (shared with this Host) | **Later**, read only, through the Host | As the Host sees them (excerpts only if shared) |
| Workspace Movement (send a folder from here to another Host's Agent) | **Exclude** | The phone has no workspace. Starting a movement between two desktops from a phone means reviewing a file manifest on a phone, which is a desk decision |
| Managed Plans (Generic Managed Worker) | **Exclude** | Not the primary product path; Review of an immutable Plan is a desk decision |

### Devices, authority and transfer

| Desktop capability | Phone | Notes |
|---|---|---|
| Pairing | **Adapt**: the phone pairs with a Host by scanning a QR code the Host shows (ticket plus code) | It reuses the internet pairing window and SPAKE2. The phone never creates a Bridge or shows a code |
| Companion grant | **New**, given only at the Host | See §7.1 |
| Full Access to or from a phone | **Exclude** | The Companion covers what a phone needs with less reach. A phone has nothing for another device to control |
| Workspace sharing | **Exclude** | Changes who may do what |
| Developer Mode (terminal) | **Exclude** | See §2 |
| Execution profile, Codex network folders, Settings | **Exclude** (shown read-only in Host details) | Changes what Agents may do unattended. Seeing the configured profile helps a user judge an approval |
| Devices & trust, Forget, Burn of desktop Bridges | **Exclude** | The phone may only give up its own grant ("Remove from this phone"). The Host can revoke it at any time |
| Host status: reachable, path (direct or relay), last seen, Agents available | **Include**, read | The phone's main honesty tool |
| Share text, files and images from the phone to a Host | **Later** (phase 5): the system share sheet → "Send to <Host>", into that Host's Inbox | Bounded size. Sent only while the phone has a live link; never queued |
| Get a file from the Host on the phone | **Later**, as a pull | The phone reads the Host's Inbox or Share thread when it is open. Nothing is pushed to a closed phone, so nothing is queued |
| Test connection, local speed test, capability probes | **Exclude** | Diagnostics for the desk |

## 7. Architectural implications

Five things are new: the **Companion grant**, the **presence proof**, the **companion link** (a client-role session), the **attention projection**, and, later, the optional **push gateway**. Everything else is reused.

### 7.1 Authority: the Companion grant

**What it is.** A durable record on a Host, created only by that Host's local command after informed consent: *"This phone may act as you on this computer, for the actions listed, when you prove you are holding it."* It names one paired phone, by its device key, its pinned HostRef and its registered presence key.

**Lifecycle.** It is modelled on Full Access (`full_access_grants`, `FULL_ACCESS_IS_ACTIVE`) so the same proven rules apply:
- given only by `grant_companion` at the Host, after a consent dialog. No Room Control event can reach it, and a test asserts `room_control.rs` names none of its mutators, as for Full Access;
- active only while it is unrevoked, the device is trusted with exactly that key, and the link is live, unburned and pinned to that key;
- ended by Revoke at the Host, by forgetting the device, by pairing another key, by Burn of the companion link, or by the phone giving it up. Revocation is stored first, so new requests are refused at once. It does not stop runs: they were the user's own Local runs, not runs the grant admitted;
- optionally, it lapses after N days without use (default off). This is the one control for a phone lost while the user cannot reach the Host.

**What it allows: a fixed allow-list of local-user commands, never a general proxy.**

| Class | Commands (existing, unless noted) | Presence proof |
|---|---|---|
| Read | Attention projection (new, §7.4); list conversations and runs; read a conversation's history page; task status and reviews; Host status; the configured execution profile, read only | No. Opening the app can require device unlock or biometrics (a phone setting) |
| Decide | `respond_local_native_decision`; `respond_remote_native_decision` for this Host's own remote tasks; `cancel_native_agent_task` (Stop); Reconcile; Retry result Return | **Yes**, per action |
| Steer | `start_local_turn` (continue a conversation, or a new one in an existing Place); model and effort for the next turn; later Continue with… and Source attach and detach | **Yes**, per action |
| Hand over | Receive into the Host's Inbox (phase 5) | Yes |

**What it never allows:** Developer Terminal; a folder by path, or a new Place; Workspace Movement; managed Plans; any Full Access, share, trust, pairing, execution-profile, network or settings change; discard or other destructive recovery; any action on another device's behalf, except through the Host's own remote-task commands.

**Ownership.** A run started from the phone is **Local** on that Host, as if typed there. It gets the user's execution profile, Sources, notifications and Stop, and the user can carry on at the desk with no hand-over. The Host records "started from <phone>" beside the task as a provenance fact for display. It is not an owner and not authority.

**Why not Full Access, or a phone-specific Full Access?** Full Access answers "may this device control this computer while nobody is here?" Its reach (any folder, terminal, process rights) and its blind spot (no approvals, no Local runs) both suit a second desktop. The Companion answers "may I act from here as myself?" It reaches less (only the user's existing places, no terminal) but sees the user's own work. Folding one into the other would either widen a phone's reach or break the rule that a peer never touches Local work. Two small grants with clear meanings are simpler than one grant with exceptions [judgement].

**Invariants kept** (architecture.md → Architecture invariants):
- Bridge membership and an authenticated session are still never execution authority: pairing a phone grants nothing until `grant_companion`.
- Native executor admission is unchanged. Companion commands are local-user commands, admitted as local invocations are today, because they *are* the local user under a grant only that user can give.
- Every task still has one immutable owner. No new owner type.
- Maris still never answers a native approval by itself. A person answers it, now possibly from their phone.
- Connectivity is still not authority: the carrier, relays and the push gateway decide nothing.

**Invariant amended**, stated plainly: *"`respond_local_native_decision` is never reachable from a peer"* becomes *"…never reachable from a peer, except a Companion this Host's user granted, with a presence proof for the exact decision."* The same amendment applies to Local Stop and `start_local_turn`.

### 7.2 The presence proof

A stolen, unlocked phone should not be able to approve a command. Each Decide, Steer or Hand over request therefore carries a signature that can be made only with the user's biometrics at that moment.

- **Key.** At grant time the phone creates a P-256 key in the Secure Enclave (iOS) or StrongBox / TEE (Android). It is not exportable, and its access policy requires current biometry (or the device passcode, a phone setting) for every signature. The public key is registered in the grant during the consent at the Host [platform: Apple CryptoKit `SecureEnclave.P256`, Android `setUserAuthenticationRequired`; to verify on devices]. The phone's Ed25519 **device identity** stays as on the desktop, a software key used for the session protocol. The Secure Enclave does not offer Ed25519, so two keys are needed.
- **What is signed.** `{grant id, Host HostRef, session pair, command, exact argument digest (for a decision: the review's content digest and the decision), the state version the phone showed, a Host-issued nonce, time}`. The Host verifies it against the registered key before running the command, then discards the nonce. A replayed, cross-session or cross-Host signature fails.
- **Result.** A decision from the phone is bound to the person, the exact content and the moment, which is stronger than a click at an unlocked desktop. The phone shows exactly what is signed: the command or file change as the review digested it.

### 7.3 Connectivity and the companion link

The link reuses the pieces that work: SPAKE2 pairing by code, pinned device and carrier keys, signed reconnect, encrypted Room Control envelopes with replay and rate limits, the carrier, and the Bridge's Burn and revocation lifecycle. Storage can model it as a Bridge of kind `companion`, so pins, carrier-pin rules and Burn apply unchanged. It differs where a phone differs:

| | Desktop Bridge | Companion link |
|---|---|---|
| Who dials | Both. Each side runs a room server and reconnects | **Only the phone.** The phone runs no room server and nothing listens on it |
| Liveness | Probes every 2 s / 5 s. Absence means reconnecting or disconnected | The phone keeps the session alive while it is in the foreground. Absence is the normal state, shown as "Phone: not open" and never as an error. The Host never tries to reconnect |
| Host → phone events | Room Control POST to the peer's room server | A long poll or stream the phone holds open on its own connection, while in the foreground |
| Path | LAN preferred, carrier optional | **Carrier preferred** (it works from cellular). LAN or overlay when present. The Host's "Across the internet" setting must be on for use away from home; the grant dialog says so |
| Pairing | Code (and ticket across the internet), shown on either side | The Host shows a QR code of `maris-pair:` ticket plus code. Only the phone scans |
| UI on the desktop | A Bridge in the sidebar with Share and Agents tabs | Settings → Devices & trust → **Companions**: the phone, its grant, last used, Revoke. Not a Bridge in the sidebar |
| Multi-peer | One pairing per Bridge (Stage L gated) | One link per Host. The phone pairs with each Host separately and combines them itself. It does not depend on Stage L |

**Multiple Hosts.** The phone is the only place that sees all of the user's Hosts at once. That makes it a natural place for the attention list across Hosts. The Hosts do not learn about each other through the phone, and the phone never relays between them.

### 7.4 State and continuity

- **The attention projection** (new, on the Host): a bounded, versioned list of what needs the user now, derived from state the Host already keeps: pending reviews, failed or outcome-unknown tasks, commands left running, finished runs not yet seen, and running runs with their last activity line. Each item has a stable id, a kind, Agent, place name, Host, time, and a state version. It is the same vocabulary as `NeedsYouV1` (`approval`, `finished`, `failed`, `unknown`, `leftover`), but as *current state*, so an item answered at the desk disappears on the phone.
- **"Seen".** Finished items leave the list once the user opens them on any device. This is a small per-user, per-Host fact, not a message queue.
- **Versioned actions.** Every Decide or Steer request names the state version it was taken against. The Host refuses it if the state moved: the review was already answered, the session gained a turn, or the run ended. The phone then refreshes. This is the desktop's "the session must still end where you saw it" rule, applied to every action.
- **Ambiguity.** Each request has an attempt id. If the link drops before the answer arrives, the phone marks the action "sent, outcome not known" and reads the state when it reconnects. It never resends, and it queues nothing. This is the existing rule ([Layer 4](../layers/layer-4-connectivity.md#decisions): no offline queues).
- **Cache.** The phone keeps the last attention list and the conversations it opened, encrypted at rest under a key in the platform keystore, labelled with their time. Content is cleared when the grant ends or the user removes the Host.
- **Drafts.** A message being written is kept on the phone. Sending it needs a live link and a current state version.

### 7.5 Background operation and notifications

**Tier 0: in-app only.** Opening the app refreshes every Host. This is always available.

**Tier 1: the user's own notify program, with deep links (no new infrastructure).** The Host's existing notify program (runs/notify.rs) already sends "something needs you" to any service the user chooses, for example a self-hosted or public ntfy topic, which has iOS and Android apps. The change is to add a `maris://host/<id>/item/<id>` link to the JSON it receives, so that tapping the notification opens the Companion at that item. Details stay off by default, as today. This delivers job 1 before any push infrastructure exists, and lets the project measure how often users act from the phone (§8, experiment M-E1).

**Tier 2: Maris push gateway (optional, off by default, self-hostable).** This is modelled on the carrier's relays: n0's public relays by default, or your own.
- APNs and FCM need the app developer's credentials, so a desktop cannot send to them directly [platform]. A small stateless gateway holds the credentials and forwards only. Android can also use UnifiedPush, with no Maris gateway.
- At pairing, the phone gives the Host its push token and a symmetric **notification key**, both through the encrypted link. A Host's push is `{token, ciphertext}`. The ciphertext is the item kind, Agent, place name and item id, encrypted under the notification key. The phone's notification service extension decrypts it on the device and shows "Codex waits for your approval in scheduler". The gateway sees a device token, a Host-specific opaque sender id, the time and the size. It never sees content, and it carries no authority.
- Rate limits and collapse ids keep a busy Host from flooding the phone. Notifications are sent only for items the phone has not seen.
- This is a new operated service and a new privacy surface (timing and volume). It stays optional, and it can be replaced by the user's own gateway or by Tier 1.

**Later: action from the notification.** "Approve once" and "Deny" buttons on the notification itself, using `authenticationRequired` and a short background task to open the link and send the signed decision. Platform limits make this best-effort: actions marked `authenticationRequired` need an unlocked device, a force-quit app may not run, and network calls from notification handlers are reported unreliable [platform: Apple docs and forums]. The phone must then show "sent, outcome not known" and resolve the outcome next time it opens. Build it only after the in-app path is proven.

**Later: a Live Activity for a running turn.** It would show the turn states Maris already uses (Sent → Accepted → Running → Result, never invented partial text) on the Lock Screen. It needs Tier 2.

**Never in a notification:** an approval's command text or diff in the clear through any relay, a reply's content unless the user allowed details on that channel, or anything that grants or completes something.

### 7.6 Code structure

- **Extract a client core instead of compiling the Host for phones.** Both E01 branches tried to build the whole crate for iOS behind `cfg(mobile)` gates [E01]. A phone needs about 5 % of it. Recommended: a new workspace crate (working name `maris-link`) holding pairing (SPAKE2, offers, `/join` proofs), device identity, the Room Control envelope (crypto, replay, bounds), carrier dialling, and the companion request and response types. The desktop depends on it too, so the protocol has one implementation. The Host keeps everything else. This is the largest engineering cost and should be done in steps behind the desktop test suite. It also gives the desktop a cleaner protocol boundary [judgement].
- **Shell: Tauri 2 mobile, with its own UI entry.** It reuses the React components that fit (Markdown renderer, conversation thread, design tokens) and has its own small set of screens (Needs you, Hosts, conversation, approval, composer). It does not reuse the desktop app's screens with responsive CSS: the desktop UI's density and navigation are wrong for a phone, and E01's attempt to hide desktop features with platform checks would mix two products in one tree [judgement]. Tauri keeps one language stack for a small team. Native pieces are small plugins: keystore and Secure Enclave signing, the QR scanner (an official Tauri plugin exists), the push token and the notification service extension [platform: community Tauri push plugins exist, none official; to verify].
- **Keep the door open to native.** If Tauri mobile limits a phase (notification extensions, Live Activities, widgets), the client core's request and response boundary should be usable through UniFFI from Swift or Kotlin. iroh itself ships Swift and Kotlin bindings [platform].
- **Desktop changes.** A companion service in `HostRuntime` that answers link requests by calling the same functions the Tauri commands call, through the allow-list; the attention projection; the grant store and consent dialog; the Companions section; the deep link in notify payloads; later, the push sender.
- **Desktop prerequisites that make the phone worth having.** Start Maris at sign-in, and keep the Host awake while a run is active or waiting for approval (macOS power assertion, Windows `SetThreadExecutionState`), as a setting. Without these, "Mac: not reachable" will be the answer the phone gives most often. Both are small and useful on their own.

### 7.7 Security and privacy

| Threat | Mitigation |
|---|---|
| Lost or stolen phone, locked | Keystore-protected data. Each consequential action needs a biometric signature. Reads can need unlock at app open |
| Stolen phone, unlocked | Each consequential action still needs biometrics. Reads are exposed to whoever holds it; that is the cost of a cache, and it is limited to the attention list and the conversations opened |
| Lost phone while the user cannot reach the Host | Biometrics stop actions. Optional idle lapse. Revocation needs the Host, which is a stated limitation |
| A Host's malicious peer tries to act as the Companion | The grant names the phone's device key, the pinned link and the presence key. Room Control cannot create or change a grant |
| A replayed or stale decision | A Host nonce in each signature, the state version and the review digest. A replay is refused |
| A compromised push gateway or relay | It sees tokens, timing and volume, never content (Tier 2 payloads are encrypted end to end). It cannot act: notifications carry no authority |
| Agent output as an attack on the user | The same untrusted-text rules as the desktop: sanitized Markdown, no HTML, no fetched images, no navigation. Approval content is shown with the existing faithful-render checks (no bidi or invisible characters) |
| A wrong decision taken in a hurry | Approve once only, never for the session. The exact content is shown before the biometric prompt. Deny is always offered |

## 8. Roadmap

Each phase ends in something a user can use, and has an exit criterion. iOS comes first: the project's own devices include an iPhone [repo: measurements over an iPhone hotspot], and iOS's limits are the stricter ones. Android follows once phase 3 is stable, sharing the client core and most of the UI.

| Phase | Goal | Scope | Exit criterion |
|---|---|---|---|
| **0. Decide and prepare** (desktop only) | The Host is reachable when the user is away, and the value is measured before the app is built | Review this definition (§9). Start at sign-in; stay awake while a run is active or waiting. Add Tier 1 deep links to the notify payload. Experiment **M-E1**: over 2 weeks of the owner's own use with ntfy, record runs waiting for approval, time to unblock, and how often a notification would have led to a phone action | Decisions recorded. M-E1 shows how much waiting a phone could have removed (expected, not yet measured) |
| **1. Client core** | One protocol implementation, usable on a phone | Extract `maris-link`; the desktop uses it with no behaviour change. The companion link (client role, carrier first, QR pairing) and the grant store. The client core builds for `aarch64-apple-ios` and the simulator | The full desktop suite passes unchanged. A test harness phone client pairs with a Host by ticket and code over the in-memory carrier and holds a client-role session |
| **2. Know and read** (iOS) | Job 1 and job 3 | The app: QR pairing, Companion consent at the Host, Hosts with honest reachability, the Needs you list across Hosts, conversations, task states, pending reviews shown read-only. Tier 1 deep links open items | On a real iPhone on cellular: pair with a Mac and a Windows PC; a run waiting at the Mac appears within 5 s of opening the app; a deep link from ntfy opens it |
| **3. Decide and steer** | Jobs 2 and 4, the core loop | The presence key and proof. Approve once or Deny, Stop, Reconcile, Retry Return. Continue a conversation; new conversation in an existing Place; model and effort. Versioned actions and "outcome not known" | Physical acceptance: approve a Codex command and deny a file change on a Local run at the Mac from the phone; Stop a run on Windows; continue a conversation and finish it at the desk; every action refused without biometrics, against a stale version, or after Revoke |
| **4. Notify when closed** | Job 1 without Tier 1 setup | Tier 2 push gateway, open source and self-hostable, off by default. Notification service extension decrypts on the device | A Host's approval wait shows on a locked phone with no content passing the gateway in the clear (check the gateway's logs), within the platform's delivery time |
| **5. Hand over** | Job 6 | Share sheet → Send to <Host> (Inbox); pull a file from the Host's Inbox | A 20 MB photo reaches the Mac's Inbox from cellular through the relay, with a matching digest |
| **6. Continuity on the phone, and Android** | Job 4 in full; second platform | Continue with…, Source detach and attach, discovered sessions, other devices' sessions through the Host. The Android app | The relay example from the continuity redesign (Codex at a usage limit → Claude Code on Windows) started from the phone |
| **Later** | Convenience, once the loop is proven | Actionable notifications; a Live Activity for a running turn; iPad layout; a widget showing Needs you | Each needs its own evidence of use |

**Not on the roadmap:** the phone as a Host, Agent-initiated phone capabilities, a terminal, Full Access for phones, workspace sharing or movement from the phone, managed Plans, offline action queues, and content in notifications by default.

## 9. Decisions for the user

1. **Accept the Companion model** (phone = the Host's user, a new grant, no Full Access for phones) over the peer-requester model E01 converged on.
2. **Accept the invariant amendment** in §7.1: a granted Companion, with a presence proof, may call `respond_local_native_decision`, Local Stop and `start_local_turn`.
3. **Push**: approve Tier 1 now and Tier 2 as optional infrastructure that the project would operate, by default, the same way it relies on n0's relays. The alternative is Tier 1 only, which keeps Maris free of any operated service.
4. **Client core extraction** before any phone UI, accepting that phase 1 delivers nothing visible.
5. **Tauri 2 mobile with a separate UI entry**, rather than native Swift and Kotlin shells or the desktop UI made responsive.
6. **iOS first**, Android at phase 6.
7. **Desktop prerequisites** (start at sign-in, stay awake while runs need you) as phase 0 work. They change the "no background service" position only by adding a setting.

## 10. Risks and things to verify first

| Risk or unknown | Why it matters | How to settle it |
|---|---|---|
| iroh on iOS in the foreground only: time to a working connection after the app opens, on cellular, through the relay | It decides whether "open → see state in 5 s" is realistic | A spike in phase 1: iroh's Swift bindings or the Rust core on a device; measure cold dial to first response on LTE, 20 runs [to verify] |
| Secure Enclave and StrongBox keys with a biometry policy, from a Tauri plugin | The presence proof depends on it | A spike: sign and verify a P-256 signature with Face ID from a Tauri app [to verify] |
| Tauri mobile and notification service extensions or app extensions | Tier 2 decryption and the share sheet need app extensions outside the webview | A spike in phase 4; if it is blocked, a native shell around the client core (§7.6) |
| The Host is asleep or Maris is not running | The most common real answer | Phase 0 prerequisites; honest status on the phone |
| The user will expect parity with the desktop | Scope pressure toward a second desktop app | This document's exclusions, and principle 3 |
| Approving on a phone, in a hurry | A wrong approval can do damage | Approve once only; the exact content before the biometric prompt; the execution profile's sandbox stays the boundary (Layer 5) |
| Operating a push gateway | A service, credentials, uptime and privacy obligations | Optional, self-hostable, content-free; Tier 1 remains |
| App Store review of a QUIC P2P app with local network use | Distribution | TestFlight early in phase 2; include the Local Network usage text [to verify] |

## Sources

- Maris repository at `1150323`: [architecture](../architecture.md), [Layer 4 Bridge](../layers/layer-4-bridge.md), [Layer 4 connectivity](../layers/layer-4-connectivity.md), [Layer 5](../layers/layer-5-agent.md), [UX and information architecture](../ux-information-architecture.md), [continuity redesign](continuity-redesign.md), [unattended collaboration (decisions of 2026-11-25)](unattended-collaboration.md), [feature inventory](../feature-inventory.md), `src-tauri/src/runs/notify.rs`, `src-tauri/Cargo.toml`.
- E01 evidence package: `artifacts/experiments/2026-11-25-mobile-support/` (`outcome.md`, and `docs/research/mobile-support.md` inside `raw/worktrees/claude/untracked.tgz`).
- iroh mobile support: [Iroh language support](https://iroh.computer/blog/iroh-language-support), [Iroh 1.0](https://iroh.computer/blog/v1), [What is iroh](https://docs.iroh.computer/what-is-iroh).
- Tauri push plugins (community): [tauri-plugin-mobile-push](https://github.com/yanqianglu/tauri-plugin-mobile-push), [tauri-plugin-remote-push](https://docs.rs/crate/tauri-plugin-remote-push/latest), [tauri-plugin-notifications](https://github.com/Choochmeque/tauri-plugin-notifications).
- iOS notification actions and background limits: [UNNotificationActionOptions.authenticationRequired](https://developer.apple.com/documentation/usernotifications/unnotificationactionoptions), [Apple forums: background task after a notification](https://developer.apple.com/forums/thread/708298), [Apple forums: network calls from notification handling](https://developer.apple.com/forums/thread/704459).
