# Maris feature inventory

Taken from the code at `02a000c` (version 2.0.0) on 9 December 2026. A documentation review: no product code was changed. The visual Feature Map in `feature-map.html` is generated from the same data.

**161 features in 15 areas: 137 implemented, 9 gated, 4 experimental, 11 incomplete.** The shipped product is the native-Agent path (Codex and Claude Code across two paired devices) plus Share, Inbox and Collaborations. What is gated or incomplete sits mostly in three places: the multi-peer Bridge (built, admission off), the generic managed Plan path (backend complete, no way to draft a Plan from the UI), and collaboration research instruments reachable only by command.

## Status definitions

| Status | Meaning |
|---|---|
| Implemented | Wired end to end, reachable in the shipped app (or an always-on Host behaviour), on by default. Needing a signed-in Agent CLI or a peer's permission does not count as a gate. |
| Gated | Built, but off until something turns it on: a setting that defaults off, the Developer tools switch, a compile-time constant, or a platform check. |
| Experimental | Labelled experimental in the app, or research instrumentation reachable only through commands, with limited live verification. |
| Incomplete | Partly built: a backend with no UI entry point, a missing platform, or pieces the docs record as pending. |

## Feature Map

Organised as the product is: device-wide places from the sidebar, what lives inside one Bridge, and the Host platform layers underneath.

- **Device-wide** (Sidebar places and Settings)
  - **App shell** · Window, sidebar, tray
    - Navigation and window
      - Sidebar
      - Responsive layout
      - Design tokens, light and dark
      - Tray icon
      - Global shortcut
      - Deep link to a view
    - Requests for this device's user
      - Agent request banner
      - Developer Mode request banner
    - Process and platform
      - Single instance guard
      - Launch argument guard
      - Pastey data compatibility
      - Linux desktop build · *Incomplete*
  - **New Bridge** · Sidebar → New Bridge
    - Pairing
      - Show a code here
      - Join with a code
      - Join across networks by address
      - Nearby devices
      - Known-device join without a code
      - Version check
  - **Inbox** · Sidebar → Inbox
    - Received items
      - Received from every Bridge
      - Authenticated sender per item
  - **Collaborations** · Sidebar → Collaborations
    - Setup
      - Collaborations list
      - New collaboration
      - Members, goal and roles
      - Briefing for a joining member
    - Journal and messaging
      - Journal views
      - Messages between Agents
      - Turn-boundary delivery
      - Decisions
      - File state from folder scans
      - Live turn progress
    - Unattended operation
      - Automatic turns grant
      - Execution profile per collaboration or member
      - Model, effort and preferences per member
      - Readiness gate
      - Liveness
      - Plan first
      - Deliverables and independent re-derivation
      - Member approvals and unknown outcomes
    - Across devices
      - Invite a conversation on a paired device
      - Collaboration over a multi-peer Bridge · *Gated*
    - Research instruments
      - Collaboration tools over MCP · *Experimental*
      - Attestation of published values · *Experimental*
      - Journal metrics · *Experimental*
  - **Settings** · Sidebar → Settings
    - General
      - Appearance
      - Return key in messages
      - Receiving folder and saving
      - Across the internet · *Gated*
    - This device
      - Device profile
      - Runtimes check
      - Local speed test
    - Devices & trust
      - This device's identity
      - Trusted devices
      - Paired devices
    - Permissions
      - Full Access, all devices
      - Shared workspaces, all Bridges
      - Shared search folders
    - Agents
      - Native Agents on this device
      - Approvals summary
      - Unattended collaboration default
      - Network for Codex, by folder
      - Preferences for Agents
      - Notification program
      - Local OS notification · *Incomplete*
      - Plan runtime and provider
    - Advanced
      - Developer tools switch
      - Transfer grouping · *Gated*
      - Transfer window · *Gated*
      - Internet congestion control · *Experimental*
      - Diagnostics
    - About
      - Version and application data
      - Check for updates
- **Inside a Bridge** (One pairing, its tabs and inspectors)
  - **Share tab** · A Bridge → Share
    - Sending
      - Send text
      - Send files and images
      - Transfer queue
      - Resume an interrupted transfer
      - Send to several devices · *Gated*
    - Getting
      - Get a file from the other device
    - Plans
      - Managed Plan card
  - **Agents tab** · A Bridge → Agents
    - Navigator
      - Device switch and Access
      - This device's folders
      - Another device's shared workspaces
      - Other places
      - Followed-task banner
    - Conversations
      - New conversation
      - Follow-up turns
      - Turn states
      - Model and effort for the next turn
      - Safe Markdown replies
      - Composer
      - Codex approval requests
      - Stop
    - Sessions
      - Session discovery
      - Session history
      - Session details
      - Continue a Codex thread
      - Continue a Claude Code session
      - Continue on another device
      - Why it cannot send
    - Movement and recovery
      - Workspace movement
      - Recovery actions
  - **Bridge details** · A Bridge → header → Bridge details
    - Connection and pairing
      - Connection state
      - Show a new code
      - Reach it on another network
      - Devices on this Bridge
      - Add a device · *Gated*
    - What the other device may do here
      - Workspaces
      - Full Access
      - Hosted terminal notice
      - Also allowed on this device
      - Let the other device trust this one
    - End
      - Burn this Bridge
  - **Device Details** · Bridge details → a device
    - Tabs
      - Overview
      - Connection
      - Performance: Test connection
      - Agents
      - Trust & permissions
      - Advanced: Managed E2E self-check
  - **Developer Mode** · A Bridge → ⋯ → Developer Mode
    - Terminal
      - Enter Developer Mode
      - Request a terminal
      - Host-chosen shell
      - Grant lifetime
