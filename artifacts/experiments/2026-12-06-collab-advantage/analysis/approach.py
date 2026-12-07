#!/usr/bin/env python3
"""Classify each timetabling run's search method from the commands in its native event stream."""
import json, os, re, sys
EXP = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EV = os.path.expanduser("~/research-playgrounds/2026-12-06-collab-advantage/events")
FEAT = {
    "annealing": r"math\.exp\(|anneal|temperature|\bT\s*\*=|\btemp\b",
    "tabu": r"tabu",
    "kempe": r"kempe",
    "swap_slots": r"swap_slots|permut|perm\(|itertools\.permutations",
    "exam_swap": r"swap",
    "restarts": r"restart|for\s+\w+\s+in\s+range\(\s*\w*\s*\):\s*#?\s*seed|random\.seed\(",
    "greedy_init": r"greedy|dsatur|saturation|largest.?first|sorted\(.*size",
    "ilp_or_exact": r"pulp|ortools|milp|branch.and.bound",
}


def commands(rid):
    p = os.path.join(EV, rid + ".jsonl")
    out = []
    if not os.path.exists(p):
        return out
    for line in open(p):
        try:
            e = json.loads(line)
        except Exception:
            continue
        if e.get("type") == "item.completed" and e["item"].get("type") in ("command_execution", "file_change"):
            out.append(e["item"].get("command") or json.dumps(e["item"].get("changes", "")))
    return out


def classify(rid):
    text = "\n".join(commands(rid))
    f = {k: bool(re.search(v, text, re.I)) for k, v in FEAT.items()}
    f["n_commands"] = len(commands(rid))
    f["code_chars"] = len(text)
    return f


if __name__ == "__main__":
    RAW = os.path.join(EXP, "raw", "runs")
    rows = {}
    for rid in sorted(os.listdir(RAW)):
        if rid.startswith(sys.argv[1] if len(sys.argv) > 1 else "tt"):
            rows[rid] = classify(rid)
            print(rid, {k: v for k, v in rows[rid].items() if v})
