#!/usr/bin/env python3
"""Exam timetabling: an open-ended optimization task with a continuous score.

  ttkit.py make <seed> <dir>          write instance.json and PROBLEM.md
  ttkit.py score <seed> <timetable>   score a timetable.json (prints JSON)
  ttkit.py solve <seed> <seconds> <out> [restarts]   observer's reference solver (no model)

Cost = sum over exam pairs (i, j) of w_ij * f(slot_i, slot_j) + late penalties;
slot capacity is a hard constraint. Lower is better.
"""
import json, math, os, random, sys, time
HERE = os.path.dirname(os.path.abspath(__file__))
DAYS, PER_DAY = 5, 3
SLOTS = DAYS * PER_DAY
CLASH, ADJ, SAMEDAY, OVERNIGHT, LATE = 100, 5, 2, 1, 25

PROBLEM = """# Exam timetabling

`instance.json` describes {E} exams and the students who take them. Assign every exam to one of {S} slots: 5 days (0-4) with 3 slots a day; slot `s` is on day `s // 3`, at position `s % 3` within the day (0 morning, 1 midday, 2 afternoon).

Write `timetable.json`: a JSON list of {E} integers, where entry `i` is the slot (0-{Smax}) of exam `i`.

**Hard constraint.** In each slot, the total `size` of the exams placed there must not exceed `capacity`. A timetable that breaks this, or is malformed, is infeasible and scores worst.

**Cost** (lower is better). For every student and every pair of that student's exams placed in slots `a` and `b`:
- same slot: 100;
- same day, adjacent positions (0 and 1, or 1 and 2): 5;
- same day, positions 0 and 2: 2;
- overnight (position 2 of day d and position 0 of day d+1): 1;
- otherwise 0.

Plus 25 for every exam with `"large": true` placed on day 2, 3 or 4.

`instance.json` gives `students` (each a list of exam indices), `size` (students per exam, which is implied by `students`), `large`, and `capacity`. A student's exam pairs count once per student: if 7 students share exams i and j, a same-slot placement costs 700.

Any program you run must finish within 60 seconds, and keep the total running time of your programs in this session under 3 minutes. Use only the Python 3 standard library. Work only inside this folder.
"""


def instance(seed):
    rng = random.Random(5000 + seed)
    E, N, PROG, PER_PROG = 180, 2500, 12, 14
    pools = [list(range(p * PER_PROG, (p + 1) * PER_PROG)) for p in range(PROG)]
    electives = list(range(PROG * PER_PROG, E))
    pop = [rng.random() ** 1.5 + 0.05 for _ in range(E)]
    students = []
    for _ in range(N):
        p = rng.randrange(PROG)
        k = rng.randint(4, 6)
        pool = pools[p]
        chosen = set()
        while len(chosen) < k - (1 if rng.random() < 0.5 else 0):
            chosen.add(rng.choices(pool, [pop[e] for e in pool])[0])
        if rng.random() < 0.5:
            chosen.add(rng.choice(electives + [rng.choice(pools[rng.randrange(PROG)])]))
        students.append(sorted(chosen))
    size = [0] * E
    for s in students:
        for e in s:
            size[e] += 1
    total = sum(size)
    cap = max(int(math.ceil(1.12 * total / SLOTS)), max(size))
    cut = sorted(size)[int(0.85 * E)]
    large = [s >= cut for s in size]
    return {"exams": E, "slots": SLOTS, "capacity": cap, "size": size, "large": large, "students": students}


def pair_weights(inst):
    w = {}
    for s in inst["students"]:
        for i in range(len(s)):
            for j in range(i + 1, len(s)):
                a, b = s[i], s[j]
                w[(a, b)] = w.get((a, b), 0) + 1
    return w


def f(a, b):
    if a == b:
        return CLASH
    da, db = a // PER_DAY, b // PER_DAY
    if da == db:
        return ADJ if abs(a - b) == 1 else SAMEDAY
    lo, hi = min(a, b), max(a, b)
    if hi == lo + 1 and lo % PER_DAY == PER_DAY - 1:
        return OVERNIGHT
    return 0