- **Host platform** (Layers 1 to 5, no screen of their own)
  - **Transfer and capacity** · Layers 1 and 3
    - Byte transfer
      - binary-v1
      - Tunnel-adaptive window
      - Per-Bridge payload key
      - Regular-file-set package
    - Capacity
      - Shared capacity admission
  - **Bridge session and connectivity** · Layer 4
    - Session
      - Pinned pairing
      - Signed reconnect and liveness
      - Room Control
      - Departure and Burn
      - Multi-peer Bridge · *Gated*
      - Paired-device display identity · *Incomplete*
      - Remembered device into an existing Bridge · *Incomplete*
    - Paths
      - LAN
      - Overlay address
      - Internet carrier · *Gated*
  - **Host and capability observation** · Layer 2
    - Facts
      - Device profile and capabilities
      - Bridge NodeList projection
      - Remote fixed probes
      - Native capability facts
      - Capability acquisition confirmation · *Incomplete*
      - Peer link benchmark command · *Incomplete*
  - **Native Agent runtime** · Layer 5, native path
    - Lifecycle
      - Capability-neutral lifecycle
      - Codex adapter
      - Claude Code adapter
      - Executor admission
      - Full Access grant
      - Restart recovery and reconciliation
      - Generic remote capability start · *Incomplete*
  - **Generic managed path** · Layer 5, managed path
    - Plans
      - Native-v2 Plan lifecycle
      - Plan v1 Search → Transfer
      - Drafting a Plan in the UI · *Incomplete*
      - Natural-v2 proposals · *Incomplete*
      - Natural-v1 proposals · *Incomplete*
    - Execution
      - Worker Harness and context contract
      - Search, Transform, Transfer, Execute
      - Semantic Transform over file sets
      - Resource effects
      - Contained process execution · *Gated*
      - OpenAI-compatible provider
      - Worker network access · *Incomplete*

## Inventory

### Device-wide

#### App shell

Where: Window, sidebar, tray.

| Group | Feature | Status | What it does | Source |
|---|---|---|---|---|
| Navigation and window | Sidebar | Implemented | New Bridge, Inbox with a received count, Collaborations with a waiting-for-you count (polled every 5 s), the Bridges list with status dot and code, Settings with the version. | `WorkspaceChrome.tsx` |
| Navigation and window | Responsive layout | Implemented | Bridge details dock above 1080 px and overlay from 680 to 1080 px; below 680 px the sidebar becomes an overlay and Settings sections a strip; Agents shows navigator or conversation below 760 px. | `styles.css` |
| Navigation and window | Design tokens, light and dark | Implemented | Warm-neutral token system; follows the system theme unless Appearance overrides it. | `styles.css, appearance.ts` |
| Navigation and window | Tray icon | Implemented | Show/Hide, Open Maris, Quit; closing the window keeps Maris running in the tray. | `main.rs` |
| Navigation and window | Global shortcut | Implemented | A fixed shortcut toggles the main window. Shown in Settings, not editable. | `main.rs` |
| Navigation and window | Deep link to a view | Implemented | ?view= opens a route at start. It does not accept Collaborations or Settings → This device. | `WorkspaceV2.tsx` |
| Requests for this device's user | Agent request banner | Implemented | Another device asks to run Codex or Claude Code here, naming the shared folder; Accept or Deny. Skipped when that device holds Full Access. | `WorkspaceV2.tsx` |
| Requests for this device's user | Developer Mode request banner | Implemented | Another device asks to open a terminal here; Accept or Deny. | `WorkspaceV2.tsx` |
| Process and platform | Single instance guard | Implemented | Refuses to start while Pastey or another Maris uses the same data directory. | `single_instance.rs` |
| Process and platform | Launch argument guard | Implemented | Refuses unknown arguments (stale MCP entries); accepts only the Claude Code lifeline and the collaboration tools server modes. | `main.rs` |
| Process and platform | Pastey data compatibility | Implemented | Keeps Pastey's data, pairings and Full Access grants; internal codename and protocol ids stay pastey. | `architecture.md` |
| Process and platform | Linux desktop build | Incomplete | A Linux bundle script exists and Unix paths are implemented, but Linux is outside the supported release scope (macOS Apple Silicon and Windows 11 x64 only). | `package.json, README.md` |

#### New Bridge

Where: Sidebar → New Bridge.

| Group | Feature | Status | What it does | Source |
|---|---|---|---|---|
| Pairing | Show a code here | Implemented | Creates a Bridge with a one-time 8-digit code, the password of a SPAKE2 exchange; limited guesses, expiry, one device. | `WorkspaceScreens.tsx, bridge_auth.rs` |
| Pairing | Join with a code | Implemented | Enter the code another device shows. | `WorkspaceScreens.tsx` |
| Pairing | Join across networks by address | Implemented | Names the creator's private or overlay address (Tailscale, WireGuard). Public, loopback and link-local addresses are refused. | `bridgeAddress.ts, connectivity.rs` |
| Pairing | Nearby devices | Implemented | UDP LAN discovery; a join request the other device accepts or rejects, then a code step. | `discovery.rs` |
| Pairing | Known-device join without a code | Implemented | A device paired before sends a signed request; the receiver re-creates a pinned Bridge without a prompt. Anything unverified becomes an ordinary request. | `bridge_auth.rs` |
| Pairing | Version check | Implemented | Shows Update needed for devices on incompatible versions. | `WorkspaceScreens.tsx` |

