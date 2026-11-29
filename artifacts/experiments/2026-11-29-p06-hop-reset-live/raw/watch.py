#!/usr/bin/env python3
"""Observer: poll P06's Journal; print a short line per new entry; exit when quiet (no new entry for 300 s and no member busy) or after 62 min."""
import json, os, time, datetime, urllib.request
H = os.path.dirname(os.path.abspath(__file__)); C = open(os.path.join(H, "collab-id.txt")).read().strip()
seen, last_change, start = set(), time.time(), time.time()
def get():
    req = urllib.request.Request("http://127.0.0.1:17431/ipc", data=json.dumps({"cmd": "get_collaboration", "args": {"collaborationId": C}}).encode(), headers={"content-type": "application/json"})
    return json.load(urllib.request.urlopen(req, timeout=30))["ok"]
while True:
    try:
        v = get(); json.dump(v, open(os.path.join(H, "view-latest.json"), "w"))
        for e in v["entries"]:
            if e["id"] in seen: continue
            seen.add(e["id"]); last_change = time.time()
            b = e["body"]; t = b.get("type"); ts = datetime.datetime.fromtimestamp(e["at"]).strftime("%H:%M:%S")
            if t == "message": print(f'{ts} msg {b.get("from")}->{b.get("to")}: {b.get("subject","")[:80]}', flush=True)
            elif t == "turn": print(f'{ts} turn {e.get("member")} {b.get("state")} auto={b.get("automatic")}', flush=True)
            elif t in ("attention", "plan_adopted", "plan_proposed"): print(f'{ts} {t} {e.get("member") or ""} {json.dumps(b)[:120]}', flush=True)
        busy = any(m.get("busy") for m in v["members"])
        if not busy and time.time() - last_change > 300: print("QUIET: no entry for 5 min, no member busy", flush=True); break
    except Exception as ex:
        print("poll error:", str(ex)[:100], flush=True)
    if time.time() - start > 62 * 60: print("CAP: 62 min", flush=True); break
    time.sleep(15)
