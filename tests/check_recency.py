"""Rebuild annual metrics from local NOX fits and check the practice-only lineage."""
from pathlib import Path
import runpy
import sys

import numpy as np

r = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/recency_trial.py"))
trial,p,u,llm,api,check,digest,read = (
    r[k] for k in ("trial","p","u","llm","api","check","digest","read"))


def verify(source,folder):
    plan = read(folder,"plan")
    check(plan["protocol"]=="recency-1" and plan["source"]==r["audit"]["verify"](source))
    check(plan["guard"] is True and plan["weights"]==[1,2] and plan["cap"]==8)
    for path in (r["here"],r["audit"]["here"],r["worker"],p["kee"]/"src/bin/kee-recency.rs"):
        check(llm["sha"](path)==plan["files"][path.name])
    locks = []
    previous = None
    norms = [read(source,f"guard-{y}-plan")["norm"] for y in (2022,2023,2024)]
    norms.append(llm["sha"](folder/"update.f32"))
    for gen,year in enumerate(api["YEARS"],1):
        a,b = read(folder,f"{year}-plan"),read(folder,str(year))
        check(a["year"]==year and b["proposal"]==digest(a) and len(b["batch"])==4)
        check(a["norms"]==dict(previous=norms[gen-1],current=norms[gen]))
        tasks = []
        for j,row in enumerate(b["batch"]):
            inherited = previous["batch"][j]["evidence"]["current"]["recent"] if previous else None
            start = r["child"](inherited) if inherited else p["t"]["baseline"]
            memory = inherited["memory"] if inherited else trial["empty"]()
            current = a["offers"]["current"][j]
            for arm in ("current","previous"):
                offer = a["offers"][arm][j]
                check(offer["q"]==j+1 and offer["context"]["parent"]==start and offer["memory"]==memory)
                check(offer["context"]["seeds"]==current["context"]["seeds"] and
                      offer["first"]==current["first"] and offer["keep"]==current["keep"])
                check(len(offer["programs"])==len(current["programs"])<=8)
                arms = row["evidence"][arm]
                equal = arms["equal"]
                check(r["rerank"](offer,equal)==arms["recent"])
                for variant,e in arms.items():
                    frame = e["frames"]["joint"]
                    i = e["pick"] if e["pick"] is not None else 0
                    check(frame["first"]==offer["first"] and frame["context"]==offer["contexts"][i])
                    check(frame["challenge"]==[e["early"][i],e["late"][i]])
                    reply = u["d"]["oracle"]["replay"](True,"pareto",[frame],None)
                    check(reply["decisions"][0]==e["decisions"]["joint"])
                    check(trial["add_memory"](memory,reply["memory"])==e["memory"])
                    if arm=="current" and variant=="recent":
                        tasks.append(dict(frame,pair=e["decisions"]["joint"]["pair"]))
        if year==2024:
            check(b["next_norm"]==norms[-1]!=norms[-2])
            check(b["edges"]==[p["review"]["edges"](task) for task in tasks])
            loss = [p["review"]["loss"](np.asarray(z).reshape(4,6,6),tasks) for z in (a["logits"]["current"],b["reload"])]
            check(loss==b["loss"] and loss[1]<loss[0])
        locks.append(digest(b))
        previous = b
    frozen = digest([plan,locks])
    check(frozen==read(folder,"freeze"))
    return frozen


def retention_probe(folder,train):
    # Post hoc only. Refit the displaced alternative on the next two
    # settled practice windows without using any annual evaluation labels.
    for year in (2023,2024):
        prior = read(folder,str(year))["batch"]
        following = read(folder,str(year+1))["batch"]
        for q,(old,new) in enumerate(zip(prior,following,strict=True),1):
            fork = old["evidence"]["current"]
            start,displaced = [r["child"](fork[key]) for key in ("recent","equal")]
            if start==displaced:
                continue
            next_edit = new["evidence"]["current"]["recent"]
            check(next_edit["frames"]["joint"]["context"]["parent"]==start)
            lane = u["Lane"](train,q)
            lane.costs,lane.parent = [],start
            programs = [displaced,r["child"](next_edit)]
            unique = [v for i,v in enumerate(programs) if v!=start and v not in programs[:i]]
            for period in (2*year,2*year+1):
                gains = lane.practice(period,unique)
                values = [[0,0] if v==start else gains[unique.index(v)] for v in programs]
                print("Displaced vs next edit",year,q,period,values)
            print("Extra fitting units",sum(row[-1] for row in lane.costs))


def annual(source,folder):
    frozen = verify(source,folder)
    train,test = api["collect"](api["panel"].load(api["base"],api["YEARS"]))
    masked = p["b"]["mask"](test)
    result = read(folder,"results")
    check(result==dict(results=result["results"],frozen=frozen,decision="hold",
                       independent=False,accepted_generations=0,l5_verified=False,production_authorized=False))
    check(len(result["results"])==12)
    for k,res in enumerate(result["results"]):
        year,q = 2023+k//4,1+k%4
        check((res["year"],res["q"],res["n"])==(year,q,len(test[year])))
        item = read(folder,str(year))["batch"][q-1]
        ref = read(source,f"guard-{year}")["evidence"][q-1]
        arms = item["evidence"]
        programs = {name+"_"+key:r["child"](e) for name,both in arms.items() for key,e in both.items()}
        programs["start"] = arms["current"]["recent"]["frames"]["joint"]["context"]["parent"]
        programs["original_start"] = ref["frames"]["joint"]["context"]["parent"]
        programs["original"] = r["child"](ref)
        replay = u["h"]["Replay"](p["b"]["sample"](train,q,0))
        by_id = {digest(program):program for program in programs.values()}
        rows = replay.fetch(2*year,masked[year],list(by_id.values()),True,[])
        last = {key:stages[-1] for key,stages in zip(by_id,rows,strict=True)}
        preds = {name:last[digest(program)] for name,program in programs.items()}
        check(digest(preds)==item["lock"] and digest([preds["original_start"],preds["original"]])==ref["lock"])
        grades = {name:p["t"]["grade"](test[year],scores) for name,scores in preds.items()}
        for label,base,new in [
            ("ranking","current_equal","current_recent"),("previous_ranking","previous_equal","previous_recent"),
            ("model","previous_recent","current_recent"),("equal_model","previous_equal","current_equal"),
            ("trajectory","original","current_recent"),("program","start","current_recent")]:
            check(res[label]==dict(api["review"].contrast(grades[base],grades[new]),changed=preds[base]!=preds[new]))
        check(res["work"]=={arm:sum(row[-1] for row in pair["recent"]["costs"]) for arm,pair in arms.items()})
    print("Verified 12 development comparisons",frozen)
    retention_probe(folder,train)


if __name__=="__main__":
    annual(*[Path(arg) for arg in sys.argv[1:]])
