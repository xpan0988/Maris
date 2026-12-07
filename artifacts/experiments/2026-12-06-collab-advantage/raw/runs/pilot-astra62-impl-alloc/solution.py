def allocate(total, weights):
    """Split an integer total proportionally using the largest remainder method."""
    if any(weight < 0 for weight in weights):
        raise ValueError("weights must be nonnegative")
    weight_sum = sum(weights)
    if weight_sum == 0:
        raise ValueError("at least one positive weight is required")

    magnitude = abs(total)
    shares = []
    remainders = []
    for weight in weights:
        share, remainder = divmod(magnitude * weight, weight_sum)
        shares.append(share)
        remainders.append(remainder)

    missing = magnitude - sum(shares)
    if missing:
        order = sorted(range(len(weights)),
                       key=lambda i: (-remainders[i], -weights[i], i))
        for i in order[:missing]:
            shares[i] += 1

    return [-share for share in shares] if total < 0 else shares
