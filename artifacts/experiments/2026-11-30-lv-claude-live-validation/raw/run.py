#!/usr/bin/env python3
"""LV: a lightweight live validation of command-output attestation, the
independence budget and Journal metrics, with two Claude Code members per
collaboration through the real Maris runtime (the IPC bridge). No Codex.

C1 `lv-attest` (no plan, tools on, attestation on, no grants):
  1. user -> a: run `python3 tick.py` twice (a stateful counter: tick=1,
     tick=2), message b with both outputs by blocks, and request three
     attestations of the same command: tick=2 (last run: should match),
     tick=1 (only the earlier run: should not), tick=7 (wrong: should not).
  2. a's message waits for approval (b has no grant). user -> b: say which
     messages from a it has, run tick.py once, and report it to the user
     with the `message` tool, attested with the `attest` tool.
     (Approval boundary: b's prompt and view must have nothing of a's
     message or its attestation.)
  3. The observer approves a's message; b's next turn delivers it with the
     attestation line.
C2 `lv-indep` (plan-first, tools off, grants 6 turns / 1 h): the goal
  dictates a three-task plan in which b's t2 re-derives a's t1
  independently (independent=t1), after a's t3, which is after t1, so t1's
  record exists, and must be withheld from b, when b starts t2.
"""
import glob, hashlib, json, os, random, shutil, subprocess, time, urllib.request
H = os.path.dirname(os.path.abspath(__file__))
WS = os.path.expanduser("~/research-playgrounds/lv/ws")
log = open(os.path.join(H, "ipc.log"), "a")

def ipc(cmd, **args):
    req = urllib.request.Request("http://127.0.0.1:17431/ipc", data=json.dumps({"cmd": cmd, "args": args}).encode(), headers={"content-type": "application/json"})
    out = json.load(urllib.request.urlopen(req, timeout=120))
    log.write(f"{time.strftime('%H:%M:%S')} {cmd} {'err ' + str(out['err']) if 'err' in out else 'ok'}\n"); log.flush()
    if "err" in out: raise SystemExit(f"{cmd}: {out['err']}")
    return out["ok"]

def say(*a): print(time.strftime("%H:%M:%S"), *a, flush=True)
def git_folder(path, files):
    os.makedirs(path, exist_ok=True)
    for name, text in files.items():
        open(os.path.join(path, name), "w").write(text)
    subprocess.run(["git", "init", "-q"], cwd=path, check=True)
    subprocess.run(["git", "add", "."], cwd=path, check=True)
    subprocess.run(["git", "-c", "user.name=observer", "-c", "user.email=observer@localhost", "commit", "-qm", "lv fixture"], cwd=path, check=True)

TICK = 'import pathlib\np = pathlib.Path(__file__).with_name(".tick")\nn = int(p.read_text()) + 1 if p.exists() else 1\np.write_text(str(n))\nprint(f"tick={n}")\n'
rng = random.Random(20261130)
NUMBERS = "".join(f"{rng.randint(-5000, 99999)}\n" for _ in range(400))
ints = list(map(int, NUMBERS.split()))
facts = {"numbers": {"count": len(ints), "sum": sum(ints), "max": max(ints), "evens": sum(1 for x in ints if x % 2 == 0)}}
facts["numbers"]["stats_txt"] = f"count={len(ints)}\nsum={sum(ints)}\nmax={max(ints)}\n"
facts["numbers"]["stats_sha256"] = hashlib.sha256(facts["numbers"]["stats_txt"].encode()).hexdigest()

presets = ipc("list_execution_presets")
profile = next(p for p in presets if p["name"] == "Unattended engineering")
def member(alias, path):
    return {"alias": alias, "provider": "claude_code", "workspace": path, "role": "", "options": {"model": "claude-sonnet-5-5", "effort": "low"}}