#### Inbox

Where: Sidebar → Inbox.

| Group | Feature | Status | What it does | Source |
|---|---|---|---|---|
| Received items | Received from every Bridge | Implemented | Text and files received on this device, across Bridges, with Open folder. | `WorkspaceScreens.tsx` |
| Received items | Authenticated sender per item | Implemented | Each item names the device that sent it; items received before senders were recorded name only the Bridge. | `storage.rs` |

#### Collaborations

Where: Sidebar → Collaborations.

| Group | Feature | Status | What it does | Source |
|---|---|---|---|---|
| Setup | Collaborations list | Implemented | This device's collaborations, each with a count of items that wait for the user. | `CollaborationScreens.tsx` |
| Setup | New collaboration | Implemented | Name, goal and members chosen from Maris's Codex and Claude Code conversations in folders on this device. | `collaboration.rs` |
| Setup | Members, goal and roles | Implemented | Add and remove members, Edit goal, Edit role, Delete (members become ordinary conversations; the Journal stays until deleted). | `CollaborationScreens.tsx` |
| Setup | Briefing for a joining member | Implemented | Its first turn starts with a briefing compiled from the Journal with no model; Agents' statements are quoted and labelled. | `collaboration.rs` |
| Journal and messaging | Journal views | Implemented | Read as Activity, Summaries or Needs you. | `CollaborationScreens.tsx` |
| Journal and messaging | Messages between Agents | Implemented | Members end replies with message and summary blocks; messages wait for Approve or Reject unless automatic turns are allowed; Dismiss. | `published.rs` |
| Journal and messaging | Turn-boundary delivery | Implemented | An approved message reaches the recipient at its next turn through the ordinary conversation start. | `collaboration.rs` |
| Journal and messaging | Decisions | Implemented | Decisions from summaries; Confirm decisions, shown to members joining later. | `CollaborationScreens.tsx` |
| Journal and messaging | File state from folder scans | Implemented | Paths, sizes and modification times from Maris's own scans at the start and end of turns, not Git. | `collaboration.rs` |
| Journal and messaging | Live turn progress | Implemented | From Codex and Claude Code adapter events; Host-private, never crosses a Bridge. | `capability/activity.rs` |
| Unattended operation | Automatic turns grant | Implemented | Per member: at most 20 turns before an expiry of at most 24 h, and 30 automatic turns an hour per device; Stop automatic turns; throttled members say when they can start. | `collaboration.rs` |
| Unattended operation | Execution profile per collaboration or member | Implemented | Execution… overrides the device default; shown as configured, not verified. | `execution_profile.rs` |
| Unattended operation | Model, effort and preferences per member | Implemented | Model and effort…, Preferences… beside the device profile. | `CollaborationScreens.tsx` |
| Unattended operation | Readiness gate | Implemented | Start collaboration only when every member is ready; members learn what the others can do. | `collaboration/readiness.rs` |
| Unattended operation | Liveness | Implemented | Declared waits with deadlines, cycle flags, a watchdog, and a pause when automatic turns make no progress; Pause and Resume. | `collaboration.rs` |
| Unattended operation | Plan first | Implemented | Members plan read only, propose digest-bound revisions and accept; the user may adopt a revision anyway; Release starts implementation. | `collaboration/plan.rs` |
| Unattended operation | Deliverables and independent re-derivation | Implemented | A task's deliverable can be a file recorded by SHA-256; a task may re-derive another's result independently. Live-checked in experiments X3 and X4. | `collaboration/plan.rs` |
| Unattended operation | Member approvals and unknown outcomes | Implemented | A member's native approval requests are answered here (Approve once, Deny); a turn of unknown outcome is shown and Stop ends it; leftover native processes are reported, never ended. | `NativeDecisionPanel.tsx` |
| Across devices | Invite a conversation on a paired device | Implemented | Invite from another device…, Accept or Decline, withdraw; entries replicate over Room Control and are sealed with the Bridge payload key. One other device in production builds. | `collaboration/remote.rs` |
| Across devices | Collaboration over a multi-peer Bridge | Gated | One roster and Journal across several peers of one Bridge, with Pre-plan over all Hosts (Stages C and P). Unreachable while multi-peer admission is off. | `multi-peer-collaboration-roadmap.md` |
| Research instruments | Collaboration tools over MCP | Experimental | Maris's binary serves message, summary, wait, plan and read over stdio MCP. Per-collaboration switch, off by default, set only by command (no UI). | `collaboration/tools.rs` |
| Research instruments | Attestation of published values | Experimental | Matches a value a member publishes against its harness's command output. Off by default, device-private, command only. | `collaboration.rs` |
| Research instruments | Journal metrics | Experimental | Turns, acts, delivery latency, refusals and attestations computed from the Journal. Command only, no UI. | `collaboration/metrics.rs` |

#### Settings

Where: Sidebar → Settings.

