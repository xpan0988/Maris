# Amendment 8 (DRAFT, not in force): confirmatory rerun of the audit anchoring contrast

Status: written 2026-12-08 after Amendment 7. **Not approved and not run.** If the user approves it, it is copied into `PREREG.md` with the approval timestamp before any of its runs starts. The numbers come from `analysis/posthoc.py` (`power`).

## Why

On the 12 existing drafts, `sonnet` under plain `review` left 5 eligible defects missing in 4 drafts, and under `review_indep_first` it left 0. On the pre-registered unit, the draft, that is 4 discordant drafts to 0: exact one-sided McNemar p = 0.0625. Those 12 drafts suggested the hypothesis, so the confirmatory test runs on **new drafts only** and does not pool with them.

## Hypothesis and test (fixed before any run)

- H2c: on a draft's eligible defects, plain `review` leaves more defects missing than `review_indep_first`.
- Unit: the draft. A draft is discordant when exactly one of the two conditions leaves at least one eligible defect missing.
- Test: exact one-sided McNemar (binomial on the discordant drafts, p = 0.5), α = 0.05.
- Eligible defect, as Amendment 4: a defect the draft missed that the reviewer finds in ≥ 2/3 of its own pool runs on that seed.
- Secondary, reported but not tested: inherited defects summed over drafts for each condition; the leave-one-out solo baseline of Amendment 7; recall and precision of each condition against the mechanical union of the draft and a fresh `sonnet` run.
- Compliance for `review_indep_first`, read from the event stream as in Amendment 4. Non-compliant runs are reported and excluded from the test.

## Power

Power was computed for the exact one-sided McNemar test at α = 0.05. Two quantities drive it:
- the share of drafts that are discordant. It was 4/12 = 0.33 observed, and could be lower.
- π, the share of discordant drafts that favour `review_indep_first`. It was 1.0 observed, and could be lower.

| Discordant share | π = 1.0 | π = 0.9 | π = 0.8 |
| --- | --- | --- | --- |
| 0.33 | 19 drafts | 32 | 56 |
| 0.25 | 26 | 42 | 74 |
| 0.20 | 33 | 53 | 92 |

(Drafts needed for 80% power.)

Proposed: **32 new drafts.** That gives 80% power if the observed discordant share holds and 9 in 10 discordant drafts favour committing first. Power at 32 drafts:
- 99% if every discordant draft favours committing first, as observed;
- 65% if the discordant share is 0.25 with π = 0.9;
- 52% if π = 0.8.

A null result at this size therefore does not exclude a weaker effect.

## Runs

The setup is the same as Amendments 3–4: Claude Code `claude-sonnet-5-5` and Codex `gpt-5.6-luna`, effort `low`, the same prompts (`harness/prompts.py`), isolation and void rules. It uses 8 new seeds, 4–11 (`auditkit.seed_mutations`, the same 29 candidates), with 4 drafts per seed, as in seeds 1–3.

| Per seed | Runs | Provider |
| --- | --- | --- |
| `luna` independent audits k = 0–3 (the drafts) | 4 | Codex |
| `sonnet` independent audits k = 0–2 (eligibility and solo baseline) | 3 | Claude |
| `sonnet` `review` of each draft | 4 | Claude |
| `sonnet` `review_indep_first` of each draft | 4 | Claude |

Total: **32 Codex runs and 88 Claude runs.** Within a seed, the two conditions of a draft start together, and their order alternates by draft.

## Expected quota use

Estimated from the Claude audit runs of 2026-12-07. 44 Claude audit runs and 21 Claude timetabling runs together moved the 5-hour utilization by +0.44 and the 7-day by +0.04. Weighting by wall time (about 20 s per audit run against about 90 s per timetabling run), one Claude audit run costs:
- about 0.3% of the 5-hour window;
- about 0.03% of the 7-day window.

If all of that usage is charged to the audit runs, the upper bound is 1.0% and 0.09%.

| | Estimate | Upper bound |
| --- | --- | --- |
| Claude, 5-hour window | about 26 points over the 88 runs: one window | about 88 points: two windows under the 70% hold |
| Claude, 7-day utilization | +2.6 points | +8 points |
| Codex weekly window | +1.6 points (≈ 0.05% per `luna` audit turn) | +3 points (0.1% per turn) |

At the last reading (2026-12-08 04:56), Codex weekly was at 76% (it resets 2026-12-13 17:49) and Claude 7-day at 0.36. The existing guards stay: no new Codex run above 70% (5-hour) or 88% (weekly); no new Claude run above 0.7 (5-hour) or 0.9 (7-day). Wall time: about 25 s per Claude run and about 60 s per `luna` run, so about 30–60 minutes at parallelism 4, excluding quota holds.

## Stop rule

If a guard stops the run before all 32 drafts are complete, seeds are completed in order (4, 5, …). The test runs on the drafts that completed, and their number is reported against the 32 planned.
