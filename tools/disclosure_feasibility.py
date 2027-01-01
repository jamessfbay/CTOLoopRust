"""After scoring only. Reconstruct frozen controls and certify unavoidable regressions."""
import argparse
import hashlib
from itertools import groupby
from pathlib import Path
import importlib.util
import json

ROOT = Path(__file__).resolve().parents[2]


def module(path):
    spec = importlib.util.spec_from_file_location(path.stem, path)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


bound = module(ROOT/"PERFITRSI/tools/queue_feasibility.py").capacity_bound
review = module(ROOT/"NOX/tools/operations/adaptive_accept.py")
v1, data, base = review.v1, review.data, review.base


def diagnose(adaptive):
    name = "formd-adaptive-v2" if adaptive else "formd-review-v1"
    fixture = json.loads((ROOT/f"CTOLoopRust/tests/fixtures/{name}.json").read_bytes())
    plan = review.plan(False) if adaptive else v1.plan(base)
    v1.require(v1.pin(plan)==fixture["lock"] and fixture["three_round_gate"] is False, "unexpected study")
    rows = data.load(base,data.YEARS) if adaptive else base.load()[0]
    results = []
    previous = fixture["lock"]
    for year, record in zip(plan["years"],fixture["rounds"],strict=True):
        v1.require(record["parent"] == ([0] if adaptive else 7) and record["year"]==year
                   and record["previous"]==previous and record["verdict"]=="hold", "unexpected lineage")
        previous = v1.pin({k:v for k,v in record.items() if k!="receipt"})
        v1.require(previous==record["receipt"],"invalid receipt")
        train, queries = data.split(base,rows,year) if adaptive else base.split(rows,year)
        if adaptive:
            v1.require(v1.pin([q[1] for q in queries])==record["cases_sha256"],"changed cases")
        budget = len(train)*20//21
        full, small = v1.audit_rates(train), v1.audit_rates(train[-budget:])
        hits, aggregate = [0,0,0], []
        for _, group in groupby(queries,key=lambda q:q[0]):
            block = list(group)
            labels = [q[-1] for q in block]
            slots = len(block)//10
            controls = []
            for arm,(rate,rule) in enumerate(((full,0),(full,7),(small,7))):
                order = sorted(range(len(block)),key=lambda i:(-rate(block[i][2],rule),block[i][1]))
                controls.append(set(order[:slots]))
                hits[arm] += sum(labels[i] for i in controls[-1])
            aggregate.append(bound(labels,controls,slots))
        for arm, total in zip(("prior","parent","matched"),hits,strict=True):
            v1.require(record["metrics"][arm]["hits"]==total
                       and record["metrics"][arm]["slots"]==sum(b["slots"] for b in aggregate),"drift")
        results.append(dict(year=year,weeks=len(aggregate),
                            impossible_weeks=sum(b["minimum_regressed_cases"]>0 for b in aggregate),
                            minimum_regressed_cases=sum(b["minimum_regressed_cases"] for b in aggregate)))
    return dict(study=name,lock=fixture["lock"],results=results,production_authorized=False)


def preflight():
    # Assess this design on already-consumed receipts only. Never pass fresh
    # targets to a preflight. A clear diagnostic is not authorization.
    path = ROOT/"CTOLoopRust/tests/fixtures/formd-capacity-v2.json"
    raw = path.read_bytes()
    v1.require(hashlib.sha256(raw).hexdigest()=="a313ee9c478f23165a832be5cb59f56d038a8c2439c5f44d4247248b17489e65",
               "unrecognized historical capacity report")
    history = json.loads(raw)
    v1.require(len(history)==2,"incomplete history")
    for adaptive, audit in zip((False, True),history,strict=True):
        plan = review.plan(False) if adaptive else v1.plan(base)
        v1.require(audit["lock"]==v1.pin(plan) and audit["production_authorized"] is False
                   and [row["year"] for row in audit["results"]]==list(plan["years"]), "wrong evidence")
        for row in audit["results"]:
            v1.require(row["weeks"]==base.WEEKS and type(row["impossible_weeks"]) is int
                       and 0<=row["impossible_weeks"]<=base.WEEKS
                       and row["minimum_regressed_cases"]>=row["impossible_weeks"],"invalid bound")
    windows = [w for a in history for w in a["results"]]
    failures = sum(w["impossible_weeks"] for w in windows)
    return dict(historical_weeks=sum(w["weeks"] for w in windows),impossible_weeks=failures,
                decision="design_hold" if failures else "needs_independent_review",
                future_outcomes_read=False,production_authorized=False)


if __name__=="__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--preflight",action="store_true")
    args = parser.parse_args()
    if args.preflight:
        status = preflight()
        print(json.dumps(status,sort_keys=True))
        raise SystemExit(2 if status["decision"]=="design_hold" else 0)
    print(json.dumps([diagnose(False),diagnose(True)],sort_keys=True,indent=2))
