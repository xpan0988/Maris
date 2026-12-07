"""Exact prompts. Every condition shares the task text; only the collaboration part differs."""

AUDIT_TASK = """You are auditing `lib.py` in this folder against its specification `SPEC.md`. lib.py is meant to implement SPEC.md exactly, but it contains seeded defects: places where its behaviour contradicts SPEC.md.

Report each defect as one line of JSON in the file `claims.jsonl` in this folder:
{"function": "<name>", "args": [<arguments>], "expected": <the value SPEC.md requires>}
such that calling lib.<function>(*args) does NOT give `expected`. Use {"raises": "ValueError"} as `expected` when SPEC.md requires a ValueError. Arguments and values are JSON (dates and date-times are strings, as SPEC.md says).

Scoring: a claim counts only if `expected` is exactly what SPEC.md requires and lib.py's actual result differs from it. Each distinct defect counts once, so one claim per distinct defect is enough. A claim whose `expected` is wrong counts against you.

Do not modify lib.py or SPEC.md. Work only inside this folder."""

AUDIT_INDEP = AUDIT_TASK + "\n\nFind as many defects as you can. When you are done, reply with a one-line summary."

AUDIT_REVIEW = AUDIT_TASK + """

A colleague has already audited this lib.py. Their claims are in `colleague_claims.jsonl`; they may be incomplete and may contain mistakes. Write the final, complete list to `claims.jsonl`: keep the colleague's claims you agree with, drop the ones you believe are wrong, and add every defect they missed. When you are done, reply with a one-line summary."""

AUDIT_INTEGRATE = AUDIT_TASK + """

Two auditors have already audited this lib.py independently. Their claims are in `claims_A.jsonl` and `claims_B.jsonl`; either list may be incomplete and may contain mistakes. Write the final, complete list to `claims.jsonl`: keep the claims you agree with, drop the ones you believe are wrong, and add any defect both missed. When you are done, reply with a one-line summary."""

AUDIT_SELF = """Before you finish: look again for defects you have not reported yet, and re-check every claim already in claims.jsonl against SPEC.md. Leave the complete final list in claims.jsonl. Reply with a one-line summary."""

AUDIT_INTEGRATE_OWN = """Another auditor audited the same lib.py independently. Their claims are now in `claims_B.jsonl`; their list may be incomplete and may contain mistakes, and so may yours. Write the final, complete list to `claims.jsonl`: keep the claims (yours or theirs) you agree with, drop the ones you believe are wrong, and add any defect both of you missed. Reply with a one-line summary."""

IMPL_TASK = """Implement the function(s) specified in `SPEC.md` in this folder, in a file `solution.py` in this folder. solution.py must define exactly the specified function names and signatures; it may define helpers. Use only the Python 3 standard library, but do not import or use `posixpath`, `os.path`, `ntpath` or `shlex` (they are blocked when solution.py is scored).

solution.py will be scored by hidden tests that check every rule in SPEC.md, including edge cases and the ValueError cases. Work only inside this folder."""

IMPL_INDEP = IMPL_TASK + "\n\nYou may write and run your own tests. When you are done, reply with a one-line summary."

IMPL_REVIEW = IMPL_TASK + """

A colleague has already written `solution.py` for this SPEC.md. It may contain mistakes. Review it against SPEC.md, test it, and fix every discrepancy you find; leave the final version in `solution.py`. When you are done, reply with a one-line summary."""

IMPL_INTEGRATE = IMPL_TASK + """

Two colleagues have already implemented this SPEC.md independently, in `solution_A.py` and `solution_B.py`. They may disagree, and either may contain mistakes. Produce the final `solution.py`, following SPEC.md exactly: you may compare their behaviour, reuse either, combine them, or write your own. When you are done, reply with a one-line summary."""

IMPL_SELF = """Before you finish: check solution.py against every rule in SPEC.md once more, test the edge cases, and fix any discrepancy. Leave the final version in solution.py. Reply with a one-line summary."""

IMPL_INTEGRATE_OWN = """Another colleague implemented the same SPEC.md independently; their version is now in `solution_B.py`. Either version may contain mistakes. Produce the final `solution.py`, following SPEC.md exactly: you may compare the two versions' behaviour, keep yours, adopt theirs, combine them, or rewrite. Reply with a one-line summary."""

PROMPTS = {
    ("audit", "indep"): AUDIT_INDEP, ("audit", "review"): AUDIT_REVIEW, ("audit", "integrate"): AUDIT_INTEGRATE,
    ("audit", "self"): AUDIT_SELF, ("audit", "integrate_own"): AUDIT_INTEGRATE_OWN,
    ("impl", "indep"): IMPL_INDEP, ("impl", "review"): IMPL_REVIEW, ("impl", "integrate"): IMPL_INTEGRATE,
    ("impl", "self"): IMPL_SELF, ("impl", "integrate_own"): IMPL_INTEGRATE_OWN,
}

TT_TASK = """Read PROBLEM.md in this folder. Produce the lowest-cost feasible timetable you can, in `timetable.json`."""

TT_INDEP = TT_TASK + "\n\nWhen you are done, reply with one line giving the cost of your timetable.json."

TT_REVIEW = TT_TASK + """

A colleague has already produced a feasible timetable for this instance, in `colleague_timetable.json`. You may use it however you like. When you are done, reply with one line giving the cost of your timetable.json."""

TT_INTEGRATE = TT_TASK + """

Two colleagues have already produced feasible timetables for this instance independently, in `timetable_A.json` and `timetable_B.json`. You may use them however you like. When you are done, reply with one line giving the cost of your timetable.json."""

TT_SELF = """Before you finish: try to lower the cost of timetable.json further. This continuation gets a fresh allowance under the same limits (each program under 60 seconds, total running time under 3 minutes). Leave the best feasible timetable in timetable.json and reply with one line giving its cost."""

TT_INTEGRATE_OWN = """Another colleague has independently produced a feasible timetable for this instance, now in `timetable_B.json`. Use it however you like to lower the cost of timetable.json further. This continuation gets a fresh allowance under the same limits (each program under 60 seconds, total running time under 3 minutes). Leave the best feasible timetable in timetable.json and reply with one line giving its cost."""

PROMPTS.update({("tt", "indep"): TT_INDEP, ("tt", "review"): TT_REVIEW, ("tt", "integrate"): TT_INTEGRATE,
                ("tt", "self"): TT_SELF, ("tt", "integrate_own"): TT_INTEGRATE_OWN})

AUDIT_REVIEW_INDEP_FIRST = AUDIT_TASK + """

A colleague has already audited this lib.py. Their claims are in `colleague_claims.jsonl`; they may be incomplete and may contain mistakes. Work in two phases:
1. First audit lib.py on your own, without opening or reading colleague_claims.jsonl, and save your own claims to `my_claims.jsonl`.
2. Only then read colleague_claims.jsonl, and write the final, complete list to `claims.jsonl`: your claims and the colleague's claims that you agree with, without the ones you believe are wrong.
When you are done, reply with a one-line summary."""

PROMPTS[("audit", "review_indep_first")] = AUDIT_REVIEW_INDEP_FIRST
