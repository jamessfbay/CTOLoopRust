"""Replay rankings, lineage, scoring invariants and optional historical controls."""
from pathlib import Path
import json
import runpy
import sys

trial = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/rule_growth_trial.py"))
check, digest = trial["check"], trial["digest"]
modes = trial["modes"]


def read(path):
    return json.loads(path.read_bytes())


def audit(trace, mode):
    parent = trial["t"]["baseline"]
    history = []
    for e,year in zip(trace,trial["api"]["YEARS"],strict=True):
        check(e["parent"]==parent and e["year"]==year)
        seeds = trial["h"]["candidates"]("halve" if mode=="error" else "hybrid",parent,e["losses"],True)
        ctx = dict(parent=parent,losses=e["losses"],seeds=seeds)
        if mode in ("static","learn","meta","recover","seed"):
            expected = (dict(edits=seeds,policy=None) if mode=="seed" else
                        trial["oracle"]["replay"](mode,ctx,history))
            check(seeds==e["seeds"] and expected["policy"]==e["policy"])
            check(e["proposal"]==digest([ctx,history,expected]))
            check(e["edits"]==expected["edits"])
        else:
            check(e["edits"]==seeds)
        first = e["first"]
        keep = (trial["h"]["shortlist"](mode,first,True) if mode=="hybrid" else
                sorted(trial["prior"]["oracle"]["ranking"](first,2)[:3]))
        check(e["kept"]==keep)
        observed = [None]*6
        gains = {}
        for j,v in zip(keep,e["second"],strict=True):
            observed[j] = v
            net = [x+y for x,y in zip(first[j],v,strict=True)]
            if min(net)>0:
                gains[j] = net
        selected = max(gains,key=gains.get,default=-1)
        parent = e["edits"][selected] if selected!=-1 else parent
        check(selected==e["selected"] and parent==e["child"])
        history.append(dict(context=ctx,first=first,second=observed))


def summarize(pool,key):
    hits = sum(x[key]["hit_delta_micro"] for x in pool)/len(pool)/1e6
    brier = sum(x[key]["error_drop"] for x in pool)/sum(x["n"] for x in pool)/1e4
    return round(hits,4),round(brier,4)


def main(folder,*prior):
    cfg = read(folder/"plan.json")
    check(digest(cfg)==digest(trial["plan"]()))
    items = [read(folder/f"{g}-q{q}-{k}.json") for g,q,k in trial["grid"]]
    result = read(folder/"results.json")
    check(result["frozen"]==read(folder/"freeze.json")==digest([cfg,items]))
    check(result["decision"]=="hold" and result["accepted_generations"]==0)
    check(result["production_authorized"] is False and result["l5_verified"] is False)
    rows = result["results"]
    check(len(prior) in (0,3,4))
    for key,item,row in zip(trial["grid"],items,rows,strict=True):
        g,q,k = key
        check((item["group"],item["q"],item["offset"])==key)
        if prior:
            name = f"q{q}-{k}.json"
            check(item["error"]==read(prior[0]/f"{g}-{name}")["error"])
            check(item["hybrid"]==read(prior[1+int(g=="repeat")]/name)["hybrid"])
            if len(prior)==4:
                before = read(prior[3]/f"{g}-{name}")
                check(all(item[k]==v for k,v in before.items()))
        for mode in modes:
            audit(item[mode],mode)
            for i,(e,score) in enumerate(zip(item[mode],row[mode],strict=True)):
                check(score["scans"]==sum(a[-1] for a in e["costs"]) and score["year"]==e["year"])
                for ref in modes[:-1]:
                    v = score["vs_"+ref]
                    check(v["both"]==(min(v["hit_delta_micro"],v["error_drop"])>0))
                    for col in ("hit_delta_micro","error_drop"):
                        check(v[col]==score["vs_error"][col]-row[ref][i]["vs_error"][col])
    for g,ids in (("base",range(12)),("repeat",range(13,25)),("full",[12])):
        for mode in modes:
            pool = [x for i in ids for x in rows[i][mode]]
            wins = sum(x["contrast"]["both"] for x in pool)
            streak = sum(all(x["contrast"]["both"] for x in rows[i][mode]) for i in ids)
            changed = [x for i in ids for x in items[i][mode][1:]
                       if "seeds" in x and x["edits"]!=x["seeds"]]
            count = sum(x["selected"]>=4 for x in changed)
            print(g,mode,wins,streak,len(changed),count,round(sum(x["scans"] for x in pool)/1e6,3),
                  {ref:summarize(pool,"vs_"+ref) for ref in modes[:-1]})


if __name__=="__main__":
    main(*map(Path,sys.argv[1:]))
