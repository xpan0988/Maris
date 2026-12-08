#!/usr/bin/env python3
"""Post-hoc (exploratory) audit analyses added 2026-12-08 after review, Amendment 7.
`posthoc.py [--json out.json]`. None of these were pre-registered.

1. precision: claim-level union of independent audits. Recall counts only defects exposed by
   valid claims (auditkit.score); a deployed union also carries the invalid claims. Reports
   valid, invalid and precision per union, and the share of invalid claims that a check needing
   no reference would remove (the claim's expectation equals what the audited lib returns).
2. anchoring_loo: the anchoring baseline with eligibility chosen on held-out runs. For each
   review draft and each reviewer pool run j on the seed, eligible_j = draft misses that every
   other pool run of the reviewer found (rate >= 2/3 among the remaining 2 runs means both);
   miss rate = eligible_j not found by run j. Gives the expected number of the 28 eligible
   defects the reviewer would miss working alone.
3. integrate_cf: integrator against "a fresh independent run of the integrator model, unioned
   mechanically with the two inputs" (same number of turns), for recall and precision.
4. power: exact one-sided McNemar power on the draft unit for a rerun of the anchoring contrast.
"""
import itertools, json, math, os, random, sys
from collections import defaultdict
EXP = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RAW = os.path.join(EXP, "raw", "runs")


def load():
    runs = {}
    for rid in os.listdir(RAW):
        p = os.path.join(RAW, rid, "result.json")
        if rid.startswith("au") and os.path.exists(p):
            runs[rid] = json.load(open(p))
    return runs


def key(row):
    return (row["function"], json.dumps(row["args"], sort_keys=True), json.dumps(row["expected"], sort_keys=True))


def claims(r):
    """Distinct claims of a run: key -> (kind, exposes, lib_agrees)."""
    out = {}
    for row in r["score"]["rows"]:
        out[key(row)] = (row["kind"], frozenset(row["exposes"]), row["expected"] == row["lib"])
    return out


def stats(cl):
    valid = [k for k, v in cl.items() if v[0] == "valid"]
    inv = [k for k, v in cl.items() if v[0] != "valid"]
    caught = [k for k in inv if cl[k][2]]  # removable without a reference: the lib already returns `expected`
    exposed = set().union(*[cl[k][1] for k in valid]) if valid else set()
    n = len(valid) + len(inv)
    return {"recall": len(exposed), "valid": len(valid), "invalid": len(inv),
            "precision": round(len(valid) / n, 3) if n else None, "invalid_lib_check_removes": len(caught)}


def merge(*cls):
    out = {}
    for c in cls:
        out.update(c)
    return out


def mean(xs):
    xs = list(xs)
    return sum(xs) / len(xs) if xs else None


def pool_of(runs):
    pool = defaultdict(list)
    for rid, r in sorted(runs.items()):
        s = r["spec"]
        if s["cond"] == "indep":
            pool[(s["model"].split("-")[-1] if "sonnet" not in s["model"] else "sonnet", s["unit"])].append(rid)
    return pool


TAG = lambda m: "sonnet" if "sonnet" in m else m.split("-")[-1]


def precision(runs, pool):
    res = {}
    seeds = sorted({u for _, u in pool})
    models = sorted({m for m, _ in pool})
    single = {}
    for m in models:
        rows = [stats(claims(runs[x])) for u in seeds for x in pool.get((m, u), [])]
        single[m] = summarize(rows)
    res["single"] = single
    pairs = {}
    for m1, m2 in itertools.combinations_with_replacement(models, 2):
        rows = []
        for u in seeds:
            a, b = pool.get((m1, u), []), pool.get((m2, u), [])
            for x, y in (itertools.combinations(a, 2) if m1 == m2 else itertools.product(a, b)):
                rows.append(stats(merge(claims(runs[x]), claims(runs[y]))))
        if rows:
            pairs[f"{m1} + {m2}"] = summarize(rows)
    res["union_pairs"] = pairs
    return res


