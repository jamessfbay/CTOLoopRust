"""Conditional G2 experiment and post-hoc G3 extension on development data."""
import argparse
from contextlib import closing
from hashlib import sha256
import json
from pathlib import Path
import runpy
import tempfile

import duckdb
import numpy as np

here = Path(__file__).resolve()
folds = runpy.run_path(str(here.with_name("atoms_folds.py")))
robust = runpy.run_path(str(here.with_name("atoms_robust.py")))
a, check = robust["a"], robust["check"]


def extend(db, fit, rules, anchor, parent, g2, log, timing):
    # Only the minority component changes. Charge both parent components in
    # full and refit them to check the lineage against the previous search.
    options = [parent] + [parent ^ (1 << j) for j in range(12)]
    costs = {k: 24*66*len(np.unique(a["pack"](fit, k))) for k in options}
    check(anchor in costs)
    ids = robust["schedule"](parent, {k:v for k,v in costs.items() if k != anchor},
                             robust["CAP"] - costs[anchor])
    log("extension", [anchor, parent, 1, costs, ids])
    models = {k: a["train"](fit, "conversion", k, log, timing) for k in [anchor]+ids}
    check(all(m["scans"] == costs[k] for k, m in models.items()))
    scores = {k: [] for k in ids}
    for i in range(3):
        block, _ = a["partition"](db, "search"+str(i), rules)
        base = a["predict"](block, anchor, models[anchor])
        for k in ids:
            s = robust["blend"](base, a["predict"](block, k, models[k]), 1)
            log("extension_locked", [i, k, sha256(s.tobytes()).hexdigest()])
            scores[k].append(a["grade"](s, block["conversion"]))
        check(scores[parent][i] == g2[parent][i])
    winner = robust["choose"](parent, scores)
    log("freeze", [anchor, parent, winner, a["pin"](scores)])
    panels = []
    for i, (old, new) in enumerate(((anchor, parent), (parent, winner)), 4):
        block, g = robust["pair"]["evaluate"](db, i, rules)
        base = a["predict"](block, anchor, models[anchor])
        rows, deletions = {}, {}
        for k in sorted({old, new}):
            s = base if k == anchor else robust["blend"](base, a["predict"](block, k, models[k]), 1)
            log("development_locked", [i, k, sha256(s.tobytes()).hexdigest()])
            rows[k] = a["grade"](s, block["conversion"])
            deletions[k] = robust["pair"]["delete_groups"](s, block["conversion"], g)
        delta = robust["pair"]["contrast"](rows[old], rows[new], deletions[old], deletions[new])
        panels.append(dict(bucket=i, scores=rows, contrast=delta))
    return dict(ids=ids, costs=costs, scans=sum(costs[k] for k in models),
                champion=winner, parent=parent, scores=scores, panels=panels,
                omissions=folds["omit_one"](parent, scores))


def study(db, r, log, timing):
    trial = r["rounds"][1]
    parent, ids = trial["parent"], trial["ids"]
    check(parent == 2048 and len(ids) == 11 and ids[0] == parent)
    log("plan", [a["pin"](r), parent, ids, [1, 2, 3],
                 [sha256(p.read_bytes()).hexdigest() for p in
                  (here, here.with_name("atoms_folds.py"), robust["here"], a["worker"])]])
    a["data"]["attach"](db)
    fit, rules = a["partition"](db, "0")
    models = {k: a["train"](fit, "conversion", k, log, timing) for k in ids}
    check(sum(m["scans"] for m in models.values()) == trial["charged"])
    scores = {w: {k: [] for k in ids} for w in (1, 2, 3)}
    for i in range(3):
        block, _ = a["partition"](db, "search"+str(i), rules)
        base = a["predict"](block, parent, models[parent])
        for k in ids:
            pred = base if k == parent else a["predict"](block, k, models[k])
            row = dict(**a["grade"](pred, block["conversion"]), scans=models[k]["scans"])
            check(row == r["search"][str(k)][i])
            for w in scores:
                blend = robust["blend"](base, pred, w)
                log("locked", [i, k, w, sha256(blend.tobytes()).hexdigest()])
                scores[w][k].append(a["grade"](blend, block["conversion"]))
        print("Verified search fold", i, flush=True)
    results = {w: folds["omit_one"](parent, table) for w, table in scores.items()}
    result = dict(parent=parent, scores=scores, decisions=results,
                  scans=trial["charged"], purpose="conditional development only",
                  accepted_generations=0, production_authorized=False)
    check(a["pin"](json.loads(a["encode"](result))) ==
          "c0cfab802639ebbd813609af2f0975deeb303e34574248d4e167a4819283d522")
    partner = robust["choose"](parent, scores[1])
    check(partner == 2052 and all(x["winner"] == partner for x in results[1]))
    result["extension"] = extend(db, fit, rules, parent, partner, scores[1], log, timing)
    print("G3", result["extension"]["champion"], result["extension"]["omissions"],
          result["extension"]["panels"], flush=True)
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("single", "paired", "robust"):
        parser.add_argument(key, type=Path)
    args = parser.parse_args()
    audit = folds["audit"]
    first = audit["verify"](args.single)
    audit["paired"](args.paired, first)
    audit["budgeted"](args.robust, first)
    r = json.loads((args.robust / "report.json").read_bytes())
    check(a["pin"](r) == "a6655f08fb825fcf803af9ef687b60458cc1fd232ef8277e3c82be2efd2d066c")
    folder = Path(tempfile.mkdtemp(prefix="g2-mix.", dir=here.parents[1]/"target"))
    print(folder, flush=True)
    tempfile.tempdir = str(folder)
    timing = []
    with (folder/"events.jsonl").open("xb") as stream:
        def log(k, v):
            stream.write(a["encode"]([k, v])+b"\n")
            stream.flush()
        with tempfile.TemporaryDirectory(dir=folder) as d:
            with closing(duckdb.connect(config={"temp_directory": d, "memory_limit": "2GB", "threads": 4})) as db:
                result = study(db, r, log, timing)
        report = json.loads(a["encode"](result))
        log("report", a["pin"](report))
        print(a["pin"](report), report["decisions"])
        for name, item in (("report", report), ("timing", timing)):
            with (folder/(name+".json")).open("xb") as dst:
                dst.write(a["encode"](item)+b"\n")
