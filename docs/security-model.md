# Security model

This page summarises how Maris decides who may do what, for readers deciding whether to trust it. The authoritative facts (protocols, bounds, tables, source files) are in [reference](reference.md) and the [architecture invariants](architecture.md#architecture-invariants); where this page and those differ, those win. Statuses follow the README: **Released** is in Pastey 2.0.0, **On main** arrives with Maris 2.1.

Maris lets one device start work on another and lets one agent read another's sessions. Both are powerful, so the model rests on one principle: **the device that holds the work and the user of that device decide**, and nothing else (network position, a name, an earlier permission) stands in for that decision.

## Identity (Released)

- Devices pair once with a one-time code. The code is the password of a SPAKE2 exchange, so it cannot be recovered by listening or guessed offline. A code answers at most 20 guesses, expires after 15 minutes, and admits one device.
- Each device pins the other's Ed25519 identity key. Every reconnect proves that key over fresh nonces.
- Addresses, device names and codes never count as identity. Pairing a different key into a Bridge first removes everything the old device was granted.
- Across the internet, the carrier key is separate from the device identity key and is pinned only through an authenticated Bridge session.

## Authority

| Who can | Given by | Ends with | Status |
|---|---|---|---|
| See sessions in a shared folder | The sharing device: Sessions switch on a share | Stop sharing, expiry, revoke, Burn | Released |
| Ask to run an agent in a shared folder | The sharing device: Agent requests switch | Same | Released |
| Run that request | **Accept** on the executing device, each time | One run | Released |
| Run without Accept | **Full Access**, given on the controlled device after a consent dialog, to one paired device, in one direction | Revoke, Forget, re-pairing, Burn | Released |
| Let its agents read sessions (Sources) | The sharing device: **Agents may read sessions** switch. Full Access does not include it | Switch off, stop sharing, expiry, revoke, Burn; Detach on the reading side | On main |
| Use the phone as a Companion | A grant made on the Host, after fingerprint comparison and consent | Revoke, Forget, optional lapse | Enabled on main |

Further rules:

- **Communication is not authority.** Bridge membership, an authenticated session, and a capability being available never let a peer run anything.
- **One owner per task.** Every agent task belongs to this device's user or to exactly one Bridge. Remote cancellation is bound to that owner.
- **Full Access replaces Accept and nothing else.** It never answers an agent's own approvals or questions, never includes reading sessions, and anything it starts has the rights of the Maris process, never more. Revoking it closes the terminals it opened and asks the tasks it admitted to stop.
- **Maris never answers a native agent's approvals.** The agent's sandbox, network rules and approval flow stay the boundary. A run setting this device's user authorises (On main) is passed to the agent's own permissions, and never includes Claude Code's `bypassPermissions` or Codex's full access; requests from other devices never use it.
- **Accept checks again when the run starts:** the requesting session, the Bridge, the share and the agent must still be as they were.

## Sources (On main)

- A Source is granted per conversation, at most 8 sessions, chosen by the user. Nothing attaches a session by itself.
- The agent reads through five read-only tools. Each call carries a token minted for that turn and revoked when its task ends, and each call checks the grant again, so Detach takes effect at the next call.
- Answers are bounded and come from the session's own record. Another device answers only from the shared folder, replaces its path, and refuses once its permission ends. When a run on another device reads a Source on this one, the grant stays here, and this device answers only for its own in-flight task there.
- Maris writes no summary of a Source and changes nothing in it.

## Movement and results (Released)

- A workspace crosses devices only through a movement the requesting user approves and the executing device admits. Both approvals are required; neither substitutes for the other.
- Movement is encrypted; each chunk is authenticated and the whole file is checked against a digest before it is accepted.
- A returned result is applied only if the source folder is unchanged; otherwise it is kept for review. A movement whose delivery is uncertain keeps the source.

## Recovery

- A dropped connection never re-runs or re-sends agent work. Restart never reruns native work.
- An uncertain outcome is never reported as success. The task says so and offers Reconcile.
- **Burn** revokes everything a Bridge authorised, even when filesystem cleanup cannot be proven.

## Transport

- Control messages between devices are encrypted, and checked for replay and rate before anything acts on them.
- Across the internet, Maris connects directly where it can and otherwise through a relay (n0's public relays by default, or your own). A relay carries encrypted bytes only. A path change or carrier loss is a transport event that never admits, resends or reruns anything.
- Devices pair without a Maris account. Agents use their own providers and sign-ins.

### Companion push

The phone can refresh directly from its Hosts whenever you open the app. If you enable notifications, the default path is Host → publisher's push relay on Google Cloud Run → Apple Push Notification service (APNs) → iPhone. This service is separate from the transport relays above.

- **Registration.** The relay receives the platform, APNs device token and sandbox or production flag. It encrypts these under its own secret and returns a send capability. The Host receives that capability from the phone.
- **Delivery.** The relay opens the capability to recover the token. It sees the encrypted notice, its size, delivery timing and status, and a collapse ID that links repeat sends for the same item. The service can observe request metadata such as source IP addresses.
- **Content and control.** Only the phone and Host have the notification key. The relay cannot decrypt the event type, agent, folder name, Host or item details. It receives no session transcript or workspace files. The phone opens the notice, and any decision still requires an authenticated session with the Host.
- **Logs.** The relay maintains no phone or notice database. Its application logs include platform, environment and delivery outcomes, including errors. They omit tokens, capabilities and notices. Cloud Run can retain request logs separately.

To switch, [deploy your own relay](../tools/push-relay/README.md) over HTTPS. APNs credentials must cover the installed app's bundle ID. With your own Apple team, build and sign the app for that team and configure the matching APNs topic. In **Notifications → Use another relay**, enter the HTTPS base URL and select **Turn on** or **Use this relay**. Unlock any remaining Hosts so they receive the new settings.

## What this model does not cover

- **The agents themselves.** Maris does not inspect what an agent does inside its sandbox. Your trust in a run is your trust in that agent's own permissions and sandbox, configured on the device that runs it.
- **A compromised device.** A device you paired and gave Full Access to can do what Full Access allows until you revoke it.
- **Installer provenance.** Windows installers are unsigned. The current macOS release workflow does not sign or notarize installers. Check the release notes for confirmation of both steps before relying on them.
- **Not yet physically verified:** see [development](development.md#automated-local-and-physical-evidence) for what has and has not been checked on real devices.

## Reporting a vulnerability

See [SECURITY.md](../SECURITY.md).
