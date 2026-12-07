#!/usr/bin/env python3
"""Audit anchoring: does a reviewer inherit the draft's misses?

For a review run with draft D (missed set M) by reviewer model R on seed u:
eligible = defects in M that R finds alone in its pool with rate >= 2/3;
inherited = eligible defects absent from the final. Compared by condition.
Compliance for review_indep_first: my_claims.jsonl written before colleague_claims.jsonl is first read.
"""
import json, os, re, sys
from collections import defaultdict
EXP = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RAW = os.path.join(EXP, "raw", "runs")
EV = os.path.expanduser("~/research-playgrounds/2026-12-06-collab-advantage/events")


def res(rid):
    return json.load(open(os.path.join(RAW, rid, "result.json")))


def compliance(rid):
    """Order of tool events: first touch of colleague_claims vs first write of my_claims."""
    seq = []
    for line in open(os.path.join(EV, rid + ".jsonl")):
        try:
            e = json.loads(line)
        except Exception:
            continue
        items = []
        if e.get("type") == "assistant":
            items = [json.dumps(c.get("input", {})) for c in e.get("message", {}).get("content", []) if c.get("type") == "tool_use"]
        if e.get("type") == "item.completed" and e["item"].get("type") in ("command_execution", "file_change"):
            items = [e["item"].get("command") or json.dumps(e["item"].get("changes", ""))]
        for s in items:  # within one call, order by first position in the call's text
            hits = sorted((s.find(k), v) for k, v in (("colleague_claims", "colleague"), ("my_claims", "mine")) if k in s)
            seq += [v for _, v in hits]
    first_col = seq.index("colleague") if "colleague" in seq else None
    first_mine = seq.index("mine") if "mine" in seq else None
    return first_mine is not None and (first_col is None or first_mine < first_col)


def main():
    runs = {r: res(r) for r in os.listdir(RAW) if os.path.exists(os.path.join(RAW, r, "result.json")) and r.startswith("au")}
    pool = defaultdict(list)
    for r in runs.values():
        if r["spec"]["cond"] == "indep":
            pool[(r["spec"]["model"], r["spec"]["unit"])].append(set(r["score"]["exposed"]))
    rows, agg = [], defaultdict(lambda: [0, 0, 0])
    for rid, r in sorted(runs.items()):
        s = r["spec"]
        if s["cond"] not in ("review", "review_indep_first", "self"):
            continue
        D = runs[s["src"][0]]
        truth = set(D["score"]["truth"])
        M = truth - set(D["score"]["exposed"])
        P = pool[(s["model"], s["unit"])]
        rate = {d: sum(d in x for x in P) / len(P) for d in truth} if P else {}
        elig = {d for d in M if rate.get(d, 0) >= 2 / 3}
        final = set(r["score"]["exposed"])
        inh = elig - final
        comp = compliance(rid) if s["cond"] == "review_indep_first" else None
        key = (s["model"], s["cond"] if s["src"][0].split("-")[1] != s["model"] else s["cond"] + "(own draft)")
        if s["cond"] == "review_indep_first" and comp is False:
            key = (s["model"], "review_indep_first(NONCOMPLIANT)")
        agg[key][0] += len(elig); agg[key][1] += len(inh); agg[key][2] += 1
        rows.append({"id": rid, "draft": s["src"][0], "missed": sorted(M), "eligible": sorted(elig), "inherited": sorted(inh),
                     "dropped_valid": len(set(D["score"]["exposed"]) - final), "invalid": r["score"]["invalid"], "compliant": comp})
    for row in rows:
        print(json.dumps(row))
    print("== by reviewer model and condition: eligible defects, inherited misses, runs")
    for k, (e, i, n) in sorted(agg.items()):
        print(k, f"eligible {e} inherited {i} ({i / e:.2f})" if e else f"eligible 0", f"runs {n}")


if __name__ == "__main__":
    main()
