#!/usr/bin/env python3
"""X1: poll the 6 collaborations; exit when each member has a turn and nothing is busy, or after 25 min."""
import json, os, time, urllib.request
H = os.path.dirname(os.path.abspath(__file__))
ids = json.load(open(os.path.join(H, "collab-ids.json")))
start = time.time(); seen = {}
def get(cid):
    req = urllib.request.Request("http://127.0.0.1:17431/ipc", data=json.dumps({"cmd": "get_collaboration", "args": {"collaborationId": cid}}).encode(), headers={"content-type": "application/json"})
    return json.load(urllib.request.urlopen(req, timeout=30))["ok"]
while True:
    done = True
    for name, cid in ids.items():
        try:
            v = get(cid)
        except Exception as ex:
            print("poll error", name, str(ex)[:80], flush=True); done = False; continue
        json.dump(v, open(os.path.join(H, f"view-{name}.json"), "w"))
        turns = {e.get("member") for e in v["entries"] if e["body"].get("type") == "turn"}
        busy = any(m.get("busy") for m in v["members"])
        state = (len(turns), busy)
        if seen.get(name) != state:
            print(time.strftime("%H:%M:%S"), name, "turns", sorted(turns), "busy" if busy else "idle", flush=True); seen[name] = state
        if len(turns) < 2 or busy: done = False
    if done: print("ALL DONE", flush=True); break
    if time.time() - start > 25 * 60: print("CAP: 25 min", flush=True); break
    time.sleep(10)
