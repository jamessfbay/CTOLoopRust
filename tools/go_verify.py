"""Development-only offline audit of graded Go localization predictions."""

import hashlib
import json
import sys


CASES = 136
BASELINES = ("lexical", "hybrid")
ARMS = {*BASELINES, "structure", "rrf", "anchor"}


def unique_object(pairs):
    obj = dict(pairs)
    if len(obj) != len(pairs):
        raise ValueError("duplicate JSON key")
    return obj


def reject_constant(value):
    raise ValueError("invalid JSON number")


def fields(obj, expected):
    if not isinstance(obj, dict) or obj.keys() != expected:
        raise ValueError("invalid object fields")


def valid_path(path):
    if (not isinstance(path, str) or not path.isprintable()
            or "\\" in path or ":" in path or not path.endswith(".go")):
        return False
    parts = path.split("/")
    return parts[-1] != ".go" and not any(p in ("", ".", "..") for p in parts)


def check_hits(paths, hits, scorable):
    fields(paths, ARMS)
    fields(hits, ARMS)
    if type(scorable) is not bool:
        raise ValueError("invalid scorable flag")

    # Rank order cannot change whether the same set contains a hit.
    by_set = {}
    for arm, ranked in paths.items():
        if not isinstance(ranked, list) or len(ranked) > 5 or not all(map(valid_path, ranked)):
            raise ValueError("invalid Go paths")
        files = frozenset(ranked)
        if len(files) != len(ranked):
            raise ValueError("duplicate Go path")
        hit = hits[arm]
        if type(hit) is not int or hit not in (0, 1):
            raise ValueError("invalid hit")
        if hit and (not scorable or not files):
            raise ValueError("impossible hit")
        if by_set.setdefault(files, hit) != hit:
            raise ValueError("inconsistent hits for identical paths")


def check_gate(gate, candidate, scorable, fixed, lost):
    if not isinstance(gate, dict) or gate.get("production_authorized") is not False:
        raise ValueError("production authorization must be false")
    if gate.get("candidate", candidate) != candidate:
        raise ValueError("wrong gate candidate")
    for key, count in (("cases", CASES), ("scorable", scorable)):
        value = gate.get(key, count)
        if type(value) is not int or value != count:
            raise ValueError("wrong gate count")

    comparisons = gate.get("comparisons")
    fields(comparisons, set(BASELINES))
    eligible = scorable >= 100
    for arm, stats in comparisons.items():
        net = fixed[arm] - lost[arm]
        expected = {"fixed": fixed[arm], "lost": lost[arm], "net": net}
        if not isinstance(stats, dict) or any(
            type(stats.get(k)) is not int or stats[k] != v for k, v in expected.items()
        ):
            raise ValueError("incorrect gate comparison")
        if lost[arm] or net <= 0:
            eligible = False
    decision = gate.get("decision")
    if decision != "hold" and not (decision == "eligible_for_review" and eligible):
        raise ValueError("invalid gate decision")


def verify(report):
    fields(report, {"tasks", "predictions", "grade", "candidate", "gate"})
    tasks, predictions, grade = report["tasks"], report["predictions"], report["grade"]
    fields(grade, {"submission", "rows"})
    rows = grade["rows"]
    if any(not isinstance(items, list) or len(items) != CASES
           for items in (tasks, predictions, rows)):
        raise ValueError("expected 136 aligned cases")
    candidate = report["candidate"]
    if not isinstance(candidate, str) or candidate not in ARMS:
        raise ValueError("unknown candidate")
    canonical = json.dumps(predictions, sort_keys=True, separators=(",", ":"), ensure_ascii=True)
    if grade["submission"] != hashlib.sha256(canonical.encode("ascii")).hexdigest():
        raise ValueError("submission mismatch")

    seen = set()
    scorable = 0
    fixed = dict.fromkeys(BASELINES, 0)
    lost = dict.fromkeys(BASELINES, 0)
    for task, prediction, row in zip(tasks, predictions, rows, strict=True):
        fields(task, {"id", "repo"})
        fields(prediction, {"id", "paths"})
        fields(row, {"id", "group", "scorable", "hits"})
        case_id, repo = task["id"], task["repo"]
        if (not isinstance(case_id, str) or not case_id.strip() or case_id in seen
                or not isinstance(repo, str) or not repo.strip()
                or case_id != prediction["id"] or case_id != row["id"] or repo != row["group"]):
            raise ValueError("duplicate or misaligned case")
        seen.add(case_id)
        hits = row["hits"]
        check_hits(prediction["paths"], hits, row["scorable"])
        scorable += row["scorable"]
        for arm in BASELINES:
            fixed[arm] += hits[candidate] > hits[arm]
            lost[arm] += hits[candidate] < hits[arm]

    check_gate(report["gate"], candidate, scorable, fixed, lost)
    return {"verified": True, "production_authorized": False, "cases": CASES}


def main():
    try:
        report = json.load(sys.stdin.buffer, object_pairs_hook=unique_object,
                           parse_constant=reject_constant)
        result = verify(report)
    except (ValueError, RecursionError, OSError) as exc:
        result = {"verified": False, "production_authorized": False, "error": str(exc)}
    print(json.dumps(result, separators=(",", ":")))
    return 0 if result["verified"] else 1


if __name__ == "__main__":
    sys.exit(main())
