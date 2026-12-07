"""Candidate seeded defects for the audit task: (id, item, [(old, new), ...]).

Each replacement's `old` must occur exactly once in reference.py. `check` in
auditkit.py verifies every mutation is non-equivalent (fails a hidden test).
"""

MUTATIONS = [
    # cron
    ("C1", "cron", [("(dom_ok or dow_ok) if either else", "(dom_ok and dow_ok) if either else")]),
    ("C2", "cron", [("end = hi if has_step else start", "end = start")]),
    ("C3", "cron", [("if 7 in sets[4]:", "if sets[4] == {7}:")]),
    ("C4", "cron", [("if names and text.upper() in names:", "if names and text in names:")]),
    ("C5", "cron", [("                if t > start:", "                if t >= start:")]),
    ("C6", "cron", [("        if item == \"*\":\n            start, end = lo, hi",
                     "        if item == \"*\":\n            start, end = (0 if has_step else lo), hi")]),
    ("C7", "cron", [("for offset in range(2922 + 1):", "for offset in range(366 * 4):")]),
    ("C8", "cron", [("            if start > end:\n                raise ValueError(text)\n", "")]),
    # business days
    ("B1", "busday", [("        while not _is_business(day, holidays):\n            day += _dt.timedelta(days=1)",
                       "        while day.weekday() >= 5:\n            day += _dt.timedelta(days=1)")]),
    ("B2", "busday", [("    while day <= b:", "    while day < b:")]),
    ("B3", "busday", [("        if _is_business(day, holidays):\n            remaining -= 1",
                       "        if day.weekday() < 5 and (n < 0 or day not in holidays):\n            remaining -= 1")]),
    ("B4", "busday", [("    remaining = abs(n)\n",
                       "    while not _is_business(day, holidays):\n        day += step\n    remaining = abs(n)\n")]),
    # split_args
    ("S1", "split", [("word.append(c + nxt)", "word.append(nxt)")]),
    ("S2", "split", [("elif c == \"#\" and not in_word:", "elif c == \"#\":")]),
    ("S3", "split", [("            word.append(line[i + 1:end])\n            in_word = True",
                      "            word.append(line[i + 1:end])\n            in_word = in_word or end > i + 1")]),
    ("S4", "split", [("if nxt in '\"\\\\$`':", "if nxt in '\"\\\\':")]),
    ("S5", "split", [("                raise ValueError(\"trailing backslash\")", "                break")]),
    # allocate
    ("A1", "alloc", [("key=lambda i: (-remainders[i], -weights[i], i)", "key=lambda i: (-remainders[i], i)")]),
    ("A2", "alloc", [("shares = [total * w // W for w in weights]", "shares = [int(total * w / W) for w in weights]")]),
    ("A3", "alloc", [("    if total < 0:\n        return [-share for share in allocate(-total, weights)]\n", "")]),
    ("A4", "alloc", [("not weights or any(w < 0 for w in weights) or not any(weights)", "not weights or sum(weights) <= 0")]),
    # rank
    ("K1", "rank", [("order = sorted(present, key=lambda i: -scores[i])", "order = sorted(present, key=lambda i: (-scores[i], -i))")]),
    ("K2", "rank", [("                result[i] = (pos + 1 + end + 1) / 2", "                result[i] = (pos + 1 + end + 1) // 2")]),
    ("K3", "rank", [("                result[i] = end + 1", "                result[i] = end")]),
    ("K4", "rank", [("    present = [i for i, s in enumerate(scores) if s is not None]\n    order = sorted(present, key=lambda i: -scores[i])",
                     "    present = list(range(len(scores)))\n    order = sorted(present, key=lambda i: -scores[i] if scores[i] is not None else float(\"inf\"))")]),
    # normalize_path
    ("P1", "path", [("not path.startswith(\"///\")", "not path.startswith(\"////\")")]),
    ("P2", "path", [("            if parts and parts[-1] != \"..\":", "            if parts:")]),
    ("P3", "path", [("            elif not prefix:", "            elif prefix:")]),
    ("P4", "path", [("        if comp in (\"\", \".\"):", "        if comp == \"\":")]),
]
