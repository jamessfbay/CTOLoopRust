"""Frozen-editor diagnostics at four label budgets. No selection on this output."""
from pathlib import Path
import json
from math import comb
import runpy
import sys

trial = runpy.run_path(str(Path(__file__).with_name("residual_trial.py")))
review = runpy.run_path(str(trial["reviewer"]))
api,check,digest,encode = [trial[k] for k in ("api","check","digest","encode")]


def subset(batch, offset, quarters):
    check(1<=quarters<=4 and 0<=offset<4)
    # Stable issuer hash order, four disjoint quarter samples. Each issuer
    # appears exactly k times across the four k-quarter subsets.
    order = sorted(range(len(batch)), key=lambda i:batch[i][1])
    take = {i for rank,i in enumerate(order) if (rank-offset)%4 < quarters}
    return [row for i,row in enumerate(batch) if i in take]


def sign_tail(win,loss):
    n = win+loss
    return sum(comb(n,k) for k in range(win,n+1))/2**n


def stress(folder):
    frozen = json.loads((folder/"frozen.json").read_bytes())
    official = json.loads((folder/"review.json").read_bytes())
    check(frozen["plan"]==trial["plan"]() and digest(frozen)==official["frozen"])
    check(official["decision"]=="hold" and not official["production_authorized"])
    train,testing = api["collect"](api["panel"].load(api["base"],api["YEARS"]))
    rows = []
    for record,score in zip(frozen["rounds"],official["results"],strict=True):
        year,idx = record["year"],record["selected"]
        batch = testing[year]
        programs = [record["programs"][i] for i in (0,idx)]
        for q in (1,2,3,4):
            trials = []
            for offset in range(4 if q<4 else 1):
                data = [row for t in range(year*2-8,year*2) for row in subset(train[t],offset,q)]
                frame = api["inputs"](data,batch,[])
                req = dict(kind="Fit",programs=programs,train=frame["train"],queries=frame["queries"])
                values = trial["submit"](req,[],[])
                check(values==review["fit"](req))
                grades = [trial["grade"](batch,r["stages"][-1]) for r in values]
                delta = api["review"].contrast(*grades)
                if q==4:
                    check(delta==score["against_parent"][idx] and len(data)==record["train_count"])
                trials.append(dict(offset=offset,train_count=len(data),input=digest(req),output=digest(values),
                                   contrast=delta,weekly_tail=sign_tail(delta["better_weeks"],delta["worse_weeks"])))
            print(year,q*25,[(round(a["contrast"]["hit_delta_micro"]/1e6,3),
                  round(a["contrast"]["error_drop"]/len(batch)/10000,3)) for a in trials],flush=True)
            rows.append(dict(year=year,quarters=q,trials=trials))
    return dict(frozen=digest(frozen),results=rows,development_only=True,production_authorized=False)


if __name__=="__main__":
    folder = Path(sys.argv[1])
    payload = encode(stress(folder))+b"\n"
    dest = folder/"stress.json"
    if dest.exists():
        check(payload==dest.read_bytes())
    else:
        with dest.open("xb") as f:
            f.write(payload)
