# Specification

Pure Python 3 (standard library only). Every argument and return value is JSON-compatible: dates are strings `"YYYY-MM-DD"`, date-times are strings `"YYYY-MM-DD HH:MM"`. "Raises ValueError" means exactly `ValueError` (a subclass is fine).

## 1. `cron_next(expr, after)`

`expr` is a cron expression; `after` is a date-time string. Returns the earliest minute **strictly after** `after` that matches `expr`, as a date-time string, or `None` if no minute in the 2922 days (8 years) after `after` matches.

- `expr` has exactly five fields, separated by one or more spaces (leading and trailing spaces are ignored): minute (0–59), hour (0–23), day of month (1–31), month (1–12), day of week (0–7, where both 0 and 7 mean Sunday).
- Each field is a comma-separated list of one or more items. An item is `*`, a value `N`, or a range `A-B` with `A <= B`, optionally followed by `/S` with `S >= 1`:
  - `*/S` means every S-th value from the field's minimum to its maximum, starting at the minimum;
  - `A-B/S` means A, A+S, A+2S, … up to B;
  - `N/S` means N, N+S, … up to the field's maximum.
- Months may be written as `JAN`…`DEC` and days of the week as `SUN`…`SAT` (`SUN` is 0), in any letter case, wherever a number may appear in that field, including in ranges (`MON-FRI`).
- A day matches as follows. If both the day-of-month field and the day-of-week field are something other than exactly `*`, a day matches when **either** of them matches. Otherwise (one or both are exactly `*`) a day matches when both match.
- The month field must also match.
- Raises ValueError for: a wrong number of fields, a value out of its field's range, an empty item, a range with `A > B`, a step of 0, an unknown name, or any other malformed text.

## 2. Business days

A business day is a Monday to Friday date that is not in `holidays` (a list of date strings, possibly with duplicates, in any order).

### `add_business_days(date, n, holidays)`

- `n > 0`: the n-th business day after `date` (`date` itself is never counted).
- `n < 0`: the |n|-th business day before `date`.
- `n == 0`: `date` if it is a business day, otherwise the first business day after it.

### `business_days_between(start, end, holidays)`

- If `end >= start`: the number of business days `d` with `start < d <= end`.
- If `end < start`: minus the number of business days `d` with `end < d <= start`.

## 3. `split_args(line)`

Splits a command line into a list of words.

- Words are separated by unquoted whitespace (space, tab, newline). Leading and trailing whitespace produce no words.
- Outside quotes, a backslash followed by a newline is removed together with the newline (a line continuation; it does not separate words). A backslash followed by any other character makes that character literal (whitespace, quotes, `#` and backslash included). A backslash at the very end of the line raises ValueError.
- Single quotes: everything up to the next `'` is literal; there are no escapes inside single quotes.
- Double quotes: a backslash followed by one of `"` `\` `$` `` ` `` stands for that character; a backslash followed by a newline is removed together with the newline; a backslash followed by any other character is kept, together with that character.
- An unterminated single or double quote raises ValueError.
- Quoted and unquoted parts that touch form a single word. A word made only of empty quotes (`''` or `""`) is an empty string word.
- An unquoted `#` at the position where a new word would begin starts a comment that runs up to (not including) the next newline; the comment produces no words. Anywhere else, `#` is an ordinary character.

## 4. `allocate(total, weights)`

Splits the integer `total` into integer shares proportional to `weights` (a list of integers), by the largest remainder method. Returns the list of shares.

- Raises ValueError if `weights` is empty, contains a negative number, or contains only zeros.
- For `total >= 0`, with `W = sum(weights)`: every share starts as `floor(total * w / W)`. The units still missing from `total` are then given, one each, to the shares with the largest fractional parts of `total * w / W`. Ties in fractional part go first to the larger weight, then to the lower index.
- For `total < 0`, the result is `allocate(-total, weights)` with every share negated.
- The computation must be exact for any size of integers.

## 5. `rank(scores, method)`

`scores` is a list of numbers or `None`. Returns a list of the same length giving each entry's rank. The highest score has rank 1. Entries that are `None` get `None` and take no part in ranking. Equal numbers (by `==`) are ties. `method`:

- `"standard"`: tied entries get the best (lowest) rank of the positions they occupy (1, 2, 2, 4).
- `"modified"`: tied entries get the worst (highest) rank of the positions they occupy (1, 3, 3, 4).
- `"dense"`: tied entries share a rank and the next distinct score gets the next integer (1, 2, 2, 3).
- `"ordinal"`: every entry gets a distinct rank; among ties, the entry earlier in `scores` gets the better rank (1, 2, 3, 4).
- `"fractional"`: tied entries get the mean of the positions they occupy (1, 2.5, 2.5, 4).

Any other `method` raises ValueError.

## 6. `normalize_path(path)`

Lexically normalizes a POSIX path string, without touching the file system.

- An empty path gives `"."`.
- A path beginning with exactly two slashes keeps `"//"` as its prefix; a path beginning with one, or with three or more, slashes gets `"/"`; any other path is relative and has no prefix.
- The rest is split on `/`. Empty components and `.` components are dropped.
- A `..` component removes the component before it, if there is one and it is not itself a `..`. Otherwise, in an absolute path the `..` is dropped; in a relative path it is kept.
- The result is the prefix followed by the remaining components joined with `/`. If no components remain, the result is the prefix for an absolute path and `"."` for a relative path.
