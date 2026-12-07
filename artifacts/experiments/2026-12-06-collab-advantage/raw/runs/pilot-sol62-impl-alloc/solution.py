def allocate(total, weights):
    """Split total proportionally using exact largest remainders."""
    weight_sum = sum(weights)
    if weight_sum <= 0 or any(weight < 0 for weight in weights):
        raise ValueError("weights must be nonnegative and include a positive weight")

    magnitude = abs(total)
    shares = []
    remainders = []
    for weight in weights:
        share, remainder = divmod(magnitude * weight, weight_sum)
        shares.append(share)
        remainders.append(remainder)

    remaining = magnitude - sum(shares)
    if remaining:
        ranked = sorted(
            range(len(weights)), key=lambda i: (-remainders[i], -weights[i], i)
        )
        for i in ranked[:remaining]:
            shares[i] += 1

    return [-share for share in shares] if total < 0 else shares
