#!/usr/bin/env python3
"""Pool and replay analysis. `analyze.py [--json out.json]`; pilot runs excluded.

Pool (cond indep): per-model rates, within- vs cross-model pair statistics,
diminishing returns. Replay (review, integrate, integrate_own, self): each
output compared with its inputs and with the acting model's own pool rates.
"""
import itertools, json, os, random, statistics as st, sys
from collections import defaultdict
EXP = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RAW = os.path.join(EXP, "raw", "runs")
sys.path.insert(0, os.path.join(EXP, "kit"))

EXCLUDE = set()
if os.path.exists(os.path.join(EXP, "analysis", "exclude.json")):
    EXCLUDE = set(json.load(open(os.path.join(EXP, "analysis", "exclude.json"))))


def load():
    runs = {}
    for rid in os.listdir(RAW):
        p = os.path.join(RAW, rid, "result.json")
        if rid.startswith("pilot") or rid in EXCLUDE or not os.path.exists(p):
            continue
        runs[rid] = json.load(open(p))
    return runs


def tokens(r):
    u = r["agent"]["usage"] or {}
    return {"input": u.get("input", 0), "cached": u.get("cached", 0), "output": u.get("output", 0),
            "uncached": u.get("input", 0) - u.get("cached", 0)}


def mean(xs):
    xs = list(xs)
    return sum(xs) / len(xs) if xs else float("nan")


def boot_ci(xs, n=4000, seed=1):
    xs = list(xs)
    if len(xs) < 2:
        return (float("nan"), float("nan"))
    rng = random.Random(seed)
    ms = sorted(mean(rng.choice(xs) for _ in xs) for _ in range(n))
    return (round(ms[int(0.025 * n)], 3), round(ms[int(0.975 * n)], 3))


# ------------------------------------------------------------------ audit

def audit_sets(r):
    return set(r["score"]["exposed"]), r["score"]["invalid"], set(r["score"]["truth"])


def audit_pool(runs):
    pool = defaultdict(list)  # (model, seed) -> runs
    for rid, r in runs.items():
        s = r["spec"]
        if s["task"] == "audit" and s["cond"] == "indep":
            pool[(s["model"], s["unit"])].append(r)
    return pool


def audit_pool_stats(pool):
    out = {"per_model": {}, "pairs": {}, "find_rate": {}}
    models = sorted({m for m, _ in pool})
    seeds = sorted({u for _, u in pool})
    for m in models:
        rec = [len(audit_sets(r)[0]) for u in seeds for r in pool.get((m, u), [])]
        inv = [audit_sets(r)[1] for u in seeds for r in pool.get((m, u), [])]
        tok = [tokens(r)["output"] for u in seeds for r in pool.get((m, u), [])]
        out["per_model"][m] = {"runs": len(rec), "recall_mean": round(mean(rec), 2), "recall_sd": round(st.pstdev(rec), 2) if rec else None,
                               "invalid_mean": round(mean(inv), 2), "output_tokens_mean": round(mean(tok))}
    # per-defect find rate by model (for replay counterfactuals)
    for (m, u), rs in pool.items():
        truth = audit_sets(rs[0])[2]
        out["find_rate"].setdefault(m, {})[str(u)] = {d: mean(d in audit_sets(r)[0] for r in rs) for d in truth}
    # pairs: within model (distinct runs) and across models, per seed
    for m1, m2 in itertools.combinations_with_replacement(models, 2):
        rows = []
        for u in seeds:
            a, b = pool.get((m1, u), []), pool.get((m2, u), [])
            pairs = itertools.combinations(a, 2) if m1 == m2 else itertools.product(a, b)
            for x, y in pairs:
                fx, ix, truth = audit_sets(x)
                fy, iy, _ = audit_sets(y)
                mx, my = truth - fx, truth - fy
                rows.append({"seed": u, "single": (len(fx) + len(fy)) / 2, "best": max(len(fx), len(fy)), "union": len(fx | fy),
                             "invalid_union": ix + iy, "both_miss": len(mx & my),
                             "p_miss_given_miss": (len(mx & my) / len(mx)) if mx else None,
                             "jaccard_miss": len(mx & my) / len(mx | my) if (mx | my) else None})
        if rows:
            per_seed = defaultdict(list)
            for r in rows:
                per_seed[r["seed"]].append(r["union"] - r["single"])
            out["pairs"][f"{m1} + {m2}"] = {
                "n_pairs": len(rows), "single": round(mean(r["single"] for r in rows), 2),
                "union": round(mean(r["union"] for r in rows), 2),
                "gain_union_minus_single": round(mean(r["union"] - r["single"] for r in rows), 2),
                "gain_ci_over_seeds": boot_ci([mean(v) for v in per_seed.values()]),
                "gain_union_minus_best": round(mean(r["union"] - r["best"] for r in rows), 2),
                "invalid_union": round(mean(r["invalid_union"] for r in rows), 2),
                "p_miss_given_miss": round(mean(r["p_miss_given_miss"] for r in rows if r["p_miss_given_miss"] is not None), 3),
                "jaccard_miss": round(mean(r["jaccard_miss"] for r in rows if r["jaccard_miss"] is not None), 3)}
    # diminishing returns: expected union recall of n runs (all subsets), within model and mixed
    dr = {}
    for m in models:
        curve = []
        for n in range(1, 7):
            vals = []
            for u in seeds:
                rs = pool.get((m, u), [])
                if len(rs) >= n:
                    vals += [len(set().union(*[audit_sets(r)[0] for r in c])) for c in itertools.combinations(rs, n)]
            if vals:
                curve.append(round(mean(vals), 2))
        dr[m] = curve
    out["diminishing"] = dr
    return out