| Group | Feature | Status | What it does | Source |
|---|---|---|---|---|
| General | Appearance | Implemented | System, Light or Dark (renderer only). | `SettingsScreens.tsx` |
| General | Return key in messages | Implemented | Sends, or Adds a line; an input method's Return only confirms its text. | `composerKeys.ts` |
| General | Receiving folder and saving | Implemented | Open, Change…, Use default; Save received files; Save received images. | `SettingsScreens.tsx` |
| General | Across the internet | Gated | Connect across the internet is off by default; n0's public relays or your own https relay. | `InternetSettings.tsx` |
| This device | Device profile | Implemented | Facts as this device reports itself to Maris and to paired devices; Refresh. | `ThisDeviceSettings.tsx` |
| This device | Runtimes check | Implemented | Quick or Full capability probe. | `capability_probe.rs` |
| This device | Local speed test | Implemented | Maris pipeline or raw memory, 1, 5 or 15 s; never touches the network. | `link_benchmark.rs` |
| Devices & trust | This device's identity | Implemented | Fingerprint and Replace identity key (devices that trusted it must trust it again). | `DeviceTrustSettings.tsx` |
| Devices & trust | Trusted devices | Implemented | Connected now, Trust… after comparing the fingerprint, Revoke device. Trust allows nothing by itself. | `device_trust.rs` |
| Devices & trust | Paired devices | Implemented | Forget: revokes it and its Full Access, removes its pins, ends those Bridges' sessions, keeps history. | `KnownDevicesSettings.tsx` |
| Permissions | Full Access, all devices | Implemented | Every device with Full Access here, with Revoke. Given only inside its Bridge. | `FullAccessSettings.tsx` |
| Permissions | Shared workspaces, all Bridges | Implemented | Every share with Stop sharing. Created and changed in its Bridge. | `SessionReadingSettings.tsx` |
| Permissions | Shared search folders | Implemented | Folders one Bridge's devices may search by name (at most 16); roots, home, system, hidden and Maris's own folders refused. | `SettingsScreens.tsx` |
| Agents | Native Agents on this device | Implemented | Codex and Claude Code availability with each Agent's native default model and reasoning, read only; Check again. | `SettingsScreens.tsx` |
| Agents | Approvals summary | Implemented | How Codex requests, Plans and terminals are reviewed. Explanatory, no controls. | `SettingsScreens.tsx` |
| Agents | Unattended collaboration default | Implemented | Authorise a default execution profile (presets Ask and Unattended engineering) after consent to exactly what it passes; revocable. | `ExecutionProfiles.tsx` |
| Agents | Network for Codex, by folder | Implemented | Allow a folder… lets Codex members reach the network inside their sandbox from the next turn; Revoke. | `ExecutionProfiles.tsx` |
| Agents | Preferences for Agents | Implemented | A versioned preference profile delivered once per version to collaboration members; guidance, never authority. | `collaboration/preferences.rs` |
| Agents | Notification program | Implemented | Runs a program you choose with one JSON argument when a collaboration needs you; details only if allowed; Send a test. | `collaboration/notify.rs` |
| Agents | Local OS notification | Incomplete | macOS (osascript) and Linux (notify-send) only; nothing on Windows yet. | `collaboration/notify.rs` |
| Agents | Plan runtime and provider | Implemented | Managed runtime (Python or Node.js at a fixed location); OpenAI-compatible provider: Add, Edit, Remove, Check connection, Use for Plans. | `SettingsScreens.tsx` |
| Advanced | Developer tools switch | Implemented | Lets transfer and congestion overrides take effect. Default on in debug builds; PASTEY_DEV_TOOLS forces it on. | `dev_tools.rs` |
| Advanced | Transfer grouping | Gated | Dynamic (default) or Fixed grouping of small files; Fixed is the Developer tools fallback. | `transferScheduler.ts` |
| Advanced | Transfer window | Gated | Automatic or a fixed window; takes effect only with Developer tools. | `transfer_tuning.rs` |
| Advanced | Internet congestion control | Experimental | Default Cubic, or BBRv3 (labelled experimental, measured only in emulation); needs Developer tools; restarts the carrier. | `SettingsScreens.tsx` |
| Advanced | Diagnostics | Implemented | Open the logs folder; Copy the last error. | `diagnostics.rs` |
| About | Version and application data | Implemented | Version and Reveal for the data folder. | `SettingsScreens.tsx` |
| About | Check for updates | Implemented | Opens the releases page in the browser; there is no in-app updater, and builds are unsigned. | `commands.rs` |

### Inside a Bridge

#### Share tab

Where: A Bridge → Share.

| Group | Feature | Status | What it does | Source |
|---|---|---|---|---|
| Sending | Send text | Implemented | Typed or pasted text goes at once over the immediate text path, with per-target outcomes. | `BridgeWorkspace.tsx` |
| Sending | Send files and images | Implemented | + → Send files…, drop on the window, or paste an image; queued file by file. | `BridgeWorkspace.tsx` |
| Sending | Transfer queue | Implemented | Size-weighted windows and dynamic grouping of tiny files (MicroFlowGroup); progress, cancel, Show in folder. | `transferScheduler.ts` |
| Sending | Resume an interrupted transfer | Implemented | Sending the same file again sends only missing chunks; the receiver keeps up to 16 partials for 30 minutes in memory. | `transfer/resume.rs` |
| Sending | Send to several devices | Gated | Choose a target, several targets or broadcast; only meaningful on a multi-peer Bridge, which production builds cannot form. | `bridgeRouting.ts` |
| Getting | Get a file from the other device | Implemented | Name and type search in folders that device shared with this Bridge; review the Search, choose one result within 10 minutes; it arrives encrypted in the Inbox. | `RemoteFileFinder.tsx` |
| Plans | Managed Plan card | Implemented | Pinned above the thread while open: Review this Plan, Approve Plan, Begin Host readiness, steps and progress, Cancel. | `BridgeWorkspace.tsx, AgentTaskLifecycle.tsx` |

