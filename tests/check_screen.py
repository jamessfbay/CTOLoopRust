"""Refit with NOX, reconstruct observed-only ridge with NumPy, verify histories and totals."""
from pathlib import Path
import runpy
import sys
import numpy as np

r = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/screen_trial.py"))
q,e,t,p,read,check,digest,arms = (r[k] for k in ("q","e","t","p","read","check","digest","arms"))
review = q["review"]


def features(stage,i,old,j):
    x = np.array(stage)
    ranks = (x<x[j]).mean(axis=0)*1.25
    delta = (x[j]>x[old]).astype(int)-(x[j]<x[old]).astype(int)
    return np.r_[1,ranks,delta,min(ranks),i/5,np.eye(5)[j]]


def fit(history):
    rows,labels = [],[]
    for item in history:
        frame = item["frame"]
        for i,(s,old,late) in enumerate(zip(frame["early"],frame["parent"],item["late"],strict=True)):
            for j,y in enumerate(late):
                if y is None or j==old:
                    continue
                before = [s[old],late[old]]
                after = [s[j],y]
                label = min(sum(before,[]))<=0 and all(a>=b for a,b in zip(y,before[1])) and all(
                    sum(a)>sum(b) for a,b in zip(zip(*after),zip(*before)))
                rows.append(features(s,i,old,j))
                labels.append(int(label))
    if not rows:
        return np.zeros(12),0
    x = np.asarray(rows)
    return np.linalg.solve(x.T@x+np.eye(12),x.T@labels),len(rows)


def select(arm,frame,history,logits):
    weights,count = fit(history if arm[:-1] in ("ridge","blend") else [])
    choices = []
    for i,(s,old) in enumerate(zip(frame["early"],frame["parent"],strict=True)):
        ids = [k for k in range(5) if k!=old]
        x = {j:features(s,i,old,j) for j in ids}
        predicted = {j:round(x[j]@weights,9) for j in ids}
        def order(j):
            ranks = [sum(values[k]>values[j] for k in ids) for values in (logits[i],predicted)]
            return dict(fixed=-sum(x[j][1:3]),ridge=ranks[1],qwen=ranks[0],blend=sum(ranks))[arm[:-1]]
        choices.append(sorted(ids,key=order)[:int(arm[-1])])
    return choices,weights,count


def verify(source,folder):
    cfg = read(folder,"plan")
    check(cfg==r["plan"](source))
    blocks,logits = q["load"](source)
    groups = t["booking"]["load"]()
    rules = {a:[[0]*6,[0]*6] for a in arms}
    history = {a:[] for a in arms}
    pending,locks = [],[]
    for gen,month in enumerate(t["targets"]):
        new = {a:[] for a in arms}
        selections = read(folder,f"g{gen+1}-selection")
        for h in range(2):
            i = 2*gen+h
            item = read(folder,f"case-{i}")
            check(item["idx"]==i and item["selection"]==digest(selections[h]))
            lane = review["Review"](groups,month,h)
            b = blocks[i]
            d,scores = review["rebuild"](lane)
            check(d==b["diagnosis"] and b["early"]==[[pair[0] for pair in stage] for stage in scores])
            check(q["early"](lane)==b)
            cache,pred = {},{}
            for a in arms:
                arm = item["arms"][a]
                if a=="frozen":
                    check(not arm["costs"] and not arm["late"])
                else:
                    selected = selections[h][a]
                    frame = selected["frame"]
                    check(frame==dict(early=b["early"],parent=rules[a][h]))
                    reply = selected["reply"]
                    if a=="full" or gen==0:
                        keep = [[j for j in range(5) if j!=v] for v in frame["parent"]]
                    else:
                        keep,w,n = select(a,frame,history[a],logits[(i-2)*6:(i-1)*6])
                        check(n==reply["observed"] and np.allclose(w,reply["weights"],atol=1e-10,rtol=0))
                    check(reply["chosen"]==keep)
                    masked = []
                    ids = []
                    for j,old in enumerate(frame["parent"]):
                        allowed = [old,*keep[j]]
                        row = scores[j]
                        check(arm["late"][j]==[v[1] if k in allowed else None for k,v in enumerate(row)])
                        masked.append([v if k in allowed else row[old] for k,v in enumerate(row)])
                        ids.extend((j,k) for k in sorted(allowed))
                    seeds = [review["generate"]([k]*6,d)[j] for j,k in ids]
                    lane.costs = []
                    q["measure"](lane,3,seeds)
                    check(arm["costs"]==b["costs"]+lane.costs)
                    rules[a][h] = review["revise"](frame["parent"],masked)
                    new[a].append(dict(frame=frame,late=arm["late"]))
                key = tuple(rules[a][h])
                if key not in cache:
                    cache[key] = e["contest"](lane,list(key))
                receipt,pred[a] = cache[key]
                check(receipt==arm["receipt"])
            pending.append((month,h,pred))
            locks.append(digest(item))
            print("Verified case",i,flush=True)
        for a in arms:
            history[a].extend(new[a])
    seal = digest([cfg,locks])
    check(read(folder,"freeze")==seal)
    grades = []
    for month,h,pred in pending:
        batch = t["build"](groups[month],h,month,True)
        grades.append({a:p["t"]["grade"](batch,z) for a,z in pred.items()})
    check(read(folder,"results")==dict(freeze=seal,grades=grades,independent=False,
                                        accepted_generations=0,production_authorized=False))
    print("Verified",seal)


if __name__=="__main__":
    verify(*map(Path,sys.argv[1:]))
