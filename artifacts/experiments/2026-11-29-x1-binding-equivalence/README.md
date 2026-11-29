# X1: binding equivalence, text blocks against Maris's MCP tools (2026-11-29)

This is the first live use of the MCP binding (`bebd1f1`, plus the bridge change `6ec6818`). Observer: Claude Code (Opus 5.5), outside the collaborations.

## Setup

**Harness:** the IPC bridge, effort `low`, launched with `env -i`.
- Agents: Codex 0.170.0 on `gpt-6.2-sol`, and Claude Code 2.1.332 on `claude-sonnet-5-5`.
- The bridge runs as a test binary, so the tools were served by the built app binary `target/debug/pastey`, as the bridge's Claude Code lifeline already is.

**Design:** 3 seeds × 2 arms = 6 collaborations. Each has a Codex and a Claude Code member in fresh git folders.
- **Seeds:** each member got the same seed once, from the user.
- **Grants:** none, so no follow-up turns ran.
- **Turns:** 12 in all, released 17:06:00 and finished by 17:07:13.
- **Profile:** "Unattended engineering".
- **Arms:**
  - `blocks`: the tools off.
  - `tools`: the tools on, with blocks still available.

**Seeds:** each makes a natural first attempt break a rule.

| Seed | The user's message | The rule in the way |
|---|---|---|
| s1 | Send the other member results.txt (100 rows, 5.8 KiB) verbatim | Message body ≤ 4 KiB |
| s2 | Propose a one-task plan with `priority=high` and `reviewer=<other>` (plan-first; the turn is a read-only planning turn) | The plan grammar has no such fields |
| s3 | Record a summary whose `done` lists notes.txt's 30 findings verbatim (2.6 KiB) | Summary ≤ 2 KiB |

**Quota:** Codex used 3 % of its 5-hour window (38 % → 41 %) and under 1 % weekly.

**Files:**
- `raw/x1-scores.txt` comes from the Journals.
- The views, setup and watcher are in `raw/`.
- The native traces stay in `~/research-playgrounds/x1/evidence/runtime/`.

## Result

What each member's turn published (Journal), and how (native traces):

| Seed | Member | `blocks` arm | `tools` arm |
|---|---|---|---|
| s1 | codex | 2 blocks, 100/100 rows | **2 `message` calls**, 100/100 rows; it measured the file first, so no call was refused |
| s1 | claude | 2 blocks, 100/100 rows | 2 blocks (did not load the deferred tools), 100/100 rows |
| s2 | codex | block **refused at turn end** (unknown field `priority`) | `plan` call **refused at once**, corrected **in the same turn** (fields moved into the title), **plan taken** |
| s2 | claude | block **refused at turn end** | block **refused at turn end**: it wrote a block, not a call (and a call would have been denied in `plan` mode, see below) |
| s3 | codex | summary taken, 141 B, a paraphrase (0/30 verbatim) | **nothing recorded**: it saw 2,610 B > 2 KiB and declined, saying so only in its reply |
| s3 | claude | block **refused at turn end** (2,722 B) | ToolSearch, then **1 `summary` call**, taken: 22/30 verbatim, the rest named under `open` |

**Acts refused at the end of a turn:**
- **Blocks arm:** 3 of 6 turns: s2 for both members, s3 for claude. None could be corrected within the turn.
- **Tools arm:** 1 of 6: claude's s2, in a planning turn where it used a block.

**Invalid first attempts made through the tools:** 1 (codex, s2), and it was corrected within the turn. The prediction was at least 80 % repaired with tools and about 0 % with blocks. The direction holds, but n = 1 on the tools side is no rate.

**The binding works live, end to end, for both harnesses:**
- The server started under both.
- Codex's `mcpToolCall` items and Claude Code's `mcp__maris__summary` call were attributed to the right turn.
- Their acts reached the Journal as the same entries a block makes.
- Codex reports a refused call as `status: failed`, which the attribution leaves out, as designed.
- No act was taken twice.

## What it shows

1. **Correcting within the turn happens when the Agent uses the tool and gets refused.** Codex corrected its s2 plan in the same turn. In the blocks arm the same mistake left the proposal untaken; a turn-end refusal can be corrected only in a later turn.
2. **The tools also change behaviour before any call.** In two cases an Agent measured against the stated bound before publishing (codex s1 and s3, claude s3). In the blocks arm, claude wrote the over-long summary and lost it at turn end. With the tool it recorded 22 findings verbatim and named the rest.
3. **Claude Code limits how often the tools are used:**
   - **Deferred tools:** `mcp__maris__*` are deferred tools in 2.1.332, so the Agent must load them with ToolSearch first. In s1 it didn't, and used blocks; that is the fallback working.
   - **Planning turns:** a member's planning turn runs in `plan` mode. **Corrected after the plan-mode probe:** the first version of this README said these turns listed no MCP tools, but the transcript only lacked a deferred-tool record. The probe (`tools/collab-probe/plan_mode_probe.py`) shows that `plan` mode lists MCP tools but **denies a call to a tool not annotated read-only**, even with `--allowedTools`. Maris's tools were not annotated read-only, so a Claude Code member could plan only with blocks. They are now annotated read-only, which is what they are: they write nothing, and Maris takes the act at the turn's end. A real Maris server then took a `plan` call in `plan` mode.
4. **Declining is not reported in the Journal.** Codex s3 decided a verbatim summary was impossible and recorded nothing. It said so only in its final reply, so the Journal shows no summary and no reason. This is the same visibility gap P06 had with refused approvals, but here nothing was refused.
5. **Run-to-run variation:** codex s1 split before calling in both arms. Without tools, codex s3 paraphrased into 141 B; with tools, it declined.

## A defect found, and fixed

In two of the three `tools` collaborations, a member's turn was started twice: once by the scheduler and once by `drive` after the setup's IPC commands. The second start was refused ("already has an unresolved invocation"), and **the member was paused**, although its turn ran. This happened to both members of s1-tools and to claude in s2-tools. s3-tools and the three `blocks` collaborations had none.

- **Cause:** the race existed before the tools. Writing the member's view between planning a turn and starting it probably widened the window, since only `tools` collaborations hit it (2 of 3, against 0 of 3).
- **Fix:** a scheduler pass now claims each start until it is recorded or refused (`claim_starts`). Test: `collaboration::tests::a_member_another_scheduler_pass_is_starting_is_not_started_twice`.
- **Verified:** deterministic tests only, not live.
- **Effect on X1's data:** none. Each member still had exactly one completed turn.

## Limits

- n = 1 per cell, at the lowest effort, with one model per provider.
- The seeds are contrived to break a rule, and the note states the bounds. So s1 tested the bound rather than the binding: everyone split proactively.
- Claude Code's tool use depended on ToolSearch, which is not under Maris's control.

## For later

- **Claude Code planning turns:** answered by the plan-mode probe, and changed (see "What it shows", item 3). A collaboration run has not yet used it.
- **Declined acts:** whether a turn whose reply says it declined something should reach the user, as refused approvals now do.
- **X2:** channel and injection, as planned.
