"""Development-only consistency check for FinQA and SWE retrieval scores."""

import hashlib
import json
import re
import sys


ARMS = ("baseline", "lexical", "structure", "hybrid", "coverage")
FIELDS = {"rows", "expected", "submission", "receipt_submission", "held_out_groups"}


def unique_object(pairs):
    obj = dict(pairs)
    if len(obj) != len(pairs):
        raise ValueError("duplicate JSON key")
    return obj


def nonempty_string(value):
    return isinstance(value, str) and len(value) > 0


def accept(report):
    if not isinstance(report, dict) or report.keys() != FIELDS:
        raise ValueError("invalid report fields")
    submission = report["submission"]
    if (not isinstance(submission, str) or not re.fullmatch("[0-9a-f]{64}", submission)
            or submission != report["receipt_submission"]):
        raise ValueError("invalid submission binding")

    rows, expected = report["rows"], report["expected"]
    if (not isinstance(rows, list) or not rows or not isinstance(expected, list)
            or len(rows) != len(expected)):
        raise ValueError("invalid case count")
    held_out = report["held_out_groups"]
    if not isinstance(held_out, list) or not all(map(nonempty_string, held_out)):
        raise ValueError("invalid held-out groups")
    excluded = set(held_out)
    seen = set()

    for pos, (row, case) in enumerate(zip(rows, expected, strict=True)):
        if not isinstance(row, dict) or row.keys() != {"id", "group", "hits"}:
            raise ValueError(f"invalid fields at row {pos}")
        case_id, group = row["id"], row["group"]
        if not nonempty_string(case_id) or not nonempty_string(group):
            raise ValueError(f"invalid id or group at row {pos}")
        if case != {"id": case_id, "group": group}:
            raise ValueError(f"unexpected case at row {pos}")
        if case_id in seen:
            raise ValueError(f"duplicate id at row {pos}")
        seen.add(case_id)
        if group in excluded:
            raise ValueError(f"held-out group at row {pos}")

        hits = row["hits"]
        if (not isinstance(hits, dict) or hits.keys() != set(ARMS)
                or any(type(hit) is not int or hit not in (0, 1) for hit in hits.values())):
            raise ValueError(f"invalid hits at row {pos}")

    canonical = json.dumps(rows, sort_keys=True, separators=(",", ":"), ensure_ascii=True)
    return {"accepted": True, "score_hash": hashlib.sha256(canonical.encode("ascii")).hexdigest(),
            "cases": len(rows)}


def main():
    try:
        result = accept(json.load(sys.stdin.buffer, object_pairs_hook=unique_object))
    except (json.JSONDecodeError, UnicodeError, RecursionError, OSError):
        result = {"accepted": False, "error": "invalid JSON input"}
    except ValueError as exc:
        result = {"accepted": False, "error": str(exc)}
    print(json.dumps(result, separators=(",", ":")))
    return 0 if result["accepted"] else 1


if __name__ == "__main__":
    sys.exit(main())
