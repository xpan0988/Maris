# P06: the progress-aware hop limit in a live run (2026-11-29)

**Observer:** Claude Code (Opus 5.5), outside the collaboration.

**Maris:** `589d4a1`. A message's depth now goes back to 1 when the sending turn made progress: a file changed, a summary was recorded, or a plan block was taken as progress. Chatter still stops at depth 4.

**Conditions:** everything else was as in P05 (`../2026-11-29-p05-fixes-live/`):
- the IPC bridge, with effort `low`;
- Codex 0.170.0 on `gpt-6.2-sol`, and Claude Code 2.1.332 on `claude-sonnet-5-5`;
- fresh clones at `572572f`, with byte-identical starting hashes to P05;
- the same goal, profile, grants (7 turns / 2 h) and plan-first phase;
- the kickoff labelled "P06";
- the bridge launched with `env -i`.

**Quota:** Codex used 6 % of its 5-hour window and 1 % of its weekly window (from 0 % and 3 %).

**Native traces:** kept outside the repository, in `~/research-playgrounds/p06/evidence/raw/runtime/`: Codex's rollout, Codex's auto-review (guardian) rollout, and Claude Code's transcript.

## What happened

- **Release and plan:** released at 16:03:08. **Plan r2 was adopted at 16:03:41**, 33 s after release (P05 took 34 s). Nobody intervened afterwards.
- **Work:** 8 Agent messages, 3 summaries, 5 plan-progress entries. No block was refused and no attention was raised.
  - claude found a reverse-schedule change that keeps Y (= 1/D) live instead of recomputing it: 865 T / 71 Q.
  - codex found a 36-Toffoli nested-norm inverter: 873 T / 69 Q.
  - claude combined the two at **801 T / 69 Q**.
  - codex rebuilt the combination independently from the messages. The gate-stream SHA-256 matched (`7428722600…3e57cc9c`).
- **End:** the last entry was at 16:06:12, after 3 min 4 s of activity. Every plan task was marked done. Claude's final summary said "Nothing further planned unless a new idea turns up." No member sent another message, so no further automatic turn was due. Grants still had turns left: codex had used 3 of 7, claude 4 of 7. **The work ending, not a limit, stopped the run.**

**The observer's own check:** both circuits were regenerated in copies of the clones, with `gen_combined.py` and `combined.py`.
- Both pass `verify.py --tier full` at L = 3: 801 Toffoli, 69 qubits, a T ratio of 0.8405 against the incumbent (953 / 71).
- claude's file hash reproduces exactly (`9bcb0afb…`).
- In both clones, the 19 files the kickoff protected are unchanged.

801 / 69 is below the best stage result in P01–P05's summaries (P02's 816 / 69). It is verified at L = 3 only: L = 4 is reserved for post-experiment validation and was not run.

## Did the new hop rule hold?

From `hop-depths.txt` (made by `hop_depths.py`). The old-rule column is recomputed from the turns each message was carried in.

| At | Message | Recorded depth | Old rule |
|---:|---|---:|---:|
| 150 s | claude → codex, combined stage verified | 1 | 2 |
| 170 s | codex → claude, combined L=3 verified | 1 | 2 |
| 176 s | codex → claude, gate-stream hash matches | **2** | 3 |

- **The rule behaved as specified.**
  - Turns that changed a file or recorded a stage sent depth-1 messages, even after receiving a message.
  - codex's 176 s turn changed nothing. It carried codex's own depth-1 message, so it went to depth 2.
- **P06 did not exercise the case P05 hit.** Under the old rule, the deepest message would have been 3, still under the limit of 4. The work ended before depth mattered, so this run does not show that the new rule lets a long productive exchange continue. That rests on `collaboration::tests::a_turn_that_makes_progress_starts_the_depth_again_so_work_runs_until_its_grants_end`.
- **The chatter bound wasn't exercised live either.** No exchange without progress went past depth 2.

## Protocol share (X0)

`x0-p01-p06.txt` and `.json` come from `../2026-11-29-p04-protocol-share/x0_compare.py`.

| Run | Context share (Claude / Codex) | Of which Maris's framing | Of which message bodies and blocks |
|---|---|---|---|
| P01–P03 | 10.1–11.3 % / 10.9–14.0 % | 6.8–7.8 % / 7.4–9.0 % | 3.2–3.5 % / 3.6–4.9 % |
| P04 | 7.9 % / 10.0 % | 4.1 % / 5.8 % | 3.7 % / 4.2 % |
| P05 | 9.2 % / 11.6 % | 4.0 % / 5.0 % | 5.2 % / 6.6 % |
| **P06** | **9.5 % / 10.8 %** | **5.4 % / 6.1 %** | **4.0 % / 4.7 %** |

- **Framing:** framing is above P04 and P05 but still below P01–P03. This is expected for a short run: the one full note is spread over fewer turns (7 / 6 prompts, mean prompt 4.0k / 4.6k characters).
- **Repetition:** repeated framing was 44–49 %, as in P04 and P05.

## Observations for later

- **Claude's commits were refused.** `git add work results && git commit …` returned "The following parts require approval". Under the "Unattended engineering" profile (`acceptEdits`, sandbox with auto-allow), git's writes are not auto-allowed. A headless turn has no one to approve them, so claude's work stayed uncommitted. claude said so in two summaries.
  - Maris never answers approvals, by design.
  - That turn's activity (107 s) shows 4 failed commands, but Maris raised no attention, so the user would not see that the member's commits are blocked.
  - Whether the profile should allow `git commit` in the member's own folder, or Maris should surface refused approvals, is open.
- **Cross-clone handoff worked by recipe again.** codex rebuilt claude's change from the message's description and checked it by hash. As in P05, committed artifacts still can't cross clones.
- **A short run.** With the hop limit no longer cutting the run short, how long a run lasts now depends on the members judging the work done. Here they judged so after one combination step, with grants left.
