# Working across devices

Continuity often means continuing on another machine: where the files, hardware or credentials are, or where you are. This guide covers the device side. Desktop previews on main still need physical acceptance.

## Sharing a folder (Released)

A device shares folders per Bridge, from **Bridge details → Workspaces**. For each folder it chooses:

- **Sessions:** the other device may see the Codex and Claude Code sessions in it (status, title, activity, changed file names), never folder paths or whole conversations.
- **Agent requests:** the other device may ask to run an agent there. Each request waits for **Accept** on the sharing device.
- **Agents may read sessions** (On main): the other device's agents may read sessions in it as Sources. Full Access does not include this.

Trusting or pairing a device lets it read nothing and run nothing.

## Accept, and what it checks (Released)

A request from another device appears on the device that would run it, and waits for **Accept** or **Deny**. On main the wait is 15 minutes (2 minutes in Pastey 2.0.0). Accept checks again, at the moment the run starts, that the requesting device's session, the Bridge, the share and the agent are as they were.

## Full Access and unattended use (Released)

**Full Access** lets one paired device start agent runs, continue sessions and open a Developer Terminal on this one without anyone clicking Accept. Give it on the controlled device, in **Bridge details → Full Access**, after a consent dialog.

- It works in one direction only and lasts until **Revoke**, Forget, re-pairing or Burn. Settings → Permissions lists every grant.
- It replaces Accept and nothing else. It never answers the agent's own approvals, never includes reading sessions, and anything it starts has the rights of the Maris process, never more.

For an unattended Windows PC: Maris has no background service and must run in a signed-in, awake Windows session (a locked screen is fine). To start it at sign-in, open `shell:startup` with Win+R and add a shortcut to Maris. Start it as a standard user, and complete first-run Windows Firewall and agent sign-in prompts before leaving. See [reference](../reference.md#unattended-windows-readiness).

## Moving a workspace (Released for Codex)

Desktop main also supports DeepSeek and Claude in Preview. Both devices need a compatible build. Choose the Agent before Review. Each movement starts a fresh run with the receiving device’s native defaults. Claude workspace trust and DSH permission checks still apply.

When the folder is not on the device that should run the work, Maris can move it:

1. You review and approve the movement on your device.
2. The folder is sent encrypted; the receiving device Accepts (or its Full Access admits it); the selected Agent runs on the copy there.
3. The result comes back exactly as produced, and is applied to your folder only if your copy is unchanged. Otherwise it is kept for you to review.

Limits: at most 1,024 regular files; symlinks, special files, empty folders, executable modes, names that collide when case is ignored, and names not portable between macOS and Windows are refused before review. A second movement or Return while one is still sending is refused, not queued.

Sending a folder together with access to a conversation's Sources is On main ([Continue with…](continue-with.md)).

## Across the internet (Released, off by default)

Turn on **Settings → General → Connect across the internet** on both devices. Paired devices on different networks then connect directly through NATs where the networks allow it, otherwise through a relay: n0's public relays (meant for development and hobby use) unless you set your own. First pairing across the internet, with no network in common, is On main ([getting started](getting-started.md#pair-two-devices)).

Throughput across the internet has been low in tests: about 0.4 MB/s over a phone hotspot, about 1 MiB/s through n0's relays. Relay-only connections have not been verified on physical devices.

## When something goes wrong (Released)

- A dropped connection never re-runs or re-sends agent work.
- When an outcome is uncertain, the task says so and offers **Reconcile**, which asks the other device what happened.
- **Stop** ends a run; on Windows it is reported only once the run's processes are gone.
- **Burn** a Bridge to revoke everything it authorised at once.

## Use an iPhone as a Companion

On main, choose **Settings → Devices & trust → Companions → Pair a phone…** on each computer. Scan the code privately, compare fingerprints and grant access on the computer. In **Computers**, unlock each Host to see its work and respond to pending requests. Pairing alone grants no authority.

[Optional push notifications](../security-model.md#companion-push) use the publisher's Cloud Run relay by default. You can switch relays or leave push off and refresh when you open the app. See [iPhone and TestFlight verification](../development.md#companion-verification).

## Not yet available

- **More than two devices in one Bridge:** built, off in the product until its physical acceptance passes.
