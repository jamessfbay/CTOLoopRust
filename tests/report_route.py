"""Report unit costs, business deltas, and locked replay demand."""
from pathlib import Path
import runpy
import sys

z = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/route_trial.py"))
arms, read, check, digest = (z[k] for k in ("arms","read","check","digest"))


def read_trial(folder):
    cfg = read(folder,"plan")
    cases = [read(folder,f"case-{i}") for i in range(6)]
    plans = [v for j in range(3) for v in read(folder,f"plan-{j}")]
    check(all(c["selection"]==digest(s) for c,s in zip(cases,plans,strict=True)))
    results = read(folder,"results")
    check(digest([cfg,list(map(digest,cases))])==results["freeze"]==read(folder,"freeze"))
    return cases,plans,results["grades"]


def stats(folder):
    cases,plans,grades = read_trial(folder)
    base = [g["frozen"][1] for g in grades]
    n = sum(v["n"] for v in base)
    print(folder,"N",n,"slots",sum(v["slots"] for v in base),"frozen hits",sum(v["hits_micro"] for v in base)/1e6,
          "brier",sum(v["error"] for v in base)/n/1e10)
    for a in arms:
        cost = 0
        gain,err,better,worse,prompts,candidates = 0,0,0,0,0,0
        changes,paired = [],[]
        for idx,(case,plan,g) in enumerate(zip(cases,plans,grades,strict=True)):
            data = case["arms"][a]
            if a!="frozen":
                prompts += 6*len(plan[a]["demand"])
                candidates += sum(map(len,plan[a]["chosen"]))
            receipt = data["receipt"]
            cost += sum(row[-1] for row in data["costs"]+receipt["review"]["raw"]["costs"]+receipt["evaluation"])
            parent,v = g[a]
            b = base[idx]
            gain += v["hits_micro"]-b["hits_micro"]
            err += b["error"]-v["error"]
            if b!=v:
                changes.append((idx,(v["hits_micro"]-b["hits_micro"])/1e6,round((b["error"]-v["error"])/v["n"]/1e10,8)))
            h,d = v["hits_micro"]-parent["hits_micro"],parent["error"]-v["error"]
            better += min(h,d)>0
            worse += max(h,d)<0
            if h or d:
                paired.append((idx,h/1e6,round(d/v["n"]/1e10,8)))
        print(a,gain/1e6,round(err/n/1e10,9),cost,prompts,candidates,better,worse,changes,paired)


if __name__=="__main__":
    for folder in sys.argv[1:]:
        stats(Path(folder))
