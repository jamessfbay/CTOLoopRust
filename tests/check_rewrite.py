"""Rebuild all field fits without invoking Rust. Compare against direct and common parents."""
from pathlib import Path
import json
import runpy
import sys

m = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/rewrite_trial.py"))
b, api, t, check, digest, encode, modes = [m[k] for k in ("b","api","t","check","digest","encode","modes")]


def replay(data, queries, item):
    cache = {}
    outputs = {}
    check(item["inventory"]==digest(data))
    for mode in modes:
        parent = t["baseline"]
        history, pending = [], []
        for year,row in zip(api["YEARS"],item[mode],strict=True):
            check(parent==row["parent"] and year==row["year"])
            end = year*2
            costs = []

            def fit(period, programs, charge=True):
                train = api["past"](data,period)
                test = period==end
                batch = queries[year] if test else data[period]
                keys = [(period,test,digest(p)) for p in programs]
                absent = [p for k,p in zip(keys,programs,strict=True) if k not in cache]
                if absent:
                    frame = api["inputs"](train,batch,[])
                    predicted = b["review"]["fit"](dict(train=frame["train"],queries=frame["queries"],programs=absent))
                    for p,pred in zip(absent,predicted,strict=True):
                        cache[period,test,digest(p)] = pred["stages"]
                if charge:
                    steps = sum(len({str(p[:j]) for p in programs}) for j in range(1,7))
                    costs.append([period,len(train),len(programs),steps*11*len(train)])
                return [cache[k] for k in keys]

            losses = []
            for i in (end-4,end-3):
                stages, = fit(i,[parent],year==api["YEARS"][0])
                grades = [t["grade"](data[i],v) for v in stages]
                diffs = [api["review"].contrast(grades[k+1],grades[k]) for k in range(6)]
                losses.append([[d["hit_delta_micro"],d["error_drop"]] for d in diffs])
            check(losses==row["losses"])
            if mode=="raw":
                edits = b["review"]["expand"](parent,[[v[1] for v in z] for z in losses])
            else:
                edits = m["oracle"]["propose"](mode,parent,losses,history)
            check(edits==row["edits"])
            gains = [[0,0] for _ in range(7)]
            for i in (end-2,end-1):
                values = fit(i,[parent,*edits])
                grades = [t["grade"](data[i],v[-1]) for v in values]
                for j,grade in enumerate(grades):
                    gains[j][0] += grade["hits_micro"]-grades[0]["hits_micro"]
                    gains[j][1] += grades[0]["error"]-grade["error"]
            selected = max((j for j in range(1,7) if min(gains[j])>0),key=gains.__getitem__,default=0)
            child = [parent,*edits][selected]
            check(row["gains"]==gains and row["selected"]==selected and row["child"]==child)
            scores = fit(end,[parent,child] if selected else [parent])
            pair = [scores[0][-1],scores[-1][-1]]
            check(row["lock"]==digest(pair) and row["costs"]==costs)
            history.append(dict(parent=parent,edits=edits,gains=gains[1:]))
            pending.append(pair)
            parent = child
        outputs[mode] = pending
    return outputs


def read(folder,name):
    return json.loads((folder/name).read_bytes())


def verify(folder):
    cfg = read(folder,"plan.json")
    check(encode(cfg)==encode(m["plan"]()))
    runs = [read(folder,f"q{q}-{offset}.json") for q,offset in b["GRID"]]
    frozen = digest([cfg,runs])
    check(frozen==read(folder,"freeze.json"))
    train,test = api["collect"](api["panel"].load(api["base"],api["YEARS"]))
    queries = b["mask"](test)
    pending = []
    for (q,o),item in zip(b["GRID"],runs,strict=True):
        check((q,o)==(item["q"],item["offset"]))
        pending.append(replay(b["sample"](train,q,o),queries,item))
        print("verified",q,o,flush=True)
    rows = m["evaluate"](runs,pending,test)
    check(read(folder,"results.json")==dict(frozen=frozen,results=rows,decision="hold",
                                            accepted_generations=0,production_authorized=False,l5_verified=False))
    return rows


if __name__=="__main__":
    verify(Path(sys.argv[1]))