def summarize(rows):
    if not rows:
        return None
    v, i = sum(r["valid"] for r in rows), sum(r["invalid"] for r in rows)
    return {"n": len(rows), "recall": round(mean(r["recall"] for r in rows), 2), "valid": round(mean(r["valid"] for r in rows), 2),
            "invalid": round(mean(r["invalid"] for r in rows), 2), "precision_pooled": round(v / (v + i), 3) if v + i else None,
            "share_with_any_invalid": round(mean(r["invalid"] > 0 for r in rows), 3),
            "invalid_lib_check_removes": sum(r["invalid_lib_check_removes"] for r in rows), "invalid_total": i}


def anchoring_loo(runs, pool):
    out = {}
    for cond in ("review", "review_indep_first"):
        n_elig = n_miss = 0
        per_draft = []
        observed_elig = observed_inh = 0
        for rid, r in sorted(runs.items()):
            s = r["spec"]
            if s["cond"] != cond or TAG(s["model"]) != "sonnet" or TAG(runs[s["src"][0]]["spec"]["model"]) != "luna":
                continue
            D = runs[s["src"][0]]["score"]
            truth = set(D["truth"]); M = truth - set(D["exposed"])
            P = [set(runs[x]["score"]["exposed"]) for x in pool[("sonnet", s["unit"])]]
            # full-pool eligibility, as pre-registered (anchoring.py)
            elig = {d for d in M if sum(d in p for p in P) / len(P) >= 2 / 3}
            observed_elig += len(elig); observed_inh += len(elig - set(r["score"]["exposed"]))
            # held-out: choose eligibility on the other runs, test on the held-out one
            de = dm = 0
            for j in range(len(P)):
                rest = P[:j] + P[j + 1:]
                ej = {d for d in M if sum(d in p for p in rest) / len(rest) >= 2 / 3}
                de += len(ej); dm += len(ej - P[j])
            n_elig += de; n_miss += dm
            per_draft.append({"id": rid, "eligible_full": len(elig), "loo_eligible": de, "loo_missed": dm})
        out[cond] = {"observed_eligible": observed_elig, "observed_inherited": observed_inh,
                     "loo_eligible_trials": n_elig, "loo_missed": n_miss, "per_draft": per_draft}
    e, m = out["review"]["loo_eligible_trials"], out["review"]["loo_missed"]
    rate = m / e if e else None
    elig = out["review"]["observed_eligible"]
    exp = rate * elig if rate is not None else None
    # P(X >= observed) for Binomial(elig, rate)
    k = out["review"]["observed_inherited"]
    p = sum(math.comb(elig, x) * rate ** x * (1 - rate) ** (elig - x) for x in range(k, elig + 1)) if rate else None
    out["baseline"] = {"loo_miss_rate": round(rate, 4) if rate is not None else None, "eligible": elig,
                       "expected_misses_alone": round(exp, 2) if exp is not None else None, "observed_review": k,
                       "observed_review_indep_first": out["review_indep_first"]["observed_inherited"],
                       "p_review_at_least_observed_if_alone": round(p, 4) if p is not None else None,
                       "note": "binomial with the pooled held-out miss rate; with zero held-out misses the rate is 0 and any inherited miss is beyond the alone baseline"}
    # sonnet's own misses of non-P4 defects (descriptive)
    return out


