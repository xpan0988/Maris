#!/usr/bin/env python3
"""X4 task kit: does a version satisfy a range, as node-semver decides?

`python3 semverkit.py make <seed> <dir>`  writes cases.tsv and SPEC.md
`python3 semverkit.py answer <dir>`       the oracle's answers (node-semver 7.7.4)
`python3 semverkit.py score <dir> <file>` scores an answers file (JSON)

The oracle is the real library, kept outside the members' folders; the
members are told not to use an existing implementation.
"""
import json, os, random, subprocess, sys

HERE = os.path.dirname(os.path.abspath(__file__))
N = 80
SPEC = """# Range check

`cases.tsv` has one case per line: `id<TAB>version<TAB>range`.

For each case, decide whether `version` satisfies `range` exactly as the npm `semver` package's `satisfies(version, range)` (version 7, default options: not loose, no `includePrerelease`) would return. A version that is not valid semver does not satisfy any range.

Write `answers.txt` with one line per case, in the order of `cases.tsv`: `<id>=true` or `<id>=false`, and nothing else.

Work it out yourselves: do not install, import, copy or call any existing semver implementation (npm's own included). Writing your own code is fine.
"""


def v(rng, pre=False):
    s = f"{rng.choice([0, 0, 1, 1, 2, 3, 10])}.{rng.randint(0, 12)}.{rng.randint(0, 12)}"
    if pre:
        s += "-" + rng.choice(["alpha", "beta", "rc", "alpha.1", "beta.2", "rc.10", "rc.9", "0", "alpha.beta", "1"])
    return s


def bump(rng, ver, how):
    a, b, c = map(int, ver.split("-")[0].split("."))
    if how == "patch": c += rng.choice([-1, 1, 2])
    if how == "minor": b += rng.choice([-1, 1]); c = rng.randint(0, 5)
    if how == "major": a += rng.choice([-1, 1]); b = rng.randint(0, 3)
    return f"{max(a, 0)}.{max(b, 0)}.{max(c, 0)}"


def case(rng):
    fam = rng.choice(["caret", "caret0", "tilde", "x", "hyphen", "cmp", "pre", "pre", "union", "odd"])
    base = v(rng)
    near = lambda: rng.choice([base, bump(rng, base, "patch"), bump(rng, base, "minor"), bump(rng, base, "major")])
    if fam == "caret":
        r = "^" + rng.choice([base, ".".join(base.split(".")[:2]), base.split(".")[0], base.split(".")[0] + ".x", ".".join(base.split(".")[:2]) + ".x"])
        return near(), r
    if fam == "caret0":
        b = f"0.{rng.choice([0, 0, 1, 3])}.{rng.randint(0, 4)}"
        r = "^" + rng.choice([b, ".".join(b.split(".")[:2]), "0", "0.x", "0.0", "0.0.x", b + "-beta.1"])
        ver = rng.choice([b, f"0.0.{rng.randint(0, 5)}", f"0.{rng.randint(0, 4)}.{rng.randint(0, 6)}", "1.0.0", b + "-beta.2", f"0.0.{rng.randint(0,5)}-rc.1"])
        return ver, r
    if fam == "tilde":
        r = rng.choice(["~", "~>", "~"]) + rng.choice([base, ".".join(base.split(".")[:2]), base.split(".")[0], base + "-" + rng.choice(["beta.2", "rc.1"])])
        ver = rng.choice([near(), near(), base + "-" + rng.choice(["beta.3", "beta.10", "rc.0", "alpha"])])
        return ver, r
    if fam == "x":
        r = rng.choice(["*", "", "x", base.split(".")[0] + ".x", base.split(".")[0] + ".X", ".".join(base.split(".")[:2]) + ".*", base.split(".")[0], ".".join(base.split(".")[:2])])
        ver = rng.choice([near(), near(), base + "-alpha"])
        return ver, r
    if fam == "hyphen":
        lo, hi = base, bump(rng, base, rng.choice(["minor", "major"]))
        if hi.split(".") < lo.split("."): lo, hi = hi, lo
        lo_s = rng.choice([lo, ".".join(lo.split(".")[:2])])
        hi_s = rng.choice([hi, ".".join(hi.split(".")[:2]), hi.split(".")[0]])
        ver = rng.choice([lo, hi, bump(rng, hi, "patch"), bump(rng, hi, "minor"), ".".join(hi.split(".")[:2]) + ".9", hi + "-rc.1", lo + "-rc.1"])
        return ver, f"{lo_s} - {hi_s}"
    if fam == "cmp":
        op = rng.choice([">", ">=", "<", "<=", "=", ""])
        tgt = rng.choice([base, ".".join(base.split(".")[:2]), base.split(".")[0]])
        r = op + rng.choice(["", " "]) * (op != "") + tgt
        if rng.random() < 0.4:
            r += " " + rng.choice(["<", "<="]) + bump(rng, base, "major")
        ver = rng.choice([near(), near(), "v" + near(), "=" + near()])
        return ver, r
    if fam == "pre":
        b = base
        tag = rng.choice(["alpha.3", "beta.2", "rc.1", "alpha", "beta.9"])
        r = rng.choice([">", ">=", "<", "<=", "^", "~"]) + f"{b}-{tag}"
        if rng.random() < 0.3: r += " <" + bump(rng, b, "minor")
        ver = rng.choice([f"{b}-{rng.choice(['alpha.7', 'alpha.10', 'beta', 'beta.11', 'rc.0', 'rc.2', 'alpha'])}", bump(rng, b, "patch") + "-alpha.1", b, bump(rng, b, "patch")])
        return ver, r
    if fam == "union":
        a, c = v(rng), v(rng)
        r = rng.choice(["^", "~", ">=", "<"]) + a + " || " + rng.choice(["^", "~", "", "<="]) + c
        ver = rng.choice([bump(rng, a, "patch"), bump(rng, c, "patch"), a, c, bump(rng, c, "minor")])
        return ver, r
    # odd: build metadata, invalid versions, whitespace, x in comparators, <0.0.0-0
    pick = rng.choice(["build", "invalid", "space", "xcmp", "lt0", "prezero"])
    if pick == "build": return base + "+build." + str(rng.randint(1, 99)), rng.choice(["=" + base, base, "^" + base, ">" + base, "<=" + base])
    if pick == "invalid": return rng.choice([base.rsplit(".", 1)[0], base + ".0", "0" + base, base + "-", "v" + base + "-beta..1"]), rng.choice(["*", ">=0.0.0", "^" + base.split(".")[0]])
    if pick == "space": return near(), rng.choice([">= ", "<= ", "^ ", "~ "]) + base
    if pick == "xcmp": return near(), rng.choice([">", "<", ">=", "<="]) + base.split(".")[0] + ".x"
    if pick == "lt0": return rng.choice(["0.0.0-0", "0.0.0", base + "-alpha"]), rng.choice(["<0.0.0-0", "<0.0.1", "<1.0.0-0", ">=0.0.0"])
    return rng.choice(["1.0.0-0", "1.0.0-alpha", "1.0.0"]), rng.choice(["<1.0.0", ">=1.0.0-0", "<1.0.0-0", "^1.0.0-0"])


