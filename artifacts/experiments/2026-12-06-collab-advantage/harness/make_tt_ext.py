#!/usr/bin/env python3
"""Timetabling extension, instances 3-5 (PREREG Amendment 6).

pool:   sol k=0,1; astra k=0,1; luna k=0 (Codex); sonnet k=0,1 (Claude), ordered by instance.
replay: draft of model X = X's valid pool run with the lowest index (outcome-independent).
        R in {sol, astra}: self, review-R, review-luna; luna-review-sol;
        sonnet: self, review-sonnet, review-sol, review-luna.
"""
import json, os, sys
EXP = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RAW = os.path.join(EXP, "raw", "runs")
M = {"sol": "gpt-6.2-sol", "astra": "gpt-6.2-astra", "luna": "gpt-5.6-luna", "sonnet": "claude-sonnet-5-5"}
UNITS = (3, 4, 5)
POOL_K = {"sol": 2, "astra": 2, "luna": 1, "sonnet": 2}


def draft(u, m):
    for k in range(6):
        p = os.path.join(RAW, f"tt{u}-{m}-indep-{k}", "result.json")
        if os.path.exists(p) and json.load(open(p))["score"].get("feasible"):
            return f"tt{u}-{m}-indep-{k}"
    return None


def pool():
    return [{"id": f"tt{u}-{m}-indep-{k}", "task": "tt", "unit": u, "cond": "indep", "model": M[m]}
            for u in UNITS for k in range(2) for m in M if k < POOL_K[m]]


def replay():
    plan = []
    for u in UNITS:
        d = {m: draft(u, m) for m in M}
        def add(rid, cond, m, src):
            if src:
                plan.append({"id": rid, "task": "tt", "unit": u, "cond": cond, "model": M[m], "src": [src]})
        for r in ("sol", "astra"):
            add(f"tt{u}-{r}-self", "self", r, d[r])
            add(f"tt{u}-{r}-review-{r}", "review", r, d[r])
            add(f"tt{u}-{r}-review-luna", "review", r, d["luna"])
        add(f"tt{u}-luna-review-sol", "review", "luna", d["sol"])
        add(f"tt{u}-sonnet-self", "self", "sonnet", d["sonnet"])
        for dm in ("sonnet", "sol", "luna"):
            add(f"tt{u}-sonnet-review-{dm}", "review", "sonnet", d[dm])
    return plan


if __name__ == "__main__":
    which = sys.argv[1]
    plan = pool() if which == "pool" else replay()
    json.dump(plan, open(os.path.join(EXP, "harness", f"plan-tt-ext-{which}.json"), "w"), indent=0)
    print(len(plan), "runs")
