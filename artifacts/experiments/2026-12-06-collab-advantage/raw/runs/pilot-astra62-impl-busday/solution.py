from bisect import bisect_right
from datetime import date as _date


def _ordinal(value):
    return _date.fromisoformat(value).toordinal()


def _weekday_holidays(holidays):
    days = {_ordinal(value) for value in holidays}
    return sorted(day for day in days if (day - 1) % 7 < 5)


def _count_through(day, holidays):
    # Ordinal 1 is a Monday. Ordinal 0 represents an empty prefix.
    weeks, remainder = divmod(day, 7)
    return weeks * 5 + min(remainder, 5) - bisect_right(holidays, day)


def add_business_days(date, n, holidays):
    day = _ordinal(date)
    excluded = _weekday_holidays(holidays)
    if n > 0:
        target = _count_through(day, excluded) + n
    else:
        # For zero, select the first business day on or after day.
        target = _count_through(day - 1, excluded) + n + 1

    low, high = 1, _date.max.toordinal()
    if target < 1 or target > _count_through(high, excluded):
        raise ValueError("Business day outside the supported date range")
    # The first day reaching this cumulative count is a business day.
    while low < high:
        middle = (low + high) // 2
        if _count_through(middle, excluded) < target:
            low = middle + 1
        else:
            high = middle
    return _date.fromordinal(low).isoformat()


def business_days_between(start, end, holidays):
    excluded = _weekday_holidays(holidays)
    return _count_through(_ordinal(end), excluded) - _count_through(_ordinal(start), excluded)
