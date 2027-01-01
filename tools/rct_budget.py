"""Offline targeting at fixed contact capacity. Keep test outcomes out of both Rust jobs."""
from collections import Counter
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile
from time import perf_counter_ns
import numpy as np

here = Path(__file__).resolve()
root = here.parents[2]
bench = root/"PERFIT-Bench"
sys.path.insert(0,str(bench))
import email_trial as email
import retention_trial as phone
import retention_data
from email_trial import digest

worker = root/"LLM-KEE/target/release/kee-budget"
gates = root/"NOX/tools/operations"
caps = (1,4,16,64)
fractions = (25,50,100)
seeds = (0,1,2,3)
names = ("recency<=3","recency<=6","history_cents>=10000","history_cents>=30000",
         "mens==1","womens==1","newbie==1")


def require(ok):
    if not ok:
        raise ValueError("RCT replay mismatch")


def job(**req):
    data = json.dumps(req,separators=(",",":"),allow_nan=False).encode()
    return json.loads(subprocess.check_output([worker],env={},input=data,timeout=30))


def features(case, group):
    def bits(values):
        return sum(int(flag)<<i for i,flag in enumerate(values))
    if case=="email":
        return [bits([f["recency"]<=3,f["recency"]<=6,f["history_cents"]>=10000,
                      f["history_cents"]>=30000,f["mens"],f["womens"],f["newbie"]])
                for _,(f,*_) in group]
    return [bits([z>0 for z in x[:7]]) for x,_,_ in group]


def targets(case, group):
    if case=="email":
        return [3*round(row[2]*100)*((row[1]=="men")-(row[1]=="none")) for _,row in group]
    counts = Counter(t for _,t,_ in group)
    require(min(counts[0],counts[1])>0)
    return [round((1-2*t)*y*len(group)*1_000_000/counts[t]) for _,t,y in group]


def split(case):
    if case=="email":
        parts = email.partition(email.hillstrom_data.load())
        return [sorted(part,key=lambda r:digest(["email-tie-v1",r[0]])) for part in parts]
    fit,test = phone.partition(retention_data.load())
    return [sorted(part,key=lambda r:digest(["orange-tie-v1",r[0]]))
            for part in (fit[:3965],fit[3965:],test)]


def order(seed):
    return [127]+sorted(range(1,127),key=lambda k:digest(["mask-v1",seed,k]))[:max(caps)-1]


def matrix(bits):
    return (np.asarray(bits)[:,None]>>np.arange(7))&1


