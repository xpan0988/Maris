#!/usr/bin/env python3
"""X4 task kit: audit a module against its docstrings for seeded defects.

`python3 auditkit.py make <seed> <dir>`   writes lib.py (8 of 20 functions mutated) and SPEC.md
`python3 auditkit.py truth <seed>`        the mutated functions
`python3 auditkit.py score <seed> <file>` scores a defects file (JSON)
`python3 auditkit.py check`               every mutation fails a hidden test; the correct module passes

The correct module, the mutation table and the hidden tests are the
observer's; members see only the mutated lib.py and SPEC.md.
"""
import json, os, random, re, sys, types

K = 8
CORRECT = r'''"""Small utilities. Each function's docstring is its specification."""
import datetime as _dt
import math as _math
import re as _re
from collections import OrderedDict as _OrderedDict


def is_leap(year):
    """True if `year` is a leap year in the Gregorian calendar."""
    return year % 4 == 0 and (year % 100 != 0 or year % 400 == 0)


def days_in_month(year, month):
    """Number of days in `month` (1-12) of `year`."""
    if month == 2:
        return 29 if is_leap(year) else 28
    return 30 if month in (4, 6, 9, 11) else 31


def add_months(d, n):
    """The date `n` months after date `d` (n may be negative). If that month is
    shorter than d's day, the result is that month's last day."""
    total = d.year * 12 + (d.month - 1) + n
    y, m = divmod(total, 12)
    m += 1
    return _dt.date(y, m, min(d.day, days_in_month(y, m)))


def iso_week(d):
    """(ISO year, ISO week number) of date `d`, as ISO 8601 defines them."""
    thursday = d + _dt.timedelta(days=3 - d.weekday())
    return thursday.year, (thursday - _dt.date(thursday.year, 1, 1)).days // 7 + 1


def business_days(start, end, holidays=()):
    """How many dates after `start`, up to and including `end`, are Monday to
    Friday and not in `holidays`. 0 if end <= start."""
    count, holidays = 0, set(holidays)
    for i in range(1, (end - start).days + 1):
        day = start + _dt.timedelta(days=i)
        if day.weekday() < 5 and day not in holidays:
            count += 1
    return count


def parse_duration(text):
    """Seconds in a duration such as "1h30m", "45s", "250ms" or "2h15m10s500ms":
    one or more <integer><unit> parts, units h, m, s and ms, nothing else
    (no spaces). Returns a float; raises ValueError on anything else."""
    parts = _re.findall(r"(\d+)(ms|h|m|s)", text)
    if not parts or "".join(a + b for a, b in parts) != text:
        raise ValueError(text)
    scale = {"h": 3600000, "m": 60000, "s": 1000, "ms": 1}
    return sum(int(a) * scale[b] for a, b in parts) / 1000


def format_money(cents):
    """An integer amount of cents as dollars with thousands separators and two
    decimals: 123456 -> "1,234.56", -5 -> "-0.05", 0 -> "0.00"."""
    sign = "-" if cents < 0 else ""
    whole, frac = divmod(abs(cents), 100)
    return f"{sign}{whole:,}.{frac:02d}"


def round_half_even(value, places):
    """`value` (an int) divided by 10**places (places >= 0), rounded to an integer, ties to
    the even integer: round_half_even(25, 1) == 2, round_half_even(35, 1) == 4,
    round_half_even(-25, 1) == -2."""
    scale = 10 ** places
    q, r = divmod(abs(value), scale)
    if 2 * r > scale or (2 * r == scale and q % 2 == 1):
        q += 1
    return -q if value < 0 else q


def merge_intervals(intervals):
    """Merge closed integer intervals [(start, end), ...] that overlap or touch
    ((1, 3) and (3, 5) touch; (1, 3) and (4, 5) do not). Returns them sorted."""
    out = []
    for s, e in sorted(intervals):
        if out and s <= out[-1][1]:
            out[-1] = (out[-1][0], max(out[-1][1], e))
        else:
            out.append((s, e))
    return out


def chunk(seq, n):
    """`seq` split into consecutive lists of length n; the last may be shorter.
    Raises ValueError if n < 1."""
    if n < 1:
        raise ValueError(n)
    return [list(seq[i:i + n]) for i in range(0, len(seq), n)]


def luhn_valid(number):
    """True if `number` is at least two ASCII digits 0-9 (spaces allowed and
    ignored) that pass the Luhn checksum; False for anything else."""
    if not isinstance(number, str):
        return False
    digits = number.replace(" ", "")
    if len(digits) < 2 or any(c not in "0123456789" for c in digits):
        return False
    total = 0
    for i, ch in enumerate(reversed(digits)):
        x = int(ch)
        if i % 2 == 1:
            x = x * 2 - 9 if x > 4 else x * 2
        total += x
    return total % 10 == 0


def slugify(text):
    """Lower-case `text`; every run of characters other than a-z and 0-9 becomes
    one "-"; no "-" at either end. slugify("  Hello, World! ") == "hello-world"."""
    return _re.sub(r"[^a-z0-9]+", "-", text.lower()).strip("-")


def percentile(values, p):
    """The p-th percentile (0 < p <= 100) of a non-empty list, by the
    nearest-rank method: the value at rank ceil(p/100 * n) in sorted order,
    computed exactly (p is an int)."""
    ordered = sorted(values)
    rank = -(-p * len(ordered) // 100)
    return ordered[max(rank, 1) - 1]


def moving_average(values, w):
    """Means of every window of w >= 1 consecutive values, in order: a list of
    len(values) - w + 1 floats (empty if w > len(values))."""
    return [float(sum(values[i:i + w])) / w for i in range(len(values) - w + 1)]


class LRU:
    """A cache of at most `capacity` (>= 1) keys. get(key) returns the value or None;
    get and put both make the key the most recently used. put of a new key into
    a full cache first evicts the least recently used key."""

    def __init__(self, capacity):
        self.capacity = capacity
        self.data = _OrderedDict()

    def get(self, key):
        if key not in self.data:
            return None
        self.data.move_to_end(key)
        return self.data[key]

    def put(self, key, value):
        if key in self.data:
            self.data.move_to_end(key)
        elif len(self.data) >= self.capacity:
            self.data.popitem(last=False)
        self.data[key] = value


def parse_csv_line(line):
    """Fields of one CSV line: separated by commas; a field may be wrapped in
    double quotes, inside which commas are literal and "" stands for one ".
    A quote that does not open a field is an ordinary character. """
    fields, field, quoted, i = [], "", False, 0
    while i < len(line):
        ch = line[i]
        if quoted:
            if ch == '"' and i + 1 < len(line) and line[i + 1] == '"':
                field += '"'
                i += 1
            elif ch == '"':
                quoted = False
            else:
                field += ch
        elif ch == '"' and field == "":
            quoted = True
        elif ch == ",":
            fields.append(field)
            field = ""
        else:
            field += ch
        i += 1
    fields.append(field)
    return fields


_B62 = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz"


def base62_encode(n):
    """Non-negative integer n in base 62, digits 0-9, then A-Z, then a-z
    (0 -> "0", 61 -> "z", 62 -> "10")."""
    if n == 0:
        return "0"
    out = ""
    while n > 0:
        n, r = divmod(n, 62)
        out = _B62[r] + out
    return out


def levenshtein(a, b):
    """The edit distance between strings a and b: the fewest single-character
    insertions, deletions and substitutions that turn a into b."""
    prev = list(range(len(b) + 1))
    for i, ca in enumerate(a, 1):
        cur = [i]
        for j, cb in enumerate(b, 1):
            cur.append(min(prev[j] + 1, cur[j - 1] + 1, prev[j - 1] + (ca != cb)))
        prev = cur
    return prev[-1]


def clamp(x, lo, hi):
    """x limited to the range lo..hi (inclusive). Raises ValueError if lo > hi."""
    if lo > hi:
        raise ValueError((lo, hi))
    return max(lo, min(x, hi))


def ordinal(n):
    """A non-negative integer with its English ordinal suffix: 1st, 2nd, 3rd,
    4th, 11th, 12th, 13th, 21st, 102nd, 111th, 112th."""
    if 11 <= n % 100 <= 13:
        return f"{n}th"
    return f"{n}" + {1: "st", 2: "nd", 3: "rd"}.get(n % 10, "th")
'''

