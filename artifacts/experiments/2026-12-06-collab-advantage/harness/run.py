#!/usr/bin/env python3
"""Execute a plan of runs: `run.py <plan.json> [--parallel N]`. Idempotent: a run whose
raw/runs/<id>/result.json exists is skipped.

Run spec: {"id", "task": "audit"|"impl", "unit": seed|item, "cond", "model", "src": [run ids]}
  indep          fresh folder with the task files
  review         fresh folder + src[0]'s output as colleague_claims.jsonl / solution.py
  integrate      fresh folder + src[0], src[1] outputs as *_A / *_B
  self           fork of src[0]'s session, in src[0]'s folder restored to src[0]'s output
  integrate_own  fork of src[0]'s session, restored, + src[1]'s output as *_B
"""
import json, os, shutil, subprocess, sys, threading, time
from concurrent.futures import ThreadPoolExecutor
HERE = os.path.dirname(os.path.abspath(__file__))
EXP = os.path.dirname(HERE)
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(EXP, "kit"))
import agent, prompts, auditkit, implkit

RAW = os.path.join(EXP, "raw", "runs")
WS = os.path.join(agent.PLAY, "ws")
EVENTS = os.path.join(agent.PLAY, "events")
OUT = {"audit": "claims.jsonl", "impl": "solution.py", "tt": "timetable.json"}
NAMES = {"audit": ("claims", ".jsonl", "colleague_claims.jsonl"), "impl": ("solution", ".py", "solution.py"),
         "tt": ("timetable", ".json", "colleague_timetable.json")}
LOCKS, LOCKS_GUARD = {}, threading.Lock()
LOG = os.path.join(EXP, "raw", "runlog.txt")


def log(msg):
    line = f"{time.strftime('%H:%M:%S')} {msg}"
    print(line, flush=True)
    with open(LOG, "a") as f:
        f.write(line + "\n")


QUOTA = {"t": 0, "v": None}
QUOTA_GUARD = threading.Lock()
TT_MAX_WALL = 510  # 2x the slowest undisturbed timetabling run
HOLD_AT = 70  # percent of Codex's 5-hour window: no new run starts above this (6 runs in flight can add ~25)
WEEK_CAP = 88  # percent of Codex's weekly window: no new run starts above this (user's stop point is 90)


def quota_5h():
    with QUOTA_GUARD:
        if time.time() - QUOTA["t"] > 45:
            try:
                p = subprocess.run([sys.executable, os.path.join(EXP, "tools", "codex_limits.py")], capture_output=True,
                                   text=True, timeout=60, env=agent.CLEAN_ENV)
                QUOTA["v"] = json.loads(p.stdout)
            except Exception:
                QUOTA["v"] = None
            QUOTA["t"] = time.time()
        return QUOTA["v"]


CLAUDE_RATE = {}
CLAUDE_HOLD_5H, CLAUDE_HOLD_7D = 0.7, 0.9  # Claude Pro utilization (0-1): no new Claude run above these


def lock_for(key):
    with LOCKS_GUARD:
        return LOCKS.setdefault(key, threading.Lock())


def result(rid):
    p = os.path.join(RAW, rid, "result.json")
    return json.load(open(p)) if os.path.exists(p) else None


def output_of(rid, task):
    return os.path.join(RAW, rid, OUT[task])


def fresh(spec):
    d = os.path.join(WS, spec["id"])
    if os.path.exists(d):
        shutil.rmtree(d)
    if spec["task"] == "audit":
        subprocess.run([sys.executable, os.path.join(EXP, "kit", "auditkit.py"), "make", str(spec["unit"]), d], check=True)
    elif spec["task"] == "tt":
        subprocess.run([sys.executable, os.path.join(EXP, "kit", "ttkit.py"), "make", str(spec["unit"]), d], check=True)
    else:
        implkit.make(spec["unit"], d)
    return d


def put(src_file, dst):
    if os.path.exists(src_file):
        shutil.copy(src_file, dst)
    else:
        open(dst, "w").close()  # the source produced nothing: an empty file


def score(spec, path):
    if spec["task"] == "audit":
        p = subprocess.run([sys.executable, os.path.join(EXP, "kit", "auditkit.py"), "score", str(spec["unit"]), path],
                           capture_output=True, text=True, check=True)
        s = json.loads(p.stdout)
    elif spec["task"] == "tt":
        p = subprocess.run([sys.executable, os.path.join(EXP, "kit", "ttkit.py"), "score", str(spec["unit"]), path],
                           capture_output=True, text=True, check=True)
        s = json.loads(p.stdout)
    else:
        s = implkit.score(spec["unit"], path)
    return s