def evaluate(inst, tt, w=None):
    E = inst["exams"]
    if not isinstance(tt, list) or len(tt) != E or not all(isinstance(x, int) and not isinstance(x, bool) and 0 <= x < SLOTS for x in tt):
        return {"feasible": False, "reason": "malformed"}
    load = [0] * SLOTS
    for e, s in enumerate(tt):
        load[s] += inst["size"][e]
    if max(load) > inst["capacity"]:
        return {"feasible": False, "reason": "capacity", "over": max(load) - inst["capacity"]}
    w = w or pair_weights(inst)
    parts = {"clash": 0, "adjacent": 0, "sameday": 0, "overnight": 0, "late": 0}
    for (a, b), k in w.items():
        v = f(tt[a], tt[b])
        if v == CLASH: parts["clash"] += k * v
        elif v == ADJ: parts["adjacent"] += k * v
        elif v == SAMEDAY: parts["sameday"] += k * v
        elif v == OVERNIGHT: parts["overnight"] += k * v
    parts["late"] = sum(LATE for e in range(E) if inst["large"][e] and tt[e] // PER_DAY >= 2)
    return {"feasible": True, "cost": sum(parts.values()), **parts}


def make(seed, d):
    os.makedirs(d, exist_ok=True)
    inst = instance(seed)
    with open(os.path.join(d, "instance.json"), "w") as fh:
        json.dump(inst, fh)
    with open(os.path.join(d, "PROBLEM.md"), "w") as fh:
        fh.write(PROBLEM.format(E=inst["exams"], S=SLOTS, Smax=SLOTS - 1))


def score(seed, path):
    inst = instance(seed)
    try:
        tt = json.load(open(path))
    except Exception:
        return {"seed": seed, "feasible": False, "reason": "missing or unreadable"}
    res = evaluate(inst, tt)
    res["seed"] = seed
    res["timetable"] = tt if res.get("feasible") else None
    ref = os.path.join(HERE, "tt_reference.json")
    if os.path.exists(ref) and res.get("feasible"):
        best = json.load(open(ref)).get(str(seed), {}).get("cost")
        if best:
            res["gap"] = round(res["cost"] / best - 1, 4)
    return res


# ------------------------------------------------------------ observer's reference solver

def solve(seed, seconds, restarts=1, rng_seed=0):
    inst = instance(seed)
    E, cap, size = inst["exams"], inst["capacity"], inst["size"]
    w = pair_weights(inst)
    adj = [[] for _ in range(E)]
    for (a, b), k in w.items():
        adj[a].append((b, k)); adj[b].append((a, k))
    F = [[f(a, b) for b in range(SLOTS)] for a in range(SLOTS)]
    latep = [[LATE if inst["large"][e] and s // PER_DAY >= 2 else 0 for s in range(SLOTS)] for e in range(E)]
    best_all = None
    for r in range(restarts):
        rng = random.Random(rng_seed * 100 + r)
        # greedy feasible start: largest first, least-loaded feasible slot
        tt = [0] * E
        load = [0] * SLOTS
        for e in sorted(range(E), key=lambda e: -size[e]):
            s = min((s for s in range(SLOTS) if load[s] + size[e] <= cap), key=lambda s: load[s])
            tt[e] = s; load[s] += size[e]
        def delta_move(e, s2):
            s1 = tt[e]
            d = latep[e][s2] - latep[e][s1]
            for b, k in adj[e]:
                sb = tt[b]
                d += k * (F[s2][sb] - F[s1][sb])
            return d
        cost = evaluate(inst, tt, w)["cost"]
        best, best_tt = cost, tt[:]
        T0, T1 = 50.0, 0.05
        t_end = time.time() + seconds / restarts
        it = 0
        start = time.time()
        while True:
            if it % 2000 == 0:
                now = time.time()
                if now >= t_end:
                    break
                frac = (now - start) / (t_end - start)
                T = T0 * (T1 / T0) ** frac
            it += 1
            e = rng.randrange(E)
            s2 = rng.randrange(SLOTS)
            s1 = tt[e]
            if s2 == s1:
                continue
            if load[s2] + size[e] <= cap:
                d = delta_move(e, s2)
                if d <= 0 or rng.random() < math.exp(-d / T):
                    tt[e] = s2; load[s1] -= size[e]; load[s2] += size[e]; cost += d
            else:  # swap with an exam in s2
                cands = [x for x in range(E) if tt[x] == s2] if it % 4 == 0 else None
                if not cands:
                    continue
                x = rng.choice(cands)
                if load[s2] - size[x] + size[e] > cap or load[s1] - size[e] + size[x] > cap:
                    continue
                d1 = delta_move(e, s2)
                tt[e] = s2
                d2 = delta_move(x, s1)
                tt[e] = s1
                d = d1 + d2
                if d <= 0 or rng.random() < math.exp(-d / T):
                    tt[e], tt[x] = s2, s1
                    load[s1] += size[x] - size[e]; load[s2] += size[e] - size[x]; cost += d
            if cost < best:
                best, best_tt = cost, tt[:]
        if best_all is None or best < best_all[0]:
            best_all = (best, best_tt)
    check = evaluate(inst, best_all[1], w)
    assert check["feasible"] and check["cost"] == best_all[0], (check, best_all[0])
    return check, best_all[1]


if __name__ == "__main__":
    cmd = sys.argv[1]
    if cmd == "make":
        make(int(sys.argv[2]), sys.argv[3])
    elif cmd == "score":
        print(json.dumps(score(int(sys.argv[2]), sys.argv[3])))
    elif cmd == "solve":
        res, tt = solve(int(sys.argv[2]), float(sys.argv[3]), int(sys.argv[5]) if len(sys.argv) > 5 else 1,
                        int(sys.argv[6]) if len(sys.argv) > 6 else 0)
        json.dump({"result": res, "timetable": tt}, open(sys.argv[4], "w"))
        print(json.dumps(res))
