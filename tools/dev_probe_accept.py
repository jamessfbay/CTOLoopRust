"""Development-only consistency check for a FinQA evidence probe receipt."""

import hashlib
import json
import re
import sys


SCOPES = {"available_total", "none", "single", "pair", "dense_context", "dense"}
ACTIONS = {"adaptive", "keep", "lead", "total", "lexical", "adjacent"}
FIELDS = {"rows", "policies", "expected_cases", "indices", "submission", "receipt_submission"}


def unique_object(pairs):
    obj = dict(pairs)
    if len(obj) != len(pairs):
        raise ValueError("duplicate JSON key")
    return obj


def binary(value):
    return type(value) is int and value in (0, 1)


def accept(report):
    if not isinstance(report, dict) or report.keys() != FIELDS:
        raise ValueError("invalid report fields")
    submission = report["submission"]
    if (not isinstance(submission, str) or not re.fullmatch("[0-9a-f]{64}", submission)
            or submission != report["receipt_submission"]):
        raise ValueError("invalid submission binding")

    count, rows, indices = report["expected_cases"], report["rows"], report["indices"]
    if (type(count) is not int or count < 1
            or not isinstance(rows, list) or len(rows) != count
            or not isinstance(indices, list) or len(indices) != count
            or any(type(i) is not int or i < 0 for i in indices)
            or len(set(indices)) != count):
        raise ValueError("invalid case count or indices")

    policies = report["policies"]
    if not isinstance(policies, list) or len(policies) != 3:
        raise ValueError("expected three policies")
    for policy in policies:
        if (not isinstance(policy, dict) or policy.keys() != SCOPES
                or any(not isinstance(a, str) or a not in ACTIONS for a in policy.values())):
            raise ValueError("invalid policy")

    for pos, row in enumerate(rows):
        if not isinstance(row, dict) or row.keys() != {"scope", "arms", "hits"}:
            raise ValueError(f"invalid fields at row {pos}")
        scope, arms, hits = row["scope"], row["arms"], row["hits"]
        if not isinstance(scope, str) or scope not in SCOPES:
            raise ValueError(f"invalid scope at row {pos}")
        if (not isinstance(hits, dict) or hits.keys() != ACTIONS
                or not all(map(binary, hits.values()))):
            raise ValueError(f"invalid hits at row {pos}")
        if (not isinstance(arms, list) or len(arms) != 3 or not all(map(binary, arms))
                or arms != [hits[policy[scope]] for policy in policies]):
            raise ValueError(f"invalid arms at row {pos}")

    canonical = json.dumps(rows, sort_keys=True, ensure_ascii=True, separators=(",", ":"))
    return {"accepted": True, "cases": count,
            "score_hash": hashlib.sha256(canonical.encode("ascii")).hexdigest()}


def main():
    try:
        report = json.load(sys.stdin.buffer, object_pairs_hook=unique_object)
        result = accept(report)
    except (json.JSONDecodeError, UnicodeError, RecursionError, OSError):
        result = {"accepted": False, "error": "invalid JSON input"}
    except ValueError as exc:
        result = {"accepted": False, "error": str(exc)}
    print(json.dumps(result, separators=(",", ":")))
    return 0 if result["accepted"] else 1


if __name__ == "__main__":
    sys.exit(main())
