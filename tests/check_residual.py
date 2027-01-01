"""Check recorded paired results and summarize a local work proxy, never a paid cost."""
import json
from pathlib import Path
import runpy
import sys

trial = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/residual_trial.py"))
api,check,digest = [trial[k] for k in ("api","check","digest")]


def analyze(folder, train):
    def read(name):
        return json.loads((folder/(name+".json")).read_bytes())

    f,r,c,s,clock = map(read,("frozen","review","reset","stress","times"))
    check(f["plan"]==trial["plan"]() and all(v["frozen"]==digest(f) for v in (r,c,s)))
    check(all(v["production_authorized"] is False for v in (f,r,c,s)))
    check(all(v["l5_verified"] is False and v["accepted_generations"]==0 for v in (f,r)))
    check(r["decision"]=="hold" and s["development_only"] is c["development_only"] is True)
    kinds = ["Fit","Fit","Expand","Fit","Fit","Fit"]*3
    check([k for k,v in clock if type(v) is int and v>0]==kinds)
    check(len(s["results"])==12)
    parent = f["plan"]["baseline"]
    summary = []
    for j,(year,rec,result,control) in enumerate(zip(api["YEARS"],f["rounds"],r["results"],c["results"],strict=True)):
        check(year==rec["year"]==result["year"]==control["year"])
        check(rec["programs"][0]==parent and control["programs"][0]==f["plan"]["baseline"])
        idx = rec["selected"]
        check(idx==result["selected"] and len(rec["programs"])==len(control["programs"])==7)
        parent = rec["programs"][idx]
        grade = result["scores"][idx]
        delta = api["review"].contrast(result["scores"][0],grade)
        check(result["against_parent"][idx]==delta)
        check(api["review"].contrast(control["grade"],grade)==control["inherited_minus_reset"])
        wins = []
        for k,panel in enumerate(s["results"][4*j:4*j+4],1):
            check(panel["year"]==year and panel["quarters"]==k)
            trials = panel["trials"]
            check([t["offset"] for t in trials]==list(range(4 if k<4 else 1)))
            check(sum(t["train_count"] for t in trials)==rec["train_count"]*(k if k<4 else 1))
            if k==4:
                check(trials[0]["contrast"]==delta)
            wins.append(sum(t["contrast"]["both"] for t in trials))
        # Each program fits six consecutive residuals using eleven candidate
        # grouping fields per step. Include all branches, even rejected ones.
        end = year*2
        rows = sum(len(api["past"](train,t))*copies for t,copies in
                   zip(range(end-4,end+1),(1,1,7,7,8),strict=True))
        # The worker caches exact prefixes within one request only.
        branches = [[rec["programs"][0]]]*2 + [rec["programs"]]*2 + [[*rec["programs"],f["plan"]["baseline"]]]
        scans = 0
        for period,programs in zip(range(end-4,end+1),branches,strict=True):
            unique = {digest(p[:depth]) for p in programs for depth in range(1,7)}
            scans += 11*len(unique)*len(api["past"](train,period))
        units = rows*6*11
        proxy = delta["hit_delta_micro"]/units
        summary.append(dict(year=year,nominal=units,after_sharing=scans,hits_per_million=proxy,
                            hits_per_million_after_sharing=delta["hit_delta_micro"]/scans,
                            per_case=proxy/grade["n"],wins=wins))
    return summary,digest([f,r,c,s])


if __name__=="__main__":
    train,_ = api["collect"](api["panel"].load(api["base"],api["YEARS"]))
    first,*rest = map(Path,sys.argv[1:])
    results = analyze(first,train)
    for path in rest:
        check(analyze(path,train)==results)
    print("Identical local reports:",len(rest)+1)
    for row in results[0]:
        print(row)
    print("Local work proxy only. No paid cost or independent acceptance.")
