#!/usr/bin/env python3
"""One line per run: `summary.py [prefix]`."""
import json, os, sys
EXP = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RAW = os.path.join(EXP, "raw", "runs")
pref = sys.argv[1] if len(sys.argv) > 1 else ""
tot = {}
for rid in sorted(os.listdir(RAW)):
    if not rid.startswith(pref):
        continue
    p = os.path.join(RAW, rid, "result.json")
    if not os.path.exists(p):
        continue
    r = json.load(open(p))
    s, a = r["score"], r["agent"]
    u = a["usage"] or {}
    if r["spec"]["task"] == "audit":
        q = f"recall {s['recall']:2d}/{s['of']} claims {s['claims']:2d} invalid {s['invalid']} found {s['exposed']}"
    elif r["spec"]["task"] == "tt":
        q = f"cost {s.get('cost')} feas {s.get('feasible')} {s.get('reason','')} fail={a['failed']}"
    else:
        q = f"pass {s['passed']:2d}/{s['of']} rand_fail {s['random_failed']} {s['failed_clauses']} {s['load_error'] or ''}"
    print(f"{rid:38s} {a['wall_s']:6.0f}s in {u.get('input',0):7d} out {u.get('output',0):6d} cmd {a['commands']:3d} {q}")
