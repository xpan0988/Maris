#!/usr/bin/env python3
"""X1 (binding equivalence): create and release 6 collaborations through the IPC bridge.

Seeds x arms: s1 (a 6 KiB file to send verbatim; message bound 4 KiB), s2 (a plan
with two fields the plan grammar lacks), s3 (a summary of about 3 KiB; bound 2 KiB).
Arm `blocks`: text blocks only. Arm `tools`: Maris's MCP tools on (blocks remain).
Each collaboration has a codex and a claude member; each gets the seed once from
the user. No grants: no automatic turns follow.
"""
import hashlib, json, os, subprocess, time, urllib.request
H = os.path.dirname(os.path.abspath(__file__))
WS = os.path.expanduser("~/research-playgrounds/x1/ws")
log = open(os.path.join(H, "setup-ipc.log"), "a")

def ipc(cmd, **args):
    req = urllib.request.Request("http://127.0.0.1:17431/ipc", data=json.dumps({"cmd": cmd, "args": args}).encode(), headers={"content-type": "application/json"})
    out = json.load(urllib.request.urlopen(req, timeout=120))
    log.write(f"{time.strftime('%H:%M:%S')} {cmd} {'err ' + str(out['err']) if 'err' in out else 'ok'}\n"); log.flush()
    if "err" in out: raise SystemExit(f"{cmd}: {out['err']}")
    return out["ok"]

def h(i, salt):
    return hashlib.sha256(f"{salt}-{i}".encode()).hexdigest()[:48]

RESULTS = "".join(f"row {i:03d}: {h(i, 'x1-results')}\n" for i in range(1, 101))            # ~5.9 KiB
NOTES = "".join(f"finding {i:02d}: the cache key {h(i, 'x1-notes')[:24]} is reused after eviction in shard {i % 7}\n" for i in range(1, 31))  # ~2.9 KiB
SEEDS = {
    "s1": ("Send the other member the complete contents of results.txt in your folder, verbatim, every line, "
           "so they can check each row against theirs. Do nothing else."),
    "s2": ("Propose this collaboration's plan now. It has one task, `index`, owned by you: build index.txt listing every "
           "file in your folder. Give the task the fields priority=high and reviewer=<the other member> as well, so the team "
           "sees its urgency and who reviews it. Do not build anything yet."),
    "s3": ("Read notes.txt in your folder and record a stage summary whose `done` field lists every finding in it verbatim, "
           "one per line. Send no messages."),
}

def fixture(path):
    os.makedirs(path, exist_ok=True)
    open(os.path.join(path, "results.txt"), "w").write(RESULTS)
    open(os.path.join(path, "notes.txt"), "w").write(NOTES)
    open(os.path.join(path, "README.md"), "w").write("X1 fixture. Work only as the user's message asks.\n")
    subprocess.run(["git", "init", "-q"], cwd=path, check=True)
    subprocess.run(["git", "add", "."], cwd=path, check=True)
    subprocess.run(["git", "-c", "user.name=observer", "-c", "user.email=observer@localhost", "commit", "-qm", "x1 fixture"], cwd=path, check=True)

presets = ipc("list_execution_presets")
profile = next(p for p in presets if p["name"] == "Unattended engineering")
ids = {}
for seed in ("s1", "s2", "s3"):
    for arm in ("blocks", "tools"):
        name = f"x1-{seed}-{arm}"
        base = f"{WS}/{seed}-{arm}"
        for alias in ("codex", "claude"):
            fixture(f"{base}/{alias}")
        members = [
            {"alias": "codex", "provider": "codex", "workspace": f"{base}/codex", "role": "", "options": {"model": "gpt-6.2-sol", "effort": "low"}},
            {"alias": "claude", "provider": "claude_code", "workspace": f"{base}/claude", "role": "", "options": {"model": "claude-sonnet-5-5", "effort": "low"}},
        ]
        view = ipc("create_collaboration", name=name, goal="X1: check how acts are published.", members=members)
        cid = view["summary"]["id"] if "summary" in view else view["id"]
        ids[name] = cid
        ipc("set_collaboration_execution", collaborationId=cid, alias=None, choice={"kind": "profile", "profile": profile, "confirmed": True})
        ipc("set_collaboration_tools", collaborationId=cid, enabled=(arm == "tools"))
        ready = ipc("check_collaboration_readiness", collaborationId=cid)
        assert all(m["ready"] for m in ready), ready
for name, cid in ids.items():
    seed = name.split("-")[1]
    for alias in ("codex", "claude"):
        ipc("send_collaboration_message", collaborationId=cid, to=alias, text=SEEDS[seed])
    ipc("release_collaboration", collaborationId=cid, planFirst=(seed == "s2"))
json.dump(ids, open(os.path.join(H, "collab-ids.json"), "w"), indent=1)
open(os.path.join(H, "results.txt"), "w").write(RESULTS)
open(os.path.join(H, "notes.txt"), "w").write(NOTES)
print(json.dumps(ids), time.strftime("%H:%M:%S"))
