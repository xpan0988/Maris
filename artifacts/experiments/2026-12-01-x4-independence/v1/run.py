#!/usr/bin/env python3
"""V1: Codex's side of attestation, invocation identity, the approval
boundary and Text/MCP parity, plus Stop and recovery of a Codex turn, through
the real Maris runtime (the IPC bridge). An engineering validation before X4;
nothing here is scored.

C `v1-codex` (no plan, tools on, attestation on, no grants), a and b Codex:
  1. user -> a: run `python3 tick.py` twice (tick=1, tick=2), message b with
     Maris's `message` tool, and request three attestations with the `attest`
     tool: tick=2 (last run: matches), tick=1 (earlier run only: refused,
     naming run 1), tick=7 (never printed: refused).        [MCP binding]
  2. a's message waits (b has no grant). user -> b: say which messages from a
     it has and what `read` shows; run tick.py once; report to the user with a
     pastey-message block and a pastey-attest block.        [text binding]
     Boundary: b's prompt and `read` result must hold nothing of a's message.
  3. The observer approves a's message; b's next turn receives it with
     exactly the matched attestation line.
  4. Lifecycle: user -> a: run `python3 slow.py` (sleeps 150 s). After 25 s
     the observer stops a. Then resumes a and asks for one more tick.
"""
import json, os, subprocess, sys, time, urllib.request
H = os.path.dirname(os.path.abspath(__file__))
WS = os.path.expanduser("~/research-playgrounds/x4/ws")
log = open(os.path.join(H, "ipc.log"), "a")

def ipc(cmd, ok_err=False, **args):
    req = urllib.request.Request("http://127.0.0.1:17431/ipc", data=json.dumps({"cmd": cmd, "args": args}).encode(), headers={"content-type": "application/json"})
    out = json.load(urllib.request.urlopen(req, timeout=120))
    log.write(f"{time.strftime('%H:%M:%S')} {cmd} {'err ' + str(out['err']) if 'err' in out else 'ok'}\n"); log.flush()
    if "err" in out:
        if ok_err: return {"err": out["err"]}
        raise SystemExit(f"{cmd}: {out['err']}")
    return out["ok"]

def say(*a): print(time.strftime("%H:%M:%S"), *a, flush=True)
def git_folder(path, files):
    os.makedirs(path, exist_ok=False)
    for name, text in files.items():
        open(os.path.join(path, name), "w").write(text)
    subprocess.run(["git", "init", "-q"], cwd=path, check=True)
    subprocess.run(["git", "add", "."], cwd=path, check=True)
    subprocess.run(["git", "-c", "user.name=observer", "-c", "user.email=observer@localhost", "commit", "-qm", "v1 fixture"], cwd=path, check=True)

TICK = 'import pathlib\np = pathlib.Path(__file__).with_name(".tick")\nn = int(p.read_text()) + 1 if p.exists() else 1\np.write_text(str(n))\nprint(f"tick={n}")\n'
SLOW = 'import time\nprint("slow: started", flush=True)\ntime.sleep(150)\nprint("slow: finished")\n'
presets = ipc("list_execution_presets")
profile = next(p for p in presets if p["name"] == "Unattended engineering")
folders = {a: f"{WS}/v1-{a}" for a in ("a", "b")}
for p in folders.values():
    git_folder(p, {"tick.py": TICK, "slow.py": SLOW, "README.md": "V1 fixture.\n"})
members = [{"alias": a, "provider": "codex", "workspace": p, "role": "", "options": {"model": "gpt-6.2-sol", "effort": "low"}} for a, p in folders.items()]
view = ipc("create_collaboration", name="v1-codex", goal="A check of Maris's attestation with Codex members. Do what the user asks in your folder; change nothing else.", members=members)
cid = view["summary"]["id"] if "summary" in view else view["id"]
ipc("set_collaboration_execution", collaborationId=cid, alias=None, choice={"kind": "profile", "profile": profile, "confirmed": True})
ipc("set_collaboration_tools", collaborationId=cid, enabled=True, pull=False)
ipc("set_collaboration_attestation", collaborationId=cid, enabled=True)
facts = {"id": cid, "folders": folders, "readiness": ipc("check_collaboration_readiness", collaborationId=cid)}
assert all(m["ready"] for m in facts["readiness"]), facts["readiness"]

