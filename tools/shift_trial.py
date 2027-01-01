"""Development replay of two fixed finalists and historical admission rules."""
from hashlib import sha256
from pathlib import Path
from types import SimpleNamespace
import json
import runpy
import sys

here = Path(__file__).resolve()
f = runpy.run_path(str(here.with_name("feature_trial.py")))
trial,pin,encode,check = (f[k] for k in ("trial","pin","encode","check"))
review = trial.load("NOX/tools/operations/shift_review.py")
booking = f["u"]["booking"]
worker = f["binary"].with_name("kee-shift")
finalists = ((1,6,7),(6,7,13))
levels = ("loss","joint","stable")


def hotel(data,month):
    mature,batch = booking.split(data,month)
    # Four-month lag is enforced by booking.split, including actual settlement.
    fit = [r for m in sorted(data) if m<=month-7 for r in data[m]]
    groups = [fit,data[month-6],data[month-5],data[month-4],batch]
    check(sum(groups[:4],[])==mature)
    keys = [{r.source for r in rows} for rows in groups]
    check(all(keys) and sum(map(len,keys))==len(set.union(*keys)))
    blocks = [[(dict(enumerate(r.features)),r.label) for r in rows] for rows in groups]
    return blocks,[r.day for r in batch],[r.day for r in groups[3]]


def tasks():
    for name in ("hillstrom","orange"):
        blocks = f["parts"](name)
        yield name,blocks,[0]*len(blocks[-1]),[0]*len(blocks[3])
    rows = f["panel"].load(trial.base,f["YEARS"])
    for y in f["YEARS"]:
        blocks,weeks = f["disclosure"](rows,y)
        group = [close for test,k,close,*_ in rows if not test and k==2*y-1]
        check(len(group)==len(blocks[3]))
        yield f"formd-{y}",blocks,weeks,group
    data = booking.load()
    for m in booking.PERIODS:
        yield f"hotel-{m}",*hotel(data,m)


def predictions(job,groups,log):
    keys = {g:i for i,g in enumerate(sorted(set(groups)))}
    groups = [keys[g] for g in groups]
    m = len(job["tune"])
    base = [r["score"] for r in job["queries"]]
    scores = {"base":(base,False)}
    audit = {}
    for slate in finalists:
        name = "-".join(map(str,slate))
        # Replay the same feature table on historical tune rows to recover
        # per-observation paired losses. Never send evaluation labels.
        req = dict(job,recipes=slate,queries=[r for r,y in job["tune"]]+job["queries"])
        log("slate",[slate,pin(req)])
        old = f["rust"](f["binary"],req)
        f["review"].verify(req,old)
        payload = dict(job,groups=groups,proposals=[t["scores"] for t in old["trials"]])
        log("registered",pin(payload))
        new = f["rust"](worker,payload)
        review.verify(payload,new)
        log("locked",pin(new))
        choice = new["previous"]["choices"][0]
        check(old["selected"]==(None if choice is None else slate[choice]))
        for k,source in ((name,"previous"),("add","additive")):
            row = new[source]
            for level,pred,idx in zip(levels,row["scores"],row["choices"],strict=True):
                key = k+"_"+level
                entry = (pred,idx is not None)
                check(scores.setdefault(key,entry)==entry)
            detail = dict(evidence=row["evidence"],choices=row["choices"])
            check(audit.setdefault(k,detail)==detail)
    return scores,audit


def replay(name,blocks,days,groups,log):
    jobs,ys = f["prepare"](name,log,None,blocks)
    locked = [predictions(j,groups,log) for j in jobs]
    log("batch",[name,pin(locked),pin(days)])
    batch = [SimpleNamespace(day=d,label=y) for d,y in zip(days,ys,strict=True)]
    scored = {}
    for method in locked[0][0]:
        results = []
        for predictions_by_method,_ in locked:
            pred,changed = predictions_by_method[method]
            h,e = f["ed"]["measure"](batch,pred)
            results.append(dict(hits=int(h*1000000),error=e,changed=changed))
        scored[method] = dict(**f["summary"](results,len(batch)),
                              changed=sum(r["changed"] for r in results))
    log("graded",[name,pin(scored)])
    return dict(n=len(batch),metrics=scored,audit=[a for _,a in locked])


def experiment(prior,log):
    verify = runpy.run_path(str(here.parents[1]/"tests/check_features.py"))["verify"]
    old = verify(prior)
    archive = old["lineages"]["archive"]
    check(sorted(set(tuple(r["path"][-1]) for r in archive.values()))==list(finalists))
    files = [here,worker.parents[2]/"src/bin/kee-shift.rs",Path(review.__file__)]
    versions = {str(p.relative_to(trial.ROOT)):sha256(p.read_bytes()).hexdigest() for p in files}
    plan = dict(versions=versions,prior=pin(old),finalists=finalists,levels=levels,
                periods=booking.PERIODS,lag=4,starts=f["ed"]["STARTS"])
    log("plan",pin(plan))
    binaries = [worker,f["binary"],f["u"]["worker"],f["p"]["worker"],f["u"]["api"]["binary"]]
    log("workers",{str(p.relative_to(trial.ROOT)):sha256(p.read_bytes()).hexdigest() for p in binaries})
    records = {}
    for name,blocks,days,groups in tasks():
        record = replay(name,blocks,days,groups,log)
        scores = record["metrics"]
        if name in old["targets"]:
            check({k:scores["base"][k] for k in ("hits","brier")}==old["baselines"][name]["unchanged"])
            for key,path in archive.items():
                metric = "-".join(map(str,path["path"][-1]))+"_loss"
                expected = old["targets"][name]["archive"][key][-1]
                check(all(expected[k]==v for k,v in scores[metric].items()))
        records[name] = record
        print("Checked",name,record["n"],flush=True)
    return dict(plan=plan,records=records,decision="hold",accepted_generations=0,
                l5_verified=False,production_authorized=False)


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