def verify(train,valid,divisor,masks,reply):
    # Independent replay of every training weight and validation choice.
    tx,ty = np.asarray(train).T
    vx,vy = np.asarray(valid).T
    base = []
    for column in matrix(tx).T:
        a,b = ty[column==1],ty[column==0]
        base.append(int(a.mean())-int(b.mean()) if min(len(a),len(b))>=30 else 0)
    mat = matrix(vx)
    best = None
    unique = set()
    for j,(mask,r) in enumerate(zip(masks,reply,strict=True)):
        w = [v if mask&(1<<k) else 0 for k,v in enumerate(base)]
        ix = np.argsort(-(mat@w),kind="stable")[:len(vy)//divisor]
        total = int(vy[ix].sum())
        if best is None or total>best:
            best,winner = total,j
        require(r==dict(mask=mask,weights=w,total=total,winner=winner))
        unique.add(tuple(sorted(ix.tolist())))
        r["unique"] = len(unique)


def score(case,test,ids):
    n,k = len(test),len(ids)
    selected = set(ids)
    require(len(selected)==k and min(ids)>=0 and max(ids)<n)
    if case=="email":
        pick = {i:"men" for i in ids}
        report = email.measure(test,pick,"men")
        report.update(counts=dict(Counter(r[1] for _,r in test)))
    else:
        def counts(subset):
            return {key:sum(test[i][1]==t for i in subset) for t,key in enumerate(phone.ARMS)}
        def churn(subset):
            return {key:sum(test[i][1]==t and test[i][2] for i in subset) for t,key in enumerate(phone.ARMS)}
        weights = [n/k if i in selected else 0. for i in range(n)]
        report = dict(n=n,slots=k,metric="retained_2m",counts=counts(ids),churns=churn(ids),
                      arm_counts=counts(range(n)),arm_churns=churn(range(n)),
                      absolute=phone.contrast(test,weights),random=phone.contrast(test,[1.]*n),
                      advantage=phone.contrast(test,[w-1 for w in weights]))
    report.update(dataset_verified=True,split_disjoint=True,production_authorized=False)
    gate = email.component(gates/("email_gate.py" if case=="email" else "retention_gate.py"))
    return dict(report=report,gate=gate.evaluate(report))


def paired(case,test,ids,baseline):
    a,b = set(ids),set(baseline)
    weights = [((i in a)-(i in b))*len(test)/len(a) for i in range(len(test))]
    if case=="retention":
        return phone.contrast(test,weights)
    return email.interval([email.contrast(row,"men","spend")*w for (_,row),w in zip(test,weights,strict=True)])


def prepare(case,timings):
    train,valid,test = split(case)
    divisor = 10 if case=="email" else 5
    # Order by a label-free hash before prefix sampling. Every budget uses the same evaluation set.
    valid_rows = list(zip(features(case,valid),targets(case,valid),strict=True))
    inputs = features(case,test)
    mat = matrix(inputs)
    plans,pending = [],[]
    for fraction in fractions:
        rows = train[:len(train)*fraction//100]
        training = list(zip(features(case,rows),targets(case,rows),strict=True))
        for seed in seeds:
            masks = order(seed)
            # Actually rerun each cap, including parsing and process launch. Alternate
            # budget order across seeds. Check that larger caps preserve every prefix.
            runs = {}
            for cap in (caps if seed%2==0 else reversed(caps)):
                start = perf_counter_ns()
                runs[cap] = job(kind="fit",train=training,valid=valid_rows,order=masks[:cap],divisor=divisor)
                elapsed = perf_counter_ns()-start
                timings.append(dict(case=case,fraction=fraction,seed=seed,cap=cap,fit_search_ns=elapsed))
            trials = runs[max(caps)]
            require(all(runs[cap]==trials[:cap] for cap in caps))
            verify(training,valid_rows,divisor,masks,trials)
            for cap in caps:
                last = trials[cap-1]
                rule = trials[last["winner"]]
                weights = rule["weights"]
                ids = job(kind="rank",bits=inputs,weights=weights,divisor=divisor)
                require(ids==np.argsort(-(mat@weights),kind="stable")[:len(test)//divisor].tolist())
                if cap==1:
                    baseline = ids
                plan = dict(case=case,seed=seed,fraction=fraction,cap=cap,
                            train=len(rows),valid=len(valid),tested=cap,distinct=last["unique"],
                            validation_rows=cap*len(valid),candidates=digest(trials[:cap]),
                            choice=last["winner"],frozen=digest(ids),rule_hash=digest(weights))
                # Do not export Orange customer data, contact lists or fitted rules.
                if case=="email":
                    plan["weights"] = weights
                plans.append(plan)
                pending.append((plan,ids,baseline))
    return plans,pending,test


def run(out):
    def save(name,body):
        with (out/name).open("x") as f:
            json.dump(body,f,sort_keys=True,allow_nan=False,indent=2)
    sources = [here,worker,root/"LLM-KEE/src/bin/kee-budget.rs",gates/"email_gate.py",
               gates/"retention_gate.py",*[Path(m.__file__) for m in (email,phone,email.hillstrom_data,retention_data)]]
    plan = dict(protocol="rct-budget-v1",caps=caps,fractions=fractions,seeds=seeds,primary_seed=0,
                email_predicates=names,retention_predicates="PC1..PC7>0",
                data=[email.hillstrom_data.SHA256,retention_data.SHA256],
                sources={f.name:hashlib.sha256(f.read_bytes()).hexdigest() for f in sources})
    save("plan.json",plan)
    timings = []
    cases = {case:prepare(case,timings) for case in ("email","retention")}
    save("timing.json",timings)
    locked = {case:values[0] for case,values in cases.items()}
    frozen = digest([plan,locked])
    save("freeze.json",dict(frozen=frozen,locked=locked))
    results = []
    for case,(_,pending,test) in cases.items():
        for record,ids,base in pending:
            require(digest(ids)==record["frozen"])
            results.append(dict(**record,**score(case,test,ids),vs_one=paired(case,test,ids,base)))
    save("results.json",dict(frozen=frozen,results=results,independent=False,production_authorized=False,
                             l5_verified=False,accepted_generations=0))
    print(frozen,flush=True)


if __name__=="__main__":
    out = Path(tempfile.mkdtemp(prefix="rct-budget.",dir=here.parents[1]/"target"))
    print(out,flush=True)
    run(out)
