#!/usr/bin/env python3
"""Audit replay plan (PREREG Amendment 1). Drafts: luna's valid pool runs k=0 (A) and k=1 (B)
on each seed (outcome-independent). Conditions per seed:
  luna-self            fork of A, look again
  luna-review          fresh luna given A's claims
  luna-integrate       fresh luna given A's and B's claims
  luna-integrate_own   fork of A given B's claims
  sol-review-luna      fresh gpt-6.2-sol given A's claims (does a strong reviewer stay at its ceiling?)
"""
import json, os, random
EXP = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
L, S = "gpt-5.6-luna", "gpt-6.2-sol"
plan = []
for u in (1, 2, 3):
    A, B = f"au{u}-luna-indep-0", f"au{u}-luna-indep-1"
    plan += [
        {"id": f"au{u}-luna-self", "task": "audit", "unit": u, "cond": "self", "model": L, "src": [A]},
        {"id": f"au{u}-luna-review", "task": "audit", "unit": u, "cond": "review", "model": L, "src": [A]},
        {"id": f"au{u}-luna-integrate", "task": "audit", "unit": u, "cond": "integrate", "model": L, "src": [A, B]},
        {"id": f"au{u}-luna-integrate_own", "task": "audit", "unit": u, "cond": "integrate_own", "model": L, "src": [A, B]},
        {"id": f"au{u}-sol-review-luna", "task": "audit", "unit": u, "cond": "review", "model": S, "src": [A]},
    ]
random.Random(9).shuffle(plan)
json.dump(plan, open(os.path.join(EXP, "harness", "plan-audit-replay.json"), "w"), indent=0)
print(len(plan))
