"""X0 on P01-P04: protocol share of context, repeated framing, and protocol health.

Usage: python3 x0_compare.py <dir of traces.py> <x0.py dir> run [run ...]
"""
import json, re, sys
sys.path.insert(0, sys.argv[1]); sys.path.insert(0, sys.argv[2])
from traces import Run  # noqa: E402
import x0  # noqa: E402

MARK = ("[Pastey", "[Maris")


def framing_repeats(events):
    seen, rep, tot = set(), 0, 0
    for e in sorted(events, key=lambda e: e["t"]):
        if e["kind"] == "input" and any(m in e["text"] for m in MARK):
            for line in x0.MSG.sub("", e["text"]).split("\n"):
                tot += len(line) + 1
                if line.strip() and line in seen:
                    rep += len(line) + 1
                seen.add(line)
    return rep, tot


def health(run):
    j = run.journal
    kinds = lambda t: [e for e in j if e["body"].get("type") == t]
    refused = [e for e in kinds("attention") if "did not take" in e["body"].get("text", "")]
    return {
        "entries": len(j),
        "turns": {m: sum(1 for e in kinds("turn") if e.get("member") == m) for m in ("claude", "codex")},
        "agent_messages": sum(1 for e in kinds("message") if e["body"].get("from") in ("claude", "codex")),
        "summaries": len(kinds("summary")),
        "plan_proposals": len(kinds("plan_proposed")),
        "plan_progress": len(kinds("plan_progress")),
        "refused_blocks": len(refused),
        "attentions": len(kinds("attention")),
    }


rows = {}
for name in sys.argv[3:]:
    run = Run(name)
    for m in ("claude", "codex"):
        a = x0.analyse(run, m, 4.0)
        rep, tot = framing_repeats(run.events[m])
        ins = [e["text"] for e in run.events[m] if e["kind"] == "input" and any(k in e["text"] for k in MARK)]
        a.update({
            "prompts": len(ins),
            "full_notes": sum("[End of Maris note]" in t or "[End of Pastey note]" in t for t in ins),
            "reminders": sum("note you were given earlier still holds" in t for t in ins),
            "framing_repeat_pct": 100 * rep / tot if tot else 0,
            "mean_prompt_chars": sum(map(len, ins)) / len(ins) if ins else 0,
        })
        rows[f"{name}/{m}"] = a
    rows[f"{name}/health"] = health(run)
print(json.dumps(rows, indent=1))
print()
print(f"{'run/member':14}{'prompts':>8}{'full':>5}{'remind':>7}{'meanPrompt':>11}{'repeat%':>8}{'ctx%':>7}{'newIn%':>7}{'out%':>6}{'fresh':>8}{'cached':>9}{'out':>7}")
for k, v in rows.items():
    if k.endswith("/health"):
        continue
    print(f"{k:14}{v['prompts']:8}{v['full_notes']:5}{v['reminders']:7}{v['mean_prompt_chars']:11.0f}{v['framing_repeat_pct']:8.0f}{100*v['ctx_share']:7.1f}{100*v['new_in_share']:7.1f}{100*v['out_share']:6.1f}{v['fresh_in']:8}{v['cached_in']:9}{v['out']:7}")
for k, v in rows.items():
    if k.endswith("/health"):
        print(k, json.dumps(v))
