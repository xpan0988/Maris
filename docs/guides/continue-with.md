# Continue with… and Sources

**Status: On main.** Everything on this page is built and covered by deterministic tests, but is not in a release yet and has not completed physical acceptance on real devices ([checklist](../development.md#sources-validation-and-physical-acceptance)). It arrives with Maris 2.1.

These are the two ways work continues across agents, sessions, workspaces and devices. Both rest on one rule: **Maris writes no summary or handoff.** The next agent reads the earlier session itself, read-only, as much as it decides it needs. See [Agent Continuity](../concepts/agent-continuity.md) for why.

## Continue with…

Open any Codex or Claude Code session and choose **Continue with…**. Choose:

- **the agent** to continue with: the same one or the other;
- **the place**: a folder on this device, or a folder another device shares with you for agent requests;
- on another device, **the folder**: one that device shares, or **Send this folder** (Codex only), which moves your folder there through workspace movement.

The new conversation starts with the original session attached as a Source. It shows "Continues S1", and the original session shows "Continued with …". If the original session is running a turn that Maris started on this device, you can choose **Stop its running turn first**. Maris cannot stop a turn another program is running, and says so.

On another device, the run waits for that device's Accept, or runs under the Full Access its user gave yours. The Source stays on your device: the other device's agent reads it through yours, and never sees your folder paths. With Send this folder, one Accept there covers both the files and that read access.

## Sources

In a Codex or Claude Code conversation on this device, **Attach a session…** above the message box lets its agent read up to 8 of your earlier Codex or Claude Code sessions. A Codex conversation can read Claude Code sessions, and the reverse.

- The agent gets five read-only tools from Maris: `sources`, `outline`, `read`, `search` and `changes`. It calls them through MCP, or from its shell as `"$MARIS" --maris-read outline S1`. Its activity shows each call.
- Maris adds only a short note naming the attached sessions, when the set changes or the conversation is new. It writes no summary and changes nothing in the sessions.
- Answers come from the session's own record, are bounded in size, and label the other agent's replies as that agent's own account.
- **Detach** (or **Detach all**) ends access at once: the next tool call is refused.
- Sources belong to one conversation. A new conversation in the same folder, another agent or another session inherits nothing.

### A session on another device

You can attach a session from another device only where that device shares its folder with **Agents may read sessions** on (Bridge details → Workspaces on that device). Full Access does not include this permission. That device answers from the shared folder only, without its path, and refuses once the share ends, the switch is off, the device is revoked or the Bridge is burned.

## Limits

- Send this folder is Codex only, because workspace movement is.
- A device on an older version refuses Continue with… with Sources before anything is sent.
- In Codex's sandbox with network off, the shell form cannot reach Maris; the MCP tools still work.
- Maris reads what the session's own record holds. Files changed by shell commands may not appear in `changes`, and the tool says so.
