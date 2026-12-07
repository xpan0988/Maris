import re
from bisect import bisect_right
from datetime import date, datetime


_ITEM = re.compile(r'([0-9]+|[A-Za-z]{3})(?:-([0-9]+|[A-Za-z]{3}))?|\*')
_DATETIME = re.compile(r'([0-9]{4})-([0-9]{2})-([0-9]{2}) ([0-9]{2}):([0-9]{2})')
_MONTH_NAMES = {
    name: number for number, name in enumerate('JAN FEB MAR APR MAY JUN JUL AUG SEP OCT NOV DEC'.split(), 1)
}
_WEEKDAY_NAMES = {
    name: number for number, name in enumerate('SUN MON TUE WED THU FRI SAT'.split())
}


def _bounded_decimal(token, limit):
    # A number larger than the limit can be represented by limit + 1.
    digits = token.lstrip('0')
    if len(digits) > len(str(limit)):
        return limit + 1
    return min(int(digits or '0'), limit + 1)


def _parse_value(token, minimum, maximum, names):
    if token[0].isdigit():
        value = _bounded_decimal(token, maximum)
    else:
        value = names.get(token.upper(), -1)
    if not minimum <= value <= maximum:
        raise ValueError('Cron field value is out of range or unknown')
    return value


def _parse_field(field, minimum, maximum, names=None):
    names = names or {}
    values = set()
    for item in field.split(','):
        base, separator, step_text = item.partition('/')
        match = _ITEM.fullmatch(base)
        if match is None or (separator and re.fullmatch(r'[0-9]+', step_text) is None):
            raise ValueError('Malformed cron item')
        step = _bounded_decimal(step_text, maximum - minimum) if separator else 1
        if step == 0:
            raise ValueError('Cron step must be positive')

        first, last = match.groups()
        if base == '*':
            start, end = minimum, maximum
        else:
            start = _parse_value(first, minimum, maximum, names)
            if last is not None:
                end = _parse_value(last, minimum, maximum, names)
            else:
                end = maximum if separator else start
        if start > end:
            raise ValueError('Cron range is descending')
        values.update(range(start, end + 1, step))
    return values


def cron_next(expr, after):
    fields = re.split(r' +', expr.strip(' '))
    if len(fields) != 5:
        raise ValueError('Expected five cron fields')
    minutes = _parse_field(fields[0], 0, 59)
    hours = _parse_field(fields[1], 0, 23)
    month_days = _parse_field(fields[2], 1, 31)
    months = _parse_field(fields[3], 1, 12, _MONTH_NAMES)
    weekdays = {value % 7 for value in _parse_field(fields[4], 0, 7, _WEEKDAY_NAMES)}
    either_day = fields[2] != '*' and fields[4] != '*'

    match = _DATETIME.fullmatch(after)
    if match is None:
        raise ValueError('Expected YYYY-MM-DD HH:MM')
    start = datetime(*map(int, match.groups()))
    first_day = start.toordinal()
    last_day = first_day + 2922
    start_minute = start.hour * 60 + start.minute
    times = sorted(hour * 60 + minute for hour in hours for minute in minutes)

    for ordinal in range(first_day, min(last_day, date.max.toordinal()) + 1):
        day = date.fromordinal(ordinal)
        if day.month not in months:
            continue
        month_day_matches = day.day in month_days
        weekday_matches = (day.weekday() + 1) % 7 in weekdays
        if either_day:
            day_matches = month_day_matches or weekday_matches
        else:
            day_matches = month_day_matches and weekday_matches
        if not day_matches:
            continue

        index = bisect_right(times, start_minute) if ordinal == first_day else 0
        if index == len(times):
            continue
        minute = times[index]
        if ordinal == last_day and minute > start_minute:
            break
        hour, minute = divmod(minute, 60)
        return f'{day.isoformat()} {hour:02d}:{minute:02d}'
    return None
