"""Second three-cycle study. Allocate second-window fits using first-window results."""
from pathlib import Path
import json
import runpy
import subprocess
import tempfile
from hashlib import sha256

here = Path(__file__).resolve()
m = runpy.run_path(str(here.with_name("rewrite_trial.py")))
c,b,t,api,check,digest,encode = [m[k] for k in ("c","b","t","api","check","digest","encode")]
worker = m["worker"].with_name("kee-halve")
modes = ("raw","halve","adaptive","hybrid")


def plan():
    sources = [here,worker,t["root"]/"LLM-KEE/src/bin/kee-halve.rs"]
    return dict(prior=m["plan"](),arms=modes,files={p.name:sha256(p.read_bytes()).hexdigest() for p in sources})


def shortlist(mode, first, verify=False):
    if mode=="raw":
        return list(range(6))
    adaptive = mode!="halve"
    def rank(i):
        a = first[i]
        return (sum(x>y for row in first for x,y in zip(row,a,strict=True)),min(a)<=0,i)
    keep = set(sorted(range(6),key=rank)[:3])
    if adaptive:
        keep.update(i for i,pair in enumerate(first) if max(pair)>0)
    if not verify:
        raw = subprocess.check_output([worker],input=encode(dict(first=first,adaptive=adaptive)),env={},timeout=30)
        check(json.loads(raw)==sorted(keep))
    return sorted(keep)


def candidates(mode,state,losses,verify):
    if verify:
        raw = b["review"]["expand"](state,[[e for _,e in row] for row in losses])
    else:
        raw = m["propose"]("raw",state,losses,[])
    if mode!="hybrid":
        return raw
    spread = (m["oracle"]["propose"]("spread",state,losses,[]) if verify else
              m["propose"]("spread",state,losses,[]))
    key = m["oracle"]["canonical"]
    seen = {key(state)}
    result = []
    for program in raw[:2]+raw[4:]+spread+raw[2:4]:
        if key(program) not in seen:
            result.append(program)
            seen.add(key(program))
        if len(result)==6:
            break
    check(len(result)==6)
    return result


def run(fits, queries, mode, verify):
    state = t["baseline"]
    cached, records, outputs = {}, [], []
    for year in api["YEARS"]:
        end = year*2
        costs = []
        losses = []
        for i in (end-4,end-3):
            if i in cached:
                stages = cached[i]
            else:
                stages, = fits.fetch(i,fits.data[i],[state],False,costs)
            losses.append(m["diagnosis"](fits.data[i],stages))
        edits = candidates(mode,state,losses,verify)
        def practice(i, indices):
            batch = fits.data[i]
            rows = fits.fetch(i,batch,[state]+[edits[j] for j in indices],False,costs)
            values = [t["grade"](batch,r[-1]) for r in rows]
            deltas = [[v["hits_micro"]-values[0]["hits_micro"],values[0]["error"]-v["error"]]
                      for v in values[1:]]
            return dict(zip([-1,*indices],rows,strict=True)),deltas

        early, first = practice(end-2,list(range(6)))
        keep = shortlist(mode,first,verify)
        lock = digest([state,edits,first,keep])
        late, second = practice(end-1,keep)
        gains = {j:[u+v for u,v in zip(first[j],pair,strict=True)]
                 for j,pair in zip(keep,second,strict=True)}
        idx = max((j for j in keep if min(gains[j])>0),key=gains.__getitem__,default=-1)
        child = edits[idx] if idx>=0 else state
        cached = {end-2:early[idx],end-1:late[idx]}
        annual = fits.fetch(end,queries[year],[state,child] if idx>=0 else [state],True,costs)
        pair = [annual[0][-1],annual[-1][-1]]
        records.append(dict(year=year,parent=state,child=child,selected=idx,losses=losses,
                            edits=edits,first=first,kept=keep,shortlist=lock,second=second,
                            costs=costs,lock=digest(pair)))
        state = child
        outputs.append(pair)
    return records,outputs


class Replay:
    def __init__(self,data):
        self.data, self.saved = data, {}

    def fetch(self,period,batch,programs,annual,costs):
        train = api["past"](self.data,period)
        keys = [(period,annual,digest(p)) for p in programs]
        absent = [p for k,p in zip(keys,programs,strict=True) if k not in self.saved]
        if absent:
            frame = api["inputs"](train,batch,[])
            values = b["review"]["fit"](dict(train=frame["train"],queries=frame["queries"],programs=absent))
            for p,v in zip(absent,values,strict=True):
                self.saved[period,annual,digest(p)] = v["stages"]
        prefixes = sum(len({str(p[:j]) for p in programs}) for j in range(1,7))
        costs.append([period,len(train),len(programs),11*len(train)*prefixes])
        return [self.saved[key] for key in keys]


def execute(folder,verify):
    def record(name,data):
        path = folder/name
        payload = encode(data)+b"\n"
        if verify:
            check(path.read_bytes()==payload)
        else:
            with path.open("xb") as f:
                f.write(payload)

    cfg = plan()
    record("plan.json",cfg)
    train,testing = api["collect"](api["panel"].load(api["base"],api["YEARS"]))
    queries = b["mask"](testing)
    runs, predictions = [], []
    for q,offset in b["GRID"]:
        fits = (Replay if verify else m["Fits"])(b["sample"](train,q,offset))
        item = dict(q=q,offset=offset,inventory=digest(fits.data))
        outputs = {}
        for mode in modes:
            item[mode],outputs[mode] = run(fits,queries,mode,verify)
        record(f"q{q}-{offset}.json",item)
        runs.append(item)
        predictions.append(outputs)
        print("verified" if verify else "locked",q,offset,flush=True)
    check(plan()==cfg)
    lock = digest([cfg,runs])
    record("freeze.json",lock)
    results = []
    for item,outputs in zip(runs,predictions,strict=True):
        result = {}
        for mode in modes:
            result[mode] = c["score"](item[mode],outputs[mode],testing)
            for i,year in enumerate(api["YEARS"]):
                def grade(arm):
                    return t["grade"](testing[year],outputs[arm][i][-1])
                result[mode][i]["against_raw"] = api["review"].contrast(grade("raw"),grade(mode))
        results.append(result)
    record("results.json",dict(frozen=lock,results=results,decision="hold",accepted_generations=0,
                               production_authorized=False,l5_verified=False))


if __name__=="__main__":
    folder = Path(tempfile.mkdtemp(prefix="halve.",dir=here.parents[1]/"target"))
    print(folder,flush=True)
    execute(folder,False)
    execute(folder,True)
