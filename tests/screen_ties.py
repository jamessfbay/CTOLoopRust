"""Post hoc stress test of fixed top-one tie breaks, never a production selector."""
from pathlib import Path
import runpy
import sys

r = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/screen_trial.py"))
e,t,p,digest,read,check = (r[k] for k in ("e","t","p","digest","read","check"))


def run(source,folder):
    cfg = read(folder,"plan")
    cases = [read(folder,f"case-{i}") for i in range(6)]
    check(cfg==r["plan"](source) and digest([cfg,list(map(digest,cases))])==read(folder,"freeze"))
    blocks,_ = r["q"]["load"](source)
    groups = t["booking"]["load"]()
    methods = ("first","last","hits","error")
    rules = {k:[[0]*6,[0]*6] for k in methods}
    ties = dict.fromkeys(methods,0)
    pending = []
    for i,case in enumerate(cases):
        h,month = i%2,t["targets"][i//2]
        b = blocks[i]
        cache,pred = {},{}
        for method in methods:
            old = rules[method][h]
            frame = dict(early=b["early"],parent=old)
            keep = []
            for j,s in enumerate(frame["early"]):
                ids = [k for k in range(5) if k!=old[j]]
                rank = {k:tuple(sum(z[d]<s[k][d] for z in s) for d in (0,1)) for k in ids}
                best = max(map(sum,rank.values()))
                tied = [k for k in ids if sum(rank[k])==best]
                ties[method] += int(i>=2 and len(tied)>1)
                pick = max(tied,key=lambda k:dict(first=-k,last=k,hits=rank[k][0],error=rank[k][1])[method])
                keep.append([pick] if i>=2 else ids)
            # Use only scores for candidates actually chosen by this branch.
            all_late = case["arms"]["full"]["late"]
            late = [[v if k==old[j] or k in keep[j] else None for k,v in enumerate(stage)]
                    for j,stage in enumerate(all_late)]
            rule = r["revise"](frame,late)
            rules[method][h] = rule
            if tuple(rule) not in cache:
                cache[tuple(rule)] = e["contest"](t["Hotel"](groups,month,h),rule)[1]
            pred[method] = cache[tuple(rule)]
        check(digest(pred["first"])==case["arms"]["fixed1"]["receipt"]["lock"])
        pending.append((month,h,pred))
    print("Prediction digest",digest(pending))
    baseline = read(folder,"results")["grades"]
    for method in methods:
        hits,error,n = 0,0,0
        for i,(month,h,pred) in enumerate(pending):
            y = t["build"](groups[month],h,month,True)
            grade = p["t"]["grade"](y,pred[method])
            hits += grade["hits_micro"]-baseline[i]["frozen"]["hits_micro"]
            error += baseline[i]["frozen"]["error"]-grade["error"]
            n += len(y)
        print(method,ties[method],hits/1e6,error/n/1e10)


if __name__=="__main__":
    run(*map(Path,sys.argv[1:]))
