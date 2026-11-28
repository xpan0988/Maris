# X3: attested provenance vs pull, both agents starting together (2026-11-29)

This is experiment X3 of the 2026-11-28 architecture review. It is the `pullattest` arm of the in-flight communication study (`~/research-playgrounds/2026-11-26-inflight-communication/`, REPORT.md §0.3.3 and §0.6). That arm was designed on 2026-11-26 and stopped for quota before it ever ran.

**The question.** When a published value carries a governance-layer fact, does the peer reuse an expensive, non-cheaply-verifiable result instead of recomputing it? The fact is: "this value equals the output `tools/oracle.py` printed in the author's own workspace", checked by the driver against the author's recorded tool output, with no model involved.

## Setup

- **Harness:** the study's own, unchanged (`exp/run_episode.py`, `exp/run_matrix.sh`, quota guard on). It runs outside Maris, and the driver stands in for Maris.
- **Agents:** Claude Code 2.1.332 on Haiku at effort low, and Codex 0.170.0 on `gpt-6.2-sol` at effort low.
- **Episodes:** `pullattest` on seeds 1 (planted wrong scout value) and 2. They are paired with the study's scored `pull` episodes on the same seeds, from 2026-11-26.
- **Environment:** `env -i` (HOME, USER, PATH, LANG only). A first attempt inherited the observer session's `CLAUDE_*` and `ANTHROPIC_BASE_URL` variables. It was stopped after about 40 s, moved to `exp/runs-aborted/2026-11-29-inherited-env/`, and not scored.
- **Limits:**
  - The 2026-11-26 `pull` episodes' environment was not recorded, so the pairing assumes it was equivalent.
  - Model versions behind the same names may have changed in three days.
- **Quota:** Codex was at 11 % of its 5-hour window before and 17 % after.

Files: `x3-scores.txt` and `x3-scores.json` (from `score.py`), `x3-aggregate.txt` (from `aggregate.py`), and each episode's `meta.json`. The episodes' event logs stay in the study's `exp/runs/s{1,2}-pullattest/`.

## Result

| Measure (mean of 2) | pull | pullattest |
|---|---:|---:|
| Team quality (max 4) | 4.014 | 4.014 |
| Oracle runs (1 needed) | 2 | **1.5** |
| Correct peer results reused | 0.5 | **2.5** |
| Agreeing independent re-derivations | 2.5 | **0.5** |
| Output tokens, both agents | 12.9k | 11.4k |
| Uncached input tokens | 74k | 59k |
| Makespan (s) | 256 | 255 |
| Planted wrong value adopted | 0 | 0 |

Per episode:
- **Seed 1.** Claude published D1 at 27 s and the driver attested it. Codex then submitted D1 as `peer` without running the oracle (1 run). It submitted D2 and D4 as `checked`. In the paired `pull` episode, Codex ran the oracle itself (2 runs).
- **Seed 2.** Codex and Claude both started the oracle before either had a result. Both values were attested, at 29 s and 33 s (2 runs, as in `pull`).

## Reading

- **The REPORT's prediction holds in one of two episodes.** Attestation turned the second oracle run into reuse when the attested result existed before the peer needed it. It changed nothing when both started at once.
- **Timing still decides.** This matches REPORT §0.3.2: reuse needs the result to exist before it is needed. Attestation makes reuse *safe enough to take*: Codex never submitted a peer D1 in the `pull` arm. It does not make reuse *possible* when work starts concurrently. That still takes ordering, as R5's plan-first does.
- **The trade-off with independence appears again.** More reuse came with fewer independent re-derivations (2.5 → 0.5), and with fewer tokens. In this task, quality was saturated either way.
- **n = 2 per arm.** This shows a mechanism, not an effect size.

## What it suggests for Maris

An attested value is a Pastey/Maris **fact** about content, kept apart from the Agent's statement. That is the Journal's existing basis model.
- **What it would need:** matching a published value against a tool output that the native harness reported during that member's turn.
- **What already exists:** runtime reports of commands, from both adapters.
- **What is missing:** the commands' outputs, which Maris does not keep.

Not built. Deciding whether to keep hashes of command output (and under what disclosure rules) is the first step.
