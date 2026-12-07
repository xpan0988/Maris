#!/usr/bin/env python3
"""Hidden tests: `python3 tests.py build` writes hidden_tests.json.

Each test: {id, item, fn, args, expect, clause}. `expect` is the reference's
value or {"raises": "ValueError"}. Hand-written cases name the SPEC clause they
probe; random cases have clause "random". The observer's only; members never see it.
"""
import json, os, random, string, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import reference as R

ITEMS = {
    "cron": ["cron_next"],
    "busday": ["add_business_days", "business_days_between"],
    "split": ["split_args"],
    "alloc": ["allocate"],
    "rank": ["rank"],
    "path": ["normalize_path"],
}
FN_ITEM = {fn: item for item, fns in ITEMS.items() for fn in fns}


def run(fn, args):
    try:
        return getattr(R, fn)(*args)
    except ValueError:
        return {"raises": "ValueError"}


def cases():
    out = []
    def T(clause, fn, *args):
        out.append((clause, fn, list(args)))

    # ---------------- cron
    c = "cron_next"
    T("cron.basic", c, "*/15 * * * *", "2024-01-01 00:00")
    T("cron.basic", c, "0 0 1 1 *", "2024-06-01 12:00")
    T("cron.basic", c, "30 9 * * *", "2024-01-31 23:59")
    T("cron.strict", c, "* * * * *", "2024-02-28 23:59")
    T("cron.strict", c, "30 9 * * *", "2024-01-01 09:30")
    T("cron.strict", c, "30 9 * * *", "2024-01-01 09:29")
    T("cron.range_step", c, "0 9-17/4 * * *", "2024-01-01 13:00")
    T("cron.range_step", c, "5,10-12 * * * *", "2024-01-01 10:10")
    T("cron.range_step", c, "0 0 1-31/10 * *", "2024-01-22 00:00")
    T("cron.n_step", c, "10/20 * * * *", "2024-01-01 10:31")
    T("cron.n_step", c, "0 20/3 * * *", "2024-01-01 20:00")
    T("cron.n_step", c, "0 0 25/3 * *", "2024-02-26 00:00")
    T("cron.n_step", c, "0 0 * * MON/2", "2024-01-03 00:00")  # 1,3,5,7: Wed->Fri
    T("cron.n_step", c, "0 0 * * MON/2", "2024-01-05 00:00")  # Fri -> Sun (7)
    T("cron.star_step", c, "*/7 * * * *", "2024-01-01 00:56")
    T("cron.star_step", c, "0 0 */10 * *", "2024-01-01 00:00")  # 1,11,21,31
    T("cron.star_step", c, "0 0 */10 * *", "2024-01-21 00:00")
    T("cron.star_step", c, "0 0 1 */5 *", "2024-01-01 00:00")  # months 1,6,11
    T("cron.names", c, "0 0 * jan,Jul *", "2024-02-10 00:00")
    T("cron.names", c, "0 12 * * mon-fri", "2024-01-05 12:00")
    T("cron.names", c, "0 0 * * Sun", "2024-01-01 00:00")
    T("cron.names", c, "0 0 1 DEC-dec *", "2024-01-01 00:00")
    T("cron.dow7", c, "0 0 * * 7", "2024-01-01 00:00")
    T("cron.dow7", c, "0 0 * * 6-7", "2024-01-01 00:00")
    T("cron.dow7", c, "0 0 * * 0,7", "2024-01-08 00:00")
    T("cron.or", c, "0 0 13 * FRI", "2024-01-01 00:00")
    T("cron.or", c, "0 0 13 * FRI", "2024-01-05 00:00")
    T("cron.or", c, "0 0 1 * MON", "2024-01-23 00:00")
    T("cron.or", c, "0 0 */1 * MON", "2024-01-02 00:00")
    T("cron.or", c, "0 0 1,15 * 1-5", "2024-06-07 00:00")
    T("cron.or", c, "0 0 29 2 MON", "2097-03-01 00:00")
    T("cron.and_star", c, "0 0 * * MON", "2024-01-02 00:00")
    T("cron.and_star", c, "0 0 15 * *", "2024-01-16 00:00")
    T("cron.and_star", c, "0 0 13 2 *", "2024-02-14 00:00")
    T("cron.horizon", c, "0 0 30 2 *", "2024-01-01 00:00")
    T("cron.horizon", c, "0 0 31 4,6,9,11 *", "2024-01-01 00:00")
    T("cron.horizon", c, "0 0 29 2 *", "2097-03-01 00:00")  # 2100 is not leap
    T("cron.horizon", c, "0 0 29 2 *", "2024-02-29 00:00")
    T("cron.month_end", c, "0 0 31 * *", "2024-04-15 00:00")
    T("cron.month_end", c, "59 23 31 12 *", "2024-12-31 23:59")
    T("cron.spaces", c, "  0   0  * * *  ", "2024-01-01 00:00")
    for bad in ["* * * *", "* * * * * *", "60 * * * *", "* 24 * * *", "* * 0 * *",
                "* * * 13 *", "* * * * 8", "*/0 * * * *", "5-1 * * * *", ",5 * * * *",
                "* * * * FUN", "a * * * *", "1-2-3 * * * *", "5/ * * * *", "* * * JAN-FOO *",
                "* * * * SAT-SUN", "1,,2 * * * *"]:
        T("cron.invalid", c, bad, "2024-01-01 00:00")

    # ---------------- business days
    a, b = "add_business_days", "business_days_between"
    H = ["2024-01-15", "2024-01-01", "2024-01-15", "2024-01-13"]  # dup, unsorted, a Saturday
    T("busday.add_pos", a, "2024-01-05", 1, [])          # Fri -> Mon
    T("busday.add_pos", a, "2024-01-12", 1, H)           # Fri -> Tue (Mon holiday)
    T("busday.add_pos", a, "2024-01-02", 10, H)
    T("busday.add_pos", a, "2024-01-03", 1, [])
    T("busday.add_from_nonbusiness", a, "2024-01-06", 1, [])   # Sat -> Mon
    T("busday.add_from_nonbusiness", a, "2024-01-15", 1, H)    # holiday Mon -> Tue
    T("busday.add_from_nonbusiness", a, "2024-01-07", -1, [])  # Sun -> Fri
    T("busday.add_neg", a, "2024-01-08", -1, [])         # Mon -> Fri
    T("busday.add_neg", a, "2024-01-16", -1, H)          # Tue -> Fri (Mon holiday)
    T("busday.add_neg", a, "2024-01-02", -1, H)          # Tue -> Fri Dec 29 (Jan 1 holiday)
    T("busday.add_neg", a, "2024-01-31", -15, H)
    T("busday.add_zero", a, "2024-01-03", 0, [])
    T("busday.add_zero", a, "2024-01-06", 0, [])         # Sat -> Mon
    T("busday.add_zero", a, "2024-01-13", 0, H)          # Sat -> Tue (Mon holiday)
    T("busday.add_zero", a, "2024-01-01", 0, H)          # holiday Mon -> Tue
    T("busday.between_pos", b, "2024-01-05", "2024-01-08", [])  # Fri->Mon = 1
    T("busday.between_pos", b, "2024-01-03", "2024-01-03", [])
    T("busday.between_pos", b, "2024-01-01", "2024-01-31", H)
    T("busday.between_pos", b, "2024-01-06", "2024-01-07", [])
    T("busday.between_neg", b, "2024-01-08", "2024-01-05", [])  # -1
    T("busday.between_neg", b, "2024-01-07", "2024-01-05", [])  # Sun->Fri: (Fri,Sun] = 0
    T("busday.between_neg", b, "2024-01-31", "2024-01-01", H)
    T("busday.between_neg", b, "2024-01-16", "2024-01-12", H)   # (Fri, Tue] minus Mon hol = 1 -> -1
    T("busday.holiday_forms", b, "2023-12-29", "2024-01-16", H + ["2024-01-14"])

    # ---------------- split_args
    s = "split_args"
    for line, clause in [
        ("a b  c", "split.basic"), ("  a\tb\nc  ", "split.basic"), ("", "split.basic"), (" \t\n ", "split.basic"),
        ("a\\ b", "split.bs_outside"), ("\\'x", "split.bs_outside"), ("\\\\", "split.bs_outside"),
        ("\\#x", "split.bs_outside"), ("a\\\"b", "split.bs_outside"), ("\\n", "split.bs_outside"),
        ("a\\\nb", "split.continuation"), ("a \\\n b", "split.continuation"), ("\\\n", "split.continuation"),
        ("abc\\", "split.trailing_bs"), ("a b\\", "split.trailing_bs"),
        ("'a b'", "split.single"), ("'a\\'", "split.single"), ("'a\"b'", "split.single"), ("'$x \\n'", "split.single"),
        ('"a\\"b"', "split.double_esc"), ('"\\$x"', "split.double_esc"), ('"\\n"', "split.double_esc"),
        ('"a\\\\b"', "split.double_esc"), ('"\\`"', "split.double_esc"), ('"a\\\'b"', "split.double_esc"),
        ('"a b\tc"', "split.double_esc"),
        ('"a\\\nb"', "split.double_continuation"), ('x"\\\n"y', "split.double_continuation"),
        ("'abc", "split.unterminated"), ('"abc', "split.unterminated"), ('"abc\\"', "split.unterminated"),
        ("a'b", "split.unterminated"),
        ("a\"b c\"'d'", "split.concat"), ("'a'\"b\"c", "split.concat"), ("x'' y", "split.concat"),
        ("''", "split.empty"), ("a '' b", "split.empty"), ('""""', "split.empty"), ('a ""', "split.empty"),
        ("'' \"\"", "split.empty"),
        ("a #c d\ne", "split.comment"), ("a#b", "split.comment"), ("#x", "split.comment"),
        ("'#'", "split.comment"), ("a \\#b", "split.comment"), ("a\n#c\nb", "split.comment"),
        ('""#x', "split.comment"), ("a #'unclosed\nb", "split.comment"), ("a\t#c", "split.comment"),
        ("x #", "split.comment"),
    ]:
        T(clause, s, line)

    # ---------------- allocate
    al = "allocate"
    T("alloc.basic", al, 10, [1, 1, 1])
    T("alloc.basic", al, 100, [1, 2, 3])
    T("alloc.basic", al, 7, [5])
    T("alloc.tie_weight", al, 2, [1, 3])
    T("alloc.tie_weight", al, 2, [3, 1])
    T("alloc.tie_weight", al, 6, [1, 3, 1, 3])
    T("alloc.tie_weight", al, 5, [2, 6, 6, 2])
    T("alloc.tie_index", al, 1, [1, 1, 1])
    T("alloc.tie_index", al, 2, [1, 1, 1])
    T("alloc.tie_index", al, 5, [2, 2, 2, 2])
    T("alloc.negative", al, -10, [1, 1, 1])
    T("alloc.negative", al, -2, [1, 3])
    T("alloc.negative", al, -1, [1, 1])
    T("alloc.zero", al, 5, [0, 1, 0, 1])
    T("alloc.zero", al, 0, [3, 4])
    T("alloc.zero", al, 3, [0, 0, 7])
    T("alloc.invalid", al, 5, [])
    T("alloc.invalid", al, 5, [0, 0])
    T("alloc.invalid", al, 5, [1, -1, 3])
    T("alloc.exact", al, 10**20 + 1, [1, 10**19, 3])
    T("alloc.exact", al, 10**18, [1, 1, 1])
    T("alloc.exact", al, 2**61 + 3, [2**40, 7, 2**40])

    # ---------------- rank
    r = "rank"
    for m in ["standard", "modified", "dense", "ordinal", "fractional"]:
        T("rank." + m, r, [10, 20, 20, 5], m)
        T("rank." + m, r, [3, 3, 3], m)
        T("rank.none", r, [None, 5, None, 5, 7], m)
        T("rank.desc", r, [-1, 0, 2.5, -1], m)
    T("rank.desc", r, [10, 20, 30], "standard")
    T("rank.mixed", r, [1, 1.0, 2, 0], "dense")
    T("rank.mixed", r, [0.0, -0.0, 1], "modified")
    T("rank.empty", r, [], "dense")
    T("rank.empty", r, [None, None], "ordinal")
    T("rank.invalid", r, [1, 2], "average")
    T("rank.invalid", r, [1, 2], "Standard")
    T("rank.invalid", r, [], "min")

    # ---------------- normalize_path
    p = "normalize_path"
    for path, clause in [
        ("", "path.empty"), ("//a/b", "path.prefix"), ("///a", "path.prefix"), ("//", "path.prefix"),
        ("/", "path.prefix"), ("////", "path.prefix"), ("//..", "path.prefix"),
        ("a//b/./c/", "path.components"), ("./.", "path.components"), ("a/./", "path.components"),
        ("a/../b", "path.dotdot"), ("a/../..", "path.dotdot"), ("../a", "path.dotdot_rel"),
        ("a/../../b", "path.dotdot_rel"), ("../../a/..", "path.dotdot_rel"), ("../..", "path.dotdot_rel"),
        ("/../a", "path.dotdot_abs"), ("/a/../../b", "path.dotdot_abs"), ("/..", "path.dotdot_abs"),
        ("...", "path.names"), ("a/.../b", "path.names"), (".a/..b/b..", "path.names"),
        ("a/b/..", "path.dotdot"), ("a/..", "path.dotdot"),
    ]:
        T(clause, p, path)
    return out


