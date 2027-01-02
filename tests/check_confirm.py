"""Reconstruct practice, supervision and annual predictions from the NOX oracle."""
from pathlib import Path
import runpy
import sys
import numpy as np

r = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/confirm_trial.py"))
p,u,llm,api,check,digest,bal,read = (
    r[k] for k in ("p","u","llm","api","check","digest","bal","read"))
ref = runpy.run_path(str(p["reviewer"].with_name("confirm_review.py")))


def lane(q, year, data, masked, replay, previous, pooled, plan, row, original):
    end = 2*year
    start = previous["programs"]["current"] if previous else p["t"]["baseline"]
    memory = previous["variants"]["current"]["raw"]["memory"] if previous else ref["empty"]()
    archive = None
    if previous and previous["variants"]["current"]["veto"]:
        archive = previous["programs"]["current_raw"]
    def practice(period, edits, costs):
        gains = []
        for k in range(0,len(edits),7):
            stages = replay.fetch(period,data[period],[start,*edits[k:k+7]],False,costs)
            grades = [p["t"]["grade"](data[period],z[-1]) for z in stages]
            gains.extend([[g["hits_micro"]-grades[0]["hits_micro"],grades[0]["error"]-g["error"]]
                          for g in grades[1:]])
        return gains
    initial = []
    losses = [u["m"]["diagnosis"](data[i],replay.fetch(i,data[i],[start],False,initial)[0])
              for i in (end-4,end-3)]
    seeds = u["h"]["candidates"]("hybrid",start,losses,True)
    first = practice(end-2,seeds,initial)
    keep = sorted(sorted(range(6),key=lambda i:first[i][::-1],reverse=True)[:3])
    programs = dict(start=start)
    for arm in ("previous","current"):
        ctx = dict(parent=start,seeds=seeds,support=u["support"](pooled[arm][q-1]))
        contexts, edits = ref["shortlist"](ctx,memory)
        offer = dict(q=q,context=ctx,memory=memory,contexts=contexts,programs=edits,first=first,keep=keep)
        check(offer==plan["offers"][arm][q-1])
        costs = initial.copy()
        early = practice(end-2,edits,costs)
        later = practice(end-1,[seeds[i] for i in keep]+edits,costs)
        variant = ref["resolve"](offer,early,later,costs)
        check(variant==row["variants"][arm])
        child = variant["raw"]["decisions"]["joint"]["child"]
        programs[arm+"_raw"] = child
        programs[arm] = start if variant["veto"] else child
    costs = []
    probe = None
    if archive is not None:
        gains = [practice(i,[archive],costs)[0] for i in (end-2,end-1)]
        probe = dict(program=archive,gains=gains,costs=costs)
    check(probe==row["probe"])
    programs["original_start"] = original["frames"]["joint"]["context"]["parent"]
    programs["original"] = original["decisions"]["joint"]["child"]
    check(row["programs"]==programs)
    unique = {digest(v):v for v in programs.values()}
    annual = []
    stages = replay.fetch(end,masked,list(unique.values()),True,annual)
    last = {k:z[-1] for k,z in zip(unique,stages,strict=True)}
    pred = {k:last[digest(v)] for k,v in programs.items()}
    check(annual==row["annual"] and digest(pred)==row["lock"])
    check(digest([pred["original_start"],pred["original"]])==original["lock"])
    return u["task"](first),pred


def training(folder,plan,rec,indices):
    tasks = []
    for i in indices:
        e = rec["batch"][i]["variants"]["current"]["raw"]
        tasks.append(dict(e["frames"]["joint"],pair=e["decisions"]["joint"]["pair"]))
    edges = [p["review"]["edges"](task) for task in tasks]
    check(edges==rec["edges"])
    current = plan["norms"]["current"]
    if not any(edges):
        check(current==rec["next_norm"] and "reload" not in rec and "loss" not in rec)
        return
    check(llm["sha"](folder/f'{plan["year"]}.f32')==rec["next_norm"]!=current)
    def loss(rows):
        z = np.array(rows).reshape(4,6,6)[indices]
        return p["review"]["loss"](z,tasks)
    values = [loss(plan["logits"]["current"]),loss(rec["reload"])]
    check(values==rec["loss"] and values[1]<values[0])


def verify(source,folder):
    files = (r["here"],r["audit"]["here"],r["worker"],p["kee"]/"src/bin/kee-confirm.rs")
    cfg = read(folder,"plan")
    check(cfg==dict(protocol="confirm-1",source=r["audit"]["verify"](source),guard=True,cap=8,
                    files={f.name:llm["sha"](f) for f in files},
                    confirm="single only, late both positive",omit="vetoed group",archive="audit only"))
    train,test = api["collect"](api["panel"].load(api["base"],api["YEARS"]))
    masked = p["b"]["mask"](test)
    data = [p["b"]["sample"](train,q,0) for q in range(1,5)]
    engines = [u["h"]["Replay"](d) for d in data]
    norms = dict(previous=read(source,"guard-2022-plan")["norm"],current=read(source,"guard-2022")["next_norm"])
    locks,pending,history = [],[],[None]*4
    for year in api["YEARS"]:
        plan,rec = read(folder,f"{year}-plan"),read(folder,str(year))
        original = read(source,f"guard-{year}")["evidence"]
        check(plan["year"]==year and plan["norms"]==norms and rec["proposal"]==digest(plan))
        pooled = {k:bal["pool"](plan["prompts"],[dict(logits=v) for v in rows])
                  for k,rows in plan["logits"].items()}
        tasks,indices = [],[]
        for i,(row,old) in enumerate(zip(rec["batch"],history,strict=True)):
            task,pred = lane(i+1,year,data[i],masked[year],engines[i],old,pooled,plan,row,original[i])
            tasks.append(task)
            pending.append((year,i+1,row,pred))
            if not row["variants"]["current"]["veto"]:
                indices.append(i)
        check(indices==rec["retained"] and bal["expand"](tasks)==plan["prompts"])
        if year<2025:
            training(folder,plan,rec,indices)
            norms = dict(previous=norms["current"],current=rec["next_norm"])
        history = rec["batch"]
        locks.append(digest(rec))
        print("Practice and predictions verified",year,flush=True)
    frozen = digest([cfg,locks])
    check(frozen==read(folder,"freeze"))
    results = []
    for year,q,row,pred in pending:
        grades = {k:p["t"]["grade"](test[year],v) for k,v in pred.items()}
        def compare(a,b="current"):
            return dict(api["review"].contrast(grades[a],grades[b]),changed=pred[a]!=pred[b])
        work = {k:sum(z[-1] for z in v["raw"]["costs"]) for k,v in row["variants"].items()}
        results.append(dict(year=year,q=q,n=len(test[year]),work=work,trajectory=compare("original"),
                            direct=compare("previous"),raw_model=compare("previous_raw","current_raw"),
                            gate=compare("current_raw"),program=compare("start")))
    check(read(folder,"results")==dict(results=results,frozen=frozen,decision="hold",independent=False,
                                      accepted_generations=0,l5_verified=False,production_authorized=False))
    print("Verified 12 development comparisons",frozen)


if __name__=="__main__":
    verify(*map(Path,sys.argv[1:]))
