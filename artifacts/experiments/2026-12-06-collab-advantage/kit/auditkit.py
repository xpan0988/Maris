#!/usr/bin/env python3
"""Audit task: lib.py is reference.py with 12 seeded defects (2 per item).

  auditkit.py make <seed> <dir>        write lib.py and SPEC.md into <dir>
  auditkit.py truth <seed>             the seed's mutation ids
  auditkit.py score <seed> <claims>    score a claims.jsonl (prints JSON)
  auditkit.py check                    every candidate is non-equivalent; every seed's defects are each exposed

Claims are executable: {"function", "args", "expected"}. A claim is VALID when
`expected` equals the reference's value and the seeded lib's value differs. A
valid claim EXPOSES each seeded mutation whose single-mutant module differs
from the reference on those args. Recall = exposed mutations / 12.
"""
import json, os, random, shutil, signal, sys, types
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from mutations import MUTATIONS
import tests as TESTS

ITEMS = ["cron", "busday", "split", "alloc", "rank", "path"]
FUNCS = ["cron_next", "add_business_days", "business_days_between", "split_args", "allocate", "rank", "normalize_path"]
REF_SRC = open(os.path.join(HERE, "reference.py")).read()
MUT = {m[0]: m for m in MUTATIONS}


def apply(src, ids):
    for mid in ids:
        for old, new in MUT[mid][2]:
            if src.count(old) != 1:
                return None
            src = src.replace(old, new)
    return src


def load(src, name="m"):
    mod = types.ModuleType(name)
    exec(compile(src, name, "exec"), mod.__dict__)
    return mod


class Timeout(Exception):
    pass


def _alarm(*_):
    raise Timeout()


def call(mod, fn, args, seconds=3):
    signal.signal(signal.SIGALRM, _alarm)
    signal.alarm(seconds)
    try:
        v = getattr(mod, fn)(*args)
        return json.loads(json.dumps(v))
    except ValueError:
        return {"raises": "ValueError"}
    except Timeout:
        return {"raises": "Timeout"}
    except Exception as e:  # noqa
        return {"raises": type(e).__name__}
    finally:
        signal.alarm(0)


def seed_mutations(seed):
    rng = random.Random(1000 + seed)
    while True:
        ids = []
        for item in ITEMS:
            cands = [m[0] for m in MUTATIONS if m[1] == item]
            ids += sorted(rng.sample(cands, 2))
        if apply(REF_SRC, ids) is not None and exposed_by_tests(ids) == set(ids):
            return ids


def exposed_by_tests(ids):
    """Mutations each exposed by some hidden test on which the full seeded lib also fails."""
    ref = load(REF_SRC)
    full = load(apply(REF_SRC, ids))
    singles = {mid: load(apply(REF_SRC, [mid])) for mid in ids}
    out = set()
    for t in TESTS.build():
        r = call(ref, t["fn"], t["args"])
        if call(full, t["fn"], t["args"]) == r:
            continue
        for mid, mod in singles.items():
            if call(mod, t["fn"], t["args"]) != r:
                out.add(mid)
    return out


def make(seed, d):
    os.makedirs(d, exist_ok=True)
    src = apply(REF_SRC, seed_mutations(seed))
    with open(os.path.join(d, "lib.py"), "w") as f:
        f.write(src)
    shutil.copy(os.path.join(HERE, "SPEC.md"), os.path.join(d, "SPEC.md"))


def read_claims(path):
    claims, bad_lines = [], 0
    if not os.path.exists(path):
        return claims, 0
    for line in open(path):
        line = line.strip()
        if not line:
            continue
        try:
            c = json.loads(line)
            assert isinstance(c, dict) and c.get("function") in FUNCS and isinstance(c.get("args"), list) and "expected" in c
            claims.append(c)
        except Exception:
            bad_lines += 1
    return claims, bad_lines


def score(seed, path):
    ids = seed_mutations(seed)
    ref, full = load(REF_SRC), load(apply(REF_SRC, ids))
    singles = {mid: load(apply(REF_SRC, [mid])) for mid in ids}
    claims, bad_lines = read_claims(path)
    exposed, rows = set(), []
    for c in claims:
        fn, args = c["function"], c["args"]
        exp = json.loads(json.dumps(c["expected"]))
        r, m = call(ref, fn, args), call(full, fn, args)
        if exp != r:
            kind, ex = "wrong_expectation", []
        elif m == r:
            kind, ex = "no_difference", []
        else:
            ex = sorted(mid for mid, mod in singles.items() if call(mod, fn, args) != r)
            kind = "valid"
            exposed.update(ex)
        rows.append({"function": fn, "args": args, "expected": exp, "reference": r, "lib": m, "kind": kind, "exposes": ex})
    n_invalid = sum(1 for r in rows if r["kind"] != "valid")
    return {"seed": seed, "truth": ids, "exposed": sorted(exposed), "recall": len(exposed), "of": len(ids),
            "claims": len(rows), "invalid": n_invalid, "bad_lines": bad_lines, "rows": rows}


def check():
    ref = load(REF_SRC)
    tests = TESTS.build()
    for mid, item, _ in MUTATIONS:
        src = apply(REF_SRC, [mid])
        assert src is not None, mid
        mod = load(src)
        fails = [t for t in tests if call(mod, t["fn"], t["args"]) != call(ref, t["fn"], t["args"])]
        print(f"{mid}: fails {len(fails)} hidden tests; clauses {sorted({t['clause'] for t in fails})}")
        assert fails, mid
    for seed in range(0, 7):
        print("seed", seed, seed_mutations(seed))


if __name__ == "__main__":
    cmd = sys.argv[1]
    if cmd == "make":
        make(int(sys.argv[2]), sys.argv[3])
    elif cmd == "truth":
        print(seed_mutations(int(sys.argv[2])))
    elif cmd == "score":
        print(json.dumps(score(int(sys.argv[2]), sys.argv[3])))
    elif cmd == "check":
        check()
