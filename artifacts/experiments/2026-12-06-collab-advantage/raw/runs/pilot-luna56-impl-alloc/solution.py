"""Largest-remainder allocation."""


def allocate(total, weights):
    """Split ``total`` proportionally among ``weights``.

    Integer arithmetic is used throughout so the result is exact for values
    of any size.
    """
    if not weights or any(weight < 0 for weight in weights) or not any(weights):
        raise ValueError("weights must contain at least one positive value")

    if total < 0:
        return [-share for share in allocate(-total, weights)]

    denominator = sum(weights)
    shares = []
    remainders = []
    for index, weight in enumerate(weights):
        numerator = total * weight
        shares.append(numerator // denominator)
        remainders.append((numerator % denominator, weight, index))

    missing = total - sum(shares)
    remainders.sort(key=lambda item: (item[0], item[1], -item[2]), reverse=True)
    for _, _, index in remainders[:missing]:
        shares[index] += 1
    return shares
