#!/usr/bin/env python3
"""Independent second implementations, to validate reference.py before any scored run.

`python3 oracles.py` compares reference.py with these on every hidden test and on
extra random inputs, and prints every disagreement. Written separately, by a
different method where possible (brute force, stdlib, counting).
"""
import datetime as dt, json, os, posixpath, random, re, shlex, sys
from fractions import Fraction
from math import floor
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import reference as R
import tests as T


# cron: expand each field by regex, then scan minute by minute (on short horizons) or day by day.
NAMES = {**{m: i + 1 for i, m in enumerate("jan feb mar apr may jun jul aug sep oct nov dec".split())},
         **{d: i for i, d in enumerate("sun mon tue wed thu fri sat".split())}}
BOUNDS = [(0, 59), (0, 23), (1, 31), (1, 12), (0, 7)]


def o_val(tok, k):
    lo, hi = BOUNDS[k]
    tok = tok.lower()
    if k == 3 and tok in NAMES and tok not in ("sun mon tue wed thu fri sat".split()):
        v = NAMES[tok]
    elif k == 4 and tok in ("sun mon tue wed thu fri sat".split()):
        v = NAMES[tok]
    elif re.fullmatch(r"\d+", tok):
        v = int(tok)
    else:
        raise ValueError
    if not lo <= v <= hi:
        raise ValueError
    return v


def o_field(text, k):
    lo, hi = BOUNDS[k]
    out = set()
    for item in text.split(","):
        m = re.fullmatch(r"(\*|[A-Za-z0-9]+|[A-Za-z0-9]+-[A-Za-z0-9]+)(?:/(\d+))?", item)
        if not m:
            raise ValueError
        base, step = m.group(1), m.group(2)
        if step is not None and int(step) == 0:
            raise ValueError
        st = int(step) if step else 1
        if base == "*":
            a, b = lo, hi
        elif "-" in base:
            x, y = base.split("-")
            a, b = o_val(x, k), o_val(y, k)
            if a > b:
                raise ValueError
        else:
            a = o_val(base, k)
            b = hi if step else a
        v = a
        while v <= b:
            out.add(v)
            v += st
    return out


def o_cron(expr, after):
    f = expr.strip().split(" ")
    f = [x for x in f if x != ""]
    if len(f) != 5:
        raise ValueError
    S = [o_field(x, k) for k, x in enumerate(f)]
    dow = {0 if v == 7 else v for v in S[4]}
    t0 = dt.datetime.strptime(after, "%Y-%m-%d %H:%M")
    end = t0 + dt.timedelta(days=2922)
    def day_ok(d):
        a = d.day in S[2]
        b = ((d.weekday() + 1) % 7) in dow
        if f[2] != "*" and f[4] != "*":
            return a or b
        return a and b
    d = t0.date()
    while d <= end.date():
        if d.month in S[3] and day_ok(d):
            for h in range(24):
                for mi in range(60):
                    if h in S[1] and mi in S[0]:
                        t = dt.datetime(d.year, d.month, d.day, h, mi)
                        if t0 < t <= end:
                            return t.strftime("%Y-%m-%d %H:%M")
        d += dt.timedelta(days=1)
    return None


def o_bus(d, hol):
    return d.weekday() < 5 and d.isoformat() not in hol


def o_add(date, n, hol):
    hol = set(hol)
    d = dt.date.fromisoformat(date)
    days = [d + dt.timedelta(days=i) for i in range(-4000, 4000)]
    if n == 0:
        return next(x for x in days if x >= d and o_bus(x, hol)).isoformat()
    if n > 0:
        return [x for x in days if x > d and o_bus(x, hol)][n - 1].isoformat()
    return [x for x in reversed(days) if x < d and o_bus(x, hol)][-n - 1].isoformat()


def o_between(a, b, hol):
    hol = set(hol)
    a, b = dt.date.fromisoformat(a), dt.date.fromisoformat(b)
    lo, hi = min(a, b), max(a, b)
    n = sum(1 for i in range(1, (hi - lo).days + 1) if o_bus(lo + dt.timedelta(days=i), hol))
    return n if b >= a else -n


