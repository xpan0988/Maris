#!/usr/bin/env python3
"""Timetabling analysis: `tt.py [--json out]`. Pilot runs excluded.

Costs are compared within instance. `gap` is cost / best-known - 1, best-known being
the lowest feasible cost seen for that instance anywhere (observer solver or any run).
Similarity of two timetables: Jaccard overlap of their same-slot exam pairs, which
does not depend on slot labels.
"""
import itertools, json, os, random, statistics as st, sys
from collections import defaultdict
EXP = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RAW = os.path.join(EXP, "raw", "runs")
TAG = {"gpt-6.2-sol": "sol", "gpt-6.2-astra": "astra", "gpt-5.6-luna": "luna", "claude-sonnet-5-5": "sonnet"}


def load():
    runs = {}
    for rid in os.listdir(RAW):
        p = os.path.join(RAW, rid, "result.json")
        if rid.startswith("tt") and os.path.exists(p):
            runs[rid] = json.load(open(p))
    return runs


def best_known(runs):
    best = defaultdict(lambda: float("inf"))
    for f in os.listdir(os.path.join(EXP, "raw", "ttref")):
        if f.endswith(".json"):
            d = json.load(open(os.path.join(EXP, "raw", "ttref", f)))
            u = int(f.split("-")[1])
            best[u] = min(best[u], d["result"]["cost"])
    for r in runs.values():
        s = r["score"]
        if s.get("feasible"):
            best[r["spec"]["unit"]] = min(best[r["spec"]["unit"]], s["cost"])
    return dict(best)


def cost(r):
    s = r["score"]
    return s["cost"] if s.get("feasible") else None


def coslot(tt):
    by = defaultdict(list)
    for e, s in enumerate(tt):
        by[s].append(e)
    return {(a, b) for g in by.values() for a, b in itertools.combinations(sorted(g), 2)}


def sim(t1, t2):
    a, b = coslot(t1), coslot(t2)
    return len(a & b) / len(a | b) if a | b else 1.0


def mean(xs):
    xs = [x for x in xs if x is not None]
    return sum(xs) / len(xs) if xs else None


def boot(xs, n=4000):
    xs = [x for x in xs if x is not None]
    if len(xs) < 2:
        return None
    rng = random.Random(3)
    ms = sorted(mean([rng.choice(xs) for _ in xs]) for _ in range(n))
    return [round(ms[int(.025 * n)], 4), round(ms[int(.975 * n)], 4)]


def tok(r):
    """(output, uncached input, total input). Codex `input` includes cached reads; Claude's excludes them."""
    u = r["agent"]["usage"] or {}
    if r["agent"].get("provider") == "claude":
        return u.get("output", 0), u.get("input", 0), u.get("input", 0) + u.get("cached", 0)
    return u.get("output", 0), u.get("input", 0) - u.get("cached", 0), u.get("input", 0)


def main():
    runs = load()
    best = best_known(runs)
    gap = lambda r: (cost(r) / best[r["spec"]["unit"]] - 1) if cost(r) is not None else None
    out = {"best_known": best}
    pool = defaultdict(list)
    for r in runs.values():
        if r["spec"]["cond"] == "indep":
            pool[(TAG[r["spec"]["model"]], r["spec"]["unit"])].append(r)
    models = sorted({m for m, _ in pool}, key=lambda m: list(TAG.values()).index(m))
    units = sorted({u for _, u in pool})
    # per model
    pm = {}
    for m in models:
        rs = [r for u in units for r in pool[(m, u)]]
        gaps = [gap(r) for r in rs]
        pm[m] = {"runs": len(rs), "infeasible": sum(g is None for g in gaps), "gap_mean": round(mean(gaps), 4),
                 "gap_sd": round(st.pstdev([g for g in gaps if g is not None]), 4),
                 "out_tokens": round(mean(tok(r)[0] for r in rs)), "uncached_in": round(mean(tok(r)[1] for r in rs)),
                 "wall_s": round(mean(r["agent"]["wall_s"] for r in rs)),
                 "per_unit_gaps": {u: [round(gap(r), 4) if gap(r) is not None else None for r in pool[(m, u)]] for u in units}}
    out["per_model"] = pm
    # pairs: best of two, similarity
    pairs = {}
    for m1, m2 in itertools.combinations_with_replacement(models, 2):
        rows = []
        for u in units:
            a, b = pool[(m1, u)], pool[(m2, u)]
            for x, y in (itertools.combinations(a, 2) if m1 == m2 else itertools.product(a, b)):
                gx, gy = gap(x), gap(y)
                if gx is None or gy is None:
                    continue
                rows.append({"u": u, "single": (gx + gy) / 2, "best": min(gx, gy), "better_model_single": None,
                             "sim": sim(x["score"]["timetable"], y["score"]["timetable"])})
        if rows:
            pairs[f"{m1}+{m2}"] = {"n": len(rows), "mean_single_gap": round(mean(r["single"] for r in rows), 4),
                                   "best_of_2_gap": round(mean(r["best"] for r in rows), 4),
                                   "similarity": round(mean(r["sim"] for r in rows), 3)}
    out["pairs"] = pairs
    # best-of-n within model
    bon = {}
    for m in models:
        curve = []
        for n in range(1, 4):
            v = mean(min(gap(r) for r in c) for u in units for c in itertools.combinations(pool[(m, u)], n)
                     if all(gap(r) is not None for r in c))
            curve.append(round(v, 4) if v is not None else None)
        bon[m] = curve
    out["best_of_n"] = bon
    # replay
    rep = defaultdict(list)
    for rid, r in sorted(runs.items()):
        s = r["spec"]
        if s["cond"] == "indep":
            continue
        srcs = [runs.get(x) for x in s["src"]]
        if any(x is None for x in srcs):
            continue
        m, u = TAG[s["model"]], s["unit"]
        own_pool = [gap(x) for x in pool[(m, u)]]
        row = {"id": rid, "model": m, "unit": u, "src": [f"{TAG[x['spec']['model']]}:{x['spec']['id']}" for x in srcs],
               "gap": round(gap(r), 4) if gap(r) is not None else None,
               "src_gaps": [round(gap(x), 4) for x in srcs], "own_pool_mean_gap": round(mean(own_pool), 4),
               "own_pool_best_gap": round(min(own_pool), 4),
               "out_tokens": tok(r)[0], "wall_s": r["agent"]["wall_s"]}
        if gap(r) is not None:
            # counterfactual "fresh draw by the acting model, keep the best of it and the input(s)"
            fresh = [gap(x) for x in pool[(m, u)] if x["spec"]["id"] not in s["src"] and gap(x) is not None]
            best_in = min(gap(x) for x in srcs)
            row["cf_select_best"] = round(mean(min(best_in, g) for g in fresh), 4) if fresh else None
            row["best_input_gap"] = round(best_in, 4)
        if r["score"].get("feasible"):
            row["sim_to_src"] = [round(sim(r["score"]["timetable"], x["score"]["timetable"]), 3) for x in srcs]
            row["sim_to_own_pool"] = round(mean(sim(r["score"]["timetable"], x["score"]["timetable"]) for x in pool[(m, u)]
                                                if x["spec"]["id"] not in s["src"]), 3)
        rep[s["cond"]].append(row)
    out["replay"] = rep
    if "--json" in sys.argv:
        json.dump(out, open(sys.argv[sys.argv.index("--json") + 1], "w"), indent=1)
    print(json.dumps({k: v for k, v in out.items() if k != "replay"}, indent=1))
    for cond, rows in rep.items():
        print("==", cond)
        for row in rows:
            print(json.dumps(row))


if __name__ == "__main__":
    main()
