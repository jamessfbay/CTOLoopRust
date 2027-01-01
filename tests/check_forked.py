"""Check frozen development records and compare the adaptive editor with its direct predecessor."""
import json
from pathlib import Path
import runpy
import sys
import tempfile
import numpy as np

here = Path(__file__).resolve()
trial = runpy.run_path(str(here.parents[1]/"tools/forked_trial.py"))
p, u, llm, api, check, digest, bal = (trial[k] for k in ("p","u","llm","api","check","digest","bal"))


def read(folder,name):
    return json.loads((folder/(name+".json")).read_bytes())


def verify(folder):
    cfg = read(folder,"plan")
    check(cfg["protocol"]=="forked-1" and cfg["arms"]==["hits","guard","adaptive"] and cfg["cap"]==8)
    check(cfg["files"]["forked_trial.py"]==llm["sha"](trial["here"]))
    locks,starts = [],[]
    for arm in cfg["arms"]:
        balance = 0
        previous = None
        for year in range(2022,2026):
            tag = f"{arm}-{year}"
            plan, rec = read(folder,tag+"-plan"), read(folder,tag)
            check(plan["year"]==year and plan["arm"]==arm and plan["balance"]==balance)
            check(plan["guard"]==(arm=="guard" or arm=="adaptive" and balance>0))
            check(rec["proposal"]==digest(plan) and len(rec["evidence"])==len(plan["proposals"])==4)
            if previous:
                check(plan["norm"]==previous["next_norm"])
            if year==2023:
                starts.append(digest([plan["norm"],plan["prompts"],plan["proposals"]]))
            for i,(prop,e) in enumerate(zip(plan["proposals"],rec["evidence"],strict=True)):
                parent = p["t"]["baseline"] if year<=2023 else previous["evidence"][i]["decisions"]["joint"]["child"]
                memory = trial["empty"]() if year<=2023 else previous["evidence"][i]["memory"]
                check(prop["q"]==i+1 and prop["context"]["parent"]==parent and prop["memory"]==memory)
                check(0<len(prop["programs"])<=8 and len(e["early"])==len(prop["programs"]))
                frame = e["frames"]["joint"]
                check(frame["first"]==prop["first"])
                check(len(prop["contexts"])==len(e["early"]))
                decisions = []
                for j,(ctx,a,b) in enumerate(zip(prop["contexts"],e["early"],e["late"],strict=True)):
                    program = u["d"]["oracle"]["propose"](ctx,trial["empty"](),True)
                    check(program["program"]==prop["programs"][j])
                    replay = u["d"]["oracle"]["replay"](True,"pareto",
                            [dict(frame,context=ctx,challenge=[a,b])],None)
                    decisions.append(replay)
                    check(ctx["parent"]==parent and ctx["seeds"]==prop["context"]["seeds"])
                check([r["decisions"][0]["take"] for r in decisions]==e["eligible"])
                totals = [list(map(sum,zip(a,b,strict=True))) for a,b in zip(e["early"],e["late"],strict=True)]
                pick = trial["select"](totals,e["eligible"],plan["guard"])
                winner = decisions[pick if pick is not None else 0]
                check(pick==e["pick"] and winner["decisions"][0]==e["decisions"]["joint"])
                j = pick if pick is not None else 0
                check(frame["context"]==prop["contexts"][j] and frame["challenge"]==[e["early"][j],e["late"][j]])
                check(trial["add_memory"](memory,winner["memory"])==e["memory"])
                check(trial["vote"](e["early"],e["late"])==e["vote"])
                balance += e["vote"]
            check(balance==rec["balance"])
            if year<2025:
                check(llm["sha"](folder/(tag+".f32"))==rec["next_norm"]!=plan["norm"])
                tasks = [dict(e["frames"]["joint"],pair=e["decisions"]["joint"]["pair"]) for e in rec["evidence"]]
                loss = [p["review"]["loss"](np.asarray(z).reshape(4,6,6),tasks)
                        for z in (plan["logits"],rec["reload"])]
                check(loss==rec["loss"] and loss[1]<loss[0])
            locks.append(digest(rec))
            previous = rec
    check(len(set(starts))==1)
    frozen = digest([cfg,locks])
    check(frozen==read(folder,"freeze"))
    return frozen


