def split_args(line):
    words = []
    word = []
    started = False
    quote = None
    index = 0

    while index < len(line):
        char = line[index]
        index += 1

        if quote is not None and char == quote:
            quote = None
        elif char == "\\" and quote != "'":
            if index == len(line):
                raise ValueError("Trailing backslash")
            escaped = line[index]
            index += 1
            if escaped == "\n":
                continue
            if quote == '"' and escaped not in '"\\$`':
                word.append(char)
            word.append(escaped)
            started = True
        elif quote is not None:
            word.append(char)
        elif char in " \t\n":
            if started:
                words.append("".join(word))
                word.clear()
                started = False
        elif char == "#" and not started:
            newline = line.find("\n", index)
            if newline == -1:
                break
            index = newline + 1
        elif char in "'\"":
            quote = char
            started = True
        else:
            word.append(char)
            started = True

    if quote is not None:
        raise ValueError("Unterminated quote")
    if started:
        words.append("".join(word))
    return words
