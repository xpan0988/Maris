"""Business-day calculations."""

from datetime import date
import re


_DATE_RE = re.compile(r"\d{4}-\d{2}-\d{2}\Z")


def _parse(value):
    if not isinstance(value, str) or _DATE_RE.fullmatch(value) is None:
        raise ValueError("invalid date")
    try:
        return date.fromisoformat(value)
    except ValueError:
        raise ValueError("invalid date")


def _holiday_set(holidays):
    if not isinstance(holidays, list):
        raise ValueError("holidays must be a list")
    return {_parse(day).toordinal() for day in holidays}


def _weekdays_between_ord(lo, hi, holidays):
    """Count business days in the inclusive ordinal interval."""
    if lo > hi:
        return 0
    length = hi - lo + 1
    weeks, remainder = divmod(length, 7)
    count = weeks * 5
    first_weekday = (lo - 1) % 7  # ordinal 1 is Monday
    for offset in range(remainder):
        if (first_weekday + offset) % 7 < 5:
            count += 1
    for holiday in holidays:
        if lo <= holiday <= hi and (holiday - 1) % 7 < 5:
            count -= 1
    return count


def _find_forward(start, count, holidays):
    """Return the ordinal of the count-th business day after start."""
    base = start.toordinal()
    low = base + 1
    if low > date.max.toordinal():
        raise ValueError("date out of range")
    high = low
    while _weekdays_between_ord(base + 1, high, holidays) < count:
        span = high - base
        if high > date.max.toordinal() - max(1, span):
            high = date.max.toordinal()
            break
        high = base + span * 2
    if _weekdays_between_ord(base + 1, high, holidays) < count:
        raise ValueError("date out of range")
    while low < high:
        middle = (low + high) // 2
        if _weekdays_between_ord(base + 1, middle, holidays) >= count:
            high = middle
        else:
            low = middle + 1
    return low


def _find_backward(start, count, holidays):
    base = start.toordinal()
    high = base - 1
    if high < date.min.toordinal():
        raise ValueError("date out of range")
    low = high
    while _weekdays_between_ord(low, base - 1, holidays) < count:
        span = base - low
        if low < date.min.toordinal() + max(1, span):
            low = date.min.toordinal()
            break
        low = base - span * 2
    if _weekdays_between_ord(low, base - 1, holidays) < count:
        raise ValueError("date out of range")
    while low < high:
        middle = (low + high + 1) // 2
        if _weekdays_between_ord(middle, base - 1, holidays) >= count:
            low = middle
        else:
            high = middle - 1
    return low


def add_business_days(date_string, n, holidays):
    """Add business days according to the rules in SPEC.md."""
    start = _parse(date_string)
    holiday_set = _holiday_set(holidays)
    if not isinstance(n, int) or isinstance(n, bool):
        raise ValueError("n must be an integer")
    ordinal = start.toordinal()
    if n > 0:
        ordinal = _find_forward(start, n, holiday_set)
    elif n < 0:
        ordinal = _find_backward(start, -n, holiday_set)
    elif ordinal in holiday_set or start.weekday() >= 5:
        ordinal = _find_forward(start, 1, holiday_set)
    return date.fromordinal(ordinal).isoformat()


def business_days_between(start, end, holidays):
    """Count business days in the directed half-open interval."""
    first = _parse(start)
    last = _parse(end)
    holiday_set = _holiday_set(holidays)
    if first <= last:
        count = _weekdays_between_ord(first.toordinal() + 1, last.toordinal(), holiday_set)
    else:
        count = -_weekdays_between_ord(last.toordinal() + 1, first.toordinal(), holiday_set)
    return count