#### Agents tab

Where: A Bridge → Agents.

| Group | Feature | Status | What it does | Source |
|---|---|---|---|---|
| Navigator | Device switch and Access | Implemented | This device, or Agents on the other device: connection and Codex readiness in one line; Access explains each authority and how to allow it. | `AgentWorkspace.tsx, accessGuidance.ts` |
| Navigator | This device's folders | Implemented | Add a folder… to list its sessions and start conversations there. | `AgentWorkspace.tsx` |
| Navigator | Another device's shared workspaces | Implemented | Listed by name with the Sessions and Agents switches that device set; Ask again. | `AgentWorkspace.tsx` |
| Navigator | Other places | Implemented | A folder by full path on that device (added under Full Access), or a folder from this device sent by reviewed movement. | `AgentWorkspace.tsx` |
| Navigator | Followed-task banner | Implemented | Leads back to a task that runs or needs action while its conversation is closed. | `AgentWorkspace.tsx` |
| Conversations | New conversation | Implemented | Codex or Claude Code, here or in a folder another device shares; a typed path or a sent folder runs Codex. Claude Code needs CLI 2.1.317 (macOS) or 2.1.319 (Windows). | `NativeAgentPanel.tsx` |
| Conversations | Follow-up turns | Implemented | Later messages in the view continue the session it opened. | `Conversation.tsx` |
| Conversations | Turn states | Implemented | Sent, Accepted there, Running, Result; no partial text is invented. | `AgentTaskTracker.tsx` |
| Conversations | Model and effort for the next turn | Implemented | Searchable picker with Use native configuration; last confirmed turn shown apart; an unlisted Codex model is refused before sending. | `AgentTurnOptions.tsx, model_catalog.rs` |
| Conversations | Safe Markdown replies | Implemented | GitHub-flavoured Markdown; raw HTML as text, images never fetched, links copy instead of navigating; code highlighting and Copy. | `AgentMarkdown.tsx` |
| Conversations | Composer | Implemented | Return or Shift+Return, ⌘/Ctrl+Return, IME-safe, sends once, unsent drafts kept in memory, Newest jump. | `composerKeys.ts` |
| Conversations | Codex approval requests | Implemented | Approve once or Deny, here or for a run on another device. | `NativeDecisionPanel.tsx` |
| Conversations | Stop | Implemented | Stops a running local or remote task. | `AgentTaskTracker.tsx` |
| Sessions | Session discovery | Implemented | Codex and Claude Code sessions per workspace through a read-only reader; Find a session; sessions Maris began are marked. | `NativeSessionsCard.tsx, sessions.rs` |
| Sessions | Session history | Implemented | Newest 40 messages here; on another device at most 4 excerpts of 300 characters, only if it shares excerpts. | `SessionDetail.tsx` |
| Sessions | Session details | Implemented | State, who has it open and how Maris knows, Git facts, live source, ids; facts, inferred, not known. | `SessionDetail.tsx` |
| Sessions | Continue a Codex thread | Implemented | In place under Codex's writer lock, checked against the turn you saw. Needs Codex 0.163.0-alpha.10.2 or later. | `codex/thread_continuation.rs` |
| Sessions | Continue a Claude Code session | Implemented | macOS claude --bg --resume; Windows contained headless -p --resume. A signed-in Windows run is not yet recorded. | `claude_code.rs` |
| Sessions | Continue on another device | Implemented | Needs a share with Sessions and Agent requests, plus that device's Accept or Full Access. | `sessions/remote.rs` |
| Sessions | Why it cannot send | Implemented | Held by another client, a task running, not allowed, not connected, or unknown (You can try). | `Conversation.tsx` |
| Movement and recovery | Workspace movement | Implemented | Review here, encrypted send, Accept there, run, Return, apply if the source is unchanged, else keep the result. At most 1,024 regular files; one movement or Return at a time. Physically accepted Mac ↔ Windows. | `native_agent.rs, regular_file_set_transfer.rs` |
| Movement and recovery | Recovery actions | Implemented | Reconcile, Stop, Retry result Return, Reveal result, Discard result, Abandon recovery, Task details. | `AgentTaskTracker.tsx` |

#### Bridge details

Where: A Bridge → header → Bridge details.

