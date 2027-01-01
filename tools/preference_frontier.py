"""Post-freeze diagnostic only. Never select or export a replacement policy."""
from pathlib import Path
import json
import runpy
import sys

audit = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tests/check_preference.py"))
api = audit["api"]
ref = api["a"]["ref"]
check = api["check"]


def compare(batch, prediction, parent):
    score = ref["review"].grade([r[0] for r in batch], [r[3] for r in batch], prediction)
    return ref["review"].contrast(parent, score)


def frontier(coverage, scores, train, evaluation):
    year = coverage["year"]
    batch = evaluation[year]
    mask = ref["funds"](batch)
    triples = sorted({tuple(actions) for rows in coverage["choices"].values() for actions in rows})
    ids = sorted({k for triple in triples for k in triple})
    request = ref["inputs"](ref["past"](train, year*2), batch, ids)
    result = ref["invoke"](request,lambda *_:None,[])
    predictions = dict(zip(ids,result["scores"],strict=True))
    parents = {v["route"]:v["scores"]["old_old"] for v in scores if v["year"]==year}
    outcomes = []
    for full,fund,other in triples:
        joint = ref["route"](mask,predictions[fund],predictions[other])
        global_delta = compare(batch,predictions[full],parents["all"])
        split_delta = compare(batch,joint,parents["split"])
        outcomes.append(dict(actions=[full,fund,other],global_delta=global_delta,split_delta=split_delta))
    baseline = coverage["choices"]["old"][0]
    for row in outcomes:
        if row["actions"] == baseline:
            for name in ("global_delta","split_delta"):
                check(row[name]["hit_delta_micro"]==row[name]["error_drop"]==0)
    return dict(year=year, outcomes=outcomes)


if __name__=="__main__":
    prior, folder = map(Path,sys.argv[1:])
    _, scores, _, _, coverage = audit["inspect"](prior,folder)
    train, evaluation = ref["collect"](ref["panel"].load(ref["base"],ref["YEARS"]))
    rows = [frontier(c,scores,train,evaluation) for c in coverage]
    for v in rows:
        print(v["year"],[(item["actions"],item["global_delta"]["both"],item["split_delta"]["both"])
                         for item in v["outcomes"]])
    lineage = json.loads((folder/"coverage.json").read_bytes())["lineage"]
    api["save"](folder/"frontier.json",dict(lineage=lineage,rounds=rows,development_only=True,
                                             accepted_generations=0,production_authorized=False))
