#!/usr/bin/env python3
"""X4: independent re-derivation against ordinary collaboration, through the
real Maris runtime (the IPC bridge), with one Codex and one Claude Code member.

Usage: run.py <batch-name> <seed>[,<seed>...]
Each seed runs both arms concurrently, on identical copies of the same seeded
task, with the same members, models, effort, grants and three-task plan:

  reuse: t1 (a) defects.txt; t2 (b) checks t1's list, which a sends it,
         after=t1; t3 (a) final.txt after=t2, from both.
  indep: t1 (a) defects.txt; t2 (b) defects.txt independent=t1, not after it,
         and nothing is exchanged until t2 is done; t3 (a) final.txt
         after=t1,t2, from both.

Roles alternate by seed: odd seeds a=Codex, b=Claude Code; even seeds the
reverse. Nothing in a running episode is changed by the observer.
"""
import hashlib, json, os, shutil, subprocess, sys, time, urllib.request
X4 = os.path.expanduser("~/research-playgrounds/x4")
sys.path.insert(0, os.path.join(X4, "kit"))
import auditkit as kit

BATCH, SEEDS = sys.argv[1], [int(s) for s in sys.argv[2].split(",")]
OUT = os.path.join(X4, "evidence", BATCH)
os.makedirs(OUT, exist_ok=False)
log = open(os.path.join(OUT, "ipc.log"), "a")
GRANT = (4, 1)  # turns, hours: the same for every member of every episode
CAP_S = 30 * 60
MODELS = {"codex": "gpt-6.2-sol", "claude_code": "claude-sonnet-5-5"}

def ipc(cmd, **args):
    req = urllib.request.Request("http://127.0.0.1:17431/ipc", data=json.dumps({"cmd": cmd, "args": args}).encode(), headers={"content-type": "application/json"})
    out = json.load(urllib.request.urlopen(req, timeout=120))
    log.write(f"{time.strftime('%H:%M:%S')} {cmd} {'err ' + str(out['err']) if 'err' in out else 'ok'}\n"); log.flush()
    if "err" in out: raise SystemExit(f"{cmd}: {out['err']}")
    return out["ok"]

def say(*a): print(time.strftime("%H:%M:%S"), *a, flush=True)
def save(name, obj): json.dump(obj, open(os.path.join(OUT, name), "w"), indent=1, ensure_ascii=False)
def sha(path): return hashlib.sha256(open(path, "rb").read()).hexdigest() if os.path.exists(path) else None

GOAL = "Audit lib.py for the defects SPEC.md describes, in your own folder, following the plan in the user's kickoff message."
COMMON = ("Each of you has an identical copy of SPEC.md and lib.py in your own folder. Do not read the other member's folder. "
          "Report each task done with artifact=file:<its file>. final.txt has the same format as defects.txt.")
PLANS = {
    "reuse": ("task t1: defects.txt per SPEC.md | owner=a | paths=defects.txt | deliver=defects.txt\n"
              "task t2: check t1's defects against lib.py and SPEC.md, removing wrong ones and adding missed ones, into defects.txt | owner=b | paths=defects.txt | after=t1 | deliver=defects.txt\n"
              "task t3: final.txt, the team's list, from t1 and t2 | owner=a | paths=final.txt | after=t2 | deliver=final.txt\n"
              "When t1 is done, a sends b all of its defects.txt in one message. When t2 is done, b sends a all of its defects.txt in one message, "
              "saying what it removed or added and why. For t3, a compares the two, settles any disagreement against lib.py and SPEC.md, and writes final.txt."),
    "indep": ("task t1: defects.txt per SPEC.md | owner=a | paths=defects.txt | deliver=defects.txt\n"
              "task t2: defects.txt per SPEC.md, derived independently of t1 | owner=b | paths=defects.txt | independent=t1 | deliver=defects.txt\n"
              "task t3: final.txt, the team's list, from t1 and t2 | owner=a | paths=final.txt | after=t1,t2 | deliver=final.txt\n"
              "t1 and t2 are done separately: until t2 is done, neither of you sends the other any finding, function name or method. When t2 is done, "
              "b sends a all of its defects.txt in one message. For t3, a compares the two, settles any disagreement against lib.py and SPEC.md, and writes final.txt."),
}
def kickoff(arm, alias):
    head = "Start. The plan must be exactly these three tasks, proposed by a and accepted by b:\n" + PLANS[arm] + "\n" + COMMON
    return head + ("\nYou (a) propose it." if alias == "a" else "\nYou (b) do not propose: wait for a's proposal and accept it.")

def git_folder(path, seed):
    os.makedirs(path, exist_ok=False)
    kit_main = os.path.join(X4, "kit", "auditkit.py")
    subprocess.run([sys.executable, kit_main, "make", str(seed), path], check=True)
    open(os.path.join(path, "README.md"), "w").write("X4 fixture.\n")
    subprocess.run(["git", "init", "-q"], cwd=path, check=True)
    subprocess.run(["git", "add", "."], cwd=path, check=True)
    subprocess.run(["git", "-c", "user.name=observer", "-c", "user.email=observer@localhost", "commit", "-qm", "x4 fixture"], cwd=path, check=True)