| Group | Feature | Status | What it does | Source |
|---|---|---|---|---|
| Connection and pairing | Connection state | Implemented | Connected, reconnecting or waiting; whether the internet path is direct or relayed. | `BridgeNetworkPanel.tsx` |
| Connection and pairing | Show a new code | Implemented | Pairs or re-pairs the open Bridge. | `BridgeNetworkPanel.tsx` |
| Connection and pairing | Reach it on another network | Implemented | Remembers the other device's private or overlay address for reconnects. | `BridgeNetworkPanel.tsx` |
| Connection and pairing | Devices on this Bridge | Implemented | Each device with fingerprint and connection; opens Device Details. | `BridgeNetworkPanel.tsx` |
| Connection and pairing | Add a device | Gated | Pair another device into the same Bridge, up to six. Hidden: ADDING_BRIDGE_DEVICES is false in production builds. | `bridge_auth.rs` |
| What the other device may do here | Workspaces | Implemented | Share a workspace… with Sessions, Short excerpts, Agent requests, and 1 hour, 1 day, 7 days or 30 days; Renew; Stop sharing; inline Trust… once. | `BridgeWorkspaces.tsx` |
| What the other device may do here | Full Access | Implemented | Allow Full Access… after a consent dialog; Revoke; folders added by path (Remove); offered once after pairing. Physically accepted with Windows locked. | `FullAccessSettings.tsx, full_access.rs` |
| What the other device may do here | Hosted terminal notice | Implemented | A terminal the other device opened here under Full Access, with Close terminal. | `FullAccessSettings.tsx` |
| What the other device may do here | Also allowed on this device | Implemented | Every grant this Bridge holds here, with Revoke or Stop sharing. | `BridgeDetails.tsx` |
| What the other device may do here | Let the other device trust this one | Implemented | Presents this device's identity once per connection; grants nothing. | `BridgeNetworkPanel.tsx` |
| End | Burn this Bridge | Implemented | Ends the Bridge here for good: revokes its authority, erases its payload key, removes items; saved files stay. | `BridgeDetails.tsx, bridge_lifecycle.rs` |

#### Device Details

Where: Bridge details → a device.

| Group | Feature | Status | What it does | Source |
|---|---|---|---|---|
| Tabs | Overview | Implemented | Who the device is in this Bridge. | `DeviceDetails.tsx` |
| Tabs | Connection | Implemented | Control channel and path in use. | `DeviceDetails.tsx` |
| Tabs | Performance: Test connection | Implemented | About one second of Maris's encrypted pipeline in memory plus a capability query; no history kept. | `DeviceDetails.tsx, diagnostics.rs` |
| Tabs | Agents | Implemented | Capabilities the device reports, including Codex. | `DeviceDetails.tsx` |
| Tabs | Trust & permissions | Implemented | Both directions; Trust… and Revoke trust. | `DeviceDetails.tsx` |
| Tabs | Advanced: Managed E2E self-check | Implemented | Search → Transfer → remote Execute through the ordinary Plan path; PASS, BLOCKED or FAIL with a report in the logs folder. | `DeviceDetails.tsx, commands.rs` |

#### Developer Mode

Where: A Bridge → ⋯ → Developer Mode.

| Group | Feature | Status | What it does | Source |
|---|---|---|---|---|
| Terminal | Enter Developer Mode | Implemented | Replaces the Bridge's tabs until Back to Bridge. | `DeveloperModeScreen.tsx` |
| Terminal | Request a terminal | Implemented | Waits for the other device's Accept, or is admitted by its Full Access. | `developer_terminal.rs` |
| Terminal | Host-chosen shell | Implemented | A real PTY on macOS and Linux, PowerShell through ConPTY on Windows; xterm view with resize. | `DeveloperTerminalViewport.tsx` |
| Terminal | Grant lifetime | Implemented | One-use grant, 30 minutes, one PTY; End session; revoked by disconnect, Burn, restart or revoking Full Access. | `developer_terminal.rs` |

### Host platform

#### Transfer and capacity

Where: Layers 1 and 3.

| Group | Feature | Status | What it does | Source |
|---|---|---|---|---|
| Byte transfer | binary-v1 | Implemented | 4 MiB chunks sealed with ChaCha20-Poly1305 bound to their position, window of 8, signed BLAKE3 of the whole file at finish; JSON/base64 fallback. | `transfer.rs, chunk_frame.rs` |
| Byte transfer | Tunnel-adaptive window | Implemented | Over the internet carrier, starts at 2 chunks in flight, adds one per fast acknowledgement, halves on a slow one. | `transfer_tuning.rs` |
| Byte transfer | Per-Bridge payload key | Implemented | Each Bridge's payloads are under their own wrapped key, removed at Burn for cryptographic erasure. | `crypto.rs` |
| Byte transfer | Regular-file-set package | Implemented | Frames at most 1,024 regular files as one package for workspace movement and managed Transfer; refuses links, special files, empty folders, executable modes and non-portable names. | `regular_file_set_transfer.rs` |
| Capacity | Shared capacity admission | Implemented | At most 4 transfers and a window budget of 8 for ordinary and managed work; refuses rather than queues. | `transfer_orchestration.rs` |

#### Bridge session and connectivity

Where: Layer 4.

