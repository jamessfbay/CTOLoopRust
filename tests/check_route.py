"""Rebuild ranking, routes, masked feedback, selection and paired scores from the local archive."""
from pathlib import Path
import runpy
import sys

here = Path(__file__).resolve()
z = runpy.run_path(str(here.parents[1]/"tools/route_trial.py"))
audit = runpy.run_path(str(here.with_name("check_screen.py")))
panel,q,r,t,p,e,check,digest,read,arms = (z[k] for k in
    ("panel","q","r","t","p","e","check","digest","read","arms"))
ref = q["review"]


class Extra(ref["Review"]):
    def __init__(self,groups,target,h):
        panel["Panel"].__init__(self,groups,target,h)


def oracle(a,frame,history,rows):
    if a=="full" or not history:
        return dict(chosen=[[j for j in range(5) if j!=v] for v in frame["parent"]],demand=[])
    if a in r["arms"]:
        chosen = audit["select"](a,frame,history,rows)[0]
        return dict(chosen=chosen,demand=list(range(6)) if a.startswith(("qwen","blend")) else [])
    local = audit["select"]("ridge1",frame,history,rows)[0]
    picks,asked = [],[]
    for i,(s,old) in enumerate(zip(frame["early"],frame["parent"],strict=True)):
        ids = [k for k in range(5) if k!=old]
        rank = {j:sum(x[c]<s[j][c] for x in s for c in (0,1)) for j in ids}
        leaders = [j for j in ids if rank[j]==max(rank.values())]
        stalled = not any(s[k][0]>s[old][0] and s[k][1]>s[old][1] for k in ids)
        ridge = local[i][0]
        if a=="fallback" and stalled:
            asked.append(i)
            pick = sorted(ids,key=lambda k:-rows[i][k])[:2]
        elif len(leaders)>1 and (a=="ask_tie" or (a=="cascade" and ridge!=leaders[0])):
            asked.append(i)
            pick = [max(leaders,key=rows[i].__getitem__)]
        elif a=="expand":
            pick = leaders[:2]
        elif a=="local_tie" and ridge in leaders:
            pick = [ridge]
        else:
            pick = leaders[:1]
        picks.append(pick)
    return dict(chosen=picks,demand=asked)


def verify(source,folder):
    cfg = read(folder,"plan")
    extra = cfg["extra"]
    check(z["settings"](source,extra)==cfg)
    blocks,logits = (panel if extra else q)["load"](source)
    months = panel["months"] if extra else t["targets"]
    groups = t["booking"]["load"]()
    banned = {v.line for k in (panel["excluded"] if extra else months) for v in groups[k]}
    prior = {a:[[0]*6,[0]*6] for a in arms}
    hist = {a:[] for a in arms}
    pending,locks = [],[]
    seen = set()
    for gen,month in enumerate(months):
        plans = read(folder,f"plan-{gen}")
        new = {a:[] for a in arms}
        for h in range(2):
            idx = 2*gen+h
            lane = (Extra if extra else ref["Review"])(groups,month,h)
            windows = lane.months[2:4]
            check(not any((h,k) in seen for k in windows) and max(windows)+4<=month)
            seen.update((h,k) for k in windows)
            check(not any(v[1] in banned for rows in lane.train.values() for v in rows))
            check(not any(v[1] in banned for i in range(4) for v in lane.data[i]))
            item = read(folder,f"case-{idx}")
            check(item["idx"]==idx and item["months"]==lane.months and digest(lane.data[4])==item["query"])
            check(item["selection"]==digest(plans[h]))
            d,scores = ref["rebuild"](lane)
            b = blocks[idx]
            check(q["early"](lane)==b and d==b["diagnosis"])
            cache,pred = {},{}
            def evaluate(rule):
                if tuple(rule) not in cache:
                    cache[tuple(rule)] = e["contest"](lane,rule)
                return cache[tuple(rule)]
            for a in arms:
                arm = item["arms"][a]
                old = prior[a][h]
                child = old
                if a=="frozen":
                    check(arm["late"]==arm["costs"]==[])
                else:
                    frame = dict(early=b["early"],parent=old)
                    expected = oracle(a,frame,hist[a],logits[(idx-2)*6:(idx-1)*6] if gen else [])
                    check(plans[h][a]==dict(frame=frame,**expected))
                    masked,ids = [],[]
                    for j,v in enumerate(old):
                        keep = sorted([v,*expected["chosen"][j]])
                        ids.extend((j,k) for k in keep)
                        stage = scores[j]
                        check(arm["late"][j]==[pair[1] if k in keep else None for k,pair in enumerate(stage)])
                        masked.append([pair if k in keep else stage[v] for k,pair in enumerate(stage)])
                    lane.costs = []
                    q["measure"](lane,3,[ref["generate"]([k]*6,d)[j] for j,k in ids])
                    check(arm["costs"]==b["costs"]+lane.costs)
                    new[a].append(dict(frame=frame,late=arm["late"]))
                    child = ref["revise"](old,masked)
                receipt,vals = evaluate(child)
                parent,previous = evaluate(old)
                check(arm["receipt"]==receipt and arm["prior"]==parent["lock"])
                prior[a][h] = child
                pred[a] = [previous,vals]
            pending.append((month,h,pred))
            locks.append(digest(item))
            print("Verified",idx,flush=True)
        for a in arms:
            hist[a].extend(new[a])
    seal = digest([cfg,locks])
    check(seal==read(folder,"freeze"))
    grades = []
    for month,h,pred in pending:
        labels = t["build"](groups[month],h,month,True)
        grades.append({a:[p["t"]["grade"](labels,v) for v in vals] for a,vals in pred.items()})
    check(read(folder,"results")==dict(freeze=seal,grades=grades,independent=False,accepted_generations=0,
                                       production_authorized=False))
    print("Verified",seal)


if __name__=="__main__":
    verify(*map(Path,sys.argv[1:]))
