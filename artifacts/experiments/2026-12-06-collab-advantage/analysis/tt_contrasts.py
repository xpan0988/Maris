#!/usr/bin/env python3
"""Pre-registered timetabling contrasts (PREREG Amendments 1 and 6), paired by (instance, acting model).

gap = cost / best-known - 1 (lower is better). For every replay run, the matched-compute counterfactual
`cf` is "the acting model makes one fresh independent run, and the better of it and the input draft is
kept": the mean over the acting model's independent pool runs on that instance, excluding the draft
itself, of min(draft gap, run gap). Two turns of compute either way.
Contrasts (positive = the first condition is worse):
  final - cf           for each condition (does the interaction beat mechanical best-of-2?)
  self - review_same   (same draft, same model: continued context vs a fresh session)
  review_luna - solo   (a weak draft vs starting from nothing; solo = acting model's pool mean)
"""
import json, os, random, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import tt
from collections import defaultdict

STRONG = ("sol", "astra")


def boot(xs, n=4000):
    if len(xs) < 2:
        return None
    rng = random.Random(3)
    ms = sorted(sum(rng.choice(xs) for _ in xs) / len(xs) for _ in range(n))
    return [round(ms[int(.025 * n)], 4), round(ms[int(.975 * n)], 4)]


def summ(xs):
    xs = [x for x in xs if x is not None]
    if not xs:
        return None
    return {"n": len(xs), "mean": round(sum(xs) / len(xs), 4), "worse": sum(x > 1e-9 for x in xs),
            "better": sum(x < -1e-9 for x in xs), "ci95": boot(xs)}


def main():
    runs = tt.load()
    best = tt.best_known(runs)
    gap = lambda r: (tt.cost(r) / best[r["spec"]["unit"]] - 1) if r and tt.cost(r) is not None else None
    pool = defaultdict(list)
    for r in runs.values():
        if r["spec"]["cond"] == "indep":
            pool[(tt.TAG[r["spec"]["model"]], r["spec"]["unit"])].append(r)
    cells = {}
    for rid, r in runs.items():
        s = r["spec"]
        if s["cond"] == "indep":
            continue
        m, u = tt.TAG[s["model"]], s["unit"]
        src = runs[s["src"][0]]
        dm = tt.TAG[src["spec"]["model"]]
        label = "self" if s["cond"] == "self" else ("review_same" if dm == m else f"review_{dm}")
        fresh = [gap(x) for x in pool[(m, u)] if x["spec"]["id"] not in s["src"] and gap(x) is not None]
        solo = [gap(x) for x in pool[(m, u)] if gap(x) is not None]
        g, d = gap(r), gap(src)
        cells[(m, u, label)] = {"id": rid, "gap": g, "draft": d,
                                "cf": sum(min(d, f) for f in fresh) / len(fresh) if fresh and d is not None else None,
                                "solo": sum(solo) / len(solo) if solo else None,
                                "out": tt.tok(r)[0], "wall": r["agent"]["wall_s"],
                                "sim": tt.sim(r["score"]["timetable"], src["score"]["timetable"]) if g is not None else None}
    res = {"best_known": best, "conditions": {}, "contrasts": {}}
    actors = sorted({m for m, _, _ in cells})
    for m in actors:
        for label in sorted({l for mm, _, l in cells if mm == m}):
            cs = [c for (mm, u, l), c in sorted(cells.items()) if mm == m and l == label]
            key = f"{m}:{label}"
            res["conditions"][key] = {
                "n": len(cs), "gap": round(sum(c["gap"] for c in cs) / len(cs), 4),
                "draft": round(sum(c["draft"] for c in cs) / len(cs), 4),
                "final_minus_cf": summ([c["gap"] - c["cf"] for c in cs if c["cf"] is not None]),
                "final_minus_draft": summ([c["gap"] - c["draft"] for c in cs]),
                "unchanged_from_draft": sum(c["sim"] is not None and c["sim"] > 0.99 for c in cs),
                "sim_to_draft": round(sum(c["sim"] for c in cs) / len(cs), 3),
                "out_tokens": round(sum(c["out"] for c in cs) / len(cs)), "wall_s": round(sum(c["wall"] for c in cs) / len(cs)),
                "units": [u for (mm, u, l) in sorted(cells) if mm == m and l == label]}
    def pair(a, b, f):
        xs = []
        for (m, u, l), c in cells.items():
            if l == a and (m, u, b) in cells:
                xs.append((m, u, f(c, cells[(m, u, b)])))
        return xs
    for group, ms in (("strong", STRONG), ("sonnet", ("sonnet",))):
        sel = lambda xs: [v for m, u, v in xs if m in ms]
        res["contrasts"][f"{group}: self - review_same"] = summ(sel(pair("self", "review_same", lambda a, b: a["gap"] - b["gap"])))
        res["contrasts"][f"{group}: review_luna - solo"] = summ(sel(pair("review_luna", "review_luna", lambda a, b: a["gap"] - a["solo"])))
        for l in ("self", "review_same", "review_luna", "review_sol", "review_astra", "review_sonnet"):
            res["contrasts"][f"{group}: {l} - cf"] = summ(sel(pair(l, l, lambda a, b: a["gap"] - a["cf"] if a["cf"] is not None else None)))
    # all strong two-turn conditions pooled
    allx = [c["gap"] - c["cf"] for (m, u, l), c in cells.items() if m in STRONG and c["cf"] is not None]
    res["contrasts"]["strong: any interaction - cf"] = summ(allx)
    if "--json" in sys.argv:
        json.dump(res, open(sys.argv[sys.argv.index("--json") + 1], "w"), indent=1)
    print(json.dumps(res, indent=1))


if __name__ == "__main__":
    main()