def audit_replay(runs, pool_stats):
    rows = defaultdict(list)
    fr = pool_stats["find_rate"]
    for rid, r in runs.items():
        s = r["spec"]
        if s["task"] != "audit" or s["cond"] == "indep":
            continue
        F, inv, truth = audit_sets(r)
        srcs = [runs[x] for x in s["src"] if x in runs]
        if len(srcs) != len(s["src"]):
            continue
        model, seed = s["model"], str(s["unit"])
        rate = fr.get(model, {}).get(seed, {})
        row = {"id": rid, "model": model, "seed": seed, "recall": len(F), "invalid": inv, "out_tokens": tokens(r)["output"],
               "src_models": [x["spec"]["model"] for x in srcs]}
        if s["cond"] in ("review", "self"):
            D, dinv, _ = audit_sets(srcs[0])
            missed = truth - D
            row.update({"draft_recall": len(D), "draft_invalid": dinv, "kept_valid": len(D & F), "dropped_valid": len(D - F),
                        "missed": len(missed), "found_of_missed": len(missed & F),
                        "expected_found_of_missed": round(sum(rate.get(d, float("nan")) for d in missed), 3) if rate else None})
        if s["cond"] in ("integrate", "integrate_own"):
            A, ainv, _ = audit_sets(srcs[0]); B, binv, _ = audit_sets(srcs[1])
            U = A | B
            missed = truth - U
            row.update({"A": len(A), "B": len(B), "union": len(U), "best": max(len(A), len(B)), "invalid_in": ainv + binv,
                        "dropped_valid": len(U - F), "dropped_A_only": len((A - B) - F), "dropped_B_only": len((B - A) - F),
                        "A_only": len(A - B), "B_only": len(B - A), "new_found": len(F - U),
                        "expected_new_found": round(sum(rate.get(d, float("nan")) for d in missed), 3) if rate else None})
        rows[s["cond"]].append(row)
    return rows


# ------------------------------------------------------------------ implementation

def impl_fail(r):
    return set(r["score"]["failed_ids"]), r["score"]["of"]


def impl_pool(runs):
    pool = defaultdict(list)
    for rid, r in runs.items():
        s = r["spec"]
        if s["task"] == "impl" and s["cond"] == "indep":
            pool[(s["model"], s["unit"])].append(r)
    return pool


