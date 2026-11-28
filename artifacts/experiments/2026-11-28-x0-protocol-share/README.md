# X0: how much of P01–P03's token use is the collaboration protocol (2026-11-28)

This analysis only reads existing evidence. It runs no Agents and makes no model calls.

- `x0.py` reads each P-run's native Codex rollout and Claude Code transcript through the in-flight study's parser, `~/research-playgrounds/2026-11-26-inflight-communication/evidence/baseline/traces.py`, which is passed as the script's argument. The traces themselves are kept outside the repository, in `~/research-playgrounds/p0{1,2,3}/evidence/raw/runtime/`.
- `x0.json` is its output, at 4.0 and 3.0 characters per token.

What it measures:
- **Protocol input** is the text Maris wrote into a member's turn: the framing (envelope, note, planning section, briefing, digest, facts, preferences) and the bodies of the messages it delivered.
- **Protocol output** is the `pastey-*` blocks in the member's own replies.
- **Context share** is, for each model call, the protocol text already in the session divided by that call's input (fresh plus cached), summed over all calls.

Totals come from the native usage records and match the P-runs' reported numbers. Protocol tokens are estimated from character counts.

| Run | Context share (Claude / Codex) | If repeated framing lines were sent once |
|---|---|---|
| P01 | 11.3 % / 12.3 % | 6.4 % / 7.4 % |
| P02 | 10.8 % / 10.9 % | 6.4 % / 6.9 % |
| P03 | 10.1 % / 14.0 % | 5.9 % / 8.0 % |
| E01 (one long turn each) | 0.16 % / 0.34 % | — |

- 70–78 % of the framing lines were exact repeats of lines sent earlier to the same session.
- The "sent once" column was computed by an inline variant of `x0.py` that counts each framing line only the first time a session receives it.
- Follow-up: [the note once per version](../../../docs/research/unattended-collaboration.md#x0-follow-up-the-note-once-per-version-2026-11-28).
