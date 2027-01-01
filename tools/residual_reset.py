"""Equal proposal counts with identical data but no inherited changes."""
from pathlib import Path
import json
import runpy
import sys

trial = runpy.run_path(str(Path(__file__).with_name("residual_trial.py")))
review = runpy.run_path(str(trial["reviewer"]))
api,check,digest,encode = [trial[k] for k in ("api","check","digest","encode")]


def compare(folder):
    source = json.loads((folder/"frozen.json").read_bytes())
    original = json.loads((folder/"review.json").read_bytes())
    check(digest(source)==original["frozen"] and source["plan"]==trial["plan"]())
    train,batches = api["collect"](api["panel"].load(api["base"],api["YEARS"]))
    cfg,journal,timing = trial["plan"](),[],[]

    def fit(train,batch,programs):
        result = trial["fit"](train,batch,programs,journal,timing)
        frame = api["inputs"](train,batch,[])
        check(result==review["fit"](dict(train=frame["train"],queries=frame["queries"],programs=programs)))
        return result

    baseline = cfg["baseline"]
    frozen = []
    for year in cfg["years"]:
        end = 2*year
        failures = []
        for period in range(end-4,end-2):
            batch = train[period]
            row, = fit(api["past"](train,period),batch,[baseline])
            sse = [trial["grade"](batch,p)["error"] for p in row["stages"]]
            failures.append([b-a for a,b in zip(sse[:-1],sse[1:],strict=True)])
        children = trial["submit"](dict(kind="Expand",parent=baseline,failures=failures),journal,timing)
        check(children==review["expand"](baseline,failures))
        programs = [baseline,*children]
        journal.append(["registered",year,digest(programs)])
        practice = []
        for period in range(end-2,end):
            batch = train[period]
            rows = fit(api["past"](train,period),batch,programs)
            practice.append([trial["grade"](batch,row["stages"][-1]) for row in rows])
        gains = [[sum(v[j]["hits_micro"]-v[0]["hits_micro"] for v in practice),
                  sum(v[0]["error"]-v[j]["error"] for v in practice)] for j in range(7)]
        idx = max((j for j,g in enumerate(gains) if min(g)>0),key=gains.__getitem__,default=0)
        journal.append(["locked",year,idx,digest(practice)])
        rows = fit(api["past"](train,end),batches[year],[*programs,baseline])
        frozen.append((year,programs,idx,rows[idx]["stages"][-1]))
    journal.append(["freeze",digest(frozen)])
    results = []
    for (year,programs,idx,pred),r,s in zip(frozen,source["rounds"],original["results"],strict=True):
        check(year==r["year"]==s["year"])
        if year==cfg["years"][0]:
            check(programs==r["programs"] and idx==r["selected"] and digest(pred)==r["fingerprints"][idx])
        grade = trial["grade"](batches[year],pred)
        diff = api["review"].contrast(grade,s["scores"][r["selected"]])
        results.append(dict(year=year,programs=programs,selected=idx,grade=grade,inherited_minus_reset=diff))
        print(year,"inherited vs reset",diff,flush=True)
    check(cfg==trial["plan"]())
    return dict(frozen=digest(source),journal=journal,results=results,development_only=True,production_authorized=False)


if __name__=="__main__":
    folder = Path(sys.argv[1])
    payload = encode(compare(folder))+b"\n"
    dest = folder/"reset.json"
    if dest.exists():
        check(payload==dest.read_bytes())
    else:
        with dest.open("xb") as f:
            f.write(payload)
