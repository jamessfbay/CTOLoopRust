"""Chronological local learning-rule search on the public development panel."""
import hashlib
import json
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
from time import monotonic_ns

HERE = Path(__file__).resolve()
api = runpy.run_path(str(HERE.with_name("recursive_trial.py")))
root, encode, digest, check = [api[k] for k in ("ROOT","encode","digest","check")]
worker = root/"LLM-KEE/target/release/kee-residual"
reviewer = root/"NOX/tools/operations/residual_review.py"
baseline = [[0,1,2] for _ in range(6)]
years = api["YEARS"]


def plan():
    files = [HERE, reviewer, worker, root/"LLM-KEE/src/bin/kee-residual.rs"]
    return dict(version="residual-editor-dev-1", years=list(years), baseline=baseline,
                budget=dict(steps=6, fields=11, variants=6, diagnosis=2, selection=2),
                archive=api["base"].SHA, source=api["plan"]()["versions"],
                versions={str(f.relative_to(root)):hashlib.sha256(f.read_bytes()).hexdigest() for f in files})


def submit(req, journal, timing):
    journal.append(["request",digest(req)])
    start = monotonic_ns()
    out = json.loads(subprocess.check_output([worker],input=encode(req),env={},timeout=180))
    timing.append([req["kind"],monotonic_ns()-start])
    journal.append(["result",digest(out)])
    return out


def fit(train, batch, programs, journal, timing):
    req = api["inputs"](train,batch,[])
    return submit(dict(kind="Fit",train=req["train"],queries=req["queries"],programs=programs),journal,timing)


def grade(batch, predictions):
    return api["review"].grade([x[0] for x in batch],[x[3] for x in batch],predictions)


def campaign(train, evaluation, journal, timing):
    parent = baseline
    rounds = []
    for year in years:
        end = 2*year
        errors = []
        for period in range(end-4,end-2):
            batch = train[period]
            result, = fit(api["past"](train,period),batch,[parent],journal,timing)
            losses = [sum((p-100000*x[3])**2 for x,p in zip(batch,s,strict=True)) for s in result["stages"]]
            errors.append([b-a for a,b in zip(losses[:-1],losses[1:],strict=True)])
        variants = submit(dict(kind="Expand",parent=parent,failures=errors),journal,timing)
        programs = [parent,*variants]
        check(len(set(map(digest,programs)))==len(programs)==7)
        journal.append(["registered",year,digest(programs)])
        practice = []
        for period in range(end-2,end):
            batch = train[period]
            rows = fit(api["past"](train,period),batch,programs,journal,timing)
            practice.append([grade(batch,x["stages"][-1]) for x in rows])
        gains = [[sum(panel[j]["hits_micro"]-panel[0]["hits_micro"] for panel in practice),
                  sum(panel[0]["error"]-panel[j]["error"] for panel in practice)] for j in range(7)]
        eligible = [j for j,(h,e) in enumerate(gains) if min(h,e)>0]
        selected = max(eligible,key=lambda j:gains[j],default=0)
        journal.append(["locked",year,selected,digest(practice)])
        # No annual labels or ratings enter the mutation or selection worker.
        tasks = api["past"](train,end)
        results = fit(tasks,evaluation[year],[*programs,baseline],journal,timing)
        record = dict(year=year,train_count=len(tasks),programs=programs,selected=selected,failures=errors,
                      practice=gains,paths=[r["trace"] for r in results],
                      fingerprints=[digest(r["stages"][-1]) for r in results])
        rounds.append(record)
        journal.append(["closed",year,digest(record)])
        parent = programs[selected]
        print(year,"practice",gains,"picked",selected,"outputs",len(set(record["fingerprints"][:7])),flush=True)
    return rounds


def main():
    folder = Path(tempfile.mkdtemp(prefix="residual.",dir=HERE.parents[1]/"target"))
    print(folder,flush=True)
    cfg = plan()
    journal, timing = [["plan",digest(cfg)]], []
    train,evaluation = api["collect"](api["panel"].load(api["base"],years))
    rounds = campaign(train,evaluation,journal,timing)
    check(plan()==cfg)
    journal.append(["freeze",digest(rounds)])
    report = dict(plan=cfg,journal=journal,rounds=rounds,accepted_generations=0,
                  production_authorized=False,l5_verified=False)
    for name,data in (("times",timing),("frozen",report)):
        with (folder/(name+".json")).open("xb") as f:
            f.write(encode(data)+b"\n")


if __name__=="__main__":
    main()
