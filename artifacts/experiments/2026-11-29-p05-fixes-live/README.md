# P05: P04's fixes in a live run (2026-11-29)

Observer: Claude Code (Opus 5.5), outside the collaboration. Maris at `7874d5f`. That commit keeps the rules in the note's reminder, states the block bounds in the note, and wakes the author of a refused block. Everything else was as in P04 (`../2026-11-29-p04-protocol-share/`):
- the IPC bridge, effort `low`;
- Codex 0.170.0 on `gpt-6.2-sol`, and Claude Code 2.1.332 on `claude-sonnet-5-5`;
- fresh clones at `572572f`; the same goal, profile, grants (7 turns / 2 h) and plan-first;
- the kickoff with "P05".

Codex used 6 % of its 5-hour window (11 % in total by the end), and 1 % of its weekly window. Native traces are kept outside the repository, in `~/research-playgrounds/p05/evidence/raw/runtime/`.

## What happened

- **Release and plan:** released at 02:56:03; **r2 adopted at 02:56:37** (34 s). Nobody intervened afterwards.
- **Work:** 13 Agent messages, the largest 3,934 bytes, all within the bound, so none was refused for size. Results crossed both ways and were reproduced byte for byte, by the members' own statements:
  - claude reproduced codex's 203 T / 63 Q, 99 T / 68 Q and 99 T / 71 Q;
  - codex reproduced claude's 873 T / 69 Q and the combined 171 T / 61 Q.
- **New point:** codex also reported **135 T / 61 Q**. If confirmed, it lies on the P01–P05 Pareto front between P01's (99 T, 65 Q) and P03's (141 T, 59 Q). The observer has not regenerated any of these.
- **End:** at 03:03:28 and 03:03:46, each member's last message was 5 messages deep, over the hop limit of 4, and was not delivered. The collaboration then went quiet: 7 min 43 s of activity. Grants still had turns left. The hop limit, not a stall or a budget, ended the run.

## Did the fixes hold?

| Fix | Exercised? | Evidence |
|---|---|---|
| Rules kept in the reminder | **Yes** | **7 summaries**, against 0 in P04 and 3–9 in P01–P03. Every implementation turn carried the reminder, not the note. |
| Bounds stated in the note | Yes, indirectly | No message was refused for size; the largest was 3,934 bytes (P04: 4,324, refused). |
| A refused block wakes its author | No | The only refusal was a stale plan acceptance. That one is deliberately told only to its author and wakes nobody. The fix rests on `collaboration::tests::a_refused_message_wakes_its_author_once_so_a_waiting_member_is_not_stranded`. |

## Protocol share (X0)

`x0-p01-p05.txt` and `.json` come from `../2026-11-29-p04-protocol-share/x0_compare.py`. The framing column splits the context share in proportion to characters, so it is approximate.

| Run | Context share (Claude / Codex) | Of which Maris's framing | Of which message bodies and blocks |
|---|---|---|---|
| P01–P03 | 10.1–11.3 % / 10.9–14.0 % | 6.8–7.8 % / 7.4–9.0 % | 3.2–3.5 % / 3.6–4.9 % |
| P04 | 7.9 % / 10.0 % | 4.1 % / 5.8 % | 3.7 % / 4.2 % |
| **P05** | **9.2 % / 11.6 %** | **4.0 % / 5.0 %** | **5.2 % / 6.6 %** |

- **Framing:** Maris's own framing is about half of what it was in P01–P03.
- **Total:** the total share barely fell in P05, because the members exchanged more content: generators and source bundles, which made blocks 22 % of Codex's output. That is the communication itself.
- **Repetition:** repeated framing was 49–50 %, mostly the plan's task lines and the envelope.
- **Sample:** n = 2 runs after the change.

## Observations for later

- **The hop limit ended a productive exchange.** Its original purpose (M2) was to bound loops between members that always reply. Here it cut off two members that were reproducing each other's results with no human involved. A progress-aware bound, such as R3's pause on turns that change nothing, might fit better. Not changed: this needs a product decision.
- **Committed artifacts still can't cross clones.** claude: "Reproduce from the recipe in the message, since I can't read codex's commit." Source went through messages, close to the 4 KiB bound.
