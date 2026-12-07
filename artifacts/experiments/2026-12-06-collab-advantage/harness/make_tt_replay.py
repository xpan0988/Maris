#!/usr/bin/env python3
"""Replay plan for the timetabling task (PREREG Amendment 1).

Draft of model X on instance u: X's valid pool run with the lowest index k
(outcome-independent). For reviewer R in {sol, astra}: self (fork of R's draft),
review of R's own draft in a fresh session, review of the other strong model's
draft, review of luna's draft; plus luna reviewing sol's draft.
"""
import json, os, random
EXP = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RAW = os.path.join(EXP, "raw", "runs")
M = {"sol": "gpt-6.2-sol", "astra": "gpt-6.2-astra", "luna": "gpt-5.6-luna"}


def draft(u, m):
    for k in range(6):
        p = os.path.join(RAW, f"tt{u}-{m}-indep-{k}", "result.json")
        if os.path.exists(p) and json.load(open(p))["score"].get("feasible"):
            return f"tt{u}-{m}-indep-{k}"
    raise SystemExit(f"no valid draft for {u} {m}")


def main():
    plan = []
    for u in (0, 1, 2):
        d = {m: draft(u, m) for m in M}
        for r, other in (("sol", "astra"), ("astra", "sol")):
            plan.append({"id": f"tt{u}-{r}-self", "task": "tt", "unit": u, "cond": "self", "model": M[r], "src": [d[r]]})
            for dm in (r, other, "luna"):
                plan.append({"id": f"tt{u}-{r}-review-{dm}", "task": "tt", "unit": u, "cond": "review", "model": M[r], "src": [d[dm]]})
        plan.append({"id": f"tt{u}-luna-review-sol", "task": "tt", "unit": u, "cond": "review", "model": M["luna"], "src": [d["sol"]]})
    random.Random(7).shuffle(plan)
    json.dump(plan, open(os.path.join(EXP, "harness", "plan-tt-replay.json"), "w"), indent=0)
    print(len(plan), "runs; drafts:", {u: {m: draft(u, m) for m in M} for u in (0, 1, 2)})


if __name__ == "__main__":
    main()
