"""Selection hyper-heuristic trial. Same proposal and retention limits in each arm."""
from pathlib import Path
from hashlib import sha256
import json
import runpy
import subprocess
import tempfile

here = Path(__file__).resolve()
r = runpy.run_path(str(here.with_name("rewrite_resample.py")))
h = r["h"]
m,c,b,t,api,check,digest,encode = [h[k] for k in ("m","c","b","t","api","check","digest","encode")]
worker = h["worker"].with_name("kee-selector")
review = m["ref"].with_name("heuristic_review.py")
oracle = runpy.run_path(str(review))
modes = ("fixed","local","carry","error")


def plan():
    files = (here,r["here"],worker,review,t["root"]/"LLM-KEE/src/bin/kee-selector.rs")
    return dict(prior=h["plan"](), arms=modes, split_week=6, salt=r["salt"],
                files={p.name:sha256(p.read_bytes()).hexdigest() for p in files})


def select(request, verify):
    if verify:
        return oracle["select"](**request)
    raw = subprocess.check_output([worker],input=encode(request),env={},timeout=30)
    return json.loads(raw)


def split_feedback(batch, rows):
    # Backtest the four rules within the first settled window. No extra fits.
    check({row[0] for row in batch} == set(range(12)))
    cut = next(i for i,row in enumerate(batch) if row[0]==6)
    def deltas(part):
        scores = [t["grade"](batch[part],rows[j][-1][part]) for j in range(-1,6)]
        return [[v["hits_micro"]-scores[0]["hits_micro"],scores[0]["error"]-v["error"]]
                for v in scores[1:]]
    return dict(input=deltas(slice(None,cut)), observed=deltas(slice(cut,None)))


def run(fits, queries, mode, verify):
    if mode == "fixed":
        return h["run"](fits, queries, "halve", verify)
    history = []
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
        edits = h["candidates"]("halve",state,losses,verify)
        def practice(i, indices):
            batch = fits.data[i]
            rows = fits.fetch(i,batch,[state]+[edits[j] for j in indices],False,costs)
            values = [t["grade"](batch,r[-1]) for r in rows]
            deltas = [[v["hits_micro"]-values[0]["hits_micro"],values[0]["error"]-v["error"]]
                      for v in values[1:]]
            return dict(zip([-1,*indices],rows,strict=True)),deltas

        early, first = practice(end-2,list(range(6)))
        feedback = split_feedback(fits.data[end-2], early)
        history.append(feedback)
        request = dict(first=first, history=history.copy() if mode=="carry" else [feedback])
        if mode=="error":
            # Static ablation, independent of feedback. Break ties by hits then index.
            request = dict(first=first)
            order = (oracle["ranking"](first,2) if verify else
                     sorted(range(6),key=lambda i:(-first[i][1],-first[i][0],i)))
            choice = dict(rule="error", keep=sorted(order[:3]))
        else:
            choice = select(request, verify)
        keep = choice["keep"]
        lock = digest([state,edits,request,choice])
        late, second = practice(end-1,keep)
        observed = [None]*6
        for j, pair in zip(keep,second,strict=True):
            observed[j] = pair
        history.append(dict(input=first, observed=observed))
        gains = {j:[u+v for u,v in zip(first[j],pair,strict=True)]
                 for j,pair in zip(keep,second,strict=True)}
        idx = max((j for j in keep if min(gains[j])>0),key=gains.__getitem__,default=-1)
        child = edits[idx] if idx>=0 else state
        cached = {end-2:early[idx],end-1:late[idx]}
        annual = fits.fetch(end,queries[year],[state,child] if idx>=0 else [state],True,costs)
        pair = [annual[0][-1],annual[-1][-1]]
        records.append(dict(year=year,parent=state,child=child,selected=idx,losses=losses,
                            edits=edits,feedback=feedback,choice=choice,first=first,kept=keep,shortlist=lock,second=second,
                            costs=costs,lock=digest(pair)))
        state = child
        outputs.append(pair)
    return records,outputs


def main():
    folder = Path(tempfile.mkdtemp(prefix="selector.",dir=here.parents[1]/"target"))
    print(folder,flush=True)
    def save(name,value):
        with (folder/name).open("xb") as f:
            f.write(encode(value)+b"\n")

    cfg = plan()
    save("plan.json",cfg)
    train,testing = api["collect"](api["panel"].load(api["base"],api["YEARS"]))
    queries = b["mask"](testing)
    records, pending = [], []
    for group,sampler,grid in (("base",b["sample"],b["GRID"]),
                               ("repeat",r["resample"],b["GRID"][:-1])):
        for q,offset in grid:
            data = sampler(train,q,offset)
            fit, replay = m["Fits"](data),h["Replay"](data)
            item = dict(group=group,q=q,offset=offset,inventory=digest(data))
            outputs = {}
            for mode in modes:
                item[mode],outputs[mode] = run(fit,queries,mode,False)
                check((item[mode],outputs[mode])==run(replay,queries,mode,True))
            check(item["local"][0]==item["carry"][0])
            save(f"{group}-q{q}-{offset}.json",item)
            records.append(item)
            pending.append(outputs)
            print("checked",group,q,offset,flush=True)
    check(plan()==cfg)
    lock = digest([cfg,records])
    save("freeze.json",lock)
    results = []
    for item,outputs in zip(records,pending,strict=True):
        result = dict(group=item["group"],q=item["q"],offset=item["offset"])
        for mode in modes:
            result[mode] = c["score"](item[mode],outputs[mode],testing)
            for i,year in enumerate(api["YEARS"]):
                def grade(arm):
                    return t["grade"](testing[year],outputs[arm][i][-1])
                for arm in ("fixed","local","error"):
                    result[mode][i]["against_"+arm] = api["review"].contrast(grade(arm),grade(mode))
        results.append(result)
    save("results.json",dict(frozen=lock,results=results,decision="hold",accepted_generations=0,
                             production_authorized=False,l5_verified=False))


if __name__=="__main__":
    main()