def compare(base,runner,folder,out):
    def save(name,data):
        with (out/(name+".json")).open("xb") as f:
            f.write(p["encode"](data)+b"\n")
    source = verify(folder)
    check(llm["sha"](base)==llm["MODEL"])
    cfg = read(folder,"plan")
    check(digest(p["plan"](runner))==digest(cfg["inherited"]))
    for path in (trial["budget"]["here"],trial["x"]["here"],trial["x"]["worker"]):
        check(cfg["files"][path.name]==llm["sha"](path))
    config = dict(source=source,checker=llm["sha"](here),arm="adaptive",cap=8)
    save("plan",config)
    train,test = api["collect"](api["panel"].load(api["base"],api["YEARS"]))
    masked = p["b"]["mask"](test)
    pending,locks,alternatives = [],[],[]
    for year in api["YEARS"]:
        tag = f"adaptive-{year}"
        plan,rec = read(folder,tag+"-plan"),read(folder,tag)
        previous = read(folder,f"adaptive-{year-1}-plan")
        # Keep the current program, practice history and memory fixed. Revert
        # the editor weights and gate to their values before the last update.
        lanes = []
        for prop in plan["proposals"]:
            lane = u["Lane"](train,prop["q"])
            lane.parent = prop["context"]["parent"]
            lanes.append(lane)
        prompts = bal["expand"]([lane.prepare(year) for lane in lanes])
        check(prompts==plan["prompts"])
        current_rows = [dict(logits=z) for z in plan["logits"]]
        for lane,row,prop in zip(lanes,bal["pool"](prompts,current_rows),plan["proposals"],strict=True):
            check(trial["propose"](lane,row,prop["memory"])==prop)
        with tempfile.TemporaryDirectory(dir=out) as tmp:
            work = Path(tmp)
            model = base
            if year>2023:
                model = work/"parent.gguf"
                llm["patch"](base,np.fromfile(folder/f"adaptive-{year-2}.f32",dtype="<f4"),model)
            check(llm["norm_hash"](model)==previous["norm"])
            meta,raw = llm["readout"](runner,model,prompts,work)
            check(p["v"].fingerprint(meta["norm"])==previous["norm"])
        offers = [trial["propose"](lane,row,prop["memory"]) for lane,row,prop in
                  zip(lanes,bal["pool"](prompts,raw),plan["proposals"],strict=True)]
        before = dict(norm=previous["norm"],guard=previous["guard"],offers=offers,logits=p["logits"](raw))
        save(str(year)+"-plan",before)
        evidence = []
        for lane,offer,prop,e in zip(lanes,offers,plan["proposals"],rec["evidence"],strict=True):
            check(offer["first"]==prop["first"] and offer["keep"]==prop["keep"]
                  and offer["context"]["seeds"]==prop["context"]["seeds"]
                  and len(offer["programs"])==len(prop["programs"]))
            start = prop["context"]["parent"]
            initial_costs = lane.costs.copy()
            old,pair = trial["settle"](lane,offer,previous["guard"],masked[year])
            check(old["lock"]==digest(pair))
            lane.parent = start
            lane.costs = initial_costs
            rebuilt,current_pair = trial["settle"](lane,prop,plan["guard"],masked[year])
            check(rebuilt==e and current_pair[0]==pair[0])
            child = current_pair[1]
            # Count practice and diagnosis separately from annual readout.
            work = [sum(row[-1] for row in r["costs"][:-1]) for r in (old,e)]
            # Extra audit fits never affect selection, policy cost or learning.
            lane.costs = []
            remaining = [i for i,ok in enumerate(e["eligible"]) if ok and i!=e["pick"]]
            audit = {}
            if remaining:
                rows = lane.fetch(2*year,[prop["programs"][i] for i in remaining],masked[year])
                for i,row in zip(remaining,rows,strict=True):
                    audit[i] = digest(row[-1])
                    alternatives.append((year,lane.q,i,child,row[-1],audit[i]))
            evidence.append(dict(old=old,current=e["lock"],work=work,
                                 extra=lane.costs,alternatives=audit,
                                 same_candidates=offer["programs"]==prop["programs"],
                                 same_set=set(map(digest,offer["programs"]))==set(map(digest,prop["programs"]))))
            pending.append((year,lane.q,pair[1],child,work,digest([pair[1],child,work])))
        record = dict(proposal=digest(before),evidence=evidence)
        save(str(year),record)
        locks.append(digest(record))
        print(year,"paired",flush=True)
    lock = digest([config,locks])
    save("freeze",lock)
    rows = []
    for year,q,old,child,work,key in pending:
        check(key==digest([old,child,work]))
        grades = [p["t"]["grade"](test[year],v) for v in (old,child)]
        rows.append(dict(year=year,q=q,n=len(test[year]),work=work,changed=old!=child,
                         **api["review"].contrast(*grades)))
    audit_rows = []
    for year,q,i,child,alternative,key in alternatives:
        check(key==digest(alternative))
        grades = [p["t"]["grade"](test[year],v) for v in (child,alternative)]
        audit_rows.append(dict(year=year,q=q,alternative=i,**api["review"].contrast(*grades)))
    save("results",dict(frozen=lock,results=rows,alternatives=audit_rows,decision="hold",independent=False,
                        accepted_generations=0,l5_verified=False,production_authorized=False))
    print("Different outputs",sum(r["changed"] for r in rows),"joint wins",sum(r["both"] for r in rows))


if __name__=="__main__":
    base,runner,folder = [Path(arg).resolve() for arg in sys.argv[1:]]
    out = Path(tempfile.mkdtemp(prefix="paired-editor.",dir=here.parents[1]/"target"))
    print(out,flush=True)
    compare(base,runner,folder,out)
