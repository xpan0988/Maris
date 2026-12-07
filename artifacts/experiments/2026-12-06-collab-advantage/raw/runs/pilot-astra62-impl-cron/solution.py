import re
from bisect import bisect_right
from datetime import date, datetime


_MONTHS = dict(zip("JAN FEB MAR APR MAY JUN JUL AUG SEP OCT NOV DEC".split(), range(1, 13)))
_WEEKDAYS = dict(zip("SUN MON TUE WED THU FRI SAT".split(), range(7)))
_TOKEN = r"(?:[0-9]+|[A-Za-z]+)"
_ITEM = re.compile(rf"(?:([*])|({_TOKEN})(?:-({_TOKEN}))?)(?:/({_TOKEN}))?")


def _number(token, names, cap):
    if token.isascii() and token.isdigit():
        digits = token.lstrip("0")
        if len(digits) > len(str(cap)):
            return cap + 1
        return min(int(digits or "0"), cap + 1)
    if token.upper() in names:
        return names[token.upper()]
    raise ValueError("Unknown field name")


def _field(field, low, high, names):
    values = set()
    for item in field.split(","):
        match = _ITEM.fullmatch(item)
        if match is None:
            raise ValueError("Malformed cron item")
        wildcard, first, last, stride = match.groups()
        start = low if wildcard else _number(first, names, high)
        if last is not None:
            end = _number(last, names, high)
        else:
            end = high if wildcard or stride else start
        step = _number(stride, names, high) if stride else 1
        if not low <= start <= end <= high or step < 1:
            raise ValueError("Invalid cron range or step")
        values.update(range(start, end + 1, step))
    return values


def cron_next(expr, after):
    if not isinstance(expr, str):
        raise ValueError("Expected a cron expression")
    minute, hour, dom, month, dow = re.split(" +", expr.strip(" "))
    minutes = sorted(_field(minute, 0, 59, {}))
    hours = sorted(_field(hour, 0, 23, {}))
    days = _field(dom, 1, 31, {})
    months = _field(month, 1, 12, _MONTHS)
    weekdays = _field(dow, 0, 7, _WEEKDAYS)
    if 7 in weekdays:
        weekdays.add(0)

    if not isinstance(after, str) or not re.fullmatch(r"[0-9]{4}-[0-9]{2}-[0-9]{2} [0-9]{2}:[0-9]{2}", after):
        raise ValueError("Expected YYYY-MM-DD HH:MM")
    anchor = datetime.fromisoformat(after)
    times = [h * 60 + m for h in hours for m in minutes]
    cutoff = anchor.hour * 60 + anchor.minute
    first_day = anchor.toordinal()
    for offset in range(min(2922, date.max.toordinal() - first_day) + 1):
        day = date.fromordinal(first_day + offset)
        if day.month not in months:
            continue
        dom_match = day.day in days
        dow_match = day.isoweekday() % 7 in weekdays
        if dom != "*" and dow != "*":
            matches = dom_match or dow_match
        else:
            matches = dom_match and dow_match
        if matches:
            index = bisect_right(times, cutoff) if offset == 0 else 0
            if index < len(times):
                value = times[index]
                if offset == 2922 and value > cutoff:
                    break
                return f"{day.isoformat()} {value // 60:02d}:{value % 60:02d}"
    return None
