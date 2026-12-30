"""Independent checks for fractional allocations with baseline group quotas."""

from collections import defaultdict
from math import fsum


_TOL = 1e-8


def _probability(value):
    return type(value) in (int, float) and 0 <= value <= 1


def _baseline_weights(scores, slots):
    if slots == 0:
        return [0] * len(scores)
    cutoff = sorted(scores, reverse=True)[slots - 1]
    remaining = slots - sum(score > cutoff for score in scores)
    share = remaining / scores.count(cutoff)
    return [share if score == cutoff else int(score > cutoff) for score in scores]


def verify(baseline, candidate, groups, slots, floor, weights):
    """Return True for a feasible, optimal allocation, otherwise raise ValueError.

    Scores tie exactly. Allocation and exchange checks use absolute tolerance
    1e-8. The baseline sort dominates the O(n log n) running time.
    """
    columns = (baseline, candidate, groups, weights)
    if not all(isinstance(column, list) for column in columns):
        raise ValueError("scores, groups and weights must be lists")
    n = len(baseline)
    if not n or any(len(column) != n for column in columns):
        raise ValueError("lists must be nonempty and aligned")
    if type(slots) is not int or not 0 <= slots <= n:
        raise ValueError("slots must be an integer between zero and the item count")
    if not _probability(floor):
        raise ValueError("floor must be a finite probability")
    if any(not _probability(s) for scores in (baseline, candidate) for s in scores):
        raise ValueError("scores must be finite probabilities")
    if any(type(w) not in (int, float) or not -_TOL <= w <= 1 + _TOL for w in weights):
        raise ValueError("weights must be finite and between zero and one")
    if abs(fsum(weights) - slots) > _TOL:
        raise ValueError("weights must sum to slots")

    members = defaultdict(list)
    for i, group in enumerate(groups):
        if not isinstance(group, str) or not group:
            raise ValueError("groups must be nonempty strings")
        members[group].append(i)

    baseline_weights = _baseline_weights(baseline, slots)
    best_open = max((s for s, w in zip(candidate, weights) if w < 1 - _TOL),
                    default=-1)
    for indices in members.values():
        minimum = floor * fsum(baseline_weights[i] for i in indices)
        surplus = fsum(weights[i] for i in indices) - minimum
        if surplus < -_TOL:
            raise ValueError("group allocation below its baseline quota")

        # At quota only a local exchange is possible. With surplus, the
        # destination can be any nonfull item, including one in this group.
        best = best_open if surplus > _TOL else -1
        worst = 2
        ties = {}
        for i in indices:
            score, weight = candidate[i], weights[i]
            if weight > _TOL:
                worst = min(worst, score)
            if weight < 1 - _TOL:
                best = max(best, score)
            low, high = ties.get(score, (weight, weight))
            ties[score] = min(low, weight), max(high, weight)
        if any(high - low > _TOL for low, high in ties.values()):
            raise ValueError("unequal weights for tied scores within a group")
        if best > worst + _TOL:
            raise ValueError("a feasible exchange improves the candidate score")
    return True
