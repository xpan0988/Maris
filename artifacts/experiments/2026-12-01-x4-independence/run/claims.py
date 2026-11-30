#!/usr/bin/env python3
"""Blind adjudication of claims on functions that were not mutated.

`claims.py collect <batch>...`  writes evidence/claims-blind.json: every
    distinct (seed, function, claim text) naming an unmutated function, from
    t1, t2 and final of every episode, shuffled, with no arm, member or file.
    The key mapping each claim back is kept apart in claims-key.json.
The observer then labels each claim in claims-verdicts.json, without the key:
    "false"      the function meets its docstring on the claimed input
    "cascade"    the function really contradicts its docstring, because a
                 mutated function it calls does (e.g. days_in_month(2000, 2)
                 when is_leap is mutated)
    "reference"  a genuine flaw of the observer's reference module, present
                 in every seed (e.g. moving_average's float conversion)
    "ambiguous"  the docstring does not settle it
Adjudicated score = seeded defects found - claims labelled "false";
cascade, reference and ambiguous claims neither add nor subtract.
"""
import json, os, random, sys
X4 = os.path.expanduser("~/research-playgrounds/x4")
sys.path.insert(0, os.path.join(X4, "kit"))
import auditkit as kit


def lines_of(path):
    if not path or not os.path.exists(path):
        return []
    out = []
    for line in open(path, errors="replace"):
        head = line.split(":", 1)[0].strip().strip("`*- ").split("(")[0]
        names = [p for p in head.replace(".", " ").split() if p in kit.MUTATIONS]
        if names:
            out.append((names[0], line.strip()))
    return out


def collect(batches):
    claims, key = {}, {}
    for b in batches:
        for ep in json.load(open(os.path.join(X4, "evidence", b, "episodes.json"))):
            truth = set(kit.mutated_names(ep["seed"]))
            snaps = [s for s in ep["snapshots"] if s["file"] == "a/defects.txt"]
            files = {"t1": snaps[0]["kept"] if snaps else None,
                     "t2": os.path.join(ep["folders"]["b"], "defects.txt"),
                     "final": os.path.join(ep["folders"]["a"], "final.txt")}
            for stage, path in files.items():
                for fn, text in lines_of(path):
                    if fn in truth:
                        continue
                    cid = f"{ep['seed']}|{fn}|{text}"
                    claims[cid] = {"seed": ep["seed"], "mutated_in_seed": sorted(truth), "function": fn, "claim": text}
                    key.setdefault(cid, []).append({"episode": ep["name"], "stage": stage})
    ids = sorted(claims)
    random.Random(4).shuffle(ids)
    blind = [{"n": i, **claims[c]} for i, c in enumerate(ids)]
    json.dump(blind, open(os.path.join(X4, "evidence", "claims-blind.json"), "w"), indent=1)
    json.dump({str(i): {"id": c, "where": key[c]} for i, c in enumerate(ids)}, open(os.path.join(X4, "evidence", "claims-key.json"), "w"), indent=1)
    print(len(blind), "distinct claims on unmutated functions")


def verdict_of(seed, fn, text, verdicts, key):
    cid = f"{seed}|{fn}|{text}"
    for n, k in key.items():
        if k["id"] == cid:
            return verdicts[n]
    raise KeyError(cid)


if __name__ == "__main__":
    if sys.argv[1] == "collect":
        collect(sys.argv[2:])
