"""P06: each Agent message's depth under the new rule (as recorded) and under the old rule (recomputed).

Old rule: depth = 1 + deepest message the sending turn carried, progress or not.
A sent message belongs to its sender's latest turn before it; a carried message names its turn in status.taskId.

Usage: python3 hop_depths.py raw/journal-export.jsonl
"""
import json, sys

entries = [json.loads(line) for line in open(sys.argv[1])]
t0 = entries[0]["at"]
carried, old, last_turn = {}, {}, {}
for e in entries:
    task = (e.get("status") or {}).get("taskId")
    if e["body"].get("type") == "message" and task:
        carried.setdefault(task, []).append(e["id"])
for e in entries:
    b = e["body"]
    if b.get("type") == "turn":
        last_turn[e["member"]] = b["taskId"]
    if b.get("type") != "message":
        continue
    if b["from"] in ("user", "pastey"):
        old[e["id"]] = 0
        continue
    depth = 1 + max([old.get(m, 0) for m in carried.get(last_turn[b["from"]], [])] + [0])
    old[e["id"]] = depth
    print(f'{e["at"] - t0:4}s {b["from"]}->{b["to"]}  recorded {b["hop"]}  old rule {depth}  {b["subject"][:60]}')
