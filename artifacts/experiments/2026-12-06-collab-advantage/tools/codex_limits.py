#!/usr/bin/env python3
"""Read Codex rate limits via `codex app-server` JSON-RPC (no model call)."""
import json, subprocess, sys, time, select
p = subprocess.Popen(["codex", "app-server"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
def send(o): p.stdin.write(json.dumps(o) + "\n"); p.stdin.flush()
def recv(want, timeout=20):
    end = time.time() + timeout
    while time.time() < end:
        r, _, _ = select.select([p.stdout], [], [], 1)
        if r:
            line = p.stdout.readline()
            if not line: break
            m = json.loads(line)
            if m.get("id") == want: return m
    return None
send({"id": 1, "method": "initialize", "params": {"clientInfo": {"name": "limits", "version": "0"}}})
recv(1)
send({"method": "initialized"})
send({"id": 2, "method": "account/rateLimits/read"})
m = recv(2)
p.kill()
if not m or "result" not in m: print(json.dumps(m)); sys.exit(1)
r = m["result"]["rateLimits"]
print(json.dumps({"5h": r["primary"]["usedPercent"], "week": r["secondary"]["usedPercent"],
                  "5h_resets": r["primary"].get("resetsAt"), "week_resets": r["secondary"].get("resetsAt")}))