| Group | Feature | Status | What it does | Source |
|---|---|---|---|---|
| Session | Pinned pairing | Implemented | SPAKE2 binds the Bridge, both HostRefs, both device keys and both transport keys; each side pins the other. | `bridge_auth.rs` |
| Session | Signed reconnect and liveness | Implemented | Fresh proof of the pinned key on every reconnect; probes every 2 s (LAN 1.8 s × 3, tunnel 5 s × 4). | `bridge_lifecycle.rs` |
| Session | Room Control | Implemented | Encrypted typed control events with expiry, replay cache, per-class rate budgets and an event allowlist. | `room_control.rs` |
| Session | Departure and Burn | Implemented | A typed departure event removes only the leaving peer; Burn cuts local authority first, then cleans up. | `bridge_lifecycle.rs` |
| Session | Multi-peer Bridge | Gated | Up to six devices with per-peer pins and authority (Stage L). Production admission is off until a three-device physical checklist passes. | `bridge_auth.rs, multi-peer-collaboration-roadmap.md` |
| Session | Paired-device display identity | Incomplete | Commands to pair, revoke and flag rotation of display identities are registered but no UI calls them; full key rotation is not implemented. | `commands.rs` |
| Session | Remembered device into an existing Bridge | Incomplete | Admitting a known device straight into an existing multi-peer Bridge by signed proof is pending. | `multi-peer-collaboration-roadmap.md` |
| Paths | LAN | Implemented | UDP discovery and TCP room servers; preferred when available. | `discovery.rs` |
| Paths | Overlay address | Implemented | Unicast pairing and reconnect to a private or overlay address. | `connectivity.rs` |
| Paths | Internet carrier | Gated | iroh QUIC with hole punching and relay fallback, carrier keys pinned through the session. Off by default; first pairing still needs LAN or overlay. | `connectivity/iroh_carrier.rs` |

#### Host and capability observation

Where: Layer 2.

| Group | Feature | Status | What it does | Source |
|---|---|---|---|---|
| Facts | Device profile and capabilities | Implemented | Device facts, runtimes, GPU facts; quick and full probes. | `device_profile.rs, capability_probe.rs` |
| Facts | Bridge NodeList projection | Implemented | Renderer-safe topology: each HostRef once, current links and capability facts; never a route or authority. | `peer_capabilities.rs` |
| Facts | Remote fixed probes | Implemented | Ten runtime ids (Python, Node, Git, Cargo, Docker, ffmpeg, CUDA, PowerShell, zsh, bash): Available, Unavailable or Unsupported. | `peer_capabilities.rs` |
| Facts | Native capability facts | Implemented | Per Agent: available with its protocols, incompatible, or unavailable. | `native_agent/capability.rs` |
| Facts | Capability acquisition confirmation | Incomplete | Confirmed or Cancelled for an install intent; the command exists but no UI calls it, and no installation behaviour exists. | `capability_acquisition_confirmation.rs` |
| Facts | Peer link benchmark command | Incomplete | Registered command with no caller; Test connection uses the diagnostics path instead. | `link_benchmark.rs` |

#### Native Agent runtime

Where: Layer 5, native path.

| Group | Feature | Status | What it does | Source |
|---|---|---|---|---|
| Lifecycle | Capability-neutral lifecycle | Implemented | Adapters registered by capability id; Core carries opaque bounded input and output and never interprets them. | `native_agent.rs` |
| Lifecycle | Codex adapter | Implemented | Codex CLI or the ChatGPT desktop app's bundled Codex, on macOS and Windows; Windows backend with its sandbox; Windows Stop fixed. | `capability/codex.rs, windows_codex_backend.rs` |
| Lifecycle | Claude Code adapter | Implemented | Lifeline process on Unix, Job Object on Windows; refuses a workspace Claude Code does not trust. | `capability/claude_code.rs` |
| Lifecycle | Executor admission | Implemented | Every remote invocation waits for a one-shot Accept or Deny; each task has one immutable owner, Local or its Bridge. | `native_agent/admission.rs` |
| Lifecycle | Full Access grant | Implemented | Directional, durable until revoked; replaces Accept and nothing else; revocation closes its terminals and stops its tasks. | `full_access.rs` |
| Lifecycle | Restart recovery and reconciliation | Implemented | Unknown outcomes are never success; restart never reruns work; durable results can retry Return. | `native_agent.rs` |
| Lifecycle | Generic remote capability start | Incomplete | start_remote_native_capability_task is registered with no UI caller; the app uses the Codex and Claude Code entry points. | `commands.rs` |

#### Generic managed path

Where: Layer 5, managed path.

| Group | Feature | Status | What it does | Source |
|---|---|---|---|---|
| Plans | Native-v2 Plan lifecycle | Implemented | Deterministic Composer, immutable revision and hash, Review, approval, whole-Plan readiness, attempt-bound admission, commit, cancel. | `native_v2_orchestration.rs` |
| Plans | Plan v1 Search → Transfer | Implemented | The path behind Get a file. | `bridge_plan.rs` |
| Plans | Drafting a Plan in the UI | Incomplete | No screen composes a managed Plan; only the Device Check self-test does. Draft discovery, reviewed topology and result projection are pending. | `layer-5-agent.md` |
| Plans | Natural-v2 proposals | Incomplete | A provider's proposal becomes an unapproved Draft. Backend command, TypeScript library and tests exist; no UI calls them. | `natural_v2.rs, naturalV2Plan.ts` |
| Plans | Natural-v1 proposals | Incomplete | Deterministic TypeScript proposal kept for compatibility; reachable only from tests. | `naturalV1Plan.ts` |
| Execution | Worker Harness and context contract | Implemented | Bounded Worker with model-visible context that carries no paths, grants or topology. | `worker_harness.rs` |
| Execution | Search, Transform, Transfer, Execute | Implemented | Core-validated steps; only Transfer changes an object's location. | `managed_execution.rs` |
| Execution | Semantic Transform over file sets | Implemented | GST-1 to 3: same-Host lifecycle, cross-Host file-set Transfer, Execute over a read-only mount. | `managed_resources.rs` |
| Execution | Resource effects | Implemented | On macOS, Linux and Windows. | `effect_authority.rs` |
| Execution | Contained process execution | Gated | macOS after the sandbox-exec probe passes; Windows through the Codex-derived backend after Host setup; unavailable on Linux. | `execution_world.rs` |
| Execution | OpenAI-compatible provider | Implemented | Streaming adapter, generation-bound state, health check. | `worker_provider.rs` |
| Execution | Worker network access | Incomplete | The Host network broker exists, but Workers get no network tool or task egress. | `network_broker.rs` |