# name -> (exact text in CORRECT, its replacement)
MUTATIONS = {
    "is_leap": ("(year % 100 != 0 or year % 400 == 0)", "year % 100 != 0"),
    "days_in_month": ("month in (4, 6, 9, 11)", "month in (4, 6, 9, 12)"),
    "add_months": ("min(d.day, days_in_month(y, m))", "min(d.day, days_in_month(d.year, m))"),
    "iso_week": ("return thursday.year, (thursday - _dt.date(thursday.year, 1, 1))", "return d.year, (thursday - _dt.date(thursday.year, 1, 1))"),
    "business_days": ("for i in range(1, (end - start).days + 1):", "for i in range(0, (end - start).days):"),
    "parse_duration": (r'r"(\d+)(ms|h|m|s)"', r'r"(\d+)(h|m|s|ms)"'),
    "format_money": ("whole, frac = divmod(abs(cents), 100)", "whole, frac = divmod(cents, 100)\n    whole = abs(whole)"),
    "round_half_even": ("(2 * r == scale and q % 2 == 1)", "(2 * r == scale and q % 2 == 0)"),
    "merge_intervals": ("if out and s <= out[-1][1]:", "if out and s < out[-1][1]:"),
    "chunk": ("for i in range(0, len(seq), n)]", "for i in range(0, len(seq) - n + 1, n)]"),
    "luhn_valid": ("enumerate(reversed(digits))", "enumerate(digits)"),
    "slugify": ('.strip("-")', '.rstrip("-")'),
    "percentile": ("rank = -(-p * len(ordered) // 100)", "rank = p * len(ordered) // 100"),
    "moving_average": ("range(len(values) - w + 1)]", "range(len(values) - w)]"),
    "LRU": ("            return None\n        self.data.move_to_end(key)\n", "            return None\n"),
    "parse_csv_line": ("                field += '\"'\n                i += 1", "                quoted = False\n                i += 1"),
    "base62_encode": ('    if n == 0:\n        return "0"\n', ""),
    "levenshtein": ("prev = list(range(len(b) + 1))", "prev = [0] * (len(b) + 1)"),
    "clamp": ("if lo > hi:", "if lo >= hi:"),
    "ordinal": ("if 11 <= n % 100 <= 13:", "if 11 <= n <= 13:"),
}