def o_alloc(total, w):
    if not w or min(w) < 0 or sum(w) == 0:
        raise ValueError
    if total < 0:
        return [-x for x in o_alloc(-total, w)]
    W = sum(w)
    q = [Fraction(total * x, W) for x in w]
    base = [floor(x) for x in q]
    frac = [x - floor(x) for x in q]
    need = total - sum(base)
    idx = sorted(range(len(w)), key=lambda i: (-frac[i], -w[i], i))[:need]
    return [base[i] + (1 if i in idx else 0) for i in range(len(w))]


def o_rank(sc, m):
    if m not in ("standard", "modified", "dense", "ordinal", "fractional"):
        raise ValueError
    vals = [x for x in sc if x is not None]
    out = []
    for i, x in enumerate(sc):
        if x is None:
            out.append(None); continue
        gt = sum(1 for y in vals if y > x)
        ge = sum(1 for y in vals if y >= x)
        if m == "standard": out.append(gt + 1)
        elif m == "modified": out.append(ge)
        elif m == "dense": out.append(len({y for y in vals if y > x}) + 1)
        elif m == "ordinal": out.append(gt + 1 + sum(1 for y in sc[:i] if y is not None and y == x))
        else: out.append((gt + 1 + ge) / 2)
    return out


def o_split(line):
    # stdlib cross-check where the spec and shlex agree; else None (no opinion)
    if any(c in line for c in "#$`\n") or "\\" in line and '"' in line:
        return None
    return shlex.split(line, posix=True)


ORACLE = {
    "cron_next": o_cron, "add_business_days": o_add, "business_days_between": o_between,
    "allocate": o_alloc, "rank": o_rank, "normalize_path": posixpath.normpath, "split_args": o_split,
}


def call(f, args):
    try:
        return f(*args)
    except ValueError:
        return {"raises": "ValueError"}


def main():
    bad = 0
    tests = T.build()
    rng = random.Random(7)
    extra = []
    for _ in range(3000):
        lead = rng.choice(["", "/", "//", "///"])
        extra.append(("normalize_path", [lead + "/".join(rng.choice(["", ".", "..", "a", "b"]) for _ in range(rng.randint(0, 7)))]))
    for _ in range(3000):
        extra.append(("allocate", [rng.randint(-10**6, 10**6), [rng.randint(0, 9) for _ in range(rng.randint(1, 5))]]))
    for _ in range(2000):
        extra.append(("rank", [[rng.choice([None, 1, 2, 3, 2.0]) for _ in range(rng.randint(0, 7))], rng.choice(["standard", "modified", "dense", "ordinal", "fractional"])]))
    for _ in range(3000):
        extra.append(("split_args", ["".join(rng.choice("ab '\"\\\t") for _ in range(rng.randint(0, 10)))]))
    for _ in range(300):
        d = dt.date(2024, 1, 1) + dt.timedelta(days=rng.randint(0, 60))
        hol = [(dt.date(2024, 1, 1) + dt.timedelta(days=rng.randint(0, 80))).isoformat() for _ in range(rng.randint(0, 6))]
        extra.append(("add_business_days", [d.isoformat(), rng.randint(-20, 20), hol]))
        extra.append(("business_days_between", [d.isoformat(), (dt.date(2024, 1, 1) + dt.timedelta(days=rng.randint(0, 60))).isoformat(), hol]))
    for t in tests:
        extra.append((t["fn"], t["args"]))
    checked = 0
    for fn, args in extra:
        o = call(ORACLE[fn], args)
        if o is None:
            continue
        checked += 1
        r = call(getattr(R, fn), args)
        if r != o:
            bad += 1
            print("DISAGREE", fn, json.dumps(args), "ref", json.dumps(r), "oracle", json.dumps(o))
    print(f"checked {checked}, disagreements {bad}")


if __name__ == "__main__":
    main()