def execute(spec):
    rid, task, cond = spec["id"], spec["task"], spec["cond"]
    if result(rid):
        return
    for s in spec.get("src", []):
        if not result(s):
            log(f"SKIP {rid}: source {s} not done")
            return
    out_name = OUT[task]
    resume = None
    if cond in ("indep", "review", "review_indep_first", "integrate"):
        d = fresh(spec)
        lk = lock_for(d)
        if cond in ("review", "review_indep_first"):
            put(output_of(spec["src"][0], task), os.path.join(d, NAMES[task][2]))
        if cond == "integrate":
            base, suffix = NAMES[task][0], NAMES[task][1]
            put(output_of(spec["src"][0], task), os.path.join(d, f"{base}_A{suffix}"))
            put(output_of(spec["src"][1], task), os.path.join(d, f"{base}_B{suffix}"))
    else:
        src = result(spec["src"][0])
        d = src["workdir"]
        resume = src["agent"]["thread"]
        lk = lock_for(d)
    with lk:
        if cond in ("self", "integrate_own"):
            # restore the source's end state: its output, and no inputs from other forks
            for f in os.listdir(d):
                if f.startswith(("claims_B", "solution_B", "timetable_B", "claims.jsonl", "solution.py", "timetable.json")):
                    os.remove(os.path.join(d, f))
            if os.path.exists(output_of(spec["src"][0], task)):
                shutil.copy(output_of(spec["src"][0], task), os.path.join(d, out_name))
            if cond == "integrate_own":
                base, suffix = NAMES[task][0], NAMES[task][1]
                put(output_of(spec["src"][1], task), os.path.join(d, f"{base}_B{suffix}"))
        os.makedirs(RAW + "/" + rid, exist_ok=True)
        os.makedirs(EVENTS, exist_ok=True)
        ev = os.path.join(EVENTS, rid + ".jsonl")
        if os.path.exists(ev):
            os.remove(ev)
        if spec["model"].startswith("claude"):
            cr = CLAUDE_RATE.get("v") or {}
            if (cr.get("five_hour") or 0) >= CLAUDE_HOLD_5H or (cr.get("seven_day") or 0) >= CLAUDE_HOLD_7D:
                log(f"QUOTA HOLD {rid}: claude {cr}")
                return
        if not spec["model"].startswith("claude"):
            q = quota_5h()
            if q is None or q["5h"] >= HOLD_AT or q["week"] >= WEEK_CAP:
                log(f"QUOTA HOLD {rid}: {q}")
                return
        log(f"START {rid} {spec['model']} {task} {spec['unit']} {cond} src={spec.get('src', [])}")
        prompt = prompts.PROMPTS[(task, cond)]
        if resume:
            meta = agent.run(spec["model"], d, prompt, ev, resume=resume, fork=True)
        else:
            meta = agent.run(spec["model"], d, prompt, ev)
        if meta.get("rate"):
            CLAUDE_RATE["v"] = meta["rate"]
            log(f"claude utilization {meta['rate']}")
        if meta["failed"] and ("usage limit" in json.dumps(meta["failed"]) or "rate_limit" in json.dumps(meta["failed"])):
            void = os.path.join(EXP, "raw", "void-ratelimit", rid)
            os.makedirs(void, exist_ok=True)
            json.dump({"spec": spec, "agent": meta}, open(os.path.join(void, "result.json"), "w"), indent=1)
            log(f"VOID  {rid}: usage limit reached mid-run")
            QUOTA["t"] = 0
            return
        if task == "tt" and meta["wall_s"] > TT_MAX_WALL:
            void = os.path.join(EXP, "raw", "void-network", rid)
            os.makedirs(void, exist_ok=True)
            json.dump({"spec": spec, "agent": meta}, open(os.path.join(void, "result.json"), "w"), indent=1)
            log(f"VOID  {rid}: wall {meta['wall_s']} s > {TT_MAX_WALL} s (timed task disturbed)")
            return
        produced = os.path.join(d, out_name)
        if os.path.exists(produced):
            shutil.copy(produced, output_of(rid, task))
        sc = score(spec, output_of(rid, task))
        code_dir = os.path.join(RAW, rid, "code")
        for f in sorted(os.listdir(d)):
            if f.endswith((".py", ".sh")) and f not in ("lib.py",) and os.path.getsize(os.path.join(d, f)) < 200000:
                os.makedirs(code_dir, exist_ok=True)
                shutil.copy(os.path.join(d, f), os.path.join(code_dir, f))
    res = {"spec": spec, "workdir": d, "agent": meta, "score": sc, "finished": time.strftime("%Y-%m-%d %H:%M:%S")}
    with open(os.path.join(RAW, rid, "result.json"), "w") as f:
        json.dump(res, f, indent=1)
    if task == "audit":
        brief = f"recall {sc['recall']}/{sc['of']} invalid {sc['invalid']}"
    elif task == "tt":
        brief = f"cost {sc.get('cost')} feasible {sc.get('feasible')} {sc.get('reason', '')}"
    else:
        brief = f"pass {sc['passed']}/{sc['of']} {sc['failed_clauses']}"
    u = meta["usage"] or {}
    log(f"DONE  {rid} {meta['wall_s']}s out={u.get('output')} fail={meta['failed']} exit={meta['exit']} {brief}")


def safe_execute(spec):
    try:
        execute(spec)
    except Exception as e:  # noqa: one failed run must not stop the others
        import traceback
        log(f"ERROR {spec['id']}: {type(e).__name__}: {e}")
        traceback.print_exc()


def main():
    plan = json.load(open(sys.argv[1]))
    par = int(sys.argv[sys.argv.index("--parallel") + 1]) if "--parallel" in sys.argv else 3
    # dependency order: waves until nothing changes
    pending = [s for s in plan if not result(s["id"])]
    while pending:
        ready = [s for s in pending if all(result(x) for x in s.get("src", []))]
        if not ready:
            log(f"STUCK: {len(pending)} runs wait on missing sources")
            break
        with ThreadPoolExecutor(par) as ex:
            list(ex.map(safe_execute, ready))
        pending = [s for s in pending if not result(s["id"])]
        if any(s in ready for s in pending):
            log(f"{sum(1 for s in ready if s in pending)} ready runs did not finish; stopping")
            break


if __name__ == "__main__":
    main()
