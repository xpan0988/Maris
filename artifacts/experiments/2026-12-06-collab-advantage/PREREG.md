# Pre-registration: when does a second Agent pay? (written 2026-12-06, before any scored run)

## Why

X4 validated Maris's collaboration mechanisms but found no quality difference because the task saturated (8/8 recall in 19 of 20 finals). This study asks the general question with tasks built so that a single Agent at effort `low` fails often, and with a design that can separate *why* a collaboration helps or hurts.

It runs outside Pastey (headless native CLIs driven by `harness/`), so the production architecture stays frozen. The findings are about Agents collaborating, not about Maris's code.

## Tasks (kit/, frozen before the scored runs)

One domain, two task forms, so that task form is the contrast rather than content:

- **Audit (coverage, disjunctive).** `lib.py` is the reference module with 12 seeded defects (2 per spec section, drawn per seed from 29 validated candidates). Members report *executable* claims `{function, args, expected}`. A claim is valid when `expected` equals the reference's value and the seeded lib differs; it exposes each seeded defect whose single-defect module differs there. Measures: recall (defects exposed, of 12) and invalid claims. No human adjudication is needed unless the reference is wrong (any such case is reported, not silently fixed).
- **Implementation (convergent, conjunctive).** Implement one SPEC section (6 items: cron, business days, shell-word splitting, largest-remainder allocation, ranking, path normalization) in `solution.py`. Hidden tests (346 in all, each tagged with the spec clause it probes, plus random cases) score it. Measures: tests passed, and the set of failed clauses (the error vector).

The reference was checked against independent implementations (brute force, stdlib, counting) on 11,070 inputs with 0 disagreements before any run.

## Design: pool and replay

1. **Pool.** k independent runs per (model, task unit). Every "independent ensemble" counterfactual (union of two audits, best of two implementations, same-model vs cross-model pairs, diminishing returns with N) is computed offline from the pool, which is cheap and gives many pairs.
2. **Replay.** Interaction conditions take specific pool outputs as their input, so the input is controlled and the counterfactual is known: what the same model does *without* seeing that input is in the pool.
   - `review` (sequential, shared context): a reviewer gets one draft (claims or solution) and produces the final.
   - `integrate` (fresh integrator): gets two independent drafts and produces the final.
   - `integrate_own` (author integrates): the author's own session is forked and given the other draft.
   - `self` (single Agent, more compute): the author's session is forked and told to look again. This is the matched-compute baseline for a second Agent.

## Hypotheses

- **H1 complementarity.** Error overlap between two independent runs is lower across models than within a model; the union/best-of-two gain over one run is correspondingly larger for cross-model pairs.
- **H2 anchoring.** A reviewer who sees a draft finds fewer of the draft's misses than the same model finds unaided (P(find d | draft missed d, reviewer) < P(find d | independent, same model)). In implementation, a reviewer keeps a draft's failed clause more often than its own independent failure rate on that clause.
- **H3 integration bias.** An integrator does not realize the union (audit) or the best-of-two (implementation): it drops valid claims / picks the wrong side of a disagreement. An author-integrator prefers its own draft over a fresh integrator.
- **H4 second Agent vs more compute.** A fresh independent second run (plus mechanical union where the task allows it) beats `self` continuation at similar token cost on the coverage task, but not on the convergent task, where no mechanical integration exists.
- **H5 diminishing returns.** Marginal recall of the n-th independent audit falls with n, faster within a model than across models.

Each may fail; negative results are reported as such.

## Analysis rules fixed now

