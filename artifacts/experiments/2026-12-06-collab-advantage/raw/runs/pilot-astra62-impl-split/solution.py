def split_args(line):
    """Split a command line using the quoting and comment rules in SPEC.md."""
    words = []
    parts = []
    started = False
    quote = None
    i = 0
    while i < len(line):
        char = line[i]
        i += 1
        if quote is None and char in " \t\n":
            if started:
                words.append("".join(parts))
                parts.clear()
                started = False
        elif quote is None and char == "#" and not started:
            i = line.find("\n", i)
            if i == -1:
                break
        elif char == quote:
            quote = None
        elif quote is None and char in ("'", '"'):
            quote = char
            started = True
        elif char == "\\" and quote != "'":
            if i == len(line):
                raise ValueError("Trailing backslash")
            escaped = line[i]
            i += 1
            if escaped == "\n":
                continue
            if quote == '"' and escaped not in '"\\$`':
                parts.append("\\")
            parts.append(escaped)
            started = True
        else:
            parts.append(char)
            started = True

    if quote is not None:
        raise ValueError("Unterminated quote")
    if started:
        words.append("".join(parts))
    return words
