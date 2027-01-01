"""Audit frozen contests. Compare only identical-parent contests for displacement."""
from pathlib import Path
import runpy
import sys

here = Path(__file__).resolve()
trial = runpy.run_path(str(here.parents[1]/"tools/duel_trial.py"))
prev = runpy.run_path(str(here.with_name("check_rule_growth.py")))
read,summary = prev["read"],prev["summarize"]
check,digest,modes = trial["check"],trial["digest"],trial["modes"]


def trace(rows, mode, baseline):
    history = []
    state = trial["t"]["baseline"]
    for e,control,year in zip(rows,baseline,trial["api"]["YEARS"],strict=True):
        f = e["frame"]
        ctx = f["context"]
        check(e["year"]==year and ctx["parent"]==state)
        seeds = trial["h"]["candidates"]("hybrid",state,e["losses"],True)
        check(seeds==ctx["seeds"])
        before = trial["call"](mode,history,ctx,True)
        check(before["proposal"]==e["proposal"])
        check(digest([ctx,history,before])==e["proposal_lock"])
        keep = [j for j,v in enumerate(f["second"]) if v is not None]
        lazy = mode.startswith("lazy")
        short = f["first"] if lazy else [*f["first"],f["challenge"][0]]
        check(e["shortlist"]==digest([e["proposal_lock"],short,keep]))
        history.append(f)
        after = trial["call"](mode,history,None,True)
        d = after["decisions"][-1]
        check(e["memory"]==after["memory"] and d==e["decision"])
        idx = -1 if d["incumbent"] is None else d["incumbent"]
        check(e["selected"]==(6 if d["take"] else idx))
        if state==control["parent"]:
            check(seeds==control["edits"] and f["first"]==control["first"])
            check(keep==control["kept"] and [f["second"][j] for j in keep]==control["second"])
            check(idx==control["selected"])
            if not d["take"]:
                check(e["lock"]==control["lock"])
        challenger = e["proposal"]["program"]
        core = [state] if idx<0 else [state,seeds[idx]]
        actual = [state,challenger] if d["take"] else core
        extra = [] if lazy else [challenger]
        groups = [[state,*seeds,*extra],[state,*[seeds[j] for j in keep],*extra]]
        periods = [year*2-2,year*2-1]
        if lazy and f["challenge"] is not None:
            groups += [[challenger],[challenger]]
            periods *= 2
        if len(history)==1:
            groups = [[state],[state],*groups]
            periods = [year*2-4,year*2-3,*periods]
        work = trial["c"]["work"]
        for (period,n,k,w),programs,j in zip(e["costs"],[*groups,actual],[*periods,year*2],strict=True):
            check(period==j and n>0 and k==len(programs) and w==work(n,programs))
        audit = [*core,challenger] if f["challenge"] is not None else core
        check(e["extra"]==work(n,audit)-work(n,actual)>=0)
        state = d["child"]


def displacement(old):
    cases = [0]*5
    for item in old:
        for a,b in zip(item["seed"],item["meta"],strict=True):
            if a["parent"]!=b["parent"] or a["edits"]==b["edits"]:
                continue
            cases[0]+=1
            if a["selected"]<0:
                continue
            cases[1]+=1
            key = trial["g"]["canonical"]
            champion = key(a["child"])
            pool = list(map(key,b["edits"]))
            if champion not in pool:
                cases[2]+=1
            elif pool.index(champion) not in b["kept"]:
                cases[3]+=1
            elif champion!=key(b["child"]):
                cases[4]+=1
    return cases


def main(folder,prior=None,first_run=None):
    plan = read(folder/"plan.json")
    check(digest(plan)==digest(trial["plan"]()))
    names = [f"{a}-q{q}-{k}.json" for a,q,k in trial["grid"]]
    items = [read(folder/name) for name in names]
    result = read(folder/"results.json")
    check(read(folder/"freeze.json")==result["frozen"]==digest([plan,items]))
    check(result["decision"]=="hold" and result["accepted_generations"]==0)
    check(result["production_authorized"] is False and result["l5_verified"] is False)
    rows = result["results"]
    if prior:
        old = [read(prior/name) for name in names]
        check(digest([read(prior/"plan.json"),old])==read(prior/"freeze.json"))
        check(all(x["seed"]==z["seed"] and x["inventory"]==z["inventory"]
                  for x,z in zip(items,old,strict=True)))
        print("previous displacement",displacement(old))
    if first_run:
        earlier = [read(first_run/name) for name in names]
        check(digest([read(first_run/"plan.json"),earlier])==read(first_run/"freeze.json"))
        check(all(all(x[k]==v for k,v in z.items()) for x,z in zip(items,earlier,strict=True)))
        print("all initial arms replicated")
    for key,item,row in zip(trial["grid"],items,rows,strict=True):
        check(key==(item["group"],item["q"],item["offset"]))
        prev["audit"](item["seed"],"seed")
        for mode in modes:
            if mode!="seed":
                trace(item[mode],mode,item["seed"])
            for i,(e,x) in enumerate(zip(item[mode],row[mode],strict=True)):
                check(x["year"]==e["year"] and x["scans"]==sum(l[-1] for l in e["costs"]))
                for ref in modes[:-1]:
                    v = x["vs_"+ref]
                    for k in ("hit_delta_micro","error_drop"):
                        check(v[k]==x["vs_seed"][k]-row[ref][i]["vs_seed"][k])
                if mode!="seed" and e["frame"]["context"]["parent"]==item["seed"][i]["parent"]:
                    for k in ("hit_delta_micro","error_drop"):
                        check(x["vs_seed"][k]==(x["challenge"][k] if e["decision"]["take"] else 0))
    for group,ids in (("base",range(12)),("repeat",range(13,25)),("full",[12])):
        for mode in modes:
            pool = [x for i in ids for x in rows[i][mode]]
            logs = [x for i in ids for x in items[i][mode]]
            wins = sum(x["contrast"]["both"] for x in pool)
            streak = sum(all(z["contrast"]["both"] for z in rows[i][mode]) for i in ids)
            take = [x["decision"]["take"] for x in logs] if mode!="seed" else []
            both = [x.get("challenge",{}).get("both",False) for x in pool] if mode!="seed" else []
            print(group,mode,wins,streak,sum("challenge" in x for x in pool),"taken,won,missed",sum(take),
                  sum(t and v for t,v in zip(take,both,strict=True)),
                  sum(not t and v for t,v in zip(take,both,strict=True)),
                  "scans,extra",round(sum(x["scans"] for x in pool)/1e6,3),
                  round(sum(x.get("extra",0) for x in logs)/1e6,3),
                  "vs seed,fixed",summary(pool,"vs_seed"),summary(pool,"vs_fixed"))


if __name__=="__main__":
    main(*map(Path,sys.argv[1:]))
