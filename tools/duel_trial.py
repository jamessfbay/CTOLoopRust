"""Lock one challenger before practice. Never train on annual outcomes."""
from concurrent.futures import ProcessPoolExecutor
from hashlib import sha256
from pathlib import Path
import json
import multiprocessing
import runpy
import subprocess
import tempfile

here = Path(__file__).resolve()
g = runpy.run_path(str(here.with_name("rule_growth_trial.py")))
h,r,m,c,b,t,api,check,digest,encode,grid = [g[k] for k in
    ("h","r","m","c","b","t","api","check","digest","encode","grid")]
worker = g["worker"].with_name("kee-duel")
review = g["review"].with_name("duel_review.py")
oracle = runpy.run_path(str(review))
modes = ("seed","fixed","pareto","confirm","rescue","lazy_fixed","lazy")


def plan():
    files = (here,worker,review,t["root"]/"LLM-KEE/src/bin/kee-duel.rs")
    return dict(prior=g["plan"](),arms=modes,feedback="practice_only",audit="paired_after_freeze",
                files={p.name:sha256(p.read_bytes()).hexdigest() for p in files})


def call(mode,history,current,verify):
    req = dict(learn=mode not in ("fixed","lazy_fixed"),
               gate={"fixed":"pareto","lazy_fixed":"lazy"}.get(mode,mode),
               history=history,current=current)
    if verify:
        return oracle["replay"](**req)
    return json.loads(subprocess.check_output([worker],input=encode(req),env={},timeout=30))


def run(fits, queries, mode, verify):
    if mode=="seed":
        records,pairs = g["run"](fits,queries,mode,verify)
        return records,pairs,[]
    history = []
    state = t["baseline"]
    cached,records,outputs,audits = {},[],[],[]
    for year in api["YEARS"]:
        end = year*2
        costs,losses = [],[]
        for i in (end-4,end-3):
            if i in cached:
                stages = cached[i]
            else:
                stages, = fits.fetch(i,fits.data[i],[state],False,costs)
            losses.append(m["diagnosis"](fits.data[i],stages))
        seeds = h["candidates"]("hybrid",state,losses,verify)
        ctx = dict(parent=state,seeds=seeds)
        before = call(mode,history,ctx,verify)
        proposal = before["proposal"]
        edits = [*seeds,proposal["program"]]
        check(len({g["canonical"](p) for p in [state,*edits]})==8)
        proposal_lock = digest([ctx,history,before])

        def practice(i,indices):
            batch = fits.data[i]
            rows = fits.fetch(i,batch,[state]+[edits[j] for j in indices],False,costs)
            values = [t["grade"](batch,r[-1]) for r in rows]
            deltas = [[v["hits_micro"]-values[0]["hits_micro"],values[0]["error"]-v["error"]]
                      for v in values[1:]]
            return dict(zip([-1,*indices],rows,strict=True)),deltas

        lazy = mode.startswith("lazy")
        early,first = practice(end-2,list(range(6 if lazy else 7)))
        order = (g["prior"]["oracle"]["ranking"](first[:6],2) if verify else
                 sorted(range(6),key=lambda i:(-first[i][1],-first[i][0],i)))
        keep = sorted(order[:3])
        lock = digest([proposal_lock,first,keep])
        late,second = practice(end-1,keep if lazy else [*keep,6])
        observed = [None]*6
        for j,value in zip(keep,second[:3],strict=True):
            observed[j] = value
        if lazy:
            challenge = None
            if not any(min(a+b for a,b in zip(first[j],observed[j],strict=True))>0 for j in keep):
                challenge = []
                for period,curves in [(end-2,early),(end-1,late)]:
                    batch = fits.data[period]
                    curves[6], = fits.fetch(period,batch,[edits[6]],False,costs)
                    old,new = [t["grade"](batch,curves[j][-1]) for j in (-1,6)]
                    challenge.append([new["hits_micro"]-old["hits_micro"],old["error"]-new["error"]])
        else:
            challenge = [first[6],second[3]]
        frame = dict(context=ctx,first=first[:6],second=observed,challenge=challenge)
        history.append(frame)
        after = call(mode,history,None,verify)
        check(after["decisions"][:-1]==before["decisions"])
        d = after["decisions"][-1]
        incumbent = -1 if d["incumbent"] is None else d["incumbent"]
        idx = 6 if d["take"] else incumbent
        child = d["child"]
        check(child==(state if idx==-1 else edits[idx]))
        cached = {end-2:early[idx],end-1:late[idx]}

        # Measure additional evaluation only, not charged to the search policy.
        ids = [-1]+([incumbent] if incumbent!=-1 else [])+([6] if challenge is not None else [])
        programs = [state]+[edits[j] for j in ids[1:]]
        all_cost = []
        predictions = fits.fetch(end,queries[year],programs,True,all_cost)
        by_id = {j:v[-1] for j,v in zip(ids,predictions,strict=True)}
        chosen = [state] if idx==-1 else [state,child]
        n = all_cost[0][1]
        costs.append([end,n,len(chosen),c["work"](n,chosen)])
        pair = [by_id[-1],by_id[idx]]
        audit = [by_id[incumbent],by_id[6]] if challenge is not None else None
        records.append(dict(year=year,losses=losses,frame=frame,proposal=proposal,proposal_lock=proposal_lock,
                            shortlist=lock,decision=d,memory=after["memory"],selected=idx,
                            costs=costs,extra=all_cost[0][-1]-costs[-1][-1],
                            lock=digest(pair),audit=digest(audit)))
        outputs.append(pair)
        audits.append(audit)
        state = child
    return records,outputs,audits


