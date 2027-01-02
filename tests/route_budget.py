"""Separate the effect of a wider late search from Qwen ordering during stalls."""
from pathlib import Path
import runpy
import sys

here = Path(__file__).resolve()
report = runpy.run_path(str(here.with_name("report_route.py")))
z = report["z"]
t,p,e,q,r,read,check,digest = (z[k] for k in ("t","p","e","q","r","read","check","digest"))


def run(source,folder):
    cfg = read(folder,"plan")
    extra = cfg["extra"]
    check(cfg==z["settings"](source,extra))
    blocks,_ = (z["panel"] if extra else q)["load"](source)
    months = z["panel"]["months"] if extra else t["targets"]
    factory = z["panel"]["Panel"] if extra else t["Hotel"]
    cases,plans,results = report["read_trial"](folder)
    groups = t["booking"]["load"]()
    previous = [[0]*6,[0]*6]
    pending = []
    for i,case in enumerate(cases):
        month,h = months[i//2],i%2
        lane = factory(groups,month,h)
        check(case["query"]==digest(lane.data[4]))
        offer = plans[i]["fallback"]
        for mode in ("paired","path"):
            old = offer["frame"]["parent"] if mode=="paired" else previous[h]
            frame = dict(parent=old,early=blocks[i]["early"])
            if i<2:
                chosen = offer["chosen"]
            else:
                # Reconstruct the trigger without logits or late scores.
                ask = z["route"](policy="fallback",**frame)["demand"]
                best = r["screen"]("fixed2",frame,[],None)["chosen"]
                chosen = [v if j in ask else v[:1] for j,v in enumerate(best)]
            late,costs = r["observe"](lane,blocks[i],frame,chosen)
            if mode=="paired":
                check(costs==case["arms"]["fallback"]["costs"])
            child = r["revise"](frame,late)
            if mode=="path":
                previous[h] = child
            receipt,values = e["contest"](lane,child)
            work = sum(v[-1] for v in costs+receipt["review"]["raw"]["costs"]+receipt["evaluation"])
            pending.append((i,mode,work,child,values))
    print(folder,digest(pending))
    for method in ("paired","path"):
        hit,loss,count,cost = 0,0,0,0
        diffs = []
        for i,mode,work,rule,values in pending:
            if method!=mode:
                continue
            labels = t["build"](groups[months[i//2]],i%2,months[i//2],True)
            g = p["t"]["grade"](labels,values)
            b = results[i]["frozen"][1]
            opponent = results[i]["fallback"][1]
            hit += g["hits_micro"]-b["hits_micro"]
            loss += b["error"]-g["error"]
            count += len(labels)
            cost += work
            if g!=opponent:
                diffs.append((i,(g["hits_micro"]-opponent["hits_micro"])/1e6,
                              (opponent["error"]-g["error"])/len(labels)/1e10))
        print(method,hit/1e6,loss/count/1e10,cost,diffs,flush=True)


if __name__=="__main__":
    run(*map(Path,sys.argv[1:]))