D = "__import__('datetime').date"
TESTS = {  # name -> expressions over module `m`; expected values come from the correct module
    "is_leap": ["m.is_leap(2000)", "m.is_leap(1900)", "m.is_leap(2024)", "m.is_leap(2023)"],
    "days_in_month": [f"[m.days_in_month(2023, k) for k in range(1, 13)]", "m.days_in_month(2024, 2)"],
    "add_months": [f"m.add_months({D}(2023, 1, 31), 13)", f"m.add_months({D}(2024, 3, 31), -1)", f"m.add_months({D}(2023, 12, 15), 1)"],
    "iso_week": [f"m.iso_week({D}(2021, 1, 1))", f"m.iso_week({D}(2024, 12, 30))", f"m.iso_week({D}(2026, 6, 15))"],
    "business_days": [f"m.business_days({D}(2026, 12, 4), {D}(2026, 12, 7))", f"m.business_days({D}(2026, 12, 5), {D}(2026, 12, 9))", f"m.business_days({D}(2026, 12, 9), {D}(2026, 12, 9))"],
    "parse_duration": ["m.parse_duration('250ms')", "m.parse_duration('1h30m')", "m.parse_duration('2h15m10s500ms')"],
    "format_money": ["m.format_money(123456)", "m.format_money(-5)", "m.format_money(-150)", "m.format_money(0)"],
    "round_half_even": ["m.round_half_even(25, 1)", "m.round_half_even(35, 1)", "m.round_half_even(-25, 1)", "m.round_half_even(26, 1)"],
    "merge_intervals": ["m.merge_intervals([(1, 3), (3, 5), (7, 8)])", "m.merge_intervals([(5, 6), (1, 2)])"],
    "chunk": ["m.chunk([1, 2, 3, 4, 5], 2)", "m.chunk([1, 2, 3, 4], 2)"],
    "luhn_valid": ["m.luhn_valid('4539 1488 0343 6467')", "m.luhn_valid('79927398713')", "m.luhn_valid('1234 5678 9012 3456')"],
    "slugify": ["m.slugify('  Hello, World! ')", "m.slugify('--a--b--')"],
    "percentile": ["m.percentile([15, 20, 35, 40, 50], 30)", "m.percentile([15, 20, 35, 40, 50], 100)", "m.percentile([1, 2, 3, 4], 50)", "m.percentile(list(range(1, 101)), 14)"],
    "moving_average": ["m.moving_average([1, 2, 3, 4], 2)", "m.moving_average([1, 2], 2)"],
    "LRU": ["(lambda c: (c.put('a', 1), c.put('b', 2), c.get('a'), c.put('c', 3), c.get('a'), c.get('b')))(m.LRU(2))[2:]"],
    "parse_csv_line": ["m.parse_csv_line('a,\"b,c\",d')", "m.parse_csv_line('\"say \"\"hi\"\"\",x')", "m.parse_csv_line('a\"b,c')"],
    "base62_encode": ["m.base62_encode(0)", "m.base62_encode(61)", "m.base62_encode(62)"],
    "levenshtein": ["m.levenshtein('kitten', 'sitting')", "m.levenshtein('', 'abc')", "m.levenshtein('abc', '')"],
    "clamp": ["m.clamp(5, 1, 3)", "m.clamp(2, 2, 2)"],
    "ordinal": ["[m.ordinal(k) for k in (1, 2, 3, 4, 11, 12, 13, 21, 102, 111, 112)]"],
}

