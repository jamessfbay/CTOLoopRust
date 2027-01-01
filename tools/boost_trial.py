"""Compare equal numbers of steps on short and expanded fitting windows."""
from hashlib import sha256
from pathlib import Path
import runpy
import sys
from types import SimpleNamespace

here = Path(__file__).resolve()
a = runpy.run_path(str(here.with_name("shift_trial.py")))
f,trial,pin,encode,check = (a[k] for k in ("f","trial","pin","encode","check"))
worker = a["worker"].with_name("kee-boost")
review = trial.load("NOX/tools/operations/boost_review.py")
audit = runpy.run_path(str(here.parents[1]/"tests/check_shift.py"))


def histories(blocks,jobs):
    fit,tune,first,second,query = blocks
    def raw(rows):
        return [(list(x.values()),y) for x,y in rows]
    p = f["p"]["inputs"](raw(fit),raw(tune),[x for x,y in raw(first+second+query)])
    short = [(row["x"],y) for row,y in jobs[0]["fit"]]
    check([x for x,y in short]==p["queries"][:len(short)])
    xs = p["queries"][len(short):]
    for job in jobs:
        check(xs==[r["x"] for r,y in job["tune"]]+[r["x"] for r in job["queries"]])
    return {"short":short,"long":p["train"]+p["tune"]+short},xs


def replay(name,blocks,days,groups,log):
    jobs,ys = f["prepare"](name,log,None,blocks)
    windows,xs = histories(blocks,jobs)
    keys = {g:i for i,g in enumerate(sorted(set(groups)))}
    predictions = {"base":[([r["score"] for r in j["queries"]],False) for j in jobs]}
    costs,choices = {},{}
    for window,fit in windows.items():
        request = dict(fit=fit,queries=xs)
        log("train",[window,pin(request)])
        model = f["rust"](worker,request)
        review.verify(request,model)
        log("fitted",pin(model))
        costs[window] = {k:model[k] for k in ("scans","unfolded")}
        proposals = [row["scores"] for row in model["candidates"]]
        choices[window] = []
        for job in jobs:
            req = dict(job,groups=[keys[g] for g in groups],proposals=proposals)
            log("registered",pin(req))
            out = f["rust"](a["worker"],req)
            a["review"].verify(req,out)
            log("locked",pin(out))
            row = out["previous"]
            choices[window].append(row["choices"])
            for mode,scores,choice in zip(a["levels"],row["scores"],row["choices"],strict=True):
                predictions.setdefault(window+"_"+mode,[]).append((scores,choice is not None))
    log("batch",[name,pin(predictions),pin(days)])
    batch = [SimpleNamespace(day=d,label=y) for d,y in zip(days,ys,strict=True)]
    metrics = {}
    for key,records in predictions.items():
        values = []
        for scores,changed in records:
            h,e = f["ed"]["measure"](batch,scores)
            values.append(dict(hits=int(h*1000000),error=e))
        metrics[key] = dict(**f["summary"](values,len(ys)),changed=sum(v for _,v in records))
    log("graded",[name,pin(metrics)])
    return dict(metrics=metrics,n=len(ys),scans=costs,choices=choices)


def experiment(prior,log):
    old = audit["verify"](prior)
    versions = dict(old["plan"]["versions"])
    for path in (here,Path(review.__file__),worker.parents[2]/"src/bin/kee-boost.rs"):
        versions[str(path.relative_to(trial.ROOT))] = sha256(path.read_bytes()).hexdigest()
    plan = dict(versions=versions,prior=pin(old),steps=24,penalties=[4,32,256],
                levels=a["levels"],periods=a["booking"].PERIODS)
    log("plan",pin(plan))
    binaries = [worker,a["worker"],f["u"]["worker"],f["p"]["worker"],f["u"]["api"]["binary"]]
    log("workers",{str(p.relative_to(trial.ROOT)):sha256(p.read_bytes()).hexdigest() for p in binaries})
    records = {}
    for name,blocks,days,groups in a["tasks"]():
        record = replay(name,blocks,days,groups,log)
        check(record["metrics"]["base"]==old["records"][name]["metrics"]["base"])
        records[name] = record
        print("Checked",name,record["n"],flush=True)
    return dict(plan=plan,records=records,decision="hold",accepted_generations=0,
                production_authorized=False,l5_verified=False)


if __name__=="__main__":
    prior,folder = map(Path,sys.argv[1:])
    with (folder/"events.jsonl").open("xb") as out:
        def log(k,v):
            out.write(encode([k,v])+b"\n")
            out.flush()
        result = experiment(prior,log)
        log("report",pin(result))
        with (folder/"report.json").open("xb") as report:
            report.write(encode(result)+b"\n")
