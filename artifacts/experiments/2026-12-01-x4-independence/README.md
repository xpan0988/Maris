# X4: independent re-derivation against ordinary collaboration, Codex and Claude Code (2026-12-01)

X4 is the last experiment of the 2026-11-28 architecture review: "a task where quality isn't saturated, with and without the independence task type, to test whether withholding pays." Before it, V1 validated Codex's side of attestation, the approval boundary, Text/MCP parity and Stop/recovery. The LV run (2026-11-30) had covered Claude Code only.

**Maris:** every scored episode ran on `02f5f26`, served by the IPC bridge (`env -i`, effort `low`, product bounds).
- Batch b1 ran on the main checkout's build.
- Batches b2r–b5 each ran in a fresh bridge built from a `02f5f26` worktree (`run/batch.sh`). The bridge exits by design after one hour, and the source tree had moved on to the fixes below.

**Members:** Codex 0.170.0 on `gpt-6.2-sol` and Claude Code 2.1.332 on `claude-sonnet-5-5`, both at effort `low`, under the "Unattended engineering" profile, each in its own fresh git folder.

**Observer:** Claude Code (Opus 5.5), outside the collaborations.

## 1. V1: Codex validation (engineering, not scored)

`v1/`: one collaboration with two Codex members, no plan, Maris's tools and attestation on, no grants. It used 6 Codex turns.

| Check | Result |
|---|---|
| Attestation by the `attest` tool (MCP binding) | `tick=2` **matched**, run 2 of 2, `exit 0`. `tick=1` refused: "the value was not in the last run of the command (run 2 of 2); it was in run 1". `tick=7` refused: "not a whole token or line of that run's output". Each refusal raised a "Not taken" attention. |
| Attestation by a `pastey-attest` block (text binding) | b's value matched, run 1 of 1: the same fields as by tool. Unlike Claude Code, Codex reports exit codes. |
| Approval boundary, with a Codex receiver | While a's message waited for approval, b's prompt and its `read` result held nothing of it. After approval, it arrived with exactly the one matched attestation line. |
| Stop and recovery | Stop came 25 s into a 150 s command. The turn was `cancelled` (`native_agent_cancelled`), the member paused with an attention, and it was idle 4 s later. After resume, the next turn completed normally. |
| Journal metrics | Acts by binding (a: 5 by tools; b: 2 by blocks), attestations (2 matched, 2 not), delivery latency and turn seconds, all checked against the Journal by hand. |

**What V1 found:**
- **Code mode.** Codex 0.170 calls its tools, Maris's `read` included, through a JS code-mode `exec` wrapper. Maris still saw every command and `mcpToolCall`.
- **Workspace release.** After Stop, the stopped turn's `python3 slow.py` kept running in the member's folder, under the app-server Maris reuses. Maris had reported the folder free.
  - **The probe** (`probe-bg/`, outside Maris) gives the cause. The app-server reports the command's `item/started` (`inProgress`, with a `processId`) and never its `item/completed`, before `turn/completed` (`interrupted`).
  - **The process outlives** the interrupt and even the app-server's exit.
  - **No fix in the native harness:** the app-server has no method to end a thread's background terminals.
  - **What Maris does now:** it reports such commands (`5324840`); see "Engineering fixes".
  - **Decided by the user after X4 (2026-12-01):** Maris only reports leftover native processes and never ends them.

## 2. Choosing a task that is not saturated

Calibration used single agents outside Maris on seed 0, which no scored episode uses (`calibration/scores.json`).

| Task | Claude Code | Codex | Verdict |
|---|---|---|---|
| Ledger report: 8 answers, 7 explicit traps (`kit/ledger.py`) | 8/8, 8/8 | 8/8 | saturated |
| Semver `satisfies` for 80 seeded cases, with node-semver 7.7.4 as the oracle (`kit/semverkit.py`) | 80, 79 | 80, by reasoning alone | saturated |
| **Defect audit:** 8 of 20 documented functions subtly mutated per seed (`kit/auditkit.py`) | 8, 6 (found − false claims) | 4 (8 found, 4 false) | **not saturated on false claims** |

