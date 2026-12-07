"""Ranking helpers specified by SPEC.md."""


def rank(scores, method):
    """Return ranks for *scores*, leaving missing scores unranked."""
    if method not in ("standard", "modified", "dense", "ordinal", "fractional"):
        raise ValueError("unknown ranking method")

    ranked_indices = [i for i, score in enumerate(scores) if score is not None]
    ranked_indices.sort(key=lambda i: scores[i], reverse=True)
    result = [None] * len(scores)

    position = 0
    dense_rank = 0
    while position < len(ranked_indices):
        first = position
        score = scores[ranked_indices[position]]
        position += 1
        while position < len(ranked_indices):
            other = scores[ranked_indices[position]]
            if other != score:
                break
            position += 1

        group_size = position - first
        best_position = first + 1
        worst_position = position
        dense_rank += 1

        if method == "standard":
            group_rank = best_position
        elif method == "modified":
            group_rank = worst_position
        elif method == "dense":
            group_rank = dense_rank
        elif method == "fractional":
            group_rank = (best_position + worst_position) / 2

        for offset in range(first, position):
            index = ranked_indices[offset]
            if method == "ordinal":
                result[index] = offset + 1
            else:
                result[index] = group_rank

    return result
