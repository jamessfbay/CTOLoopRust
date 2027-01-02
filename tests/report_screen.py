"""Summarize paired outcomes, measuring acquisition separately from execution."""
from pathlib import Path
import runpy
import sys

r = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/screen_trial.py"))
read,digest,check,arms = (r[k] for k in ("read","digest","check","arms"))


def report(source,folder):
    cfg = read(folder,"plan")
    check(cfg==r["plan"](source))
    cases = [read(folder,f"case-{i}") for i in range(6)]
    seal = digest([cfg,list(map(digest,cases))])
    results = read(folder,"results")
    check(results["freeze"]==seal==read(folder,"freeze"))
    rows = results["grades"]
    print("Qwen",read(source,"timing"),"Cases",sum(row["full"]["n"] for row in rows))
    for a in arms:
        samples = [case["arms"][a] for case in cases]
        cost = [sum(v[-1] for v in z["costs"]) for z in samples]
        execution = sum(sum(v[-1] for v in z["receipt"]["review"]["raw"]["costs"]+z["receipt"]["evaluation"])
                        for z in samples)
        changes = []
        for i,row in enumerate(rows):
            s,v = row[a],row["frozen"]
            changes.append((s["hits_micro"]-v["hits_micro"],v["error"]-s["error"]))
        n = sum(row[a]["n"] for row in rows)
        hits = sum(h for h,_ in changes)/1e6
        drop = sum(v for _,v in changes)/n/1e10
        exact = sum(case["arms"][a]["receipt"]["lock"]==case["arms"]["full"]["receipt"]["lock"]
                    for case in cases[2:])
        matches = sum(case["arms"][a]["receipt"]["rule"]==case["arms"]["full"]["receipt"]["rule"]
                      for case in cases[2:])
        time = sum(seconds for arm,seconds in read(folder,"timing")["screen"] if arm==a)
        print(a,"acq",sum(cost),"warm",sum(cost[2:]),"exec",execution,
              "hits",hits,"drop",round(drop,9),"same pred,rule",exact,matches,
              "screen_s",round(time,3),"changes",[(i,h/1e6,v) for i,(h,v) in enumerate(changes) if h or v])


if __name__=="__main__":
    report(*map(Path,sys.argv[1:]))
