"""Fixed-size Rust portfolios. Cache individual sources, then freeze before transfer."""
from hashlib import sha256
from itertools import product, permutations
import json
from pathlib import Path
import runpy
import sys
from types import SimpleNamespace

here = Path(__file__).resolve()
b = runpy.run_path(str(here.with_name("boost_trial.py")))
a,f,pin,check,encode = (b[k] for k in ("a","f","pin","check","encode"))
review = b["trial"].load("NOX/tools/operations/policy_review.py")
worker = b["worker"].with_name("kee-policy")
rules = list(product(range(3),repeat=3))
base = (0,0,0)
sources = ("bank","churn","shoppers")


def run_model(fit,xs,slate,log):
    req = dict(policy=[rules[i] for i in slate],fit=fit,queries=xs)
    log("register",[slate,pin(req)])
    out = f["rust"](worker,req)
    check(review.oracle(req)==out)
    if slate==base:
        check(out==f["rust"](b["worker"],dict(fit=fit,queries=xs)))
    log("model",[pin(out),out["scans"]])
    return out


def select(job,pool,group):
    req = dict(job,groups=group,proposals=pool)
    result = f["rust"](a["worker"],req)
    a["review"].verify(req,result)
    return result["previous"]


def measure(batch,scores):
    hits,error = f["ed"]["measure"](batch,scores)
    return int(hits*1000000),error


def source(name,prior,log):
    blocks = f["parts"](name)
    jobs,ys = f["prepare"](name,log,prior,blocks)
    windows,xs = b["histories"](blocks,jobs)
    fit = windows["long"]
    batch = [SimpleNamespace(day=0,label=y) for y in ys]
    m = len(jobs[0]["tune"])
    history = blocks[0]+blocks[1]+blocks[2]
    profiles = [len({tuple(x.values()) for x,y in block}) for block in (history,blocks[3],blocks[4])]
    # Each slot has its own regularizer. Its historical evidence and
    # predictions are independent of the other two programs.
    records = []
    for i in range(len(rules)):
        model = run_model(fit,xs,(i,i,i),log)
        pool = [v["scores"] for v in model["candidates"]]
        graded = [select(j,pool,[0]*m) for j in jobs]
        log("locked",pin(graded))
        measurements = [measure(batch,p[m:]) for p in pool]
        records.append(dict(evidence=[g["evidence"] for g in graded],scores=measurements,
                            checks=[measure(batch,g["scores"][1]) for g in graded]))
    original = [measure(batch,[r["score"] for r in j["queries"]]) for j in jobs]
    row = dict(n=len(ys),profiles=profiles,history_rows=len(history),scans=model["scans"],
               original=original,records=records)
    for i,r in enumerate(records):
        check(choose(row,(i,i,i))==r["checks"])
    log("source",[name,pin(row)])
    return row


def choose(row,slate):
    output = []
    for j,prior in enumerate(row["original"]):
        best = 0
        score = prior
        for slot,program in enumerate(slate):
            item = row["records"][program]
            savings,gain,_ = item["evidence"][j][slot]
            if gain>0 and savings>best:
                best,score = savings,item["scores"][slot]
        output.append(score)
    return output


def total(rows):
    return tuple(map(sum,zip(*rows,strict=True)))


def better(parent,child):
    deltas = [(b-a,c-d) for (a,c),(b,d) in zip(parent,child,strict=True)]
    return all(min(v)>=0 for v in deltas) and any(min(v)>0 for v in deltas)


def neighbors(parent):
    for i,old in enumerate(parent):
        for v in range(len(rules)):
            if v!=old:
                yield parent[:i]+(v,)+parent[i+1:]


def learn(order,tables,stats,inherit):
    path,stages = [base],[]
    for depth in (1,2,3):
        names = order[:depth]
        def vector(s):
            return tuple(tables[n][s] for n in names)
        options = list(neighbors(path[-1] if inherit else base))
        passed = [s for s in options if better(vector(path[-1]),vector(s))]
        def priority(s):
            return (-sum(tables[n][s][0]/stats[n]["n"] for n in names),
                    sum(tables[n][s][1]/stats[n]["n"] for n in names),s)
        path.append(min(passed,key=priority,default=path[-1]))
        stages.append(dict(proposals=len(options),passed=len(passed),
                           logical_scans=(len(options)+1)*sum(stats[n]["scans"] for n in names)))
    return dict(path=path,stages=stages)