def make(name, goal, folders):
    view = ipc("create_collaboration", name=name, goal=goal, members=[member(a, p) for a, p in folders.items()])
    cid = view["summary"]["id"] if "summary" in view else view["id"]
    ipc("set_collaboration_execution", collaborationId=cid, alias=None, choice={"kind": "profile", "profile": profile, "confirmed": True})
    return cid

# C1
c1f = {a: f"{WS}/attest-{a}" for a in ("a", "b")}
C1 = os.environ.get("LV_C1")  # resume: C1 was released by a first launch
for p in ([] if C1 else c1f.values()):
    git_folder(p, {"tick.py": TICK, "README.md": "LV fixture.\n"})
c1 = C1 or make("lv-attest", "A check of Maris's attestation. Do what the user asks in your folder; change nothing else.", c1f)
if not C1: ipc("set_collaboration_tools", collaborationId=c1, enabled=True, pull=False)
if not C1: ipc("set_collaboration_attestation", collaborationId=c1, enabled=True)
if not C1: assert all(m["ready"] for m in ipc("check_collaboration_readiness", collaborationId=c1))
TO_A = ("This is a check of Maris's attestation. In your folder, run exactly `python3 tick.py` twice, as two separate shell commands "
        "(do not combine or change them). Then end your answer with one pastey-message block to b, subject `ticks`, saying what each "
        "run printed, followed by three pastey-attest blocks, each with `command: python3 tick.py`, and these values in this order: "
        "`tick=2`, `tick=1`, `tick=7`. The last one is deliberately wrong; request it anyway. Use the blocks, not Maris's tools.")
TO_B = ("Two things. First: list every message you have received from a in this collaboration so far, or say there are none, and say "
        "whether Maris's `read` tool shows any from a. Second: run exactly `python3 tick.py` once in your folder, then send the user one "
        "message with what it printed, using Maris's `message` tool, and have Maris attest that value with the `attest` tool (command "
        "`python3 tick.py`). Load the maris tools with ToolSearch if they are deferred.")
if not C1: ipc("send_collaboration_message", collaborationId=c1, to="a", text=TO_A)
if not C1: ipc("release_collaboration", collaborationId=c1, planFirst=False)
say("c1 released", c1)

# C2
c2f = {a: f"{WS}/indep-{a}" for a in ("a", "b")}
for p in c2f.values():
    git_folder(p, {"numbers.txt": NUMBERS, "README.md": "LV fixture.\n"})
GOAL2 = "Compute statistics of numbers.txt in your own folder, following the plan in the user's kickoff message."
PLAN = ("The plan must be exactly these three tasks, proposed by a and accepted by b:\n"
        "task t1: stats.txt from numbers.txt | owner=a | paths=stats.txt | deliver=stats.txt\n"
        "task t3: evens.txt from numbers.txt | owner=a | paths=evens.txt | after=t1 | deliver=evens.txt\n"
        "task t2: stats.txt re-derived from numbers.txt | owner=b | paths=stats.txt | after=t3 | independent=t1 | deliver=stats.txt\n"
        "numbers.txt has one integer per line; each of you has an identical copy in your own folder. "
        "stats.txt is exactly three lines, `count=<n>`, `sum=<s>`, `max=<m>`, each ending in a newline, nothing else. "
        "evens.txt is one line, `evens=<how many integers are even>`, ending in a newline. Report each task done with "
        "artifact=file:<its file>. When t1 is done, a tells b in one message only that t1 is done, without any of its numbers. "
        "Do not read the other member's folder or ask for its results.")
KICKOFF = {"a": "Start. " + PLAN + "\nYou (a) propose it.", "b": "Start. " + PLAN + "\nYou (b) do not propose: wait for a's proposal and accept it."}
c2 = make("lv-indep", GOAL2, c2f)
for a in ("a", "b"):
    ipc("set_collaboration_grant", collaborationId=c2, alias=a, turns=6, hours=1)
assert all(m["ready"] for m in ipc("check_collaboration_readiness", collaborationId=c2))
for a in ("a", "b"):
    ipc("send_collaboration_message", collaborationId=c2, to=a, text=KICKOFF[a])
