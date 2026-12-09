# When does a second Agent pay? Multi-agent collaboration against single-agent execution (2026-12-08)

> **Context 2026-12-09.** This study's evidence informed the [continuity redesign](continuity-redesign.md), which retired Collaboration. The report and its raw evidence are kept unchanged.

Status: research report, written 2026-12-08 after the last run (2026-12-06 to 2026-12-08). The production architecture was frozen throughout. The study ran outside Pastey, with headless native CLIs and its own harness, and changed no product code. The evidence package is in [`artifacts/experiments/2026-12-06-collab-advantage/`](../../artifacts/experiments/2026-12-06-collab-advantage/README.md).

## Evidence labels

- **[prereg]**: `PREREG.md`, its hypotheses and analysis rules written before any scored run, and its Amendments 1–6, each timestamped before the runs it governs. Amendment 7 records the post-hoc analyses after all runs.
- **[run]**: a scored run under `raw/runs/<id>/`, with its native event stream in `raw/events.tar.gz`.
- **[analysis]**: `analysis/*.py` output on the final data.
- **[observed]**: something read in event streams or outputs. It describes what happened, not why.
- **[inferred]**: an interpretation that the design does not isolate.
- **[post-hoc]**: an exploratory analysis added after the report was written, at a reviewer's request (Amendment 7, `analysis/posthoc.py`). It was not pre-registered, and it is reported as exploratory.

## Summary

X4 found no quality difference because its task saturated. This study asked the general question again with tasks built to leave headroom, and with a pool-and-replay design that controls what each collaborator sees. It used four models from two vendors (Codex: `gpt-6.2-sol`, `gpt-6.2-astra`, `gpt-5.6-luna`; Claude Code: `claude-sonnet-5-5`), all at effort `low`, over three task forms:
- a spec implementation (conjunctive);
- a defect audit (disjunctive, with executable claims);
- an exam-timetabling optimization (continuous cost).

The conclusion: **a second Agent pays when, and roughly only when, the first leaves headroom that is *not shared* with the second.**
- Where outputs can be combined by a rule (a union of claims, a minimum over costs), the rule captured all of the measured coverage gain.
- A rule does not reject wrong claims. On the audit, that filtering was the one thing a strong integrator added beyond its own solo ability [post-hoc].
- When one Agent reads another's work before doing its own, the usual result is anchoring, which committing to its own result first removes.

1. **No headroom, no upside; a small downside remains.** The implementation task saturated for every model, and the audit saturated for both strong Codex models (12/12). Collaboration cannot raise a saturated score. It can lower one: a strong reviewer given a weak draft kept a defect the draft had missed in 1 of 3 cases (`sol` found that defect alone every time), and `sonnet` reviewing weak drafts averaged 10.92 against 11.22 on its own.
2. **Complementarity is error decorrelation, and it is scarce.**
   - Two runs of the same weak model shared most misses: P(miss | other missed) = 0.72 against a base rate of 0.25. Their union gained +1.11 defects.
   - Two `sonnet` runs shared every miss (1.0), so their union gained +0.11.
   - Crossing vendors did not decorrelate the weak models. `sonnet` and `luna` shared a blind spot on one defect (P4, a `.` path component) in every run, so the union exceeded the better member by only 0.08 defects.
   - Most of the "cross-model gain" is simply having the stronger model, not complementarity.
3. **Sequential review anchors; reviewing independently first removes it.** A strong `sonnet` reviewer given a weak draft left 5 of 28 defects that the draft had missed and that `sonnet` finds alone at least 2 times in 3. When the same reviewer had to save its own audit before opening the draft (`review_indep_first`), it left 0 of 28 (exact one-sided McNemar: p = 0.031 over defects, 5 to 0; p = 0.0625 over drafts, 4 to 0). Recall matched the mechanical union of reviewer and draft (11.33) for +18% output tokens.

   [post-hoc] Eligibility was chosen on the same runs that measure the solo rate, so the solo baseline could be flattered. A held-out estimate (leave one pool run out) does not change the reading. All 28 eligible defects were found by all three `sonnet` pool runs (0 misses in 84 held-out trials). The expected solo miss count is about 0, and at most about 1.9 of 28 at a 95% upper bound. So plain review left more missing than working alone would have (P ≈ 0.04 even at that bound), not only more than committing first.
4. **A strong integrator adds its own ability plus filtering, not integration as such.** The comparison is with a matched counterfactual [post-hoc]: a fresh run of the integrator's model, unioned mechanically with the two inputs, at the same number of turns.
   - The weak model, integrating two lists, fell short of their mechanical union in 2 of 6 cases and dropped 1–2 valid claims each time. It reached 9.67 (as integrator) and 10.0 (as author) against 10.5 for the counterfactual.
   - `sonnet`, integrating two `luna` lists, reached 11, 10, 12 (mean 11.0). That is above the inputs' union (10.33), but level with `sonnet` alone (11.22) and below the counterfactual (11.33). The two defects it found beyond the union are ones it finds on its own.
   - What it added beyond the counterfactual is precision. It kept no invalid claim, where the counterfactual union carried 1.1 per seed (precision 1.00 against 0.96), and it returned 12 claims instead of 27–33.
