"""Local replay with uncached NumPy fits and the previously frozen raw control."""
from pathlib import Path
import json
import runpy
import sys

c = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/residual_carry.py"))
b,api,ref,t,check,digest,encode = (c[k] for k in ("b","api","ref","t","check","digest","encode"))
# Pin the full reference traces and scores separately from machine-specific
# binary hashes. Each run still has to match its local source/binary plan.
prior_content = "5929e835aa3a119499394ac82b02453a92160801fb8455c40bbf85b5d05a37e4"


def read(folder, name):
    return json.loads((folder/name).read_bytes())


def unpack(folder, plan):
    cfg = read(folder,"plan.json")
    check(encode(cfg)==encode(plan))
    items = [read(folder,f"q{q}-{o}.json") for q,o in b["GRID"]]
    lock = digest([cfg,items])
    result = read(folder,"results.json")
    check(result["frozen"]==lock==read(folder,"freeze.json"))
    check(result["decision"]=="hold" and result["accepted_generations"]==0)
    check(result["l5_verified"] is False and result["production_authorized"] is False)
    return items,result["results"],lock


def uncached(train, test, q, records):
    state = [t["baseline"]]
    predictions = []
    for year,r in zip(api["YEARS"],records,strict=True):
        check(year==r["year"] and r["parent"]==state)
        end = year*2
        costs = []

        def run(period, variants, query, charge=True):
            data = api["past"](train,period)
            programs = state+variants
            frame = api["inputs"](data,query,[])
            values = b["review"]["fit"](dict(train=frame["train"],queries=frame["queries"],programs=programs))
            stages = [x["stages"] for x in values]
            if charge:
                for group in c["groups"](programs):
                    count = sum(len({str(p[:j]) for p in group}) for j in range(1,7))
                    costs.append([period,len(data),len(group),11*len(data)*count])
            return ref["combine"](q,stages[:len(state)],stages[len(state):])

        # Always recompute both diagnosis windows, even for cached generations.
        errors = [ref["errors"](train[i],run(i,[],train[i],year==api["YEARS"][0])["parent"])
                  for i in (end-4,end-3)]
        check(errors==r["errors"])
        edits = b["review"]["expand"](state[-1],errors)
        check(edits==r["edits"])
        gain = [[0,0] for _ in range(7)]
        for i in (end-2,end-1):
            result = run(i,edits,train[i])
            baseline = t["grade"](train[i],result["parent"][-1])
            for j,stages in enumerate(result["children"],1):
                delta = api["review"].contrast(baseline,t["grade"](train[i],stages[-1]))
                gain[j][0] += delta["hit_delta_micro"]
                gain[j][1] += delta["error_drop"]
        check(gain==r["gains"])
        decision = ref["advance"](q,state,edits,gain)
        idx = decision["selected"]
        check(idx==r["selected"] and r["child"]==decision["lineage"])
        result = run(end,[edits[idx-1]] if idx else [],test[year])
        pair = [result["parent"][-1],(result["children"] or [result["parent"]])[0][-1]]
        check(r["lock"]==digest(pair) and costs==r["costs"])
        predictions.append(pair)
        state = r["child"]
    return predictions


def verify(folder, prior, fast=None):
    old, benchmarks, _ = unpack(prior,b["plan"]())
    check(digest([old,benchmarks])==prior_content)
    runs, scores, _ = unpack(folder,c["plan"]())
    if fast:
        path = Path(__file__).resolve().parents[1]/"tools/residual_fast.py"
        fast_plan = dict(engine=c["plan"](),arm="raw",source=c["hashlib"].sha256(path.read_bytes()).hexdigest())
        items, grades, _ = unpack(fast,fast_plan)
        check(items==[{k:v for k,v in r.items() if k!="carry"} for r in runs])
        check(grades==[s["raw"] for s in scores])
    train,testing = api["collect"](api["panel"].load(api["base"],api["YEARS"]))
    queries = b["mask"](testing)
    for (q,o),prev,bench,item,result in zip(b["GRID"],old,benchmarks,runs,scores,strict=True):
        subset = b["sample"](train,q,o)
        check((q,o)==(item["q"],item["offset"]) and item["inventory"]==prev["inventory"]==digest(subset))
        for r,a,v,score in zip(prev["rounds"],item["raw"],bench,result["raw"],strict=True):
            check(r["failures"]==a["errors"] and r["practice"]==a["gains"])
            check(r["selected"]==a["selected"] and r["programs"]==a["parent"]+a["edits"])
            check(v["raw"]==score["contrast"])
        paired = {}
        for mode in c["arms"]:
            pending = uncached(subset,queries,q if mode=="carry" else 4,item[mode])
            check(c["score"](item[mode],pending,testing)==result[mode])
            paired[mode] = [t["grade"](testing[y],child) for y,(_,child) in zip(api["YEARS"],pending,strict=True)]
        print("verified",q,o,flush=True)
        yield [api["review"].contrast(a,d) for a,d in zip(paired["raw"],paired["carry"],strict=True)]


if __name__=="__main__":
    folder,prior,*optional = map(Path,sys.argv[1:])
    paired = list(verify(folder,prior,*optional))
    output = dict(frozen=read(folder,"freeze.json"),against_raw=paired,independent=False)
    dest = folder/"paired.json"
    if dest.exists():
        check(output==read(folder,dest.name))
    else:
        with dest.open("xb") as f:
            f.write(encode(output)+b"\n")
