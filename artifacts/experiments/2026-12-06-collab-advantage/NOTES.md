# Observer notes (chronological, written during the runs)

- 2026-12-06 18:00 Pilot: impl saturated for all three Codex models; audit saturated for sol/astra (12/12 in ~35 s, reading lib.py against SPEC.md; no reads outside the folder). Their "invalid" claims are reference-boundary inputs (year 9999 overflow, 10^70-digit steps), not mistakes.
- 18:24 The timetabling pool used 77% of Codex's 5-hour window; the limit cut 15 runs (void). Strong Codex timetabling runs use ~0.4-1.2 M input tokens (mostly cached) per turn.
- 18:45 Observer's SA (8-20 min, restarts) is 2-7% worse than strong agents' 3-minute solutions: best known comes from agent runs.
- Overnight: host slept / lost network; 7 timetabling runs void (wall > 510 s). Keep-awake requested.
- 2026-12-07 10:40 Audit pool: luna's misses are concentrated (P4, C7 never found on seeds 1-2), P(miss | other run missed) = 0.72 vs base 0.25.
- 10:55 Claude arm (Pro): sonnet audit 11/12, misses P4 every time (as luna does); sonnet timetabling stops after ~60 s instead of using the 3-minute allowance.
- 11:05 Anchoring in audit review: A3 missing from luna's seed-2 draft stayed missing under both strong reviewers (sol, sonnet), though each finds A3 alone every time.
- 11:15 Timetabling reviewers seed their search with the colleague's timetable and then anneal far from it (final similarity to the draft ~ that of independent runs). Similarity cannot detect use of a draft here; read the event streams instead. Weak reviewers (luna) given a strong draft return it unchanged (similarity 0.86-1.0); self-continuations of an already good draft return it unchanged.

## 2026-12-07 12:48 budget raised by the user

The user set the stopping point at 90% of quota. The resume cap for the Codex weekly window goes from 46% to 90%, and the Claude 7-day hold from 0.6 to 0.9. The 5-hour guards are unchanged: they only pace runs and prevent rate-limit voids.

- 2026-12-07 21:00 The host slept with its lid closed on battery from before the 17:57 Codex reset until 20:58 (pmset log: Maintenance Sleep / DarkWake). The keep-awake hold prevents idle sleep only. Runs started in a dark wake at 18:45 stalled. tt0- and tt1-sol-review-sonnet are void under Amendment 2 and will be rerun. The audit runs au1- and au2-luna-review-sonnet finished with long walls and are kept, as Amendment 2 allows for audit runs.

## 2026-12-08 04:56: extension finished

The last resume pass started at the 04:47 Codex reset and ran tt5's seven Codex replays; `EXT DONE` at 04:56, 33 of 33 extension replays scored, no new voids after 21:05 on 2026-12-07. Final quota: Codex weekly 76% (cap 88%, never reached), Claude 7-day 0.36. Pooled over instances 0–5, the instance 0–2 hint that `sonnet` gains from a `luna` draft did not replicate (1 of 3 on instances 3–5).
