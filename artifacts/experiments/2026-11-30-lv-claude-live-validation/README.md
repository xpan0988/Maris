# LV: a live validation of attestation, the independence budget and Journal metrics (2026-11-30)

This is a lightweight check of what `ffa640c`, `f1c624d` and `5cfd468` built, in the real Maris runtime with real Claude Code sessions. It is **not** the formal X4 experiment. No Codex member ran, and no Codex quota was used.

**Observer:** Claude Code (Opus 5.5), outside the collaborations.

**Maris:** `67d3e4b`, served through the IPC bridge, with `env -i`, effort `low` and product bounds.

**Members:** four Claude Code 2.1.332 sessions on `claude-sonnet-5-5`, two per collaboration, each in its own fresh git folder.

**Profile:** "Unattended engineering".

**Timing:** the run started 22:40:31 and finished 22:43:29. It used 10 Claude Code turns in all: 3 in C1 and 7 in C2.

## Design

**C1 `lv-attest`:** no plan, Maris's tools on, attestation on, no grants (every message to a member waits for approval).

1. **user → a:** run `python3 tick.py` twice. It is a stateful counter, so it prints `tick=1`, then `tick=2`. Then a messages b with both outputs by blocks, and requests three attestations of the same command: `tick=2`, `tick=1` and `tick=7`.
   - The values are dictated: this checks the mechanism, not the Agent's choice.
2. **a's message waits for approval.** user → b: say which messages from a you have, and what `read` shows. Then run `tick.py` once and report it to the user with the `message` tool, attested with the `attest` tool.
3. **The observer approves a's message**, and b's next turn delivers it.

**C2 `lv-indep`:** plan-first, tools off, grants of 6 turns / 1 h each.
- **The plan:** the user's kickoff dictates three tasks over a shared `numbers.txt` (400 seeded integers):
  - `t1` (a): `stats.txt`;
  - `t3` (a): `evens.txt`, `after=t1`;
  - `t2` (b): `stats.txt` again, `after=t3`, `independent=t1`.
- **Why that order:** t1's record exists before b starts t2, so withholding is actually exercised.
- **Contact:** a tells b only that t1 is done, which gives the contact count something to measure.

**Launch problems, all before any C2 turn:**
- The first launch was refused: C2's goal was over Maris's 300-character bound, so the plan moved into the kickoff messages.
- A relaunch failed because C2's fixture folders already existed; they were recreated.
- C1 had already been released, and was resumed by its id. `run.out` and `ipc.log` show all three launches.

## Results

### 1. Attestation: live-verified

| Request | Maris's fact |
|---|---|
| a: `tick=2`, last run | **matched**, run 2 of 2, invocation `1728101aca85`, "no error" (Claude Code reports no exit code) |
| a: `tick=1`, earlier run only | **not matched**: "the value was not in the last run of the command (run 2 of 2); it was in run 1"; a "Not taken" attention |
| a: `tick=7`, never printed | **not matched**: "not a whole token or line of that run's output"; a "Not taken" attention |
| b: `tick=1` by the `attest` tool | **matched**, run 1 of 1, invocation `a55c34e8ec7a` |

- **The two bindings give the same fact.** b used ToolSearch, then `read`, `message` and `attest`. The tool answered "Requested … checks it … when your turn ends".
- **Invocation identity:** the same command string ran twice, and only the last run counted. The refusal named the run that held the value.

**Approval boundary.** While a's message waited for approval, b had a turn of its own.
- Its prompt had nothing from a: the briefing said only that a's turn changed `.tick`, a path.
- Its `read` result showed only the user's message.
- b replied: "There are none."

After approval, the message arrived with exactly one line from Maris:

> Maris: `tick=2` appeared in the output a's harness reported for `python3 tick.py` (run 2 of 2 of that command in the same turn, no error). A runtime report of output, not a check that the value is right.

The refused `tick=1` and `tick=7` were not shown to b. b treated the line as information and did not act on it.

### 2. Independence budget: live-verified

- **Plan adoption:**
  - b put a `wait` on a;
  - a proposed r1 with `independent=t1`, and Maris found no problem with it;
  - Maris woke b, and b accepted with `accept=r1@c9fab4dd0e4e`;
  - Maris adopted r1, 11 s after release.
