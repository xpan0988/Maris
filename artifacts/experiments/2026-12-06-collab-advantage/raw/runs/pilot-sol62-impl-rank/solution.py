def rank(scores, method):
    if method not in ("standard", "modified", "dense", "ordinal", "fractional"):
        raise ValueError("Unknown ranking method")

    ranks = [None] * len(scores)
    ordered = sorted(
        (index for index, score in enumerate(scores) if score is not None),
        key=scores.__getitem__,
        reverse=True,
    )
    if method == "ordinal":
        for position, index in enumerate(ordered, start=1):
            ranks[index] = position
        return ranks

    start = 0
    dense_rank = 0
    while start < len(ordered):
        score = scores[ordered[start]]
        end = start + 1
        while end < len(ordered) and scores[ordered[end]] == score:
            end += 1

        dense_rank += 1
        if method == "standard":
            group_rank = start + 1
        elif method == "modified":
            group_rank = end
        elif method == "dense":
            group_rank = dense_rank
        else:
            group_rank = (start + 1 + end) / 2

        for position in range(start, end):
            ranks[ordered[position]] = group_rank
        start = end

    return ranks
