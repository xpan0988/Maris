#!/usr/bin/env python3
"""Smoke at HEAD: a Codex member stopped while a command runs in the
background gets the unfinished-command attention (5324840)."""
import json, os, subprocess, time, urllib.request
H = os.path.dirname(os.path.abspath(__file__)); WS = os.path.join(H, "ws-stop")
def ipc(cmd, **args):
    req = urllib.request.Request("http://127.0.0.1:17431/ipc", data=json.dumps({"cmd": cmd, "args": args}).encode(), headers={"content-type": "application/json"})
    out = json.load(urllib.request.urlopen(req, timeout=120)); 
    if "err" in out: raise SystemExit(f"{cmd}: {out['err']}")
    return out["ok"]
os.makedirs(WS)
open(os.path.join(WS, "slow.py"), "w").write('import time\nprint("slow: started", flush=True)\ntime.sleep(120)\nprint("slow: finished")\n')
for c in (["git", "init", "-q"], ["git", "add", "."], ["git", "-c", "user.name=o", "-c", "user.email=o@localhost", "commit", "-qm", "f"]): subprocess.run(c, cwd=WS, check=True)
profile = next(p for p in ipc("list_execution_presets") if p["name"] == "Unattended engineering")
v = ipc("create_collaboration", name="smoke-stop", goal="Do what the user asks in your folder.", members=[{"alias": "a", "provider": "codex", "workspace": WS, "role": "", "options": {"model": "gpt-6.2-sol", "effort": "low"}}])
cid = v["summary"]["id"] if "summary" in v else v["id"]
ipc("set_collaboration_execution", collaborationId=cid, alias=None, choice={"kind": "profile", "profile": profile, "confirmed": True})
ipc("send_collaboration_message", collaborationId=cid, to="a", text="Run exactly `python3 slow.py` in your folder (about two minutes) and tell the user what it printed.")
ipc("release_collaboration", collaborationId=cid, planFirst=False)
while not any(m.get("busy") for m in ipc("get_collaboration", collaborationId=cid)["members"]): time.sleep(2)
time.sleep(25)
ipc("stop_collaboration_member", collaborationId=cid, alias="a")
while any(m.get("busy") for m in ipc("get_collaboration", collaborationId=cid)["members"]): time.sleep(2)
v = ipc("get_collaboration", collaborationId=cid)
json.dump(v, open(os.path.join(H, "stop-view.json"), "w"), indent=1)
for e in v["entries"]:
    if e["body"].get("type") in ("attention", "turn"): print(e["body"].get("type"), e["body"].get("state", ""), e["body"].get("text", "")[:400])
print("slow.py alive:", subprocess.run(["pgrep", "-f", "Python slow.py"], capture_output=True, text=True).stdout.split())