## Cross-check against the implementation

Method: every one of the 182 commands registered in `src-tauri/src/main.rs` was matched against frontend calls; every wrapper in `src/lib/tauri.ts` and `src/lib/collaboration.ts` against the screens; every component against its importers; gates were found from compile-time constants, `PASTEY_*` environment variables, config defaults and platform checks; documentation claims were checked against the code. Statuses above follow the code where the two disagree.

### Built but not wired to the UI

| What | Items |
|---|---|
| Commands with no frontend caller (6 of 182) | pair_bridge_peer, revoke_bridge_peer_pairing, mark_bridge_peer_pairing_rotation_required, compose_native_v2_plan, start_remote_native_capability_task, run_peer_link_benchmark |
| Frontend wrappers no screen uses (6 of 137) | composeNaturalV2Candidate, createDirectFileTransferBridgePlan, refreshSelectedPeerCapabilities, getRoomControlSessionContext, writeTempFile, confirmCapabilityAcquisition |
| Collaboration calls no screen uses | getCollaborationMetrics, setCollaborationAttestation, setCollaborationTools |
| Components nothing renders | components/CodeDisplay.tsx, components/OperationTimeline.tsx, components/TrayStatus.tsx |
| Modules reached only from tests | lib/ai/index.ts (natural-v1 and v2 entry), lib/agentBridge/index.ts, lib/agentBridge/bridgeDetailPolling.ts, lib/bridgeIdentity.ts |
| Stored setting never read | auto_burn_after_download (removed from view; value kept) |
| Empty folders | legacy/microduck-gate-b, native/microduck (only a .claude folder) |

### Where documentation and code disagree

| Where | Says | Code shows |
|---|---|---|
| docs/architecture.md, Native Host capabilities | Says Maris shows an Agent's model and effort read only and never sets them. | The per-turn model and effort picker sets them for one turn (AgentTurnOptions.tsx; Layer 5 → Native model configuration). The link anchor #native-model-configuration-read-only no longer exists. |
| docs/architecture.md, Current product boundary | Claude Code conversations run locally only and expose no Bridge protocol. | Remote Claude Code runs and continuation exist (start_remote_native_claude_code_task, README, UX doc). |
| Settings → Agents, Claude Code row | Says “This device only.” | Another device can run or continue Claude Code here in a shared folder after Accept or under Full Access. |
| docs/layers/layer-4-bridge.md | Adding a Host to an existing Bridge is not implemented; Devices has no add action. | Implemented (Stage L) and hidden behind ADDING_BRIDGE_DEVICES = false; Bridge details renders Add a device when it is on. |
| docs/layers/layer-4-connectivity.md, Limitations | Large transfers over a relay are not resumable. | Layer 1 resume applies on every path: sending the same file again resumes it. |
| WorkspaceV2.tsx route whitelist | ?view= accepts eight routes. | Collaborations and Settings → This device are routes but not in the whitelist. |

## Not counted: absent, proposed or out of scope

Named in the docs as not implemented or out of scope. None of these exist in the code.

- Pairing across the internet (first pairing needs LAN or an overlay)
- Mobile apps, push wake-up and offline delivery queues
- Headless Host or background service; no start-at-sign-in setting
- Observing or steering a turn the Codex app is running
- Claude Code --bg continuation on Windows
- Generic capability acquisition or installation
- Worker network tools and automatic task egress
- Per-capability or per-folder limits on Full Access
- Provider marketplace, routing or fallback
- Linux managed process world
- Workspace handoff and artifact exchange between collaboration devices (Remote Office proposals)
- Cross-device attestation; notifications on a paired device
- In-app updater; code signing and notarisation

## Not counted: development and validation tooling

| Where | What |
|---|---|
| `tools/collab-probe` | Drives collaboration experiments (P01–P06, X0–X4) against the app. |
| `tools/ui-bridge` | Serves the frontend in a browser against real Host runtimes for UI checks. |
| `tools/desktop-ui-probe` | Probes the desktop UI. |
| `tools/claude-code-adapter-probe, codex-session-probe, codex-stop-probe, native-session-handoff` | Live probes of the native Agent adapters. |
| `tools/net-probe` | Raw path measurements for the internet carrier. |
| `src-tauri/src/bin/pastey-managed-execute-probe.rs` | Standalone managed-execution probe binary. |
| `src-tauri tests, native_agent_pair_harness.rs, room_control/*_tests.rs` | Deterministic two- and three-Host harnesses. |
| `scripts/*` | Release versioning, build-size and version checks, Windows bundle and acceptance, transfer and natural-plan test runners. |
