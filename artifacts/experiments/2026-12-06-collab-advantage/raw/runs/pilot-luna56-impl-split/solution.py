"""Command-line word splitting as specified in SPEC.md."""


def split_args(line):
    """Split *line* into words, honoring the specified quoting rules."""
    words = []
    word = []
    in_word = False
    i = 0
    n = len(line)

    while i < n:
        ch = line[i]

        if ch in " \t\n":
            if in_word:
                words.append("".join(word))
                word = []
                in_word = False
            i += 1
            continue

        if ch == "#" and not in_word:
            # A comment ends at the newline; parsing then resumes on the
            # following line, where another comment or a word may begin.
            while i < n and line[i] != "\n":
                i += 1
            continue

        if ch == "\\":
            in_word = True
            if i + 1 >= n:
                raise ValueError("trailing backslash")
            following = line[i + 1]
            if following == "\n":
                i += 2
            else:
                word.append(following)
                i += 2
            continue

        if ch == "'":
            in_word = True
            i += 1
            start = i
            while i < n and line[i] != "'":
                word.append(line[i])
                i += 1
            if i >= n:
                raise ValueError("unterminated single quote")
            i += 1
            continue

        if ch == '"':
            in_word = True
            i += 1
            while i < n:
                ch = line[i]
                if ch == '"':
                    i += 1
                    break
                if ch == "\\":
                    if i + 1 >= n:
                        raise ValueError("trailing backslash in double quote")
                    following = line[i + 1]
                    if following == "\n":
                        i += 2
                    elif following in ('"', "\\", "$", "`"):
                        word.append(following)
                        i += 2
                    else:
                        word.append("\\")
                        word.append(following)
                        i += 2
                    continue
                word.append(ch)
                i += 1
            else:
                raise ValueError("unterminated double quote")
            continue

        in_word = True
        word.append(ch)
        i += 1

    if in_word:
        words.append("".join(word))
    return words
