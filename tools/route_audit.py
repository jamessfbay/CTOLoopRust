"""Independently verify binary ranking metrics using only the standard library."""

from itertools import groupby
from math import fsum, isfinite


_FIELDS = {"n", "positives", "slots", "hits", "precision", "recall", "ap", "brier"}
_TOLERANCE = 1e-10


def _number(value):
    return type(value) in (int, float) and (
        type(value) is int or isfinite(value)
    )


def verify(scores, labels, divisor, reported):
    """Return True for matching metrics; raise ValueError for invalid data.

    Cutoff ties contribute their expected hits under uniform selection. AP is
    the sum of precision times recall increase at each distinct score threshold.
    Precision is zero when floor(n / divisor) is zero. All reported numbers
    use absolute tolerance 1e-10 (no relative tolerance). Inputs are not mutated.
    """
    if not isinstance(scores, list) or not isinstance(labels, list):
        raise ValueError("scores and labels must be lists")
    if len(scores) != len(labels) or not scores:
        raise ValueError("scores and labels must be nonempty and aligned")
    if any(not _number(score) or not 0 <= score <= 1 for score in scores):
        raise ValueError("scores must be finite probabilities without booleans")
    if any(type(label) is not int or label not in (0, 1) for label in labels):
        raise ValueError("labels must be binary integers without booleans")
    n = len(scores)
    positives = sum(labels)
    if not 0 < positives < n:
        raise ValueError("labels must contain both classes")
    if type(divisor) is not int or divisor < 2:
        raise ValueError("divisor must be an integer at least two")
    if not isinstance(reported, dict) or reported.keys() != _FIELDS:
        raise ValueError("reported must contain exactly the metric keys")
    if any(not _number(value) for value in reported.values()):
        raise ValueError("reported metrics must be finite numbers without booleans")

    slots = n // divisor
    seen = found = 0
    hit_terms, ap_terms = [], []
    ranked = sorted(zip(scores, labels), key=lambda pair: pair[0], reverse=True)
    for _, group in groupby(ranked, key=lambda pair: pair[0]):
        group_labels = [label for _, label in group]
        size, count = len(group_labels), sum(group_labels)
        taken = min(size, max(0, slots - seen))
        hit_terms.append(count * (taken / size))
        seen += size
        found += count
        ap_terms.append((count / positives) * (found / seen))
    hits = fsum(hit_terms)
    expected = {
        "n": n,
        "positives": positives,
        "slots": slots,
        "hits": hits,
        "precision": hits / slots if slots else 0.0,
        "recall": hits / positives,
        "ap": fsum(ap_terms),
        "brier": fsum((score - label) ** 2
                      for score, label in zip(scores, labels)) / n,
    }
    for key, value in expected.items():
        try:
            matches = abs(reported[key] - value) <= _TOLERANCE
        except OverflowError:
            matches = False
        if not matches:
            raise ValueError(f"reported {key} does not match recomputed value")
    return True