def capacity(order,tables):
    # Post-hoc reachability. A dead path cannot resume in a later stage.
    frontier = {base}
    counts = []
    for depth in (1,2,3):
        def vector(s):
            return tuple(tables[n][s] for n in order[:depth])
        nxt = set()
        for parent in frontier:
            v = vector(parent)
            nxt.update(s for s in neighbors(parent) if better(v,vector(s)))
        frontier = nxt
        counts.append(len(frontier))
    return counts


def target(name,blocks,days,groups,slates,old,log):
    jobs,ys = f["prepare"](name,log,None,blocks)
    windows,xs = b["histories"](blocks,jobs)
    ids = {g:i for i,g in enumerate(sorted(set(groups)))}
    group = [ids[g] for g in groups]
    batch = [SimpleNamespace(day=d,label=y) for d,y in zip(days,ys,strict=True)]
    results = []
    for slate in slates:
        model = run_model(windows["long"],xs,slate,log)
        check(model["scans"]==old["scans"]["long"]["scans"])
        pool = [v["scores"] for v in model["candidates"]]
        locked = [select(j,pool,group) for j in jobs]
        log("locked",[name,slate,pin(locked)])
        hits,error = total([measure(batch,v["scores"][1]) for v in locked])
        metrics = dict(hits=hits/7000000,brier=error/(7*len(batch)*10**8),
                       changed=sum(v["choices"][1] is not None for v in locked))
        if slate==base:
            check(metrics==old["metrics"]["long_joint"])
        results.append(metrics)
    log("target",[name,pin(results)])
    return dict(n=len(batch),scans=model["scans"],scores=results,original=old["metrics"]["base"])


def experiment(update,boost,log):
    tests = here.parents[1]/"tests"
    runpy.run_path(str(tests/"check_update.py"))["verify"](update)
    prior = json.loads((update/"report.json").read_bytes())
    old = runpy.run_path(str(tests/"check_boost.py"))["verify"](boost)
    versions = dict(old["plan"]["versions"])
    for file in (here,Path(review.__file__),worker.parents[2]/"src/bin/kee-policy.rs"):
        versions[str(file.relative_to(b["trial"].ROOT))]=sha256(file.read_bytes()).hexdigest()
    plan = dict(versions=versions,prior=pin(prior),boost=pin(old),rules=rules,sources=sources,
                orders=list(permutations(sources)),rounds=24,slots=3,selection="joint")
    log("plan",pin(plan))
    binaries = (worker,b["worker"],a["worker"],f["u"]["worker"],f["p"]["worker"],f["u"]["api"]["binary"])
    log("workers",{str(p.relative_to(b["trial"].ROOT)):sha256(p.read_bytes()).hexdigest() for p in binaries})
    stats = {n:source(n,prior,log) for n in sources}
    tables = {n:{s:total(choose(row,s)) for s in product(range(len(rules)),repeat=3)}
              for n,row in stats.items()}
    paths = {mode:{"-".join(o):learn(o,tables,stats,mode=="inherit") for o in plan["orders"]}
             for mode in ("reset","inherit")}
    frozen = sorted({s for arm in paths.values() for row in arm.values() for s in row["path"]})
    log("freeze",pin([paths,frozen]))
    counts = {"-".join(o):capacity(o,tables) for o in plan["orders"]}
    print("Frozen",frozen,"reachable",counts,flush=True)
    targets = {}
    for name,blocks,days,groups in a["tasks"]():
        targets[name] = target(name,blocks,days,groups,frozen,old["records"][name],log)
        print("Checked",name,flush=True)
    return dict(plan=plan,sources=stats,paths=paths,capacity=counts,frozen=frozen,targets=targets,
                decision="hold",accepted_generations=0,l5_verified=False,production_authorized=False)


if __name__=="__main__":
    update,boost,folder = map(Path,sys.argv[1:])
    with (folder/"events.jsonl").open("xb") as journal:
        def log(k,v):
            journal.write(encode([k,v])+b"\n")
            journal.flush()
        result = experiment(update,boost,log)
        log("report",pin(result))
        with (folder/"report.json").open("xb") as report:
            report.write(encode(result)+b"\n")