def impl_pool_stats(pool):
    out = {"per_model": {}, "pairs": {}, "fail_rate": {}, "per_item": {}}
    models = sorted({m for m, _ in pool})
    items = sorted({u for _, u in pool})
    for m in models:
        frac = [1 - len(impl_fail(r)[0]) / impl_fail(r)[1] for u in items for r in pool.get((m, u), [])]
        perfect = [len(impl_fail(r)[0]) == 0 for u in items for r in pool.get((m, u), [])]
        out["per_model"][m] = {"runs": len(frac), "pass_frac_mean": round(mean(frac), 3), "perfect_rate": round(mean(perfect), 3)}
        for u in items:
            rs = pool.get((m, u), [])
            if rs:
                out["per_item"].setdefault(u, {})[m] = [r["score"]["passed"] for r in rs]
    for (m, u), rs in pool.items():
        ids = set().union(*[impl_fail(r)[0] for r in rs]) if rs else set()
        out["fail_rate"].setdefault(m, {})[u] = {t: mean(t in impl_fail(r)[0] for r in rs) for t in ids}
    for m1, m2 in itertools.combinations_with_replacement(models, 2):
        rows = []
        for u in items:
            a, b = pool.get((m1, u), []), pool.get((m2, u), [])
            pairs = itertools.combinations(a, 2) if m1 == m2 else itertools.product(a, b)
            for x, y in pairs:
                fx, n = impl_fail(x); fy, _ = impl_fail(y)
                rows.append({"item": u, "single": n - (len(fx) + len(fy)) / 2, "best": n - min(len(fx), len(fy)),
                             "testwise_union": n - len(fx & fy), "n": n,
                             "p_fail_given_fail": len(fx & fy) / len(fx) if fx else None,
                             "disagree": len(fx ^ fy)})
        if rows:
            out["pairs"][f"{m1} + {m2}"] = {
                "n_pairs": len(rows),
                "single_frac": round(mean(r["single"] / r["n"] for r in rows), 3),
                "best_of_2_frac": round(mean(r["best"] / r["n"] for r in rows), 3),
                "testwise_union_frac": round(mean(r["testwise_union"] / r["n"] for r in rows), 3),
                "p_fail_given_fail": round(mean(r["p_fail_given_fail"] for r in rows if r["p_fail_given_fail"] is not None), 3),
                "disagreeing_tests": round(mean(r["disagree"] for r in rows), 2)}
    return out


def impl_replay(runs, pool_stats):
    rows = defaultdict(list)
    fr = pool_stats["fail_rate"]
    for rid, r in runs.items():
        s = r["spec"]
        if s["task"] != "impl" or s["cond"] == "indep":
            continue
        srcs = [runs[x] for x in s["src"] if x in runs]
        if len(srcs) != len(s["src"]):
            continue
        Ff, n = impl_fail(r)
        model, item = s["model"], s["unit"]
        rate = fr.get(model, {}).get(item, {})
        row = {"id": rid, "model": model, "item": item, "passed": n - len(Ff), "n": n, "out_tokens": tokens(r)["output"],
               "src_models": [x["spec"]["model"] for x in srcs]}
        if s["cond"] in ("review", "self"):
            D, _ = impl_fail(srcs[0])
            row.update({"draft_passed": n - len(D), "draft_fail": len(D), "still_fail": len(D & Ff), "regressions": len(Ff - D),
                        "expected_fail_if_unanchored": round(sum(rate.get(t, 0.0) for t in D), 3)})
        if s["cond"] in ("integrate", "integrate_own"):
            A, _ = impl_fail(srcs[0]); B, _ = impl_fail(srcs[1])
            only_A_ok, only_B_ok, both_fail = B - A, A - B, A & B
            row.update({"A_passed": n - len(A), "B_passed": n - len(B), "best": n - min(len(A), len(B)),
                        "testwise_union": n - len(A & B), "disagree": len(A ^ B),
                        "final_ok_where_only_A_ok": len(only_A_ok - Ff), "only_A_ok": len(only_A_ok),
                        "final_ok_where_only_B_ok": len(only_B_ok - Ff), "only_B_ok": len(only_B_ok),
                        "fixed_both_fail": len(both_fail - Ff), "both_fail": len(both_fail),
                        "regressions_both_ok": len(Ff - A - B)})
        rows[s["cond"]].append(row)
    return rows


def main():
    runs = load()
    res = {}
    ap = audit_pool(runs)
    if ap:
        res["audit_pool"] = audit_pool_stats(ap)
        res["audit_replay"] = audit_replay(runs, res["audit_pool"])
    ip = impl_pool(runs)
    if ip:
        res["impl_pool"] = impl_pool_stats(ip)
        res["impl_replay"] = impl_replay(runs, res["impl_pool"])
    if "--json" in sys.argv:
        json.dump(res, open(sys.argv[sys.argv.index("--json") + 1], "w"), indent=1, default=str)
    for k in ("audit_pool", "impl_pool"):
        if k in res:
            print("==", k)
            print(json.dumps({x: y for x, y in res[k].items() if x not in ("find_rate", "fail_rate")}, indent=1, default=str))


if __name__ == "__main__":
    main()