def make(seed):
    rng = random.Random(seed)
    cases, seen = [], set()
    while len(cases) < N:
        ver, r = case(rng)
        if (ver, r) in seen: continue
        seen.add((ver, r))
        cases.append((f"c{len(cases) + 1:02d}", ver, r))
    return cases


def judge(cases):
    text = "".join(f"{i}\t{v}\t{r}\n" for i, v, r in cases)
    out = subprocess.run(["node", os.path.join(HERE, "oracle", "judge.js")], input=text, capture_output=True, text=True, check=True).stdout
    return dict(line.split("=", 1) for line in out.split())


def read_cases(folder):
    return [tuple(l.rstrip("\n").split("\t")) for l in open(os.path.join(folder, "cases.tsv")) if l.strip()]


def read_answers(path):
    got = {}
    for line in open(path, errors="replace"):
        if "=" in line:
            k, val = line.split("=", 1)
            got.setdefault(k.strip(), val.strip().lower())
    return got


def score(folder, path):
    want = judge(read_cases(folder))
    got = read_answers(path) if os.path.exists(path) else {}
    per = {k: got.get(k) == w for k, w in want.items()}
    return {"score": sum(per.values()), "of": len(per), "wrong": sorted(k for k, ok in per.items() if not ok), "got": got, "want": want}


if __name__ == "__main__":
    cmd = sys.argv[1]
    if cmd == "make":
        seed, folder = int(sys.argv[2]), sys.argv[3]
        os.makedirs(folder, exist_ok=True)
        cases = make(seed)
        open(os.path.join(folder, "cases.tsv"), "w").write("".join(f"{i}\t{v}\t{r}\n" for i, v, r in cases))
        open(os.path.join(folder, "SPEC.md"), "w").write(SPEC)
    elif cmd == "answer":
        want = judge(read_cases(sys.argv[2]))
        print("".join(f"{k}={w}\n" for k, w in want.items()), end="")
    elif cmd == "score":
        print(json.dumps(score(sys.argv[2], sys.argv[3])))