def init(train,queries):
    global samples,masked
    samples,masked = train,queries


def trajectory(key):
    group,q,k = key
    data = (b["sample"] if group=="base" else r["resample"])(samples,q,k)
    fit,replay = m["Fits"](data),h["Replay"](data)
    item = dict(group=group,q=q,offset=k,inventory=digest(data))
    outputs,audits = {},{}
    for mode in modes:
        result = run(fit,masked,mode,False)
        check(result==run(replay,masked,mode,True))
        item[mode],outputs[mode],audits[mode] = result
    check(item["fixed"][0]==item["pareto"][0])
    return item,outputs,audits


def main():
    folder = Path(tempfile.mkdtemp(prefix="duel.",dir=here.parents[1]/"target"))
    print(folder,flush=True)
    def save(name,value):
        with (folder/name).open("xb") as f:
            f.write(encode(value)+b"\n")

    cfg = plan()
    save("plan.json",cfg)
    train,testing = api["collect"](api["panel"].load(api["base"],api["YEARS"]))
    records,pending = [],[]
    with ProcessPoolExecutor(max_workers=3,mp_context=multiprocessing.get_context("spawn"),
                             initializer=init,initargs=(train,b["mask"](testing))) as pool:
        for key,(item,outputs,audits) in zip(grid,pool.map(trajectory,grid),strict=True):
            group,q,k = key
            save(f"{group}-q{q}-{k}.json",item)
            records.append(item)
            pending.append((outputs,audits))
            print("verified",group,q,k,flush=True)
    check(plan()==cfg)
    lock = digest([cfg,records])
    save("freeze.json",lock)
    results = []
    for item,(outputs,audits) in zip(records,pending,strict=True):
        result = {mode:c["score"](item[mode],outputs[mode],testing) for mode in modes}
        for i,year in enumerate(api["YEARS"]):
            grades = {a:t["grade"](testing[year],outputs[a][i][-1]) for a in modes}
            for a in modes:
                for ref in modes[:-1]:
                    result[a][i]["vs_"+ref] = api["review"].contrast(grades[ref],grades[a])
                if a!="seed":
                    pair = audits[a][i]
                    check(digest(pair)==item[a][i]["audit"])
                    if pair is None:
                        continue
                    result[a][i]["challenge"] = api["review"].contrast(
                        *(t["grade"](testing[year],p) for p in pair))
        results.append(result)
    save("results.json",dict(frozen=lock,results=results,decision="hold",accepted_generations=0,
                             production_authorized=False,l5_verified=False))


if __name__=="__main__":
    main()
