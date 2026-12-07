from bisect import bisect_right
from datetime import date as _date


def _weekday_holidays(holidays):
    ordinals = {_date.fromisoformat(holiday).toordinal() for holiday in holidays}
    return sorted(day for day in ordinals if (day - 1) % 7 < 5)


def _business_day_count(day, holidays):
    # Ordinal 1 was a Monday. Count through the given ordinal, inclusively.
    weeks, remainder = divmod(day, 7)
    return weeks * 5 + min(remainder, 5) - bisect_right(holidays, day)


def add_business_days(date, n, holidays):
    day = _date.fromisoformat(date).toordinal()
    excluded = _weekday_holidays(holidays)
    if n > 0:
        target = _business_day_count(day, excluded) + n
    else:
        target = _business_day_count(day - 1, excluded) + n + 1

    low, high = 1, _date.max.toordinal()
    if target < 1 or target > _business_day_count(high, excluded):
        raise ValueError("result is outside the supported date range")

    while low < high:
        middle = (low + high) // 2
        if _business_day_count(middle, excluded) < target:
            low = middle + 1
        else:
            high = middle
    return _date.fromordinal(low).isoformat()


def business_days_between(start, end, holidays):
    first = _date.fromisoformat(start).toordinal()
    last = _date.fromisoformat(end).toordinal()
    excluded = _weekday_holidays(holidays)
    return _business_day_count(last, excluded) - _business_day_count(first, excluded)