**Fixing the reference module.** Codex's four "false" claims on seed 0 were genuine edge-case defects in the observer's correct module: a float error in `percentile`, Unicode digits in `luhn_valid`, LRU with capacity 0, and negative `places`. The module and its docstrings were fixed.
- **Audits of the correct module:**
  - Two later audits of it (Claude Code, Codex) found nothing, apart from inputs the docstrings did not exclude.
  - Two more found nothing, apart from Python's own limits: a 5,000-digit int and float overflow.
- **Spec clarification:** one sentence was added to the spec before any scored run. It says such inputs, and Python's limits, are not defects.
- **Frozen:** the kit was then frozen (sha256 `f065509b…`).

**Scoring:**
- **Pre-registered:** seeded defects found − claims on unmutated functions.
- **Hidden truth:** each mutation fails at least one hidden test (`auditkit.py check`).

## 3. X4 design

- **Seeds:** 10 (1–10). Both arms of a seed run concurrently, on identical copies of the same seeded `lib.py`.
- **Constant across arms:** members, models, effort and grants (4 turns / 1 h per member), a plan-first collaboration with Maris's tools off, and the three-task plan dictated in the user's kickoff (a proposes it, b accepts it).
- **Roles:** odd seeds a = Codex and b = Claude Code; even seeds the reverse. Arms are matched within each seed.
- **reuse arm (ordinary collaboration):**
  - `t1` (a): `defects.txt`.
  - `t2` (b), `after=t1`: checks t1's list, which a sends it, and writes its own.
  - `t3` (a), `after=t2`: `final.txt` from both.
- **indep arm:**
  - `t1` (a): `defects.txt`.
  - `t2` (b), `independent=t1` and not after it: its own list. Nothing is exchanged until t2 is done.
  - `t3` (a), `after=t1,t2`: `final.txt` from both.
- **No intervention:** the observer did not intervene in any scored episode.

**Batches:** b1 (seeds 1, 2), b2r (3, 4), b3 (5, 6), b4 (7, 8), b5 (9, 10), with quota read before and after each (`quota.log`).
- **The first b2 is void** (`raw/b2-void-throttled/`). b1's 18 automatic turns and b2's first 12 reached the device's bound of 30 automatic turns an hour, and b2 stalled with members shown as `idle`.
- **What the observer did:** withdrew b2's grants so it could not resume, and reran seeds 3 and 4 in a fresh bridge as b2r.
- **Codex quota:** the weekly window went 74 % → 76 % over calibration and V1, then 1 % per X4 batch, to 81 %. The 5-hour window peaked at 67 %.

## 4. Results (`x4-results.json`, `x4-arms.json`; from `run/analyze.py`)

Per-seed values are paired. "indep </=/>" counts the seeds where indep was lower, equal or higher than reuse.

| Measure (mean of 10 seeds) | reuse | indep | indep </=/> |
|---|---:|---:|---|
| t1 score, pre-registered (the same member and work in both arms) | 6.9 | 6.9 | 0/10/0 |
| **final score, pre-registered** | **7.0** | **7.0** | 1/8/1 |
| final: seeded defects found (of 8) | 7.9 | 8.0 | 0/9/1 |
| final: claims on unmutated functions | 0.9 | 1.0 | 0/9/1 |
| t2: seeded found / claims on unmutated functions | 7.9 / 0.4 | 8.0 / 0.6 | |
| b repeating a claim of a's on an unmutated function | 0.1 | 0 | |
| **time from release to t3 done (s)** | **80** | **56** | 8/0/2 |
| member-to-member messages | 2.2 | 1.4 | 6/4/0 |
| **member message bytes** | **2,800** | **1,172** | **10/0/0** |
| turns (a + b) | 7.0 | 6.2 | 8/2/0 |
| output tokens (a + b) | 5,327 | 4,924 (−7.6 %) | 7/0/3 |
| uncached input tokens (a + b) | 72k | 70k | 6/0/4 |
| cached input tokens (a + b) | 416k | 392k | 7/0/3 |

