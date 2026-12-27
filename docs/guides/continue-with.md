# Continue with… and Sources

**Status: On main.** Everything on this page is built and covered by deterministic tests, but is not in a release yet and has not completed physical acceptance on real devices ([checklist](../development.md#sources-validation-and-physical-acceptance)). It arrives with Maris 2.1.

These are the two ways work continues across agents, sessions, workspaces and devices. Both rest on one rule: **Maris writes no summary or handoff.** The next agent reads the earlier session itself, read-only, as much as it decides it needs. See [Agent Continuity](../concepts/agent-continuity.md) for why.

## GPT ↔ DeepSeek demo

[Watch the live desktop recording](../assets/maris-gpt-deepseek.gif) or inspect the [tide clock files and run evidence](../../artifacts/experiments/relay-live/README.md). The recording uses two original prompts, two handoffs in the same folder and a review code that appears only in the DeepSeek reply before GPT reads it.

### Offline walkthrough

Use a disposable project with a test for two files. The [offline runner](../../scripts/test-dsh-offline.py) sets up this example with scripted model replies and no account quota. A live prompt in the app uses the selected engine's account.

1. Start GPT in the project. Ask it to put `sentinel pending` in both files and plan to replace `pending` with `red`. Leave the changes unfinished.
2. Send a correction to GPT. “Use violet instead. Preserve sentinel. Leave the files for the next turn.”
3. Open that session and choose **Continue with… → DeepSeek** in the same folder. Ask it to read both user turns from S1, finish both files and run the test. Check the two Source reads and the files. Each should contain `sentinel violet`.
4. Ask DeepSeek to rerun the test. Verify that the session ID stays the same. Open the DeepSeek session and choose **Continue with… → GPT** for review. Check the lineage and the distinct native IDs.
5. Detach S1. A new request for that Source must fail. Detach cannot erase a response already read.

## Continue with…

Open a GPT, DeepSeek or Claude session and choose **Continue with…**. Select the agent and place.

- **the agent** to continue with: GPT, DeepSeek or Claude;
- **the place**: a folder on this device, or a folder another device shares with you for agent requests;
- on another device, **the folder**: one that device shares, or **Sent from this device**, which moves your folder there through workspace movement.

The new conversation starts with the original session attached as a Source. It shows "Continues S1", and the original session shows "Continued with …". If the original session is running a turn that Maris started on this device, you can choose **Stop its running turn first**. Maris cannot stop a turn another program is running, and says so.

On another device, the run waits for that device's Accept, or runs under the Full Access its user gave yours. The Source stays on your device: the other device's agent reads it through yours, and never sees your folder paths. With Send this folder, one Accept there covers both the files and that read access.

## Sources

In a conversation on this device, **Attach a session…** lets the agent read up to 8 earlier sessions across all three engines.

- The agent gets five read-only tools from Maris: `sources`, `outline`, `read`, `search` and `changes`. It calls them through MCP, or from its shell as `"$MARIS" --maris-read outline S1`. Its activity shows each call.
- Maris adds only a short note naming the attached sessions, when the set changes or the conversation is new. It writes no summary and changes nothing in the sessions.
- Answers come from the session's own record, are bounded in size, and label the other agent's replies as that agent's own account.
- **Detach** (or **Detach all**) ends access at once: the next tool call is refused.
- Sources belong to one conversation. A new conversation in the same folder, another agent or another session inherits nothing.

### A session on another device

You can attach a session from another device only where that device shares its folder with **Agents may read sessions** on (Bridge details → Workspaces on that device). Full Access does not include this permission. That device answers from the shared folder only, without its path, and refuses once the share ends, the switch is off, the device is revoked or the Bridge is burned.

## Limits

- DSH needs an installed, configured ACP profile on the executing Host. Maris checks the native writer lock and the inspected history before sending. Review pending input or an interactive approval directly in DSH.
- DSH Sources provide user text, replies and tool names. The `changes` tool and per-turn file attribution are unavailable. Check the working tree and tests separately.
- After a lost connection, check the original session. Use **Reconcile** on a remote task. If the outcome remains unknown, explicitly **Stop** before continuing. Maris never resends the original prompt automatically.

- A sent copy runs once with the selected Agent’s native defaults. DeepSeek and Claude movement are desktop previews on main. Claude Code may refuse an untrusted copy with project configuration. DSH cancels requests requiring interactive approval.
- A device on an older version refuses Continue with… with Sources before anything is sent.
- In Codex's sandbox with network off, the shell form cannot reach Maris; the MCP tools still work.
- Maris reads what the session's own record holds. Files changed by shell commands may not appear in `changes`, and the tool says so.
