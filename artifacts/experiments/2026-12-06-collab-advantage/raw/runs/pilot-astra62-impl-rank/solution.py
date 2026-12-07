def rank(scores, method):
    """Return descending ranks in input order, leaving missing scores unranked."""
    if method not in ("standard", "modified", "dense", "ordinal", "fractional"):
        raise ValueError("unknown ranking method")

    order = [i for i, score in enumerate(scores) if score is not None]
    order.sort(key=scores.__getitem__, reverse=True)
    result = [None] * len(scores)
    start = 0
    dense_rank = 0
    while start < len(order):
        end = start + 1
        score = scores[order[start]]
        while end < len(order) and scores[order[end]] == score:
            end += 1

        dense_rank += 1
        if method == "standard":
            group_rank = start + 1
        elif method == "modified":
            group_rank = end
        elif method == "fractional":
            group_rank = (start + 1 + end) / 2
        else:
            group_rank = dense_rank

        for pos in range(start, end):
            result[order[pos]] = pos + 1 if method == "ordinal" else group_rank
        start = end
    return result
