"""Offline editor study. All target queries are label-free at the worker boundary."""
from bisect import bisect_left
from collections import defaultdict
from hashlib import sha256
from itertools import combinations, permutations
import json
from pathlib import Path
import runpy
import subprocess
import sys

here = Path(__file__).resolve()
api = runpy.run_path(str(here.with_name("synthesis_trial.py")))
trial,booking = api["trial"],api["booking"]
worker = api["binary"].with_name("kee-portfolio")
pin,encode = trial.pin,trial.encode
review = trial.load("NOX/tools/operations/portfolio_review.py")
operations = trial.load("PERFIT-Bench/operations_data.py")
shopper = trial.load("PERFIT-Bench/shopper_data.py")
sys.modules["operations_data"] = operations
ops = trial.load("PERFIT-Bench/operations_trial.py")
sources = ("bank","churn","shoppers")


def inputs(train,tune,query):
    columns = [sorted(v) for v in zip(*(x for x,y in train),strict=True)]
    cuts = [[c[(len(c)*j-1)//8] for j in range(1,8)] for c in columns]
    def project(x):
        return [bisect_left(t,v) for t,v in zip(cuts,x,strict=True)]
    return dict(train=[(project(x),y) for x,y in train],tune=[(project(x),y) for x,y in tune],
                queries=list(map(project,query)))


def measure(batch,scores,tiebreak=None):
    if len(scores)!=len(batch) or not batch:
        raise ValueError("alignment")
    if tiebreak is None:
        tiebreak = [0]*len(batch)
    by_day = defaultdict(list)
    square = 0
    for r,v,tie in zip(batch,scores,tiebreak,strict=True):
        square += (10000*r.label-v)**2
        by_day[r.day].append(((v,tie),r.label))
    hits,slots = 0.,0
    for entries in by_day.values():
        take = len(entries)//10
        if take:
            cutoff = sorted(entries,reverse=True)[take-1][0]
            sure = [y for p,y in entries if p>cutoff]
            ties = [y for p,y in entries if p==cutoff]
            hits += sum(sure)+(take-len(sure))*sum(ties)/len(ties)
            slots += take
    return dict(hits=hits,error=square,n=len(batch),slots=slots)


def invoke(data,ref,history,budget,log,diverse=False):
    request = dict(**data,history=history,budget=budget,diverse=diverse)
    raw = encode(request)
    log("request",sha256(raw).hexdigest())
    reply = json.loads(subprocess.check_output([worker],input=raw,timeout=30,env={}))
    log("prediction",pin(reply))
    review.verify(ref,history,budget,reply,diverse)
    log("verified",pin(reply))
    return reply


def source_task(name):
    if name not in sources:
        raise ValueError("unknown domain")
    train,tune,_ = shopper.load() if name=="shoppers" else ops.split(name,operations.load(name))
    def build(rows):
        return [(list(x.values()),y) for x,y in rows]
    return inputs(build(train),build(tune),[])


def hotel(data,month):
    _,batch = booking.split(data,month)
    train,tune = booking.split(data,month-4)
    keys = [{r.source for r in block} for block in (train,tune,batch)]
    if any(x&y for x,y in combinations(keys,2)):
        raise ValueError("profile overlap")
    def x(r):
        return [r.features[i] for i in (0,3,4,5,6,7,8)]
    return inputs([(x(r),r.label) for r in train],[(x(r),r.label) for r in tune],
                  [x(r) for r in batch]),batch


def summarize(rows):
    n = sum(r["n"] for r in rows)
    return dict(n=n,hits=sum(r["hits"] for r in rows),slots=sum(r["slots"] for r in rows),
                brier=sum(r["error"] for r in rows)/(100000000*n))


def sensitivity(months,history,diverse=False):
    def aggregate(ids):
        return summarize([m["outcomes"][min(ids,key=lambda i:(m["loss"][i],i))] for m in months])
    ceiling = aggregate(range(12))
    uniform = [aggregate(ids) for ids in combinations(range(12),3)]
    grid = {}
    for path in permutations(range(3)):
        chain = [history[i] for i in path]
        grid["-".join(sources[i] for i in path)] = [
            aggregate(review.order(chain[:j],diverse)[:3]) for j in range(4)]
    return dict(full=ceiling,mean_uniform={k:sum(v[k] for v in uniform)/len(uniform)
                for k in ("hits","brier")},orders=grid)


def racing(past,month):
    # Two consecutive mature, informative comparisons must agree before
    # skipping proposals. A single-arm run supplies no comparative feedback.
    prior = [past[k] for k in sorted(past) if k+4<=month]
    evidence = [r["comparisons"] for r in prior if any(r["comparisons"])]
    skip = (len(prior)>=2 and all(max(r["comparisons"])==2 for r in prior[-2:])
            and prior[-1]["chosen"]==prior[-2]["chosen"])
    return evidence,1 if skip else 3


def experiment(log):
    plan = dict(domains=sources,hotel=booking.SOURCE,archives={**operations.DIGESTS,"shoppers":shopper.SHA256},
                versions=dict(trial.VERSIONS),budget=3,months=booking.PERIODS,
                frozen=review.FROZEN,loss="Brier",holdout="none: previously used development data")
    for path in (here,here.with_name("synthesis_trial.py"),here.with_name("contrast_trial.py"),
                 trial.ROOT/"LLM-KEE/src/bin/kee-portfolio.rs",trial.ROOT/"LLM-KEE/src/bin/kee-synthesize.rs"):
        plan["versions"][str(path.relative_to(trial.ROOT))] = sha256(path.read_bytes()).hexdigest()
    log("plan",pin(plan))
    log("binary",[sha256(w.read_bytes()).hexdigest() for w in (worker,api["binary"])])
    history = []
    source_work = 0
    for name in sources:
        data = source_task(name)
        out = invoke(data,review.reference(**data),history,12,log)
        history.append(out["feedback"])
        source_work += len(data["tune"])*12*out["pairs"]
        log("revision",[name,pin(history),review.order(history)])
    data = booking.load()
    months,local = [],{}
    racers = {"race_local":{},"race_transfer":{}}
    for month in booking.PERIODS:
        payload,batch = hotel(data,month)
        # Only older calibration feedback can enter these two controls.
        memory = [local[m] for m in sorted(local) if m+4<=month]
        arms = {"g"+str(i):history[:i] for i in range(4)}
        arms.update(local=memory,combined=history+memory,reverse=[[-v for v in row] for row in history])
        arms.update({"diverse"+str(i):history[:i] for i in range(1,4)})
        arms.update(single=history,first=[],local_first=memory)
        budgets = {name:1 if name in ("single","first","local_first") else 3 for name in arms}
        for name,past in racers.items():
            votes,budgets[name] = racing(past,month)
            arms[name] = (history if name=="race_transfer" else [])+votes
        log("locked",[month,pin(payload),pin(arms),budgets])
        ref = review.reference(**payload)
        decisions = {}
        for name,prior in arms.items():
            budget = budgets[name]
            out = invoke(payload,ref,prior,budget,log,name.startswith("diverse"))
            if name in racers:
                racers[name][month] = dict(comparisons=out["comparisons"],chosen=out["chosen"])
            decisions[name] = dict(candidates=out["orders"][-1][:budget],chosen=out["chosen"])
        audit = invoke(payload,ref,[],12,log)
        local[month] = audit["feedback"]
        train,tune = booking.split(data,month-4)
        def labelled(rows):
            return [(api["hotel_bits"](r),r.label) for r in rows]
        old = api["run_worker"](labelled(train),labelled(tune),[api["hotel_bits"](r) for r in batch],
                                api["cold"],log)
        anchor = [10*p for p in old["scores"]]
        log("locked_predictions",pin([decisions,anchor]))
        outcomes = [measure(batch,s) for s in audit["scores"]]
        for row in decisions.values():
            row.update(outcomes[row["chosen"]])
            adjusted = [(3*a+b)//4 for a,b in zip(anchor,audit["scores"][row["chosen"]],strict=True)]
            row["blend"] = measure(batch,adjusted)
            row["ties"] = measure(batch,anchor,audit["scores"][row["chosen"]])
        checks = audit["pairs"]*(len(payload["tune"])+len(batch))
        months.append(dict(anchor=measure(batch,anchor),anchor_checks=old["feature_checks"],date=str(booking.start(month)),loss=audit["losses"],decisions=decisions,
                           checks_per_method=checks,training_pairs=audit["pairs"]*len(payload["train"]),
                           outcomes=outcomes))
        log("scored",pin(months[-1]))
    summary = {name:summarize([m["decisions"][name] for m in months]) for name in arms}
    blends = {name:summarize([m["decisions"][name]["blend"] for m in months]) for name in arms}
    ties = {name:summarize([m["decisions"][name]["ties"] for m in months]) for name in arms}
    return dict(ties=ties,anchor=summarize([m["anchor"] for m in months]),blends=blends,
                diversity=sensitivity(months,history,True),plan=plan,history=history,months=months,summary=summary,sensitivity=sensitivity(months,history),
                source_method_pairs=source_work,per_arm_method_pairs={name:sum(len(m["decisions"][name]["candidates"])*m["checks_per_method"] for m in months) for name in arms},
                all_target_method_pairs=sum((sum(len(v["candidates"]) for v in m["decisions"].values())+12)*m["checks_per_method"] for m in months),
                decision="hold",accepted_generations=0,l5_verified=False,production_authorized=False)


if __name__=="__main__":
    with Path(sys.argv[1]).open("xb") as stream:
        def log(name,value):
            stream.write(encode([name,value])+b"\n")
            stream.flush()
        report = experiment(log)
        log("report",pin(report))
        print(encode(report).decode())