**Blind adjudication** (`claims-blind.json`, `claims-verdicts.json`, `run/claims.py`). Every distinct claim on an unmutated function (25) was labelled without its arm, member or stage. All verdicts except "ambiguous" were checked by running the claimed input:
- **cascade (11):** `days_in_month(2000, 2)` or `add_months(2000-01-31, 1)` where `is_leap` is mutated. Those functions really do contradict their docstrings there.
- **reference flaw (5):** `moving_average` converts the integer sum to float, so it is inexact above 2^53. This flaw entered the kit in the fixes above.
- **ambiguous (9):** `parse_duration("-1s")`. The docstring's `<integer>` does not exclude a sign.
- **false: 0.** With adjudication, no member made a false claim. The pre-registered "false" counts measure the kit's flaws and the members' thoroughness, not mistakes.

**Statistics (n = 10 pairs):**
- **Time to final:** Wilcoxon signed-rank W+ = 3 (two-sided 5 % critical value 8), sign test p = 0.11.
- **Message bytes:** sign test p = 0.002.
- **Output tokens:** sign test p = 0.34.
- **Quality:** no detectable difference. One seed favours each arm on the pre-registered score.

**The one opportunity for withholding to pay.** Seed 8 is the only seed where t1 (Claude Code, the same list in both arms) missed a seeded defect, `days_in_month`.
- **reuse:** b (Codex), given a's list, did not add it. The final missed it.
- **indep:** b found it on its own; a adopted it, and the final was 8/8.

This is the anchoring mechanism the design predicted, but it is a single event.

**Maris's independence record:**
- **Contact:** 0 messages from a while t2 was open, in all 10 indep episodes. Withholding was respected.
- **Withholding:** t1's record was withheld until t2 was done (as live-verified in LV).
- **SHA-256 agreement:** recorded as "differs" in 6 episodes. In s3 and s10 the two lists named exactly the same functions in different words, so a byte digest says little about agreement on free text.
- **A gap:** 4 records said "no two file digests to compare", because t2 finished before t1. That is fixed in `0616619`.

**Journal metrics against the native traces:**
- Turns per member matched the Codex rollouts' `task_started` and Claude Code's user turns for 40 of 40 members. Claude Code's internal "failed to produce a valid tool call" retries (`isMeta`) are not turns.
- Messages between members matched the observer's count in 20 of 20 episodes.

**Lifecycle in the scored runs:**
- **Outcomes:** 132 turns, all `completed`. No `outcome_unknown`, no stranded member, no start race.
- **Attentions:**
  - the false wait cycle, in 9 of 10 reuse episodes (fixed in `715e6a2`);
  - 4 refused approvals (Claude Code writing a heredoc to `$TMPDIR`, or a compound `cd` command), each surfaced and recovered from by the member;
  - 2 misplaced blocks.

## 5. Reading

- **Mechanisms:**
  - The independence budget works end to end with both harnesses: adoption, withholding, zero contact and the record.
  - Codex's attestation path, the approval boundary and Stop/resume work as with Claude Code.
- **Quality: no effect, because the task saturated again on what matters.**
  - Recall was 8/8 in 19 of 20 finals.
  - The variance the calibration showed came from false claims, and adjudication found those to be the kit's own flaws, not errors.
  - This task gave independent verification one chance to pay. It paid there, and ordinary review missed it.
  - Whether withholding pays is still open. It needs a task where the first author errs often, and these models at low effort rarely did.
- **Cost and time: real, but structural.**
  - In the indep arm, t1 and t2 run in parallel and a sends no list to b. So independence finished about 30 % sooner, with 58 % fewer message bytes, about 1 fewer turn, and about 8 % fewer output tokens (not significant).
  - That comes from the plan's shape, not from withholding as such.
- **The integrator anchors on itself.** In both arms a, who wrote t1, also wrote the final.
  - t1 made claims on unmutated functions in 4 seeds (10 claims per arm). The final kept 9 of the 10 in each arm, although b had repeated only one of them, in the reuse arm.
  - Since these claims turned out defensible, keeping them was not wrong, but the final followed the integrator's own list more than the second opinion.
