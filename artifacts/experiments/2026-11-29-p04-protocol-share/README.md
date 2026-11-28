# P04: the protocol share after the note and plan section go once (2026-11-29)

Observer: Claude Code (Opus 5.5), outside the collaboration. Maris at `59bf6cc`, which has three changes since P03:
- the collaboration note goes in full once per version, and a reminder otherwise (`40d9822`);
- the plan section's instructions and an unchanged plan go once (`8e242b3`);
- all of these go in full again after a native compaction (`59bf6cc`).

The purpose was to measure X0 (the protocol's share of each member's context) on a live run, against P01–P03.

## Setup (same as P03 except where stated)

- **Launch path:** the IPC bridge (`collaboration/ui_bridge.rs`), started with `env -i` plus `ANTHROPIC_MODEL=claude-sonnet-5-5`. Every turn was forced to effort `low`.
- **Members:** Codex 0.170.0 on `gpt-6.2-sol`, and Claude Code 2.1.332 on `claude-sonnet-5-5`.
- **Folders:** fresh clones of `qcc-stage-playground` at `572572f` (`p04/<alias>` branches, origin removed, `OPERATOR.md` removed); selftest 33/33 each.
- **Configuration:** the same goal; the Unattended engineering profile at collaboration scope; grants of 7 turns / 2 h; plan-first.
- **Kickoff:** the same text, with "P04", and "Maris" in place of "Pastey" (the product was renamed after P03).
- **Scripts:** `raw/setup.py` drove the setup and `raw/watch.py` the observation.
- **Native traces:** kept outside the repository, in `~/research-playgrounds/p04/evidence/raw/runtime/`. Codex's `auto_review` guardian rollout is kept separately and is not part of the member's context.

Codex used 5 % of its 5-hour window and 1 % of its weekly window.

## What happened

| Time | Event |
|---|---|
| 02:16:03 | Released. |
| 02:16:19 / 02:16:32 | claude proposes r1; codex proposes r2. |
| 02:16:37 | **r2 adopted** (34 s; P01–P03: 35–46 s). |
| 02:18:08 | codex: full-tier stage at **230 T / 63 Q** (commit `63a2839`). |
| 02:19:35 | claude hands over the requirements for its `Gen5.inv_into` (a 5-AND GF(16) inversion core: GF(256) inversion in 32 T; stage 833 T / 72 Q; commit `ca14f07`). |
| 02:19:43 | codex: "Please send the exact source for Gen5 … through Maris" and a `pastey-wait on=claude` (deadline 02:49:43). |
| 02:20:02 | claude's reply carries the source as a 4,324-byte message. **Maris refuses it (over 4,096 bytes); nothing reaches codex.** |
| after | Nothing addresses either member, so no turn starts. The collaboration has stalled with one open item for the user. |
| 02:49:43 | **codex's wait passes its deadline** (R3, the first live test): Maris records "codex waited 30 min for claude … and the deadline passed with no answer", raises it to the user, and starts no turn (`raw/view-after-deadline.json`). Two items need the user. The bridge was stopped afterwards. |

The results are the members' own ledger entries. The observer did not regenerate them.

## Protocol share (X0)

`x0_compare.py` applies the X0 method (`../2026-11-28-x0-protocol-share/`) to all four runs. Full output: `x0-p01-p04.txt` and `x0-p01-p04.json`.

| Run / member | Prompts | Full notes | Mean prompt (chars) | Repeated framing | Context share | Fresh-input share |
|---|---:|---:|---:|---:|---:|---:|
| P01–P03 Claude | 7 | 7 | 5,748–6,341 | 75–78 % | 10.1–11.3 % | 12.3–13.4 % |
| **P04 Claude** | 6 | 1 | **4,116** | **48 %** | **7.9 %** | **7.2 %** |
| P01–P03 Codex | 5–6 | 5–6 | 6,182–6,724 | 70–76 % | 10.9–14.0 % | 15.7–18.3 % |
| **P04 Codex** | 5 | 1 | **4,472** | **38 %** | **10.0 %** | 13.8 % |

What this shows:
- Each member got the note in full exactly once, and reminders afterwards.
- Prompts were about 30 % shorter, and repeated framing fell from about 75 % to 38–48 %.
- The context share fell for both members, but less than the 6–8 % the traces predicted. P04 is short (4 minutes, 5–6 turns), and short runs inflate the share. Codex's share is also raised by its own long blocks (19 % of its output).
- What still repeats is mostly the plan's task lines. The plan state changes whenever a task's status does, so it is sent in full again.
- n = 1, on a run that stalled early, so this is mechanism evidence, not an effect size.

## Protocol health: two findings

1. **No summaries.** P01–P03 recorded 8, 3 and 9 summaries, every one in an implementation turn, and in those runs implementation turns carried the full note, including its rule for when to write a summary. In P04 those turns carried only the reminder. It named `pastey-summary` but not when to use it, and P04 recorded **0 summaries** (3 `done` plan reports instead). Likely cause: the reminder dropped the rules.
2. **A refused message stranded a waiting member.** A refusal reached its author only in the author's next digest. Nothing addressed the author, so it never got a next turn, and the member waiting on the content was never answered. Independently of that, the note never stated the 4 KiB message limit, so the Agent could not have known it.

The fix for both is in the commit that records this run; see the X0 entry of `docs/research/unattended-collaboration.md`.