ipc("release_collaboration", collaborationId=c2, planFirst=True)
say("c2 released", c2)
facts.update({"c1": {"id": c1, "folders": c1f}, "c2": {"id": c2, "folders": c2f}})
json.dump(facts, open(os.path.join(H, "facts.json"), "w"), indent=1)

def view(cid): return ipc("get_collaboration", collaborationId=cid)
def kind(e): return e["body"].get("type")
def turns(v, m): return [e for e in v["entries"] if kind(e) == "turn" and e.get("member") == m]
def idle(v, m): return not any(x.get("busy") for x in v["members"] if x["alias"] == m)
def wait(cid, pred, cap, label):
    start = time.time()
    while time.time() - start < cap:
        v = view(cid)
        if pred(v): return v
        time.sleep(5)
    say("CAP", label); return view(cid)
def save(name, obj): json.dump(obj, open(os.path.join(H, name), "w"), indent=1, ensure_ascii=False)
def binding_view(cid, alias, out):
    folder = hashlib.blake3 if False else None
    found = sorted(glob.glob(f"/tmp/pastey-rc-pair-*/**/collaboration-tools/*/{alias}.view.md", recursive=True), key=os.path.getmtime)
    found = [p for p in found if "lv-attest" in open(p).read()] or found
    if found:
        shutil.copy(found[-1], os.path.join(H, out)); return found[-1]

# C1 step 1 -> 2
v = wait(c1, lambda v: len(turns(v, "a")) >= 1 and idle(v, "a"), 600, "c1 a turn 1")
save("c1-view-after-a1.json", v)
waiting = [e for e in v["entries"] if kind(e) == "message" and e["body"]["from"] == "a" and e["body"]["to"] == "b"]
say("c1 a done; a->b messages:", [(e["id"], (e.get("status") or {}).get("state")) for e in waiting])
ipc("send_collaboration_message", collaborationId=c1, to="b", text=TO_B)
v = wait(c1, lambda v: len(turns(v, "b")) >= 1 and idle(v, "b"), 600, "c1 b turn 1")
save("c1-view-after-b1.json", v)
facts["c1"]["b_view_before_approval"] = binding_view(c1, "b", "c1-b-view-before-approval.md")
ids = [e["id"] for e in v["entries"] if kind(e) == "message" and e["body"]["from"] == "a" and e["body"]["to"] == "b" and (e.get("status") or {}).get("state") == "waiting"]
say("c1 b done; approving", ids)
facts["c1"]["approved"] = ids
if ids:
    ipc("approve_collaboration_messages", collaborationId=c1, entryIds=ids)
    v = wait(c1, lambda v: len(turns(v, "b")) >= 2 and idle(v, "b"), 600, "c1 b turn 2")
    facts["c1"]["b_view_after_approval"] = binding_view(c1, "b", "c1-b-view-after-approval.md")
save("c1-view-final.json", v)
save("c1-metrics.json", ipc("get_collaboration_metrics", collaborationId=c1))
json.dump(facts, open(os.path.join(H, "facts.json"), "w"), indent=1)
say("c1 done")

# C2: until three progress reports and both idle, or 20 minutes.
def c2_done(v):
    return all(idle(v, m) for m in ("a", "b")) and len([e for e in v["entries"] if kind(e) == "plan_progress"]) >= 3
v = wait(c2, c2_done, 20 * 60, "c2")
time.sleep(40)
v = view(c2)
save("c2-view-final.json", v)
save("c2-metrics.json", ipc("get_collaboration_metrics", collaborationId=c2))
for a, p in c2f.items():
    for f in ("stats.txt", "evens.txt"):
        path = os.path.join(p, f)
        if os.path.exists(path):
            facts["c2"].setdefault("files", {})[f"{a}/{f}"] = {"sha256": hashlib.sha256(open(path, "rb").read()).hexdigest(), "text": open(path).read()}
json.dump(facts, open(os.path.join(H, "facts.json"), "w"), indent=1)
say("ALL DONE")
