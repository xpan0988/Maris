"""Utilities specified in SPEC.md."""
import datetime as _dt
import re as _re

# ---------------------------------------------------------------- cron_next

_MONTHS = ["JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC"]
_DAYS = ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"]
_FIELDS = [  # (minimum, maximum, names, first name's value)
    (0, 59, None, 0),
    (0, 23, None, 0),
    (1, 31, None, 0),
    (1, 12, _MONTHS, 1),
    (0, 7, _DAYS, 0),
]


def _cron_value(text, lo, hi, names, base):
    if names and text.upper() in names:
        value = names.index(text.upper()) + base
    elif _re.fullmatch(r"[0-9]+", text):
        value = int(text)
    else:
        raise ValueError(text)
    if not lo <= value <= hi:
        raise ValueError(text)
    return value


def _cron_field(text, lo, hi, names, base):
    values = set()
    for item in text.split(","):
        if not item:
            raise ValueError(text)
        step = 1
        if "/" in item:
            item, _, step_text = item.partition("/")
            if not _re.fullmatch(r"[0-9]+", step_text) or int(step_text) == 0:
                raise ValueError(text)
            step = int(step_text)
            has_step = True
        else:
            has_step = False
        if item == "*":
            start, end = lo, hi
        elif "-" in item:
            a, _, b = item.partition("-")
            start = _cron_value(a, lo, hi, names, base)
            end = _cron_value(b, lo, hi, names, base)
            if start > end:
                raise ValueError(text)
        else:
            start = _cron_value(item, lo, hi, names, base)
            end = hi if has_step else start
        values.update(range(start, end + 1, step))
    return values


def _parse_cron(expr):
    fields = expr.split()
    if len(fields) != 5 or any(c not in " " and c.isspace() for c in expr):
        raise ValueError(expr)
    sets = [_cron_field(f, *spec) for f, spec in zip(fields, _FIELDS)]
    if 7 in sets[4]:
        sets[4].add(0)
    restricted = fields[2] != "*" and fields[4] != "*"
    return sets, restricted


def cron_next(expr, after):
    (minutes, hours, mdays, months, wdays), either = _parse_cron(expr)
    start = _dt.datetime.strptime(after, "%Y-%m-%d %H:%M")
    hours_sorted, minutes_sorted = sorted(hours), sorted(minutes)
    for offset in range(2922 + 1):
        day = start.date() + _dt.timedelta(days=offset)
        if day.month not in months:
            continue
        dom_ok = day.day in mdays
        dow_ok = (day.isoweekday() % 7) in wdays
        if not ((dom_ok or dow_ok) if either else (dom_ok and dow_ok)):
            continue
        for h in hours_sorted:
            for m in minutes_sorted:
                t = _dt.datetime(day.year, day.month, day.day, h, m)
                if t > start:
                    if t - start > _dt.timedelta(days=2922):
                        return None
                    return t.strftime("%Y-%m-%d %H:%M")
    return None


# ---------------------------------------------------------------- business days

def _date(text):
    return _dt.date.fromisoformat(text)


def _is_business(day, holidays):
    return day.weekday() < 5 and day not in holidays


def add_business_days(date, n, holidays):
    day, holidays = _date(date), {_date(h) for h in holidays}
    if n == 0:
        while not _is_business(day, holidays):
            day += _dt.timedelta(days=1)
        return day.isoformat()
    step = _dt.timedelta(days=1 if n > 0 else -1)
    remaining = abs(n)
    while remaining:
        day += step
        if _is_business(day, holidays):
            remaining -= 1
    return day.isoformat()


def business_days_between(start, end, holidays):
    a, b, holidays = _date(start), _date(end), {_date(h) for h in holidays}
    sign = 1
    if b < a:
        a, b, sign = b, a, -1
    count = 0
    day = a + _dt.timedelta(days=1)
    while day <= b:
        if _is_business(day, holidays):
            count += 1
        day += _dt.timedelta(days=1)
    return sign * count


# ---------------------------------------------------------------- split_args

def split_args(line):
    words, word, in_word = [], [], False
    i, n = 0, len(line)
    while i < n:
        c = line[i]
        if c in " \t\n":
            if in_word:
                words.append("".join(word))
                word, in_word = [], False
            i += 1
        elif c == "#" and not in_word:
            while i < n and line[i] != "\n":
                i += 1
        elif c == "\\":
            if i + 1 >= n:
                raise ValueError("trailing backslash")
            if line[i + 1] == "\n":
                i += 2
                continue
            word.append(line[i + 1])
            in_word = True
            i += 2
        elif c == "'":
            end = line.find("'", i + 1)
            if end < 0:
                raise ValueError("unterminated single quote")
            word.append(line[i + 1:end])
            in_word = True
            i = end + 1
        elif c == '"':
            i += 1
            while True:
                if i >= n:
                    raise ValueError("unterminated double quote")
                c = line[i]
                if c == '"':
                    i += 1
                    break
                if c == "\\" and i + 1 < n:
                    nxt = line[i + 1]
                    if nxt in '"\\$`':
                        word.append(nxt)
                        i += 2
                        continue
                    if nxt == "\n":
                        i += 2
                        continue
                    word.append(c + nxt)
                    i += 2
                    continue
                word.append(c)
                i += 1
            in_word = True
        else:
            word.append(c)
            in_word = True
            i += 1
    if in_word:
        words.append("".join(word))
    return words


# ---------------------------------------------------------------- allocate

def allocate(total, weights):
    if not weights or any(w < 0 for w in weights) or not any(weights):
        raise ValueError("bad weights")
    if total < 0:
        return [-share for share in allocate(-total, weights)]
    W = sum(weights)
    shares = [total * w // W for w in weights]
    remainders = [total * w % W for w in weights]
    missing = total - sum(shares)
    order = sorted(range(len(weights)), key=lambda i: (-remainders[i], -weights[i], i))
    for i in order[:missing]:
        shares[i] += 1
    return shares


# ---------------------------------------------------------------- rank

def rank(scores, method):
    if method not in ("standard", "modified", "dense", "ordinal", "fractional"):
        raise ValueError(method)
    present = [i for i, s in enumerate(scores) if s is not None]
    order = sorted(present, key=lambda i: -scores[i])  # stable: earlier first among ties
    result = [None] * len(scores)
    pos, dense = 0, 0
    while pos < len(order):
        end = pos
        while end + 1 < len(order) and scores[order[end + 1]] == scores[order[pos]]:
            end += 1
        dense += 1
        for k in range(pos, end + 1):
            i = order[k]
            if method == "standard":
                result[i] = pos + 1
            elif method == "modified":
                result[i] = end + 1
            elif method == "dense":
                result[i] = dense
            elif method == "ordinal":
                result[i] = k + 1
            else:
                result[i] = (pos + 1 + end + 1) / 2
        pos = end + 1
    return result


# ---------------------------------------------------------------- normalize_path

def normalize_path(path):
    if path == "":
        return "."
    if path.startswith("//") and not path.startswith("///"):
        prefix = "//"
    elif path.startswith("/"):
        prefix = "/"
    else:
        prefix = ""
    parts = []
    for comp in path.split("/"):
        if comp in ("", "."):
            continue
        if comp == "..":
            if parts and parts[-1] != "..":
                parts.pop()
            elif not prefix:
                parts.append(comp)
            continue
        parts.append(comp)
    result = prefix + "/".join(parts)
    return result or "."