def random_cases(rng):
    out = []
    # cron: random valid-ish expressions
    mins = ["*", "0", "*/5", "15,45", "10-20/5", "7/13", "59"]
    hrs = ["*", "0", "9-17", "*/6", "23", "3/7"]
    doms = ["*", "1", "15", "31", "*/10", "28-31", "29"]
    mons = ["*", "2", "jan,jul", "*/3", "FEB-apr", "12"]
    dows = ["*", "0", "7", "mon-fri", "SAT,sun", "2/2", "5"]
    for _ in range(30):
        e = " ".join(rng.choice(x) for x in (mins, hrs, doms, mons, dows))
        y = rng.randint(2023, 2099); mo = rng.randint(1, 12); d = rng.randint(1, 28)
        out.append(("random", "cron_next", [e, f"{y:04d}-{mo:02d}-{d:02d} {rng.randint(0,23):02d}:{rng.randint(0,59):02d}"]))
    # business days
    import datetime as dt
    base = dt.date(2024, 1, 1)
    for _ in range(20):
        hol = sorted({(base + dt.timedelta(days=rng.randint(0, 90))).isoformat() for _ in range(rng.randint(0, 8))})
        d0 = (base + dt.timedelta(days=rng.randint(0, 80))).isoformat()
        if rng.random() < 0.5:
            out.append(("random", "add_business_days", [d0, rng.randint(-25, 25), hol]))
        else:
            d1 = (base + dt.timedelta(days=rng.randint(0, 80))).isoformat()
            out.append(("random", "business_days_between", [d0, d1, hol]))
    # split_args
    alpha = ["a", "b", " ", " ", "\t", "\n", "'", '"', "\\", "#", "$", "x"]
    for _ in range(30):
        out.append(("random", "split_args", ["".join(rng.choice(alpha) for _ in range(rng.randint(1, 14)))]))
    # allocate
    for _ in range(20):
        w = [rng.choice([0, 1, 2, 3, 5, 7, 10**12]) for _ in range(rng.randint(1, 6))]
        if not any(w):
            w[0] = 1
        out.append(("random", "allocate", [rng.choice([-1, 1]) * rng.randint(0, 10**rng.randint(1, 22)), w]))
    # rank
    for _ in range(15):
        sc = [rng.choice([None, 1, 2, 2, 3, 3.0, -1, 0]) for _ in range(rng.randint(0, 8))]
        out.append(("random", "rank", [sc, rng.choice(["standard", "modified", "dense", "ordinal", "fractional"])]))
    # normalize_path
    comps = ["", ".", "..", "a", "b", "...", ".x"]
    for _ in range(25):
        lead = rng.choice(["", "/", "//", "///"])
        out.append(("random", "normalize_path", [lead + "/".join(rng.choice(comps) for _ in range(rng.randint(0, 6)))]))
    return out


def build():
    rng = random.Random(20261206)
    tests = []
    for i, (clause, fn, args) in enumerate(cases() + random_cases(rng)):
        tests.append({"id": i, "item": FN_ITEM[fn], "fn": fn, "args": args, "expect": run(fn, args), "clause": clause})
    return tests


if __name__ == "__main__":
    tests = build()
    path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "hidden_tests.json")
    with open(path, "w") as f:
        json.dump(tests, f, indent=0)
    from collections import Counter
    print(len(tests), Counter(t["item"] for t in tests))
