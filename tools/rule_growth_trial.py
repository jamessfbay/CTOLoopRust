"""Offline three-generation rule induction and rate adaptation, no annual feedback."""
from concurrent.futures import ProcessPoolExecutor
from hashlib import sha256
from pathlib import Path
import json
import multiprocessing
import runpy
import subprocess
import tempfile

here = Path(__file__).resolve()
prior = runpy.run_path(str(here.with_name("heuristic_trial.py")))
h,r,m,c,b,t,api,check,digest,encode = [prior[k] for k in
    ("h","r","m","c","b","t","api","check","digest","encode")]
worker = h["worker"].with_name("kee-rule-growth")
review = prior["review"].with_name("rule_growth_review.py")
oracle = runpy.run_path(str(review))
canonical = oracle["canonical"]
modes = ("error","hybrid","seed","static","learn","meta","recover")
grid = [(g,q,k) for g in ("base","repeat") for q,k in b["GRID"] if g=="base" or q<4]


def plan():
    files = (here,worker,review,t["root"]/"LLM-KEE/src/bin/kee-rule-growth.rs")
    return dict(prior=prior["plan"](),arms=modes,grid=grid,feedback="practice_only",
                files={p.name:sha256(p.read_bytes()).hexdigest() for p in files})


def generate(req,verify):
    if verify:
        return oracle["replay"](**req)
    return json.loads(subprocess.check_output([worker],input=encode(req),env={},timeout=30))


def run(fits, queries, mode, verify):
    if mode=="error":
        return prior["run"](fits,queries,mode,verify)
    if mode=="hybrid":
        return h["run"](fits,queries,mode,verify)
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
        seeds = h["candidates"]("hybrid",state,losses,verify)
        context = dict(parent=state,losses=losses,seeds=seeds)
        proposal = (dict(edits=seeds,policy=None) if mode=="seed" else
                    generate(dict(mode=mode,current=context,history=history),verify))
        edits = proposal["edits"]
        check(len({canonical(p) for p in [state,*edits]})==7)
        proposal_lock = digest([context,history,proposal])
        def practice(i, indices):
            batch = fits.data[i]
            rows = fits.fetch(i,batch,[state]+[edits[j] for j in indices],False,costs)
            values = [t["grade"](batch,r[-1]) for r in rows]
            deltas = [[v["hits_micro"]-values[0]["hits_micro"],values[0]["error"]-v["error"]]
                      for v in values[1:]]
            return dict(zip([-1,*indices],rows,strict=True)),deltas

        early, first = practice(end-2,list(range(6)))
        order = (prior["oracle"]["ranking"](first,2) if verify else
                 sorted(range(6),key=lambda i:(-first[i][1],-first[i][0],i)))
        keep = sorted(order[:3])
        lock = digest([state,edits,first,keep])
        late, second = practice(end-1,keep)
        observed = [None]*6
        for j,value in zip(keep,second,strict=True):
            observed[j] = value
        history.append(dict(context=context,first=first,second=observed))
        gains = {j:[u+v for u,v in zip(first[j],pair,strict=True)]
                 for j,pair in zip(keep,second,strict=True)}
        idx = max((j for j in keep if min(gains[j])>0),key=gains.__getitem__,default=-1)
        child = edits[idx] if idx>=0 else state
        cached = {end-2:early[idx],end-1:late[idx]}
        annual = fits.fetch(end,queries[year],[state,child] if idx>=0 else [state],True,costs)
        pair = [annual[0][-1],annual[-1][-1]]
        records.append(dict(year=year,parent=state,child=child,selected=idx,losses=losses,
                            seeds=seeds,policy=proposal["policy"],proposal=proposal_lock,
                            edits=edits,first=first,kept=keep,shortlist=lock,second=second,
                            costs=costs,lock=digest(pair)))
        state = child
        outputs.append(pair)
    return records,outputs


def init(train,queries):
    global samples,masked
    samples,masked = train,queries


def trajectory(key):
    group,q,k = key
    data = (b["sample"] if group=="base" else r["resample"])(samples,q,k)
    fit,replay = m["Fits"](data),h["Replay"](data)
    item = dict(group=group,q=q,offset=k,inventory=digest(data))
    outputs = {}
    for mode in modes:
        item[mode],outputs[mode] = run(fit,masked,mode,False)
        check((item[mode],outputs[mode])==run(replay,masked,mode,True))
    check(item["learn"][0]==item["meta"][0]==item["static"][0])
    check(item["learn"][0]["lock"]==item["seed"][0]["lock"])
    return item,outputs


def main():
    folder = Path(tempfile.mkdtemp(prefix="growth.",dir=here.parents[1]/"target"))
    print(folder,flush=True)
    def save(name,value):
        with (folder/name).open("xb") as f:
            f.write(encode(value)+b"\n")

    cfg = plan()
    save("plan.json",cfg)
    train,testing = api["collect"](api["panel"].load(api["base"],api["YEARS"]))
    records,pending = [],[]
    with ProcessPoolExecutor(max_workers=3, mp_context=multiprocessing.get_context("spawn"),
                             initializer=init, initargs=(train,b["mask"](testing))) as pool:
        for key,(item,outputs) in zip(grid,pool.map(trajectory,grid),strict=True):
            g,q,k = key
            save(f"{g}-q{q}-{k}.json",item)
            records.append(item)
            pending.append(outputs)
            print("verified",g,q,k,flush=True)
    check(plan()==cfg)
    lock = digest([cfg,records])
    save("freeze.json",lock)
    results = []
    for item,outputs in zip(records,pending,strict=True):
        result = {mode:c["score"](item[mode],outputs[mode],testing) for mode in modes}
        for i,year in enumerate(api["YEARS"]):
            grades = {a:t["grade"](testing[year],outputs[a][i][-1]) for a in modes}
            for a in modes:
                for ref in modes[:-1]:
                    result[a][i]["vs_"+ref] = api["review"].contrast(grades[ref],grades[a])
        results.append(result)
    save("results.json",dict(frozen=lock,results=results,decision="hold",accepted_generations=0,
                             production_authorized=False,l5_verified=False))


if __name__=="__main__":
    main()