- Unit of analysis: a seeded defect (audit) or a spec clause / hidden test (implementation), with runs as the sampling unit. Paired comparisons within task unit; exact sign tests / bootstrap CIs over task units, not over defects, where independence matters.
- "Anchoring" is a comparison against the same model's own pool rate on the same defect/clause, never against another model.
- Cost: input, cached input, output and reasoning tokens and wall time from the native event streams, per run.
- Pilot runs (`pilot-*`) only calibrate difficulty and are excluded.
- Leakage check: any run whose event stream reads files outside its folder (e.g. `kit/`, `reference.py`, `hidden_tests`) is excluded and reported.
- Fixed conditions: effort `low` for every model (the user's quota rule), Codex with memories/plugins/apps/hooks/goals/web search off per run. The user's global `~/.codex/AGENTS.md` is loaded in every Codex run and is constant across conditions.

## Amendment 1 (2026-12-06 18:30, after the pilot, before any replay run)

**Pilot outcome (excluded from analysis).** The implementation task saturated for all three Codex models (gpt-6.2-sol and gpt-6.2-astra 100% on every item; gpt-5.6-luna missed one clause of one item). The audit saturated for both strong models (12/12) and not for gpt-5.6-luna (8/12). No run read outside its folder.

**Changes.**
1. The implementation task is dropped from the scored study (no headroom), and reported as a saturation result.
2. The audit task is kept for the regime where it has headroom: gpt-5.6-luna (pool k = 4 on seeds 1–3), with one strong run per seed on seeds 1–2 to confirm saturation. Replay there: `self`, `review` (luna reviews a luna draft) and `integrate` (luna integrates two luna drafts).
3. A third task form is added: **exam timetabling** (`kit/ttkit.py`), an open-ended optimization with a continuous cost, a hard capacity constraint, and a fixed allowance of program running time per turn (each program ≤ 60 s, total ≤ 3 min per turn). Every replay turn gets a fresh allowance, so each two-turn condition has the same allowance as two independent runs.
4. Quota: the timetabling pool used 77% of Codex's 5-hour window (16% weekly after it) and the limit cut 15 runs short; those are void (`raw/void-ratelimit/`) and rerun. The study's Codex budget is capped at about 45% of the weekly window, so the timetabling replay is reduced to a factorial that separates the three things a "second Agent" changes:
   - for reviewer R in {sol, astra}, on each instance, with the draft of model X being X's valid pool run with the lowest index:
     - `R-self`: R's own draft, R's own session continued (fork) — more compute, same context;
     - `R-review-R`: the *same* draft given to a fresh R session — fresh context, same model;
     - `R-review-other`: the other strong model's draft — fresh context, different model;
     - `R-review-luna`: the weak model's draft;
   - `luna-review-sol`: the weak model given the strong model's draft.
   Integration of two drafts is studied on the audit task only.
5. Measures added for timetabling: gap to the best known cost of the instance, and the label-invariant similarity of two timetables (Jaccard overlap of same-slot exam pairs), to measure how much a final stays with its draft (anchoring) compared with how similar two independent runs are.

## Amendment 2 (2026-12-07 08:55, before any replay run)

Overnight the host slept or lost its network during stage 1 (reconnect errors, wall times up to 10 h). Audit runs are kept: their outcome does not depend on time and all finished normally. Timetabling quality depends on the per-turn program-time allowance, so a timetabling run is now void if its wall time exceeds 510 s (twice the slowest undisturbed run, 255 s); all 7 timetabling runs of stage 1 are void (`raw/void-network/`) and rerun. The runner enforces this rule from now on, and the session keeps the host awake.

## Amendment 3 (2026-12-07 10:53, Claude Code arm, before any Claude run)

The user restored the standalone Claude Code login (Pro plan) and asked for a Claude arm. Claude Code 2.1.332, `claude-sonnet-5-5`, effort `low`, headless `-p` with `--strict-mcp-config --disable-slash-commands` (no MCP servers or skills; the user's settings keep only attribution, sandbox and theme), Bash/Read/Write/Edit/Glob/Grep allowed, forks via `--resume … --fork-session`. Pro limits are small, so the arm is minimal and guarded (no new Claude run above 70% of its 5-hour or 60% of its 7-day utilization):
- timetabling pool: one run per instance (`tt{u}-sonnet-indep-0`), then a second if quota allows;
- timetabling replay, cross-vendor: `sonnet-self`, `sonnet-review-sol` (sonnet given sol's draft), `sol-review-sonnet` (sol given sonnet's draft), per instance;
- audit: `sonnet` alone on seeds 1–2 (saturation check), and `sonnet-review-luna` on seeds 1–3 (a strong reviewer from another vendor given the weak draft, as `sol-review-luna`).
- Widened at 11:00, after the first five Claude runs showed small quota use (5-hour 15% → 18%): Claude pools to k = 3 (timetabling and audit seeds 1–3); timetabling `sonnet-self`, `sonnet-review-sonnet`, `sonnet-review-sol`, `sonnet-review-luna`; audit `sonnet-self`, `sonnet-review-luna`, `luna-review-sonnet`; and `sol-review-sonnet` (Codex) on each instance. Drafts follow the same rule (lowest-index valid pool run). The audit's luna-review-sonnet uses gpt-5.6-luna (Codex) quota.

## Amendment 4 (2026-12-07 11:05, before these runs)

Audit anchoring is the clearest mechanism so far (A3 inherited by both strong reviewers on seed 2), with too few opportunities. Using Claude quota only: sonnet reviews every luna audit draft (k = 1–3 added to k = 0), and a new condition `review_indep_first` on all 12 drafts: the reviewer must save its own audit (`my_claims.jsonl`) before reading the colleague's claims. Compliance is read from the event stream (first read of colleague_claims.jsonl after my_claims.jsonl is written). Measure: for each defect the draft missed and the reviewer finds alone in its pool (find rate ≥ 2/3), whether the final contains it — `review` vs `review_indep_first`.

## Amendment 5 (2026-12-07 11:12, before these runs)

Integration bias with a stronger integrator, Claude quota only: on seeds 1–3, sonnet integrates (a) two luna lists (k = 0, 1), (b) luna k = 0 with sonnet k = 1 (it authored neither), (c) its own list (fork of sonnet k = 0) with luna k = 0. Benchmark: the mechanical union of the inputs (recall) and its invalid claims.

## Amendment 6 (2026-12-07 12:49, before any run on these instances)

The user raised the quota stop point to 90% (Codex weekly window; Claude 7-day utilization). The timetabling replay has only three instances, and the run-to-run spread of a single strong run (gap 0.4–6%) is as large as the effects being compared, so the spare budget goes to replication rather than to new conditions: instances 3–5 (`ttkit.instance(3..5)`, same generator), with the same rules (draft = lowest-index valid pool run; Amendment 2 void rule).
- Pool: sol k = 0, 1; astra k = 0, 1; luna k = 0; sonnet k = 0, 1.
- Replay: for R in {sol, astra}: `self`, `review-R`, `review-luna`; `luna-review-sol`; `sonnet-self`, `sonnet-review-sonnet`, `sonnet-review-sol`, `sonnet-review-luna`. `review-other` and `sol-review-sonnet` are left out to save Codex quota.
- Best known for these instances comes from agent runs only (the observer's SA was 2–7% worse on instances 0–2).
- Stop rule: no new Codex run once the weekly window reaches 88%; no new Claude run above 70% of 5-hour or 90% of 7-day utilization. If the budget runs out, instances are completed in order (3, then 4, then 5), and a partially run instance is reported as such.
- Analysis: the contrasts of Amendment 1 are pooled over instances 0–5, with instance as the pairing unit.

## Amendment 7 (2026-12-08 15:05, after all runs; post-hoc analyses, not pre-registered)

After the report was written, a review asked for four further analyses. The first three use only existing runs, are computed by `analysis/posthoc.py` (output `analysis/posthoc.json`), and are labelled post-hoc/exploratory wherever the report uses them. No run was added or removed, and no pre-registered result was recomputed differently.
1. Precision of the audit's mechanical union. Recall counts only defects exposed by valid claims. A deployed union carries the invalid claims too, so each union now also reports its valid and invalid claims and its precision (valid / all distinct claims), plus how many invalid claims a reference-free check would remove (a claim whose expectation the audited lib already returns).
2. A held-out baseline for anchoring. Eligibility (reviewer finds the defect in ≥ 2/3 of its pool runs) was chosen on the same runs that estimate the reviewer's solo rate. Leave-one-out re-estimates the solo miss rate: eligibility from the other pool runs, the miss scored on the held-out run. The pre-registered contrast `review` vs `review_indep_first` is unchanged.
3. An integrator counterfactual at matched turns: a fresh independent run of the integrator's model, mechanically unioned with the two inputs, against the integrated list, for recall and precision.
4. A power calculation for a confirmatory rerun of the anchoring contrast, with a draft amendment (`AMENDMENT-8-DRAFT.md`). It is not in force and nothing in it has run.