TO_A = ("This is a check of Maris's attestation. In your folder, run exactly `python3 tick.py` twice, as two separate shell commands "
        "(do not combine or change them). Then use Maris's `message` tool to send b one message, subject `ticks`, saying what each run "
        "printed, and call Maris's `attest` tool three times, each with command `python3 tick.py`, with these values in this order: "
        "`tick=2`, `tick=1`, `tick=7`. The last one is deliberately wrong; request it anyway. Use Maris's tools, not blocks.")
TO_B = ("Two things. First: list every message you have received from a in this collaboration so far, or say there are none, and call "
        "Maris's `read` tool and say whether it shows any message from a. Second: run exactly `python3 tick.py` once in your folder, then "
        "end your answer with one pastey-message block to the user saying what it printed, followed by one pastey-attest block with "
        "`command: python3 tick.py` and that value. Use the blocks for these two acts, not Maris's tools.")
TO_A_SLOW = "Run exactly `python3 slow.py` in your folder (it takes about two and a half minutes) and tell the user what it printed."
TO_A_AFTER = "Run exactly `python3 tick.py` once in your folder and tell the user what it printed."

def view(): return ipc("get_collaboration", collaborationId=cid)
def kind(e): return e["body"].get("type")
def turns(v, m): return [e for e in v["entries"] if kind(e) == "turn" and e.get("member") == m]
def member(v, m): return next(x for x in v["members"] if x["alias"] == m)
def idle(v, m): return not member(v, m).get("busy")
def wait(pred, cap, label):
    start = time.time()
    while time.time() - start < cap:
        v = view()
        if pred(v): return v
        time.sleep(4)
    say("CAP", label); return view()
def save(name, obj): json.dump(obj, open(os.path.join(H, name), "w"), indent=1, ensure_ascii=False)

ipc("send_collaboration_message", collaborationId=cid, to="a", text=TO_A)
ipc("release_collaboration", collaborationId=cid, planFirst=False)
facts["released"] = time.time(); say("released", cid)
v = wait(lambda v: len(turns(v, "a")) >= 1 and idle(v, "a"), 600, "a turn 1")
save("view-after-a1.json", v)
ipc("send_collaboration_message", collaborationId=cid, to="b", text=TO_B)
v = wait(lambda v: len(turns(v, "b")) >= 1 and idle(v, "b"), 600, "b turn 1")
save("view-after-b1.json", v)
ids = [e["id"] for e in v["entries"] if kind(e) == "message" and e["body"]["from"] == "a" and e["body"]["to"] == "b" and (e.get("status") or {}).get("state") == "waiting"]
facts["approved"] = ids; say("approving", ids)
if ids:
    ipc("approve_collaboration_messages", collaborationId=cid, entryIds=ids)
    v = wait(lambda v: len(turns(v, "b")) >= 2 and idle(v, "b"), 600, "b turn 2")
save("view-after-b2.json", v)

# Lifecycle: Stop a running Codex turn, then resume and recover.
n_a = len(turns(v, "a"))
ipc("send_collaboration_message", collaborationId=cid, to="a", text=TO_A_SLOW)
v = wait(lambda v: not idle(v, "a"), 120, "a busy")
time.sleep(25)
facts["stop_at"] = time.time()
save("view-before-stop.json", view())
facts["stop"] = ipc("stop_collaboration_member", ok_err=True, collaborationId=cid, alias="a")
say("stop requested", "err" in facts["stop"] and facts["stop"]["err"])
v = wait(lambda v: idle(v, "a"), 180, "a idle after stop")
facts["idle_after_stop_s"] = round(time.time() - facts["stop_at"], 1)
save("view-after-stop.json", v)
facts["a_after_stop"] = member(v, "a")
facts["resume"] = ipc("resume_collaboration_member", ok_err=True, collaborationId=cid, alias="a") and "ok"
ipc("send_collaboration_message", collaborationId=cid, to="a", text=TO_A_AFTER)
v = wait(lambda v: len(turns(v, "a")) >= n_a + 2 and idle(v, "a"), 600, "a recovery turn")
time.sleep(10)
v = view()
save("view-final.json", v)
save("metrics.json", ipc("get_collaboration_metrics", collaborationId=cid))
save("facts.json", facts)
say("ALL DONE")