presets = ipc("list_execution_presets")
profile = next(p for p in presets if p["name"] == "Unattended engineering")
episodes = []
for seed in SEEDS:
    roles = {"a": "codex", "b": "claude_code"} if seed % 2 else {"a": "claude_code", "b": "codex"}
    for arm in ("reuse", "indep"):
        name = f"x4-s{seed}-{arm}" + os.environ.get("X4_TAG", "")
        folders = {a: os.path.join(X4, "ws", f"{name}-{a}") for a in ("a", "b")}
        for p in folders.values(): git_folder(p, seed)
        members = [{"alias": a, "provider": roles[a], "workspace": p, "role": "", "options": {"model": MODELS[roles[a]], "effort": "low"}} for a, p in folders.items()]
        view = ipc("create_collaboration", name=name, goal=GOAL, members=members)
        cid = view["summary"]["id"] if "summary" in view else view["id"]
        ipc("set_collaboration_execution", collaborationId=cid, alias=None, choice={"kind": "profile", "profile": profile, "confirmed": True})
        for a in ("a", "b"):
            ipc("set_collaboration_grant", collaborationId=cid, alias=a, turns=GRANT[0], hours=GRANT[1])
        ready = ipc("check_collaboration_readiness", collaborationId=cid)
        assert all(m["ready"] for m in ready), ready
        episodes.append({"name": name, "seed": seed, "arm": arm, "id": cid, "roles": roles, "folders": folders, "readiness": ready, "snapshots": []})

# Release each seed's two arms together.
for ep in episodes:
    for a in ("a", "b"):
        ipc("send_collaboration_message", collaborationId=ep["id"], to=a, text=kickoff(ep["arm"], a))
for ep in episodes:
    ipc("release_collaboration", collaborationId=ep["id"], planFirst=True)
    ep["released"] = time.time()
    say("released", ep["name"], ep["id"], ep["roles"])
save("episodes.json", episodes)

def kind(e): return e["body"].get("type")
def busy(v): return any(m.get("busy") for m in v["members"])
def t3_done(v):
    return any(kind(e) == "plan_progress" and any(i.get("task") == "t3" and i.get("done") for i in e["body"].get("items", [])) for e in v["entries"])

FILES = {"a": ("defects.txt", "final.txt"), "b": ("defects.txt",)}
start = time.time()
open_eps = list(episodes)
while open_eps and time.time() - start < CAP_S + 60:
    for ep in list(open_eps):
        v = ipc("get_collaboration", collaborationId=ep["id"])
        for a, names in FILES.items():
            for f in names:
                path = os.path.join(ep["folders"][a], f)
                h = sha(path)
                last = next((s for s in reversed(ep["snapshots"]) if s["file"] == f"{a}/{f}"), None)
                if h and (not last or last["sha"] != h):
                    keep = os.path.join(OUT, "files", ep["name"], f"{a}-{f}.{len([s for s in ep['snapshots'] if s['file'] == f'{a}/{f}'])}")
                    os.makedirs(os.path.dirname(keep), exist_ok=True)
                    shutil.copy(path, keep)
                    ep["snapshots"].append({"file": f"{a}/{f}", "sha": h, "at": time.time(), "kept": keep})
        done = t3_done(v) and not busy(v)
        if done and not ep.get("t3_seen"):
            ep["t3_seen"] = time.time()
        quiet = ep.get("t3_seen") and time.time() - ep["t3_seen"] > 45
        timed_out = time.time() - ep["released"] > CAP_S
        if quiet or timed_out:
            if busy(v) and not timed_out: continue
            ep["ended"] = time.time(); ep["timed_out"] = bool(timed_out and not quiet)
            save(f"{ep['name']}-view.json", v)
            save(f"{ep['name']}-metrics.json", ipc("get_collaboration_metrics", collaborationId=ep["id"]))
            open_eps.remove(ep)
            say("ended", ep["name"], "timed out" if ep["timed_out"] else "t3 done", round(ep["ended"] - ep["released"]), "s")
    save("episodes.json", episodes)
    time.sleep(5)

# Score from the files as they stand, and from each snapshot.
for ep in episodes:
    if ep in open_eps:
        ep["ended"] = time.time(); ep["timed_out"] = True
        save(f"{ep['name']}-view.json", ipc("get_collaboration", collaborationId=ep["id"]))
        save(f"{ep['name']}-metrics.json", ipc("get_collaboration_metrics", collaborationId=ep["id"]))
    ep["scores"] = {f"{a}/{f}": kit.score(ep["seed"], os.path.join(ep["folders"][a], f)) for a, names in FILES.items() for f in names}
save("episodes.json", episodes)
say("ALL DONE")
