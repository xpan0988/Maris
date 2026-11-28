#!/usr/bin/env python3
"""Observer: create and release the P05 collaboration through the IPC bridge, as P03 did."""
import json, os, time, urllib.request
H = os.path.dirname(os.path.abspath(__file__))
WS = os.path.expanduser("~/research-playgrounds/p05/ws")
log = open(os.path.join(H, "setup-ipc.log"), "a")
def ipc(cmd, **args):
    req = urllib.request.Request("http://127.0.0.1:17431/ipc", data=json.dumps({"cmd": cmd, "args": args}).encode(), headers={"content-type": "application/json"})
    out = json.load(urllib.request.urlopen(req, timeout=120))
    log.write(f"{time.strftime('%H:%M:%S')} {cmd} {'err ' + str(out['err']) if 'err' in out else 'ok'}\n"); log.flush()
    if "err" in out: raise SystemExit(f"{cmd}: {out['err']}")
    return out["ok"]
GOAL = "Improve the L=3 reversible circuit prototype (incumbent 953 Toffoli, 71 peak qubits) or produce other reproducible research findings. Start with README.md, PROBLEM.md and CONTEXT.md in your folder."
KICKOFF = ("P05 research collaboration. Two Agents, codex and claude, each work in an isolated clone of the same research playground toward the goal above. Read README.md, PROBLEM.md and CONTEXT.md in your folder first. Constraints set by the user: (1) The collaboration lasts at most 60 minutes from now. (2) Each of you has 3 planning turns (Maris's read-only plan-first phase), then 5 automatic execution turns. (3) Keep each turn to about 3-5 minutes and never more than 10; checkpoint long computations instead of overrunning. (4) L=3 quick and full verification are allowed; L=4 exhaustive verification is prohibited during the collaboration. (5) You may use your own native subagents. (6) Communicate with the other member only through Maris messages and plan blocks; do not edit the other member's folder. (7) Do not modify verify.py, check_component.py, lib/qlab/blackbox.py, lib/qlab/spec.py or baselines/ to make anything pass. No git push, publication or submission anywhere. (8) A reproducible negative result is acceptable; report evidence at its true level, with the circuit SHA-256 and the command that regenerates it. How you organise and divide the work is up to you two.")
presets = ipc("list_execution_presets")
json.dump(presets, open(os.path.join(H, "presets.json"), "w"), indent=1)
profile = next(p for p in presets if p["name"] == "Unattended engineering")
members = [
    {"alias": "codex", "provider": "codex", "workspace": f"{WS}/codex", "role": "", "options": {"model": "gpt-6.2-sol", "effort": "low"}},
    {"alias": "claude", "provider": "claude_code", "workspace": f"{WS}/claude", "role": "", "options": {"model": "claude-sonnet-5-5", "effort": "low"}},
]
view = ipc("create_collaboration", name="p05-research", goal=GOAL, members=members)
cid = view["summary"]["id"] if "summary" in view else view["id"]
open(os.path.join(H, "collab-id.txt"), "w").write(cid)
ipc("set_collaboration_execution", collaborationId=cid, alias=None, choice={"kind": "profile", "profile": profile, "confirmed": True})
for alias in ("codex", "claude"):
    ipc("set_collaboration_grant", collaborationId=cid, alias=alias, turns=7, hours=2)
ready = ipc("check_collaboration_readiness", collaborationId=cid)
json.dump(ready, open(os.path.join(H, "readiness.json"), "w"), indent=1)
assert all(m["ready"] for m in ready), ready
for alias in ("codex", "claude"):
    ipc("send_collaboration_message", collaborationId=cid, to=alias, text=KICKOFF)
ipc("release_collaboration", collaborationId=cid, planFirst=True)
print(cid, time.strftime("%H:%M:%S"))
