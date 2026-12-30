"""Offline consistency audit of supplied Go source predictions and grades.

This checks evidence consistency, not relevance against an external truth set.
Paths are data only: no files are opened and no submitted code is executed.
"""

import hashlib
import json
import sys


ARMS = {"lexical", "hybrid", "anchor", "semantic", "graph", "routed"}
CASES = 136


def require(condition, message):
    if not condition:
        raise ValueError(message)


def fields(value, expected):
    require(isinstance(value, dict) and value.keys() == expected,
            "invalid object fields")


def label(value):
    return isinstance(value, str) and bool(value.strip()) and value.isprintable()


def go_path(value):
    return (label(value) and value.endswith(".go") and "\\" not in value
            and ":" not in value and value.split("/")[-1] != ".go"
            and all(part not in ("", ".", "..") for part in value.split("/")))


def unique_object(pairs):
    result = dict(pairs)
    require(len(result) == len(pairs), "duplicate JSON key")
    return result


def reject_constant(value):
    raise ValueError("invalid JSON number")


def verify(report):
    fields(report, {"predictions", "grade", "routes", "indexed", "gate"})
    grade = report["grade"]
    fields(grade, {"submission", "rows", "ranks"})
    predictions, rows, ranks, routes = (
        report["predictions"], grade["rows"], grade["ranks"], report["routes"])
    require(all(isinstance(items, list) and len(items) == CASES
                for items in (predictions, rows, ranks, routes)),
            "expected 136 aligned cases")
    canonical = json.dumps(predictions, sort_keys=True, separators=(",", ":"),
                           ensure_ascii=True).encode("ascii")
    require(grade["submission"] == hashlib.sha256(canonical).hexdigest(),
            "submission mismatch")
    indexed = report["indexed"]
    require(isinstance(indexed, list) and all(label(item) for item in indexed),
            "invalid indexed IDs")
    require(len(set(indexed)) == len(indexed), "duplicate indexed ID")
    indexed = set(indexed)
    seen = set()
    fixed = lost = scorable = 0
    for prediction, row, rank, route in zip(predictions, rows, ranks, routes):
        fields(prediction, {"id", "paths"})
        fields(row, {"id", "group", "scorable", "hits"})
        fields(route, {"id", "arm", "reason"})
        case_id = prediction["id"]
        require(label(case_id) and case_id not in seen, "invalid or duplicate ID")
        require(row["id"] == case_id == route["id"], "misaligned IDs")
        seen.add(case_id)
        require(label(row["group"]), "invalid repository group")
        require(type(row["scorable"]) is bool, "invalid scorable flag")
        paths, hits = prediction["paths"], row["hits"]
        for mapping in (paths, hits, rank):
            fields(mapping, ARMS)
        positive, negative = set(), set()
        for arm in ARMS:
            files, hit, position = paths[arm], hits[arm], rank[arm]
            require(isinstance(files, list) and len(files) <= 5
                    and all(go_path(path) for path in files), "invalid Go paths")
            require(len(set(files)) == len(files), "duplicate Go path")
            require(type(hit) is int and hit in (0, 1), "invalid hit")
            require(type(position) is int and 0 <= position <= len(files),
                    "invalid rank")
            require(hit == int(position > 0), "rank/hit mismatch")
            require(row["scorable"] or hit == 0, "unscorable hit")
            if position:
                positive.add(files[position - 1])
                negative.update(files[:position - 1])
            else:
                negative.update(files)
        require(not positive.intersection(negative), "inconsistent path grades")
        selected = route["arm"]
        require(isinstance(selected, str) and selected in {"hybrid", "semantic", "graph"}
                and label(route["reason"]), "invalid route")
        require(case_id in indexed or selected == "hybrid", "missing hybrid fallback")
        require(paths["routed"] == paths[selected]
                and hits["routed"] == hits[selected]
                and rank["routed"] == rank[selected], "routed prediction mismatch")
        fixed += hits["routed"] > hits["hybrid"]
        lost += hits["routed"] < hits["hybrid"]
        scorable += row["scorable"]
    require(indexed <= seen, "unknown indexed ID")
    gate = report["gate"]
    require(isinstance(gate, dict) and gate.get("decision") == "hold"
            and gate.get("production_authorized") is False, "gate must hold production")
    full = gate.get("full")
    require(isinstance(full, dict), "missing full gate statistics")
    for key, expected in {"fixed": fixed, "lost": lost, "net": fixed - lost}.items():
        require(type(full.get(key)) is int and full[key] == expected,
                "incorrect gate math")
    for stats in (gate, full):
        for key, expected in {"cases": CASES, "scorable": scorable}.items():
            if key in stats:
                require(type(stats[key]) is int and stats[key] == expected,
                        "incorrect gate count")
    return {"verified": True, "cases": CASES, "production_authorized": False}


def main():
    try:
        report = json.load(sys.stdin.buffer, object_pairs_hook=unique_object,
                           parse_constant=reject_constant)
        result = verify(report)
    except (ValueError, UnicodeError, RecursionError, OSError) as exc:
        result = {"verified": False, "production_authorized": False, "error": str(exc)}
    print(json.dumps(result, separators=(",", ":")))
    return 0 if result["verified"] else 1


if __name__ == "__main__":
    sys.exit(main())
