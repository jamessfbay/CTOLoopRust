"""Audit selector snapshots and compare to the fixed baseline, optionally from older runs."""
from collections import Counter
import json
from pathlib import Path
import runpy
import sys

trial = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/heuristic_trial.py"))
check, digest = trial["check"], trial["digest"]


def read(path):
    return json.loads(path.read_bytes())


def metrics(pool, key):
    hits = sum(x[key]["hit_delta_micro"] for x in pool)/1e6/len(pool)
    drop = sum(x[key]["error_drop"] for x in pool)/sum(x["n"] for x in pool)/1e4
    return round(hits,5), round(drop,5)


def verify_trace(trace, mode):
    frames = []
    for e in trace:
        if mode=="fixed":
            check(e["kept"]==trial["h"]["shortlist"]("halve",e["first"],True))
        else:
            frames.append(e["feedback"])
            req = dict(first=e["first"])
            if mode=="error":
                choice = dict(rule="error",keep=sorted(trial["oracle"]["ranking"](e["first"],2)[:3]))
            else:
                req["history"] = frames if mode=="carry" else frames[-1:]
                choice = trial["oracle"]["select"](**req)
            check(e["choice"]==choice and e["kept"]==choice["keep"])
            check(e["shortlist"]==digest([e["parent"],e["edits"],req,choice]))
        observed = [None]*6
        gains = {}
        for idx,v in zip(e["kept"],e["second"],strict=True):
            observed[idx] = v
            net = tuple(a+b for a,b in zip(e["first"][idx],v,strict=True))
            if min(net)>0:
                gains[idx] = net
        winner = max(gains,key=gains.get,default=-1)
        check(e["selected"]==winner)
        check(e["child"]==(e["parent"] if winner<0 else e["edits"][winner]))
        frames.append(dict(input=e["first"],observed=observed))


def main(folder,*priors):
    cfg = read(folder/"plan.json")
    check(digest(cfg)==digest(trial["plan"]()))
    result = read(folder/"results.json")
    check(result["decision"]=="hold" and result["accepted_generations"]==0)
    check(result["l5_verified"] is False and result["production_authorized"] is False)
    grid = trial["b"]["GRID"]
    files = [(g,q,k) for g in ("base","repeat") for q,k in grid if g=="base" or q<4]
    items = [read(folder/f"{g}-q{q}-{k}.json") for g,q,k in files]
    check(digest([cfg,items])==result["frozen"]==read(folder/"freeze.json"))
    rows = result["results"]
    check(len(priors) in (0,2))
    for i,(key,item,row) in enumerate(zip(files,items,rows,strict=True)):
        group,q,k = key
        for data in (item,row):
            check((data["group"],data["q"],data["offset"])==key)
        if priors:
            prior = priors[int(group=="repeat")]
            old = read(prior/f"q{q}-{k}.json")
            check(old["inventory"]==item["inventory"] and old["halve"]==item["fixed"])
            expected = read(prior/"results.json")["results"][i%len(grid)]["halve"]
            for a,z in zip(expected,row["fixed"],strict=True):
                check(all(a[key]==z[key] for key in ("contrast","year","n","scans")))
        for mode in trial["modes"]:
            trace = item[mode]
            verify_trace(trace,mode)
            check([e["year"] for e in trace]==list(trial["api"]["YEARS"]))
            for j,(e,score) in enumerate(zip(trace,row[mode],strict=True)):
                check(e["parent"]==(trace[j-1]["child"] if j else trial["t"]["baseline"]))
                check(len(e["edits"])==6 and len(set(e["kept"]))==len(e["second"])==3)
                check(e["selected"] in [-1,*e["kept"]])
                check(score["year"]==e["year"] and score["scans"]==sum(x[-1] for x in e["costs"]))
    for group,indices in (("base",range(12)),("repeat",range(13,25)),("full",[12])):
        for mode in trial["modes"]:
            pool = [e for i in indices for e in rows[i][mode]]
            rules = Counter(e["choice"]["rule"] for i in indices for e in items[i][mode] if "choice" in e)
            wins = sum(e["contrast"]["both"] for e in pool)
            streaks = sum(all(x["contrast"]["both"] for x in rows[i][mode]) for i in indices)
            different = sum(e["lock"]!=f["lock"] for i in indices
                            for e,f in zip(items[i][mode],items[i]["fixed"],strict=True))
            print(group,mode,dict(wins=wins,streaks=streaks,vs_fixed=metrics(pool,"against_fixed"),
                  vs_error=metrics(pool,"against_error"),scans=sum(e["scans"] for e in pool),
                  changed_pairs=different,rules=dict(rules)))


if __name__=="__main__":
    main(*map(Path,sys.argv[1:]))