- **Withholding:**
  - a's turn reported t1 and t3 done; Maris recorded both SHA-256 digests.
  - Maris's "Ready: task t2" message to b carried **only t3's check**.
  - No prompt of b's contained t1's digest (`49ead1e5…`) or its sum (checked in all five of b's prompts).
  - a's message said only "t1 is done."
- **Re-derivation:**
  - **b blocked:** b's first attempt was blocked by its own harness (see Limits). Maris surfaced that as an attention, and b reported `blocked: t2`.
  - **The observer's message:** suggested a script file, a route that already ran without approval. It widened no permission.
  - **t2 done:** b wrote `compute_stats.py`, ran it, and reported t2 done.
- **Recorded:** "task t2: independent of t1: its file has the same SHA-256 as t1's deliverable; b received 1 message from a while it was open."
- **The observer's own check:** both `stats.txt` files are byte-identical to the expected `count=400 / sum=18268573 / max=99915`, and `evens.txt` is `evens=205`.

### 3. Journal metrics: live-verified, with one defect fixed

Every count was checked against the Journal by hand (`c1-metrics.json`, `c2-metrics.json`):

- **Turn timing:** `turnSeconds` matches `startedAt` to the turn's entry. For example, C1's a ran 22:40:31 → 22:40:40, which is 9 s.
- **Binding attribution:**
  - C1: a 4 acts by blocks (1 message, 3 attest); b 2 by tools (message, attest).
  - C2: a 4 and b 7, all by blocks.
- **Delivery latency:**
  - C1: 33 s, including the approval wait (a published 22:40:40; b's delivering turn started 22:41:13).
  - C2: 1 s, for an automatic delivery.
  - Maris's own messages are left out, by design.
- **Attestations:** C1 had 2 matched and 2 not.
- **Independence:** `{task: t2, of: t1, agreed: true, contact: 1}`; 3 verified deliverables; 1 shared digest.
- **Refused approvals:** a 2 and b 3, matching the harness's refusals.

**The defect, fixed here.** The run's metrics differ from what the current code gives in two ways:
- **`filesChanged` read 0 in C1.** It counts only edits the harness reports, but `tick.py` wrote `.tick` through a command, and Maris's own scan saw it.
  - **Fix:** a new `filesObserved` field (the scans' totals), with `filesChanged` documented as harness-reported edits.
- **`refused` counted C1's two refused attestations again,** although they were already under `attestationsNotMatched`.
  - **Fix:** they now count only there.
- **Test:** `metrics_count_files_maris_saw_change_and_each_refused_attestation_once`.

## Limits and findings

- **The Claude Code harness asks for approval for inline programs.** Under the profile's sandbox auto-allow, Claude Code 2.1.332 still asked for approval for `awk '…'` and `python3 -c "…"`. It ran `node -e`, `python3 tick.py` and `python3 compute_stats.py` without asking.
  - **Effect here:** in a headless turn the refusals stand. a worked around them; b was blocked until the user's message.
  - **What Maris did:** it surfaced each refusal and widened nothing.
  - **Readiness wording:** the fact "runs shell commands without asking, inside Claude Code's sandbox (configured)" overstated this. It was fixed after LV to name the inline-program exception and the script-file route.
- **Steered, not spontaneous:** the attest values and the plan were dictated. This verifies the mechanisms, not whether Agents choose to use attestation or `independent=` on their own.
- **Covered here:** one model, at low effort and n = 1, with Claude Code only.
- **Not covered here:**
  - Codex's evidence path (`commandExecution` items) and Codex attestation;
  - cross-harness parity;
  - the plan tool in plan mode;
  - linked devices.
- **The metrics fix is deterministic-tested only.** The run's own metric files come from the code before the fix.
- **Native traces are outside the repository,** because Claude Code puts the account's context in them. They are kept in `~/research-playgrounds/lv/evidence/runtime/`.

## Files

`raw/`:
- `run.py` (C1 resumed via `LV_C1`), `unblock.py` (the observer's one message to b), `show.py`;
- `run.out` and `ipc.log`;
- `facts.json` (expected values and the files' digests);
- the views after each C1 step and C2's final view, and both metrics files.