5. **On the coverage task, a second Agent beats more compute for the same Agent.** Continuing the weak model's own session (`self`) found 0 of the draft's misses, where its own pool rates predicted 1.0. A mechanical union of two independent runs gained +1.11 at the same number of turns.
6. **On the optimization task, interaction matched mechanical selection and did not beat it.**
   - Over six instances, the strong models' 45 interaction runs came out +0.31 points of gap *worse* than "run twice independently and keep the better" (95% CI −0.22 to +1.0; 19 worse, 23 better). The conditions were `self`, a fresh review of the same draft, a review of the other strong model's draft, and a review of a weak draft.
   - Reviewers of a draft of similar quality kept about half its structure and improved it locally. Reviewers of a weak draft discarded it.
   - A weak model given a strong draft returned it unchanged or nearly so: safe, and no better than selection.
   - A hint from the first three instances, that `sonnet` does better starting from a weak model's draft than alone, did not replicate on instances 3–5.

**Practical implication.** Default to parallel independent work.
- Combine by a rule where one exists: best-of-n by an objective, or tests.
- For findings that cannot be checked mechanically, a union keeps every true finding and every false one. A capable model filtering the union adds precision, not recall.
- Use sequential review only with an independent-first protocol.
- Expect no gain where the best single member already saturates. The task characteristics that predict a gain are listed in [What predicts a gain](#what-predicts-a-gain).

## Question and hypotheses

The brief asked when, why and under what conditions multi-agent collaboration produces meaningful advantages over single-agent execution. It named six directions:
- quality at comparable compute;
- heterogeneous complementarity;
- independent versus shared context;
- error propagation, anchoring and integration bias;
- coordination costs and diminishing returns;
- predictive task characteristics.

The pre-registration [prereg] fixed five hypotheses, each allowed to fail:

| | Hypothesis | Verdict |
| --- | --- | --- |
| H1 | Error overlap is lower across models than within a model, and the union or best-of-two gain is larger for cross-model pairs | **Partly supported.** Cross-model unions gained more than same-model ones, but mostly because one member was stronger. Union beyond the better member: luna+luna +0.67, sonnet+luna +0.08. The same blind spot (P4) appeared across vendors. Timetabling: **not supported**. Independent timetables are all structurally different (similarity 0.05–0.085), within a model as much as across, so a same-model best-of-2 already decorrelates (sonnet+sonnet 9.2% → 5.6%). A cross-model pair gains nothing beyond its stronger member (luna+sonnet 9.0% against sonnet alone 9.1%) |
| H2 | A reviewer who sees a draft finds fewer of its misses than the same model finds unaided | **Supported** (audit): sonnet 5/28 inherited, sol 1/6; removed by `review_indep_first` (0/28). [post-hoc] A held-out solo baseline gives about 0 expected misses (95% upper bound 1.9 of 28), so the harm stands against working alone, not only against committing first. On the pre-registered unit (the draft), p = 0.0625; a confirmatory rerun is drafted, not run. Timetabling: no measurable harm. Reviewers keep about half of a comparable draft's structure (similarity 0.42–0.58 against 0.07 between independent runs) and end level with selection. They discard a weak draft (0.05–0.08) and end level with their own solo runs |
| H3 | An integrator does not realize the union; an author-integrator prefers its own draft | **Supported for the weak integrator, refuted for the strong one.** Luna lost 2 of 6; author-integrator dropped the other's unique claim in 1 of 3; sonnet 0 of 9 lost, +2 beyond the union. [post-hoc] The +2 are `sonnet`'s own finds: a fresh `sonnet` run unioned with the inputs matched or beat every integration on recall (11.33 against 11.0). The strong integrator's distinct gain is precision (no invalid claims, against 1.1 per union) |
| H4 | A fresh second run plus mechanical union beats `self` at similar cost on the coverage task, not on the convergent task | **Supported on coverage** (luna `self` +0.0, union +1.11). The convergent task saturated and could not test it. Timetabling: **selection ≥ `self`**. Strong models: `self` − selection +0.13 points (CI −0.33 to +0.70), for about 2× the output tokens. `sonnet`: +3.0 points, worse in 4 of 6 (CI −0.5 to +7.9) |
| H5 | Marginal recall of the n-th independent audit falls with n, faster within a model than across models | **Supported within a model**: luna 9.0 → 10.11 → 10.5 → 10.67; sonnet 11.22 → 11.33 → 11.33. Across models the second member's gain is dominated by its strength |

## Method

### Tasks

All three were frozen before the scored runs [prereg].

- **Implementation (convergent).** A six-section spec:
  - `cron_next`;
  - business days;
  - shell-word splitting;
  - largest-remainder allocation;
  - ranking;
  - path normalisation.

  Hidden tests (346, each tagged with the spec clause it probes) score `solution.py`. `posixpath`, `ntpath`, `shlex` and `os.path` are blocked while scoring. Independent oracles agree with the reference on 11,070 inputs.
- **Audit (disjunctive).** `lib.py` is the reference with 12 seeded defects, 2 per spec section, drawn per seed from 29 validated candidates. A claim is executable: `{function, args, expected}`. It is valid when `expected` equals the reference's value and the seeded lib differs. It *exposes* every seeded defect whose single-defect module differs on those arguments. Recall is the number of defects exposed. No human judgment is needed.
- **Timetabling (optimization).** 180 exams, 15 slots (5 days × 3) and about 2,500 students, with a hard slot-capacity limit:
  - pairwise costs: 100 for a clash, 5 for adjacent slots, 2 for the same day, 1 overnight;
  - a 25 late penalty for large exams.

  Each turn may run programs for at most 60 s each and 3 min in total. Every replay turn gets a fresh allowance, so two turns of an interaction condition have the same allowance as two independent runs. Quality is the gap to the best known cost of the instance. Similarity of two timetables is the Jaccard overlap of their same-slot exam pairs, independent of slot labels.

### Design: pool and replay

1. **Pool.** k independent runs per model and task unit. All ensemble counterfactuals are computed offline from the pool: union of two audits, best of two timetables, same-model and cross-model pairs, the n-th run's marginal gain.
2. **Replay.** Interaction conditions take specific pool outputs as input, chosen by a rule fixed in advance (the draft of model X is X's lowest-index valid pool run). So the input is controlled, and what the acting model does *without* that input is known from its own pool.

| Condition | What the acting Agent gets | What it isolates |
| --- | --- | --- |
| `self` | Its own session, forked and asked to look again or improve | More compute for the same Agent and context |
| `review` | A fresh session, plus one draft (same or other model) | A second Agent with shared context |
| `review_indep_first` | As `review`, but it must save its own audit before reading the draft | Independent reasoning, then sharing |
| `integrate` | A fresh session, plus two independent drafts | Integration by a third party |
| `integrate_own` | Its own session forked, plus another Agent's draft | Integration by an author |

**Matched compute.** Every replay condition is a second turn on top of a draft turn. Its counterfactual uses the same two turns without interaction. For the audit, that is the mechanical union of the draft and one fresh independent run of the acting model. For timetabling, it is the better of the draft and one fresh independent run of the acting model (`cf`), averaged over the acting model's pool runs on that instance, excluding the draft itself.

### Models and isolation

Effort `low` throughout (the user's quota rule).
- **Codex 0.170.0:** memories, plugins, apps, hooks and goals disabled; web search off; workspace-write sandbox.
- **Claude Code 2.1.337:** `-p` with no MCP servers, skills or slash commands, and Bash/Read/Write/Edit/Glob/Grep allowed.

Each run had a fresh folder containing only the task files and its inputs. No run read outside its folder. The user's global `~/.codex/AGENTS.md` was loaded in every Codex run, the same in every condition.

### Quota and void rules

A runner guard started no new Codex run above 70% of the 5-hour window, and none at all above 88% of the weekly window (the user set the stop point at 90%). Claude runs were held above 70% (5-hour) or 90% (7-day) utilization.

Two failures were voided by pre-registered rules and rerun; the voided runs are kept in `raw/void-*`:
- 15 runs cut short by a provider limit (Amendment 1);
- 11 timetabling runs that exceeded 510 s of wall time because the host slept (Amendment 2): 7 in stage 1, and 4 when the lid was closed on the evening of 2026-12-07 (`NOTES.md`). Two audit runs from that evening (`au1/au2-luna-review-sonnet`) also ran long. They were kept, as Amendment 2 provides, because an audit's outcome does not depend on time.

Quota use. The study produced 225 scored runs (and 26 voided). The Codex weekly window went from 0% to 76%, under the 88% cap, so the cap never stopped a run. Claude's 7-day utilization ended at 0.36. A strong-model timetabling turn cost about 0.8–0.9% of the weekly Codex window; an audit turn cost about a tenth of that.

### Deviations from the pre-registration

All are recorded as amendments before the affected runs:
- the implementation task was dropped from replay because it saturated in the pilot (Amendment 1);
- the audit replay was confined to the weak model, where it has headroom (Amendment 1);
- timetabling was added (Amendment 1);
- the Claude arm was added at the user's request (Amendments 3–5);
- timetabling was extended to instances 3–5 with the budget the user raised (Amendment 6).

Two analysis-script fixes were made after the runs:
- the timetabling counterfactual for `self` and same-model review had included the draft among the "fresh" runs, which flattered the interaction;
- the Claude token accounting (Claude's `input` excludes cached reads).

**Post-hoc revisions (2026-12-08, Amendment 7).** These were made after a review of the report. All are exploratory and labelled [post-hoc], and none changes a pre-registered result. For each, the direction it moves the conclusions:

| Revision | What changed | Direction for collaboration |
| --- | --- | --- |
| Precision of the audit's mechanical union (§2) | Unions now report valid and invalid claims and precision. Recall was, and is, counted on valid claims only. A union carries every invalid claim (`luna`+`luna` precision 0.934), and no reference-free check removes them. | **More favourable** to Agent-mediated combination. The claim that mechanical combination captures nearly all of the gain is limited to recall; a filter is needed for precision. |
| Strong integrator's filtering stated as a gain (§4, Summary 4) | Removing every invalid input claim is now listed as the strong integrator's benefit over the union. | **More favourable** to integration by a strong model. |
| Held-out solo baseline for anchoring (§3, H2) | Leave-one-out: 0 solo misses in 84 held-out trials, 95% upper bound 1.9 of 28, against 5 inherited under plain review. | **Unchanged.** The worry was that the bias overstated harm; it does not. Plain review stays worse than working alone on these defects, and the paired 5-against-0 contrast is untouched. |
| Integrator counterfactual (§4, H3, Summary 4) | A fresh run of the integrator's model ∪ the inputs, same turns: `sonnet` 11.33 against 11.0 integrated; `luna` 10.5 against 9.67–10.0. | **Less favourable** on recall: the strong integrator's +2 beyond the union came from its own ability, not from integrating. **More favourable** on precision (1.00 against 0.96). |
| Wording | The one-sentence conclusion, Summary 3–4, the practical implication, What predicts a gain 3, and Practical implications (integrator, objective checks) now separate recall from precision. | Mixed, as above. |
| Table correction (§4) | `sonnet` integrating two `luna` lists: invalid inputs kept, "0 of 2" corrected to "0 of 3" (the inputs' union holds 2 + 1 + 0). | **Slightly more favourable** to the strong integrator. |
| Rerun plan (`AMENDMENT-8-DRAFT.md`) | 32 new drafts (32 Codex and 88 Claude runs) for 80% power on the draft unit, under stated assumptions. | Not run; no effect yet. |

## Results

### 1. Saturation: where a single Agent is already right, a second one can only cost

[run] pilot and pool:
- Implementation: 100% of hidden tests for `sol` and `astra` on every section. `luna` missed one clause of one section.
- Audit: `sol` and `astra` scored 12/12 on every seed, in about 35 s. `sonnet` scored 11.22 (it never found P4). `luna` scored 9.0 (sd 1.15).

With the strong models, interaction could only hold the score or lower it, and it did both:

| Reviewer | Draft | Reviewer alone | After reviewing the draft |
| --- | --- | --- | --- |
| `sol` | `luna` seeds 1–3 | 12, 12 (2 runs) | 12, **11**, 12: kept the draft's A3 miss (negative totals in `allocate`) on seed 2, a defect `sol` finds alone every time |
| `sonnet` | 12 `luna` drafts | 11.22 (9 runs) | **10.92** |

The reverse direction, a weaker reviewer given a stronger draft, neither lost nor gained. `luna` reviewed `sonnet`'s drafts on seeds 1–3 [run]: final recall equalled the draft's (11, 11, 12). It kept every valid claim, added no defect, and kept no invalid claim, at 2,280 output tokens per run. The draft passed through unchanged in substance.

[observed] The strong Codex models made 21 "invalid" claims in all.
- 20 are inputs where the reference itself raises `OverflowError` or `ValueError` (year 9999, a step of 10^60) and the model expected a value.
- 1 is `FRı` (dotless i), which the reference accepts because Python upper-cases `ı` to `I`; `astra` expected a `ValueError`.

All 21 are disputes about the reference's boundary, not misreadings of the spec. The score counts them against the model, and they do not affect recall. The weak models' invalid claims (`luna` 9, `sonnet` 7, two more `sonnet` claims that the lib does not violate) are real mistakes, such as a wrong holiday roll or an off-by-one in a 31-digit allocation.

### 2. Complementarity is error decorrelation, and models share blind spots

[analysis] Audit pool, all pairs of independent runs on the same seed:

| Pair | Single (mean) | Union | Union − better member | P(miss given other missed) | Union: valid / invalid claims [post-hoc] | Union precision [post-hoc] |
| --- | --- | --- | --- | --- | --- | --- |
| luna + luna (18 pairs) | 9.00 | 10.11 | +0.67 | 0.72 | 18.2 / 1.28 | 0.934 |
| sonnet + sonnet (9) | 11.22 | 11.33 | 0.00 | 1.00 | 16.6 / 0.22 | 0.987 |
| sonnet + luna (36) | 10.11 | 11.33 | +0.08 | 0.86 | 19.9 / 0.78 | 0.962 |
| luna + strong Codex (16) | 10.25 | 12.00 | 0.00 | 0.00 | 20.9 / 3.88 | 0.844 |

Precision of single runs, for reference: `luna` 0.939, `sonnet` 0.991, `sol` 0.889, `astra` 0.743.

[post-hoc] Recall counts only defects exposed by *valid* claims. In use there is no reference, so a mechanical union carries the invalid claims as well:
- 78% of `luna`+`luna` unions held at least one invalid claim, and 58% of `sonnet`+`luna` unions.
- None of the invalid claims would be removed by a check that needs no reference, such as dropping a claim whose expectation the audited lib already returns. That check removes 0 of the 21 invalid claims in the independent runs, and 2 of 39 across all audit runs (two `no_difference` claims in replay runs). Telling them apart needs the reference, or judgment.
- Every invalid claim of the strong Codex models is a dispute about the reference's boundary (§1). Their low precision therefore partly reflects the scorer.
- The union's recall gain comes with a small loss of precision, from 0.94 to 0.93 for `luna` pairs.
- The base rate of a miss is 0.25 for `luna` and 0.06 for `sonnet`. Two runs of the same model are far from independent.
- [observed] The two weaker models from different vendors missed the same defect, P4 (`.` path components kept by `normalize_path`), in every run. Within `luna`, C7 (the cron search horizon shortened from 8 years to 4, which skips 29 February 2100) was never found on seeds 1–2.
- A cross-vendor pairing therefore did not decorrelate by itself.
- Diminishing returns (H5): `luna`'s expected recall for the best union of n runs is 9.0, 10.11, 10.50, 10.67. The third and fourth runs add 0.39 and 0.17. `sonnet` saturates at 11.33 after two.
- Timetabling behaves differently: its errors are stochastic, not systematic. Independent solutions are all structurally different, and a same-model best-of-2 already roughly halves the gap (§6). Decorrelation is plentiful within a model, so crossing models adds nothing to it.

### 3. Anchoring: a draft's misses survive review, unless the reviewer commits first

H2 is tested on *eligible* defects: those the draft missed and that the reviewer finds alone in at least 2 of 3 pool runs. [analysis] `anchoring.py`:

| Reviewer, protocol | Drafts | Eligible defects | Left missing (inherited) | Mean recall | Output tokens | Wall |
| --- | --- | --- | --- | --- | --- | --- |
| sonnet, `review` | 12 luna | 28 | **5** (in 4 drafts) | 10.92 | 2,621 | 24 s |
| sonnet, `review_indep_first` | the same 12 | 28 | **0** | 11.33 | 3,095 | 28 s |
| sol, `review` | 3 luna | 6 | 1 | 11.67 | 964 | 32 s |
| sonnet alone (reference) | — | — | — | 11.22 | 2,315 | 21 s |

- All 12 `review_indep_first` runs complied: the event streams show `my_claims.jsonl` written before `colleague_claims.jsonl` was first read.
- The paired difference on the same drafts: 5 defects in 4 drafts were left only under plain review, 0 the other way. Exact one-sided McNemar: p = 0.031 over defects, p = 0.0625 over drafts [analysis]. The pre-registration prefers the draft as the unit, so the protocol effect is strong in direction and borderline in significance at this n.
- `review_indep_first` reached the mechanical union of an independent `sonnet` run and the draft (11.33). Plain review fell below `sonnet` alone.
- [post-hoc] **Held-out solo baseline.** Choosing eligible defects with the same pool runs that measure the reviewer's solo rate would overstate that rate, and so make inherited misses look worse than solo. Leave-one-out re-estimates it: for each draft and each `sonnet` pool run, eligibility is taken from the other two runs, and the miss is scored on the held-out run.
  - 0 misses in 84 held-out trials. All 28 eligible defects (14 distinct defect–seed pairs) were found by all three pool runs; none was found by exactly 2 of 3.
  - Taking the 42 run–defect observations as independent, the 95% upper bound on the solo miss rate is 6.9%, or 1.9 expected misses of 28.
  - The 5 inherited misses exceed that bound: P(≥ 5) = 0.04 at the bound, and smaller at any lower rate.
  - The selection bias is real in principle but does not move this result. Plain review did worse than `sonnet` alone on these defects, and the paired review vs `review_indep_first` comparison (5 against 0), which the bias does not touch, stands as before.
  - On the pre-registered unit it remains p = 0.0625. A confirmatory rerun on new drafts is drafted in `AMENDMENT-8-DRAFT.md` and has not run.
- [inferred] A reviewer who reads a list first audits *the list*, checking and extending it, rather than the code. Committing to one's own audit first restores the independent search. The protocol is a change to the prompt, not a new mechanism.

### 4. Integration: loss depends on who integrates

[analysis] Recall of the integrated list against the mechanical union of its inputs, seeds 1–3:

| Integrator | Inputs | Final vs union | Valid claims dropped | Invalid inputs kept | Defects beyond the union |
| --- | --- | --- | --- | --- | --- |
| luna (fresh) | luna k=0, k=1 | 10 / 10, 9 / 9, **10 / 12** | 2 (seed 3) | 1 of 3 | 0 |
| luna (author, forked) | own k=0 + luna k=1 | **9 / 10**, 9 / 9, 12 / 12 | 1: the *other's* unique claim | 0 of 3 | 0 |
| sonnet (fresh) | luna k=0, k=1 | **11 / 10**, **10 / 9**, 12 / 12 | 0 | 0 of 3 | +1, +1 |
| sonnet (fresh) | luna k=0 + sonnet k=1 | 11 / 11, 11 / 11, 12 / 12 | 0 | 0 | 0 |
| sonnet (author, forked) | own k=0 + luna k=0 | 11 / 11, 11 / 11, 12 / 12 | 0 | 0 | 0 |

- The weak model's integration loss matches H3, including an author dropping the other auditor's unique claim.
- The strong integrator removed every invalid input claim, kept every valid one, and went beyond the union twice.

[post-hoc] **Against a matched counterfactual.** The counterfactual is a fresh independent run of the integrator's own model, unioned mechanically with the same two inputs: the same three turns, no interaction. It is averaged over the integrator's pool runs that were not inputs.

| Integrator, inputs | Final recall (mean) | Inputs' union | Fresh run ∪ inputs | Integrator alone | Invalid claims, final / counterfactual (per seed) | Precision, final / counterfactual | Claims returned, final / counterfactual |
| --- | --- | --- | --- | --- | --- | --- | --- |
| luna, luna k=0 + k=1 | 10, 9, 10 (9.67) | 10.33 | 10.5 | 9.0 | 0.33 / 1.67 | 0.984 / 0.942 | 14.3 / 27.2 |
| luna as author, own k=0 + luna k=1 | 9, 9, 12 (10.0) | 10.33 | 10.5 | 9.0 | 0 / 1.67 | 1.000 / 0.942 | 14.3 / 27.2 |
| sonnet, luna k=0 + k=1 | 11, 10, 12 (11.0) | 10.33 | 11.33 | 11.22 | 0 / 1.11 | 1.000 / 0.963 | 12 / 28.9 |
| sonnet, luna k=0 + sonnet k=1 | 11, 11, 12 (11.33) | 11.33 | 11.33 | 11.22 | 0 / 0.17 | 1.000 / 0.994 | 12 / 25.2 |
| sonnet as author, own k=0 + luna k=0 | 11, 11, 12 (11.33) | 11.33 | 11.33 | 11.22 | 0 / 0.17 | 1.000 / 0.994 | 14.7 / 25.2 |

- **Recall.** No integrator beat the counterfactual. `sonnet`'s lead over the inputs' union (+0.67) equals what its own solo run brings: its integration is level with `sonnet` alone and 0.33 below the counterfactual. All of the strong integrator's recall gain is attributable to its own ability, none to integration.
- **Precision.** Every integrator removed invalid claims that the counterfactual union keeps: `sonnet` all of them (1.1 per seed on the `luna` pair), `luna` most of them. For the strong integrator, this, together with a list half the length, is the measurable value of reading the inputs instead of concatenating them.
- **The weak integrator** paid for its precision with recall: 9.67–10.0 against 10.5.
- [observed] `sonnet`'s author-integration could not show bias here: `luna`'s list held nothing `sonnet` lacked. That cell is uninformative, not negative.
- Error propagation of wrong claims: `sonnet` reviewers kept 3 of 8 invalid draft claims under plain review and 1 of 8 under `review_indep_first`. `sonnet` integrators kept 0 of 3.

### 5. A second Agent against more compute for the same Agent

**Audit, `luna`, the same draft and two turns:**

| Second turn | Recall (seeds 1–3) | Mean | Found of the draft's misses | Output tokens (2nd turn) |
| --- | --- | --- | --- | --- |
| `self` (fork, "look again") | 9, 9, 12 | 10.0 | 0 of 6 (own rates predict 1.0) | 4,610 |
| fresh `luna` `review` | 10, 9, 10 | 9.67 | 1 of 6; dropped 2 valid on seed 3 | 3,039 |
| fresh independent run + mechanical union | — | 10.11 (all pairs) | — | 2,882 |

- `self` changed nothing on seeds 1–2. On seed 3 the draft was already 12/12.
- [observed] A forked session re-reads its own list and confirms it. A fresh session, even of the same model, searches again and finds something.
- The best use of the second turn was the one without interaction, combined mechanically.
- Timetabling: see §6.

### 6. Timetabling: interaction matched selection and did not beat it

Six instances from the same generator. Instances 3–5 were added under Amendment 6 to replicate 0–2. Gap is relative to the best cost any agent run found on the instance.

**Pool** [analysis] `tt.py`:

| Model | Runs | Mean gap | SD | Best of 2 | Output tokens | Wall |
| --- | --- | --- | --- | --- | --- | --- |
| `astra` | 13 | 1.32% | 1.57 | 0.36% | 5,145 | 243 s |
| `sol` | 12 | 2.26% | 1.73 | 1.22% | 6,960 | 242 s |
| `sonnet` | 15 | 9.08% | 5.54 | 5.63% | 2,006 | 66 s |
| `luna` | 9 | 20.5% | 8.05 | 18.9% (3 pairs) | 3,708 | 166 s |

- Every run was feasible. The spread of a single run (SD 1.6–1.7 points for the strong models) is as large as most of the effects below.
- Similarity between independent solutions was 0.05–0.085 for every pair type, within a model as much as across:
  - sol+sol 0.072, sol+astra 0.073;
  - sonnet+sonnet 0.059, luna+sonnet 0.059.

  Each run found a structurally different timetable.
- Best-of-2 within one model roughly halves the gap. A cross-model pair gains nothing beyond its stronger member: luna+sonnet 9.0% against sonnet alone 9.1%, and sol+luna 2.4% against sol alone 2.3%.

**Replay** [analysis] `tt_contrasts.py`. Each cell is one run per instance. "− cf" is the final gap minus the matched best-of-2 counterfactual: negative means the interaction beat selection.

| Acting | Condition | n | Draft gap | Final gap | Final − cf (95% CI) | Worse / better | Unchanged | Similarity to draft | Output tokens | Wall |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| sol | `self` | 6 | 2.5% | 1.3% | +0.09 (−0.66, +1.05) | 2 / 2 | 3 | 0.63 | 15,104 | 249 s |
| sol | review, same | 6 | 2.5% | 1.3% | +0.12 (−0.51, +0.93) | 2 / 3 | 2 | 0.56 | 7,696 | 253 s |
| sol | review, luna | 6 | 18.4% | 2.5% | +0.21 (−1.21, +1.57) | 3 / 3 | 0 | 0.06 | 6,896 | 238 s |
| sol | review, astra | 3 | 2.6% | 1.0% | −0.42 (−1.14, −0.04) | 0 / 3 | 0 | 0.58 | 8,124 | 272 s |
| sol | review, sonnet | 3 | 10.3% | 1.7% | −0.67 (−2.0, +1.98) | 1 / 2 | 0 | 0.19 | 6,979 | 256 s |
| astra | `self` | 6 | 1.8% | 0.6% | +0.16 (−0.35, +0.86) | 2 / 4 | 1 | 0.55 | 12,095 | 276 s |
| astra | review, same | 6 | 1.8% | 0.5% | +0.05 (−0.71, +0.86) | 3 / 3 | 0 | 0.42 | 5,632 | 246 s |
| astra | review, luna | 6 | 18.4% | 3.2% | +1.99 (−0.44, +6.29) | 3 / 3 | 0 | 0.08 | 5,335 | 241 s |
| astra | review, sol | 3 | 3.9% | 1.6% | +0.57 (+0.05, +1.6) | 3 / 0 | 0 | 0.12 | 5,298 | 249 s |
| luna | review, sol | 6 | 2.5% | 2.5% | +0.02 (−0.03, +0.10) | 1 / 2 | 3 | 0.92 | 4,456 | 171 s |
| sonnet | `self` | 6 | 9.7% | 9.0% | +2.97 (−0.47, +7.9) | 4 / 1 | 1 | 0.41 | 2,398 | 111 s |
| sonnet | review, same | 6 | 9.7% | 9.0% | +2.94 (−0.98, +8.2) | 4 / 2 | 2 | 0.40 | 2,019 | 101 s |
| sonnet | review, luna | 6 | 18.4% | 6.3% | −2.40 (−5.8, +1.4) | 2 / 4 | 0 | 0.21 | 2,208 | 78 s |
| sonnet | review, sol | 6 | 2.5% | 2.3% | +0.21 (−0.18, +0.81) | 2 / 2 | 2 | 0.58 | 2,792 | 164 s |

(Gaps and differences in percentage points. Reviews of the other strong model's draft, and `sol` reviewing `sonnet`, ran on instances 0–2 only, to save quota (Amendment 6). "Unchanged" means similarity above 0.99 to the draft.)

What the table shows:
- **Strong models: interaction ≈ selection.** All 45 strong-model interaction runs pooled: +0.31 points against cf (CI −0.22 to +1.0; 19 worse, 23 better). No condition beat selection by more than its own noise. The two cross-model reviews among the strong models point in opposite directions (`sol` reviewing `astra` better 3/3; `astra` reviewing `sol` worse 3/3, both under 0.6 points, n = 3). That is no evidence of complementarity between them.
- **`self` buys nothing over a fresh review of the same draft**: `self` − review +0.04 points, 4 worse and 6 better of 12. It costs about twice the output tokens (12–15 k against 5.6–7.7 k).
- **A comparable draft is kept and polished; a weak draft is discarded.**
  - Reviewers kept about half the structure of a same-quality draft. They improved on it in 4–6 of 6 instances (final − draft −1.1 to −1.3 points), landing where a fresh run plus selection lands.
  - Given `luna`'s draft (18% gap), the strong models rebuilt from scratch (similarity 0.06–0.08). They ended level with their own solo runs: review of luna − solo +1.1 points, 6 worse and 6 better, CI −0.56 to +3.4.
  - [observed] This corrects a reading of instances 0–2, that reviewers warm-start and then anneal far away. That holds for weak drafts only.
- **A weaker reviewer passes a strong draft through.** `luna` returned `sol`'s draft unchanged in 3 of 6 instances and nearly unchanged in the rest (similarity 0.92). `sonnet` adopted `sol`'s draft and polished it slightly (better than the draft in 4 of 6, −0.14 points). In both cases the outcome is the strong model's quality, which choosing the strong model would have given directly.
- **`sonnet` continuing from its own draft did worse than a fresh `sonnet` run plus selection.** By about 3 points, in 4 of 6 instances for both `self` and same-model review. The CIs include 0. [observed] Each `sonnet` turn writes one simulated-annealing script and runs it once or twice. Warm-starting from its own annealed result leaves it in the same basin.
- **Replication mattered.** On instances 0–2, `sonnet` reviewing `luna`'s draft beat `sonnet` alone in 3 of 3 (−6.1 points). On instances 3–5 it did so in 1 of 3. Pooled: −2.7 points, 4 of 6, CI −6.1 to +0.9. The early result was within the noise of single runs, and the report does not claim it.

### 7. Coordination cost

[analysis] Output tokens per second turn, against one more independent turn of the same model:

| Task, acting model | Independent turn | `self` | Review | Review, independent first | Integrate |
| --- | --- | --- | --- | --- | --- |
| Audit, `luna` | 2,882 | 4,610 (+60%) | 3,039 (+5%) | — | 2,658 (−8%); as author 4,646 (+61%) |
| Audit, `sonnet` | 2,315 | 1,830 (−21%, n = 2) | 2,621 (+13%) | 3,095 (+34%) | 2,699 (+17%); as author 652 (−72%) |
| Timetabling, `sol` | 6,960 | 15,104 (+117%) | 6,896–8,124 (≈) | — | — |
| Timetabling, `astra` | 5,145 | 12,095 (+135%) | 5,298–5,632 (≈) | — | — |
| Timetabling, `sonnet` | 2,006 | 2,398 (+20%) | 2,019–2,792 (≈ to +39%) | — | — |

- **A forked session is the expensive way to spend a second turn for the Codex models.** It carries the first turn's whole context. For `luna` and the strong models it produced 1.6–2.4× the output of a fresh turn, for equal or worse quality. `sonnet`'s forks were not more expensive, and were no better.
- **Review costs about the same as one more independent run.** Reading the draft is cheap; the independent-first protocol added 18% over plain review.
- **Latency is the cost the token count hides.** Every interaction condition is sequential: two turns, one after the other, about 500 s for strong-model timetabling. Two independent runs plus selection take one turn's wall time (about 245 s) when run in parallel. At matched quality, the mechanical alternative is about twice as fast.
- **Combining cost nothing** in this harness. A union of executable claims or a minimum over costs is a few lines of code, and no model call. That is the condition under which mechanical combination dominates. Where no such rule exists, the cost moves into an integrator turn, and §4 shows that turn is only as good as the integrator.

## What predicts a gain

Across the three tasks, five characteristics separated the cases where a second Agent paid from those where it did not. They are listed in the order in which they cut off the gain.

1. **Headroom of the best member.** If the strongest available member already saturates the task, nothing can be gained, and interaction can only lose. This held for the implementation task (every model), the audit (both strong Codex models) and, almost, timetabling for `astra` (best-of-2 at 0.36%). It is the most common case for strong models at effort `low` on bounded tasks.
2. **Whether the members' errors are systematic or stochastic.**
   - Audit misses were systematic. Runs of a model shared them (P = 0.72–1.0), and the two weaker vendors shared P4. A second run of the same model barely helps, and only a member without the blind spot helps.
   - Timetabling errors were stochastic. Every run lands in a different basin, so best-of-n within one model already decorrelates, and a different model adds nothing beyond its strength.
   - Which kind of error dominates decides whether "more runs" or "a different member" is the lever.
3. **A cheap, reliable combiner.** Where outputs can be combined by a rule (claims → union; an objective → minimum), mechanical combination captured all of the measured *recall or quality* gain.
   - No reviewer or integrator beat a fresh run of its own model combined mechanically at the same number of turns. The two defects the strong integrator found beyond its inputs' union are ones it finds alone [post-hoc]. On timetabling, interaction never beat selection.
   - With plain sequential review on the audit, interaction subtracted.
   - The qualification [post-hoc]: a union keeps every wrong claim. A union of two weak audits carried 1.3 invalid claims (precision 0.93), and no reference-free check removed them. Where outputs are claims that cannot all be verified mechanically, the rule wins on coverage, and a capable integrator is still needed for precision.
   - Where an objective or tests decide (timetabling), the rule needs no such help.
4. **The relative strength of reader and author.**
   - A weaker reader passes the author's work through (`luna` on `sol` and `sonnet` drafts).
   - A stronger reader mostly redoes the work: the gain is its own strength, and it can still inherit a miss (`sol` kept A3).
   - A comparable reader polishes, ending about where selection ends.
5. **Commitment before exposure.** For a reader on a coverage task, saving its own result before reading the draft removed inherited misses (5 → 0 of 28) for 18% more tokens. It is the one interaction protocol in this study that met the mechanical union.

## Practical implications for Pastey

These are evidence for decisions about Pastey's collaboration features. They are not decisions. The study measured quality on one task at matched compute. It did not measure what Pastey collaborations are mostly used for: dividing separable work, running in parallel, or a second opinion the user wants for trust.

- **Do not present collaboration as a quality booster by default.** For a single bounded task, a strong model alone was as good as any pairing. Two members cost about 2× the tokens, and in sequence about 2× the wall time.
- **When a second opinion is wanted, prefer independent first, then exchange.** Plain sequential review lost defects; committing first removed the loss. In Pastey's terms, a member would record its own result (a summary or artifact entry in the Journal) before its briefing or digest includes a peer's result on the same objective. This is a protocol and briefing-order question, not a new mechanism.
- **Prefer a fresh session to continuing one.** Asking the same session to "look again" found nothing new on the audit and doubled tokens on timetabling. A fresh member, even of the same model, searches again.
- **Pick members for decorrelated errors, and do not assume another vendor provides it.** Two weak models from different vendors shared the same blind spot. A same-model pair helps on stochastic search, not on systematic misses.
- **Put the strongest available model on integration and judgment, and know what it is for.**
  - The weak integrator lost valid claims.
  - The strong one found nothing that its own fresh run, unioned with the inputs, would not have found. What it did contribute was rejecting every wrong claim and halving the list [post-hoc]. Use an integrator to filter and condense findings that no check can verify, not to raise coverage; coverage comes from independent members.
  - A weak reviewer of a strong member's output is a rubber stamp and should not count as verification.
- **Where the task has an objective check (tests, a cost), let the check combine results** rather than a member's reading of another's output. Executable claims are checkable only against a reference. Without one, a union of claims needs a filter, either a capable integrator or the user, before its findings count. This matches the existing direction of Pastey facts over Agent statements in the Journal's evidence bases.

## Limitations

- **Small n.** The audit has three seeds per cell. Timetabling has six instances with one replay run per cell, and three for the cross-strong reviews. Most timetabling contrasts cannot exclude effects of about ±1–3 points, and the single-run spread is of that size. "Indistinguishable from selection" means no effect larger than that was seen. It does not mean the effect is zero.
- **One setting.** Effort `low` for every model (the user's quota rule). Higher effort would shift saturation and headroom, and with them every conclusion that depends on headroom.
- **One-shot interactions.** One draft, one reader, one turn. Multi-round exchange, division of labour, long-horizon work and the message protocol of Pastey's collaborations were not tested. P01–P06 cover those mechanics, not their quality advantage.
- **Synthetic tasks.** Seeded defects from one reference library, one timetabling generator, and best-known costs from agent runs, not a proven optimum. Gaps are relative to those costs.
- **Models.** Three Codex models and one Claude model. The Claude Pro limits kept the Claude arm small (no `review_indep_first` for Codex models, no Claude integrator on timetabling). Every Codex run loaded the user's global `AGENTS.md`, the same in every condition.
- **Time.** Runs were spread over two days. Eleven timetabling runs voided for host sleep were rerun hours later, so provider-side changes over time are not controlled. Within a cell, the conditions ran close together.
- **Observation and cause.** Replay fixes each condition's input, so differences between conditions on the same draft are causal for that draft. The mechanisms offered (reading the list instead of the code, staying in one annealing basin) are read from event streams and labelled [observed] or [inferred]. The design does not isolate them.
- **Post-hoc analyses (Amendment 7).** The union-precision, held-out-baseline and integrator-counterfactual results were requested after the report was written and are exploratory. They reuse the same small samples: three audit seeds, three integrations per cell. The confirmatory anchoring rerun is a draft and has not run.
- **Analysis after the runs.** The timetabling counterfactual was corrected to exclude the draft from the "fresh" runs, and the Claude token accounting was fixed (§Deviations). Both corrections made interaction look less favourable, not more. The Claude Code version was 2.1.337, not the 2.1.332 that Amendment 3 records.

## Revision history

- 2026-12-08, first version after the last run.
- 2026-12-08, post-hoc revisions after review (Amendment 7): union precision, a held-out anchoring baseline, an integrator counterfactual, and a draft confirmatory rerun. Each is listed with the direction it moves the conclusions under [Deviations from the pre-registration](#deviations-from-the-pre-registration).