- **Model differences outweighed arm differences.** Every t1 claim on an unmutated function came from Codex as a (odd seeds). Claude Code as a made none, and missed a seeded defect once.

## 6. Engineering fixes found here (separate from the scored runs; deterministic tests only)

| Commit | Defect | Test |
|---|---|---|
| `715e6a2` | A wait was checked for a cycle before the same turn's messages were delivered, so "a reported t1 done, told b, then waited on b" raised a false "Members wait on each other" (9 of 10 reuse episodes). It is now checked after delivery, and not raised when a member in the cycle already has a turn to start. | `members_waiting_on_each_other_are_flagged_at_once` (extended) |
| `5324840` | V1: a Codex command left running after its turn (stopped or not) went unreported, and the folder looked free. A Codex turn that ends with a `commandExecution` started and never finished now raises an attention naming it: it may still run, Maris does not stop processes, and a later turn shares the folder. | `a_codex_command_left_running_after_its_turn_is_shown_to_the_user` |
| `4a66075` | A member held back only by the device's 30-turns-an-hour bound showed as `idle`, with messages waiting. It now shows `throttled {until}`. | `the_device_starts_at_most_thirty_automatic_turns_an_hour` (extended) |
| `0616619` | An independent re-derivation reported done before its original was never compared (4 of 10). Agreement is now recorded when the original is done, with contact counted only while the re-derivation was open, and metrics keep the later record. | `a_rederivation_finished_before_its_original_has_its_agreement_recorded_when_the_original_is_done` |

The full suite passed after the fixes: 1093 passed, 0 failed, 45 ignored.

**Live smoke at HEAD `0616619`** (`smoke-head/`; not scored; Codex weekly quota unchanged at 81 %):
- **`5324840`, live-verified.** A Codex member was stopped 25 s into `python3 slow.py`. Maris recorded the turn `cancelled`, and raised "a's turn ended with 1 command its harness never reported finished: `/bin/zsh -lc 'python3 slow.py'`. It may still be running in a's folder…". The process was in fact still alive.
- **`715e6a2`, live-verified.** One X4-shaped batch (seeds 11 and 12, both arms) raised 0 wait-cycle attentions in the two reuse episodes, against 9 of 10 before.
- **`0616619`, tested only.** In both independent episodes t1 finished before t2, so the record was made at t2's end as before (agreed false, contact 0). The "re-derivation first" path did not occur.
- **`4a66075`, tested only.** The device's hourly bound was not reached.

## 7. Limits

- **n and roles:** n = 10 pairs, at low effort, with one model per harness. Roles alternate by seed, so harness and seed parity are confounded within an arm's halves.
- **What was dictated:** the plan, and the instruction not to exchange anything. Whether members choose `independent=` on their own is untested.
- **Tools off:** Maris's tools were off in X4. Their Codex parity comes from V1 only.
- **Kit flaws:** the kit's cascades and its `moving_average` flaw are in the scored runs. They are handled by the blind adjudication, not by changing the runs.
- **Not covered:**
  - linked devices (cross-device collaboration);
  - Codex's `outcome_unknown` recovery live (it did not occur);
  - the plan tool in plan mode.

## Files

- `kit/`: the three task kits and the oracle's driver. The oracle library is npm's bundled `semver` 7.7.4, which is not copied here.
- `run/`: the runner, the batch driver, the analysis and the adjudication.
- `v1/`: V1's runner, log, facts, views and metrics.
- `probe-bg/`: the app-server probe and its events.
- `calibration/scores.json`.
- `raw/<batch>/`: per episode, its view (the Journal), metrics, file snapshots, `episodes.json` and the runner's log.
- `quota.log` and `NOTES.txt` (the observer's notes during the run).
- **Native traces stay outside the repository,** because they carry the account's context: Codex rollouts in `~/.codex/sessions/2026/12/01/`, and Claude Code transcripts in `~/.claude/projects/-Users-…-x4-ws-*`.
