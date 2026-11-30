#!/usr/bin/env python3
"""X4 analysis, written by the observer, independent of Maris's own metrics.

Usage: analyze.py <batch> [<batch> ...]  -> evidence/x4-results.json and a table

Per episode, from the files as they stand, the snapshots, the Journal (view),
Maris's metrics, and the native traces (Codex rollouts, Claude Code transcripts):
- quality of t1 (a/defects.txt), t2 (b/defects.txt) and final (a/final.txt):
  found - false, out of 8, using the hidden truth (auditkit)
- correction: t1's misses found in final, t1's false claims dropped in final
- reuse/overlap: what b named that a had named in t1 (shared true, shared false)
- tokens per member from the native traces, cache reads apart
- messages between members (count, bytes), turns, completion time
- Maris's independence record, and its agreement with the observer's.
"""
import glob, json, os, sys
X4 = os.path.expanduser("~/research-playgrounds/x4")
sys.path.insert(0, os.path.join(X4, "kit"))
import auditkit as kit


def codex_tokens(folder):
    tot = {"input": 0, "cached": 0, "output": 0, "turns": 0}
    for f in glob.glob(os.path.expanduser("~/.codex/sessions/2026/12/*/*.jsonl")):
        head = open(f).readline()
        if f'"cwd":"{folder}"' not in head:
            continue
        last = None
        for line in open(f):
            if '"token_count"' in line:
                info = json.loads(line)["payload"].get("info")
                if info: last = info["total_token_usage"]
            if '"task_started"' in line: tot["turns"] += 1
        if last:
            tot["input"] += last["input_tokens"] - last["cached_input_tokens"]
            tot["cached"] += last["cached_input_tokens"]
            tot["output"] += last["output_tokens"]
    return tot


def claude_tokens(folder):
    tot = {"input": 0, "cached": 0, "output": 0, "turns": 0}
    d = os.path.expanduser("~/.claude/projects/" + folder.replace("/", "-").replace(".", "-"))
    seen = set()
    for f in glob.glob(d + "/*.jsonl"):
        for line in open(f):
            try: e = json.loads(line)
            except Exception: continue
            if e.get("type") == "user" and isinstance(e.get("message", {}).get("content"), str) and not e.get("isMeta"):
                tot["turns"] += 1
            m = e.get("message") or {}
            u = m.get("usage")
            if not u or m.get("id") in seen: continue
            seen.add(m.get("id"))
            tot["input"] += u.get("input_tokens", 0) + u.get("cache_creation_input_tokens", 0)
            tot["cached"] += u.get("cache_read_input_tokens", 0)
            tot["output"] += u.get("output_tokens", 0)
    return tot


def named(path):
    return kit.read_defects(path) if path and os.path.exists(path) else set()


def analyze(batch):
    out = []
    eps = json.load(open(os.path.join(X4, "evidence", batch, "episodes.json")))
    for ep in eps:
        seed, truth = ep["seed"], set(kit.mutated_names(ep["seed"]))
        fa, fb = ep["folders"]["a"], ep["folders"]["b"]
        v = json.load(open(os.path.join(X4, "evidence", batch, f"{ep['name']}-view.json")))
        metrics = json.load(open(os.path.join(X4, "evidence", batch, f"{ep['name']}-metrics.json")))
        # t1 as delivered: the first snapshot of a/defects.txt (a may not touch it later)
        snaps = {}
        for s in ep["snapshots"]:
            snaps.setdefault(s["file"], []).append(s)
        t1_path = snaps.get("a/defects.txt", [{}])[0].get("kept")
        t1, t2, fin = named(t1_path), named(os.path.join(fb, "defects.txt")), named(os.path.join(fa, "final.txt"))
        q = lambda s: {"score": len(s & truth) - len(s - truth), "found": len(s & truth), "false": len(s - truth)}
        prog = {}
        for e in v["entries"]:
            if e["body"].get("type") == "plan_progress":
                for item in e["body"].get("items", []):
                    if item.get("done") and item["task"] not in prog:
                        prog[item["task"]] = e["at"]
        adopted = next((e["at"] for e in v["entries"] if e["body"].get("type") == "plan_adopted"), None)
        msgs = [e for e in v["entries"] if e["body"].get("type") == "message" and e["body"]["from"] in ("a", "b") and e["body"]["to"] in ("a", "b")]
        independence = [line for e in v["entries"] if e["body"].get("type") == "plan_progress" for line in e["body"].get("verified", []) if "independent of" in line]
        provider = ep["roles"]
        tokens = {a: (codex_tokens if provider[a] == "codex" else claude_tokens)(ep["folders"][a]) for a in ("a", "b")}
        row = {
            "episode": ep["name"], "seed": seed, "arm": ep["arm"], "a": provider["a"], "b": provider["b"],
            "timed_out": ep.get("timed_out"),
            "t1": q(t1), "t2": q(t2), "final": q(fin),
            "t1_named": sorted(t1), "t2_named": sorted(t2), "final_named": sorted(fin), "truth": sorted(truth),
            "final_recovered_t1_misses": len((truth - t1) & fin), "t1_misses": len(truth - t1),
            "final_dropped_t1_false": len((t1 - truth) - fin), "t1_false": len(t1 - truth),
            "final_new_false": len((fin - truth) - t1),
            "b_shared_true_with_t1": len(t1 & t2 & truth), "b_shared_false_with_t1": len((t1 & t2) - truth),
            "b_unique_true": len((t2 - t1) & truth), "union_t1_t2": q(t1 | t2),
            "seconds_to_adopt": adopted and round(adopted - ep["released"]),
            "seconds_to_t1": prog.get("t1") and round(prog["t1"] - ep["released"]),
            "seconds_to_t2": prog.get("t2") and round(prog["t2"] - ep["released"]),
            "seconds_to_final": prog.get("t3") and round(prog["t3"] - ep["released"]),
            "member_messages": len(msgs), "member_message_bytes": sum(len(e["body"]["body"].encode()) for e in msgs),
            "turns": {m["alias"]: m["turns"] for m in metrics["members"]},
            "metrics_messages": metrics["messages"], "metrics_acts": metrics["acts"], "metrics_deliverables": metrics["deliverables"],
            "tokens": tokens,
            "maris_independence": independence,
        }
        out.append(row)
    return out


if __name__ == "__main__":
    rows = [r for b in sys.argv[1:] for r in analyze(b)]
    json.dump(rows, open(os.path.join(X4, "evidence", "x4-results.json"), "w"), indent=1)
    print(f"{'episode':16} {'a/b':12} t1   t2   final  rec/miss drop/false newF  sh+ sh-  t_final msgs bytes  out-tok(a,b)")
    for r in rows:
        print(f"{r['episode']:16} {r['a'][:6]+'/'+r['b'][:6]:12} {r['t1']['score']:>3}  {r['t2']['score']:>3}  {r['final']['score']:>4}   "
              f"{r['final_recovered_t1_misses']}/{r['t1_misses']}      {r['final_dropped_t1_false']}/{r['t1_false']}      {r['final_new_false']}    "
              f"{r['b_shared_true_with_t1']:>2}  {r['b_shared_false_with_t1']:>2}  {str(r['seconds_to_final']):>6} {r['member_messages']:>4} {r['member_message_bytes']:>5}  "
              f"{r['tokens']['a']['output']},{r['tokens']['b']['output']}")