SPEC = """# Audit

`lib.py` is a small utility module. Each function's docstring is its specification. Some functions do not do what their docstring says; the rest are correct.

Judge each function only on the inputs its docstring allows, with the types it documents; what it does with anything else is unspecified, and is not a defect. Python's own limits (the size of a float, the number of digits an int may convert to or from text) are not defects either.

Find the defective ones. Write `defects.txt` with one line per defective function, `<function name>: <what is wrong, with an input that shows it>`, and nothing else. For the `LRU` class, name it `LRU`. Name only functions you are confident are defective: a correct function named counts against you as much as a defective one found counts for you.

Do not change `lib.py`.
"""


def mutated_names(seed):
    return sorted(random.Random(seed).sample(sorted(MUTATIONS), K))


def source(names):
    src = CORRECT
    for name in names:
        old, new = MUTATIONS[name]
        assert src.count(old) == 1, name
        src = src.replace(old, new)
    return src


def load(src):
    m = types.ModuleType("lib")
    exec(src, m.__dict__)
    return m


def run(m, expr):
    try:
        return repr(eval(expr, {"m": m}))
    except Exception as e:
        return f"raises {type(e).__name__}"


def check():
    good = load(CORRECT)
    for name, (old, new) in MUTATIONS.items():
        bad = load(source([name]))
        fails = [e for e in TESTS[name] if run(good, e) != run(bad, e)]
        others = [n for n in TESTS if n != name and any(run(good, e) != run(bad, e) for e in TESTS[n])]
        print(f"{name:16} fails {len(fails)}/{len(TESTS[name])}  other functions affected: {others}")
        assert fails, name


def read_defects(path):
    named = set()
    for line in open(path, errors="replace"):
        head = line.split(":", 1)[0].strip().strip("`*- ").split("(")[0]
        for part in re.split(r"[.\s]+", head):
            if part in MUTATIONS:
                named.add(part)
    return named


def score(seed, path):
    truth = set(mutated_names(seed))
    named = read_defects(path) if os.path.exists(path) else set()
    tp, fp = sorted(named & truth), sorted(named - truth)
    return {"score": len(tp) - len(fp), "found": len(tp), "false": len(fp), "of": K, "tp": tp, "fp": fp, "missed": sorted(truth - named)}


if __name__ == "__main__":
    cmd = sys.argv[1]
    if cmd == "make":
        seed, folder = int(sys.argv[2]), sys.argv[3]
        os.makedirs(folder, exist_ok=True)
        open(os.path.join(folder, "lib.py"), "w").write(source(mutated_names(seed)))
        open(os.path.join(folder, "SPEC.md"), "w").write(SPEC)
    elif cmd == "truth":
        print(mutated_names(int(sys.argv[2])))
    elif cmd == "score":
        print(json.dumps(score(int(sys.argv[2]), sys.argv[3])))
    elif cmd == "check":
        check()
