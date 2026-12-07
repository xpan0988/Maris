from datetime import datetime, timedelta
import re


_NAMES = {
    3: {"JAN": 1, "FEB": 2, "MAR": 3, "APR": 4, "MAY": 5, "JUN": 6,
        "JUL": 7, "AUG": 8, "SEP": 9, "OCT": 10, "NOV": 11, "DEC": 12},
    4: {"SUN": 0, "MON": 1, "TUE": 2, "WED": 3, "THU": 4, "FRI": 5, "SAT": 6},
}
_LIMITS = ((0, 59), (0, 23), (1, 31), (1, 12), (0, 7))
_INTEGER = re.compile(r"[0-9]+\Z")


def _atom(text, field):
    if text == "":
        raise ValueError("empty item")
    upper = text.upper()
    if upper in _NAMES.get(field, {}):
        return _NAMES[field][upper]
    if not _INTEGER.fullmatch(text):
        raise ValueError("malformed value")
    value = int(text)
    lo, hi = _LIMITS[field]
    if not lo <= value <= hi:
        raise ValueError("value out of range")
    return value


def _field(text, field):
    if text == "":
        raise ValueError("empty field")
    lo, hi = _LIMITS[field]
    result = set()
    for item in text.split(","):
        if item == "":
            raise ValueError("empty item")
        pieces = item.split("/")
        if len(pieces) > 2 or pieces[0] == "":
            raise ValueError("malformed step")
        step = 1
        if len(pieces) == 2:
            if not _INTEGER.fullmatch(pieces[1]):
                raise ValueError("malformed step")
            step = int(pieces[1])
            if step < 1:
                raise ValueError("invalid step")
        base = pieces[0]
        if base == "*":
            start, end = lo, hi
        elif base.count("-") == 1:
            left, right = base.split("-")
            start, end = _atom(left, field), _atom(right, field)
            if start > end:
                raise ValueError("reverse range")
        elif "-" in base:
            raise ValueError("malformed range")
        else:
            start = _atom(base, field)
            end = hi if len(pieces) == 2 else start
        result.update(range(start, end + 1, step))
    return result


def _parse_after(value):
    if not isinstance(value, str) or not re.fullmatch(r"[0-9]{4}-[0-9]{2}-[0-9]{2} [0-9]{2}:[0-9]{2}", value):
        raise ValueError("invalid date-time")
    try:
        return datetime.strptime(value, "%Y-%m-%d %H:%M")
    except (TypeError, ValueError):
        raise ValueError("invalid date-time")


def cron_next(expr, after):
    if not isinstance(expr, str):
        raise ValueError("invalid expression")
    if any(ch not in " 0123456789,-/*ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz" for ch in expr):
        raise ValueError("malformed expression")
    fields = [part for part in expr.strip(" ").split(" ") if part]
    if len(fields) != 5 or any(x == "" for x in fields):
        raise ValueError("wrong number of fields")
    parsed = [_field(fields[i], i) for i in range(5)]
    if 7 in parsed[4]:
        parsed[4].add(0)
        parsed[4].discard(7)
    start = _parse_after(after) + timedelta(minutes=1)
    end = _parse_after(after) + timedelta(days=2922)
    dom, dow = parsed[2], parsed[4]
    dom_star, dow_star = fields[2] == "*", fields[4] == "*"
    current = start
    while current <= end:
        if current.month in parsed[3]:
            day_dom = current.day in dom
            day_dow = ((current.weekday() + 1) % 7) in dow
            day_ok = (day_dom or day_dow) if not dom_star and not dow_star else (day_dom and day_dow)
            if day_ok and current.hour in parsed[1] and current.minute in parsed[0]:
                return current.strftime("%Y-%m-%d %H:%M")
        current += timedelta(minutes=1)
    return None
