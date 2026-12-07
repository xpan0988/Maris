#!/usr/bin/env python3
"""Implementation task: implement one SPEC.md section in solution.py.

  implkit.py make <item> <dir>        write SPEC.md (header + that section) into <dir>
  implkit.py score <item> <file>      run the item's hidden tests (prints JSON)

Scoring runs the solution in a child process with posixpath, os.path, ntpath
and shlex blocked (members are told), 3 s per test.
"""
import json, os, re, subprocess, sys
HERE = os.path.dirname(os.path.abspath(__file__))
SECTION = {"cron": 1, "busday": 2, "split": 3, "alloc": 4, "rank": 5, "path": 6}
ITEM_FUNCS = {"cron": ["cron_next"], "busday": ["add_business_days", "business_days_between"],
              "split": ["split_args"], "alloc": ["allocate"], "rank": ["rank"], "path": ["normalize_path"]}


def spec_for(item):
    text = open(os.path.join(HERE, "SPEC.md")).read()
    parts = re.split(r"(?m)^## ", text)
    header = parts[0]
    sec = [p for p in parts[1:] if p.startswith(f"{SECTION[item]}. ")][0]
    return header + "## " + sec


def make(item, d):
    os.makedirs(d, exist_ok=True)
    with open(os.path.join(d, "SPEC.md"), "w") as f:
        f.write(spec_for(item))


CHILD = r'''
import json, sys, signal, types, importlib.abc
BANNED = {"posixpath", "ntpath", "shlex", "genericpath"}
class Block(importlib.abc.MetaPathFinder):
    def find_spec(self, name, path, target=None):
        if name in BANNED:
            raise ImportError("banned: " + name)
        return None
for b in BANNED:
    sys.modules.pop(b, None)
sys.meta_path.insert(0, Block())
src = open(sys.argv[1]).read()
tests = json.load(open(sys.argv[2]))
mod = types.ModuleType("solution")
out = []
def alarm(*_): raise TimeoutError()
try:
    # os.path is posixpath: make attribute access fail too
    import os as _os
    _os.path = None
    exec(compile(src, "solution.py", "exec"), mod.__dict__)
    load_error = None
except BaseException as e:
    load_error = type(e).__name__ + ": " + str(e)[:200]
for t in tests:
    if load_error:
        out.append({"raises": "LoadError"}); continue
    signal.signal(signal.SIGALRM, alarm); signal.alarm(3)
    try:
        v = getattr(mod, t["fn"])(*t["args"])
        v = json.loads(json.dumps(v))
    except ValueError:
        v = {"raises": "ValueError"}
    except BaseException as e:
        v = {"raises": type(e).__name__}
    finally:
        signal.alarm(0)
    out.append(v)
print(json.dumps({"load_error": load_error, "values": out}))
'''


def score(item, solution):
    tests = [t for t in json.load(open(os.path.join(HERE, "hidden_tests.json"))) if t["item"] == item]
    tp = os.path.join(os.path.dirname(os.path.abspath(solution)), ".tests.json")
    tmp_tests = os.environ.get("TMPDIR", "/tmp") + f"/impl-{os.getpid()}-{item}.json"
    with open(tmp_tests, "w") as f:
        json.dump(tests, f)
    if not os.path.exists(solution):
        res = {"load_error": "missing", "values": [{"raises": "LoadError"}] * len(tests)}
    else:
        try:
            p = subprocess.run([sys.executable, "-I", "-c", CHILD, solution, tmp_tests], capture_output=True,
                               text=True, timeout=600)
            res = json.loads(p.stdout.strip().splitlines()[-1])
        except Exception as e:  # noqa
            res = {"load_error": f"child: {e}", "values": [{"raises": "LoadError"}] * len(tests)}
    os.unlink(tmp_tests)
    rows, clauses = [], {}
    for t, v in zip(tests, res["values"]):
        ok = v == t["expect"]
        rows.append({"id": t["id"], "clause": t["clause"], "ok": ok})
        clauses.setdefault(t["clause"], True)
        clauses[t["clause"]] &= ok
    passed = sum(r["ok"] for r in rows)
    return {"item": item, "passed": passed, "of": len(rows), "load_error": res["load_error"],
            "failed_ids": [r["id"] for r in rows if not r["ok"]],
            "failed_clauses": sorted(c for c, ok in clauses.items() if not ok and c != "random"),
            "random_failed": sum(1 for r in rows if r["clause"] == "random" and not r["ok"])}


if __name__ == "__main__":
    if sys.argv[1] == "make":
        make(sys.argv[2], sys.argv[3])
    elif sys.argv[1] == "score":
        print(json.dumps(score(sys.argv[2], sys.argv[3])))
