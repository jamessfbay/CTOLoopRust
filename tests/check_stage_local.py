"""Verify both follow-up arms. Apply a post hoc guard to the selected offspring."""
from pathlib import Path
import runpy
import sys

x = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/stage_local.py"))
review,t,p,digest,read,check = (x[k] for k in ("review","t","p","digest","read","check"))
ref = t["ref"]


def confirmed(record):
    r = record["review"]
    raw = r["raw"]
    decision,frame = raw["decisions"]["joint"],raw["frames"]["joint"]
    if decision["take"]:
        late = frame["challenge"][1]
    elif decision["incumbent"] is not None and not r["veto"]:
        late = frame["second"][decision["incumbent"]]
    else:
        return False
    return min(late)>0


def verify(source,folder):
    cfg = read(folder,"plan")
    check(cfg==dict(protocol="stage-local-1",source=read(source,"freeze"),
                    methods=["local","consensus"],sha=t["llm"]["sha"](x["here"])))
    groups = t["booking"]["load"]()
    prior = {k:[[0]*6,[0]*6] for k in cfg["methods"]}
    locks,pending = [],[]
    for gen,month in enumerate(t["targets"],1):
        for h in (0,1):
            tag = f"g{gen}-{h}"
            rec = read(folder,tag)
            lane = review["Review"](groups,month,h)
            d = review["e"]["diagnosis"](lane)
            scores = [read(source,f"g{gen}-{1-i}-proposal")["source"]["scores"] for i in (h,1-h)]
            predictions = {}
            for k in cfg["methods"]:
                old = prior[k][h]
                own,other = [review["revise"](old,s) for s in scores]
                new = own if k=="local" else [a if a==b else c for a,b,c in zip(own,other,old,strict=True)]
                prior[k][h] = new
                for arm,rule in ((k+"_parent",old),(k+"_child",new)):
                    record = rec[arm]
                    lane.seeds = review["generate"](rule,d)
                    check(record["rule"]==rule and record["seeds"]==lane.seeds and record["diagnosis"]==d)
                    ctx = dict(parent=lane.parent,seeds=lane.seeds,support=[5,4,3,2,1,0])
                    contexts,programs = ref["shortlist"](ctx,ref["empty"]())
                    first = lane.practice(2,lane.seeds)
                    lane.keep = sorted(sorted(range(6),key=lambda i:first[i][::-1],reverse=True)[:3])
                    lane.fixed_costs = []
                    offer = dict(contexts=contexts,programs=programs,first=first,keep=lane.keep,memory=ref["empty"]())
                    raw,veto,child,_ = review["audit"]["resolve"](lane,offer,False)
                    check(dict(raw,costs=record["review"]["raw"]["costs"])==record["review"]["raw"])
                    check(veto==record["review"]["veto"])
                    predictions[arm] = lane.fetch(4,[child])[0][-1]
                    check(digest(predictions[arm])==record["lock"])
            locks.append(digest(rec))
            pending.append((tag,h,month,predictions,rec))
    seal = digest([cfg,locks])
    check(read(folder,"freeze")==seal)
    grades = []
    for tag,h,month,pred,rec in pending:
        labels = t["build"](groups[month],h,month,True)
        scores = {a:p["t"]["grade"](labels,v) for a,v in pred.items()}
        grades.append(scores)
        eligible = confirmed(rec["local_child"])
        # Only a one-step comparison. No claim of a new trajectory after a fork.
        current = scores["local_child" if eligible else "local_parent"]
        g = t["api"]["review"].contrast(scores["local_parent"],current)
        print(tag,"confirmed",eligible,"vs parent",g["hit_delta_micro"]/1e6,g["error_drop"]/1e10/len(labels))
    check(read(folder,"results")==dict(freeze=seal,grades=grades,independent=False,accepted_generations=0))
    print("Verified",seal)


if __name__=="__main__":
    verify(*map(Path,sys.argv[1:]))