def integrate_cf(runs, pool):
    rows = []
    for rid, r in sorted(runs.items()):
        s = r["spec"]
        if s["cond"] not in ("integrate", "integrate_own"):
            continue
        m = TAG(s["model"])
        A, B = runs[s["src"][0]], runs[s["src"][1]]
        cA, cB = claims(A), claims(B)
        U = stats(merge(cA, cB))
        F = stats(claims(r))
        fresh = [x for x in pool[(m, s["unit"])] if x not in s["src"]]
        cfs = [stats(merge(claims(runs[x]), cA, cB)) for x in fresh]
        alone = [stats(claims(runs[x])) for x in pool[(m, s["unit"])]]
        rows.append({"id": rid, "cond": s["cond"], "integrator": m, "seed": s["unit"], "inputs": [A["spec"]["id"], B["spec"]["id"]],
                     "final": F, "union_inputs": U,
                     "cf_fresh_union": {"n": len(cfs), "recall": mean(c["recall"] for c in cfs), "valid": mean(c["valid"] for c in cfs),
                                        "invalid": mean(c["invalid"] for c in cfs),
                                        "precision": mean(c["precision"] for c in cfs if c["precision"] is not None)} if cfs else None,
                     "alone_recall": mean(a["recall"] for a in alone)})
    groups = defaultdict(list)
    for x in rows:
        groups[(x["integrator"], x["cond"], "+".join(sorted(TAG(runs[i]["spec"]["model"]) for i in x["inputs"])))].append(x)
    summary = {}
    for g, xs in groups.items():
        cf = [x["cf_fresh_union"] for x in xs if x["cf_fresh_union"]]
        summary[" ".join(g)] = {
            "n": len(xs), "final_recall": [x["final"]["recall"] for x in xs], "final_invalid": [x["final"]["invalid"] for x in xs],
            "union_inputs_recall": [x["union_inputs"]["recall"] for x in xs], "union_inputs_invalid": [x["union_inputs"]["invalid"] for x in xs],
            "cf_recall": [round(c["recall"], 2) for c in cf], "cf_invalid": [round(c["invalid"], 2) for c in cf],
            "alone_recall": [round(x["alone_recall"], 2) for x in xs],
            "mean_final_recall": round(mean(x["final"]["recall"] for x in xs), 2),
            "mean_cf_recall": round(mean(c["recall"] for c in cf), 2) if cf else None,
            "mean_alone_recall": round(mean(x["alone_recall"] for x in xs), 2),
            "mean_final_precision": round(mean(x["final"]["precision"] for x in xs), 3),
            "mean_cf_precision": round(mean(c["precision"] for c in cf), 3) if cf else None}
    return {"rows": rows, "summary": summary}


def mcnemar_power(n, p_disc, pi, alpha=0.05):
    """Exact one-sided McNemar on n paired units: discordant D ~ Bin(n, p_disc), favourable X ~ Bin(D, pi);
    reject when P(Bin(D, .5) >= X) <= alpha."""
    pw = 0.0
    for d in range(n + 1):
        pd = math.comb(n, d) * p_disc ** d * (1 - p_disc) ** (n - d)
        if d == 0:
            continue
        crit = next((x for x in range(d + 1) if sum(math.comb(d, y) for y in range(x, d + 1)) / 2 ** d <= alpha), None)
        if crit is None:
            continue
        pw += pd * sum(math.comb(d, x) * pi ** x * (1 - pi) ** (d - x) for x in range(crit, d + 1))
    return pw


def power():
    grid = {}
    for p_disc in (0.33, 0.25, 0.20):
        for pi in (1.0, 0.9, 0.8):
            row = {}
            for n in (12, 16, 20, 24, 28, 32, 36, 40, 48, 60):
                row[n] = round(mcnemar_power(n, p_disc, pi), 3)
            first = next((n for n in range(4, 200) if mcnemar_power(n, p_disc, pi) >= 0.8), None)
            grid[f"p_disc={p_disc} pi={pi}"] = {"power_by_drafts": row, "drafts_for_80": first}
    return grid


def main():
    runs = load()
    pool = pool_of(runs)
    res = {"precision": precision(runs, pool), "anchoring_loo": anchoring_loo(runs, pool),
           "integrate_cf": integrate_cf(runs, pool), "power": power()}
    if "--json" in sys.argv:
        json.dump(res, open(sys.argv[sys.argv.index("--json") + 1], "w"), indent=1, default=str)
    print(json.dumps({k: v for k, v in res.items() if k != "integrate_cf"}, indent=1, default=str))
    print(json.dumps(res["integrate_cf"]["summary"], indent=1, default=str))


if __name__ == "__main__":
    main()
