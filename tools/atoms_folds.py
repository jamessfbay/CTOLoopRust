"""Conditional one-step replay on logged search folds. No new acceptance data."""
import argparse
import json
from pathlib import Path
import runpy

ROOT = Path(__file__).resolve().parents[1]
audit = runpy.run_path(str(ROOT / "tests/check_atoms.py"))
choose = runpy.run_path(str(ROOT / "tools/atoms_robust.py"))["choose"]
check = audit["check"]


def omit_one(parent, scores):
    check(parent in scores and all(len(rows) == 3 for rows in scores.values()))
    result = []
    for held in range(3):
        selection = {k: [row for i, row in enumerate(rows) if i != held]
                     for k, rows in scores.items()}
        k = choose(parent, selection)
        base, candidate = scores[parent][held], scores[k][held]
        check(base["n"] == candidate["n"] and base["n"] > 0)
        hits = candidate["hits_micro"] - base["hits_micro"]
        error = base["error"] - candidate["error"]
        result.append(dict(omitted=held, winner=k, hit_delta=hits/1e6,
                           brier_drop_micro=error/base["n"]/1e6,
                           improved=hits > 0 and error > 0))
    return result


def replay(rounds, search, mix):
    table = {}
    for i, trial in enumerate(rounds, 1):
        parent = trial["parent"]
        scores = {k: search[str(k)] for k in trial["ids"]}
        check(choose(parent, scores) == trial["child"])
        table[f"G{i}"] = omit_one(parent, scores)
    last = rounds[-1]
    parent = last["parent"]
    check(parent == last["child"])
    pool = {int(k): rows for k, rows in mix["scores"].items()}
    check(pool[0] == search[str(parent)] and choose(0, pool) == mix["winner"])
    # Candidate k uses key 4*k+w for a weight of w quarters. Zero denotes
    # the unchanged parent. Preserve the original schedule for tie-breaking.
    for w in (1, 2, 3):
        subset = {k: pool[0 if k == parent else 4*k+w] for k in last["ids"]}
        table[f"G3-{w*25}%"] = omit_one(parent, subset)
    ordered = {0: pool[0]}
    for k in last["ids"]:
        if k != parent:
            for w in (1, 2, 3):
                ordered[4*k+w] = pool[4*k+w]
    check(ordered == pool)
    table["G3-grid"] = omit_one(0, ordered)
    # Never splice a suffix from another parent onto a divergent history.
    prefix_lengths = []
    for held in range(3):
        length = 0
        for i, trial in enumerate(rounds, 1):
            row = table[f"G{i}"][held]
            if not row["improved"] or row["winner"] != trial["child"]:
                break
            length += 1
        prefix_lengths.append(length)
    return table, prefix_lengths


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("single", "paired", "robust"):
        parser.add_argument(key, type=Path)
    args = parser.parse_args()
    first = audit["verify"](args.single)
    audit["paired"](args.paired, first)
    audit["budgeted"](args.robust, first)
    r = json.loads((args.robust / "report.json").read_bytes())
    check(audit["pin"](r) == "a6655f08fb825fcf803af9ef687b60458cc1fd232ef8277e3c82be2efd2d066c")
    table, prefix = replay(r["rounds"], r["search"], r["mix"])
    print("Search folds only. Per omission: winner, hits gained, Brier drop x 1e6.")
    for name, rows in table.items():
        print(name, sum(x["improved"] for x in rows), "/ 3",
              [(x["winner"], round(x["hit_delta"], 4),
                round(x["brier_drop_micro"], 4)) for x in rows])
    print("Supported improving prefixes before divergence or hold:", prefix)


if __name__ == "__main__":
    main()
