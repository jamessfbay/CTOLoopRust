"""Offline residual feature portfolios. Targets cannot participate in editor search."""
from collections import Counter
from hashlib import sha256
from itertools import combinations, permutations
from pathlib import Path
from types import SimpleNamespace
import json
import runpy
import subprocess
import sys

here = Path(__file__).resolve()
ed = runpy.run_path(str(here.with_name("editor_trial.py")))
u,trial,encode,pin = (ed[k] for k in ("u","trial","encode","pin"))
p = u["p"]
hill = trial.load("PERFIT-Bench/hillstrom_data.py")
orange = trial.load("PERFIT-Bench/retention_data.py")
review = trial.load("NOX/tools/operations/feature_review.py")
panel = trial.load("PERFIT-Bench/formd_panel.py")
binary = ed["worker"].with_name("kee-features")
mutator = binary.with_name("kee-revise")
BASE = (0,4,8)
RECIPES = tuple(range(18))
YEARS = (2023,2024,2025)
TARGETS = ("hillstrom","orange")+tuple(f"formd-{y}" for y in YEARS)


def disclosure(rows,year):
    check(year in YEARS and YEARS==panel.DEV)
    train,queries = panel.split(trial.base,rows,year)
    first = 2*(year-4)
    # Use the first four semesters only for category frequencies and bin cuts.
    fit = [r["x"][:10] for r in train if r["cohort"] < first+4]
    counts = list(map(Counter,zip(*fit,strict=True)))
    def project(x):
        return {i:(int(v) if v!="?" else -1) if i in (2,3,4) else counts[i][v]
                for i,v in enumerate(x[:10])}
    blocks = [[] for _ in range(5)]
    for r in train:
        i = r["cohort"]-first
        block = 0 if i<4 else 1 if i<6 else i-4
        blocks[block].append((project(r["x"]),r["y"]))
    blocks[4] = [(project(x),y) for _,_,x,y in queries]
    weeks = [week for week,_,_,_ in queries]
    check(all(blocks) and set(weeks)==set(range(39)))
    return blocks,weeks


def check(ok):
    if not ok:
        raise ValueError("feature replay mismatch")


def parts(name):
    if name=="hillstrom":
        # Original email training and validation groups only. Ignore assignment and spend.
        groups = ([],[])
        for x,_,_,y in hill.load():
            bucket = int(pin(["hillstrom-split-v1",x]),16)%10
            if bucket<8:
                groups[int(bucket>=6)].append((x,y))
        train,validation = groups
    elif name=="orange":
        # Retain the original training half and use only its first ten PCs.
        grouped = {pin(["orange-v1",x]):(dict(enumerate(x[:10])),y) for x,_,y in orange.load()}
        check(len(grouped)==11896)
        source = [grouped[k] for k in sorted(grouped)[:len(grouped)//2]]
        train,validation = [],[]
        for x,y in source:
            (validation if int(pin(["orange-dev",x]),16)%5==0 else train).append((x,y))
    elif name=="shoppers":
        train,validation,_ = p["shopper"].load()
    else:
        check(name in ("bank","churn"))
        train,validation,_ = p["ops"].split(name,p["operations"].load(name))
    if name in ("bank","shoppers"):
        i,j = 3*len(train)//5,4*len(train)//5
        feedback = train[j:]
        return train[:i],train[i:j],feedback[:len(feedback)//2],feedback[len(feedback)//2:],validation
    blocks = ([],[],[])
    for x,y in train:
        b = int(pin(["update-v1",x]),16)%5
        blocks[max(0,b-2)].append((x,y))
    fit,tune,feedback = blocks
    feedback.sort(key=lambda item:pin(item[0]))
    mid = len(feedback)//2
    while mid<len(feedback) and feedback[mid-1][0]==feedback[mid][0]:
        mid+=1
    split = [fit,tune,feedback[:mid],feedback[mid:],validation]
    keys = [{pin(x) for x,y in block} for block in split]
    check(all(keys) and sum(map(len,keys))==len(set.union(*keys)))
    return split


def prepare(name,log,old,blocks=None):
    fit,tune,first,second,validation = parts(name) if blocks is None else blocks
    def raw(rows):
        return [(list(x.values()),y) for x,y in rows]
    payload = p["inputs"](raw(fit),raw(tune),[x for x,y in raw(first+second+validation)])
    pairs = u["pair_fit"](payload,lambda x:sum(v<<(3*i) for i,v in enumerate(x)),log)
    a,b = len(first),len(first)+len(second)
    ys = [y for x,y in first+second+validation]
    feedback = [(0,u["moment"](pairs[:a],ys[:a])),(1,u["moment"](pairs[a:b],ys[a:b]))]
    if name in u["domains"]:
        check([u["moment"](pairs[:b],ys[:b]),u["moment"](pairs[b:],ys[b:])]==old["sources"][name])
    jobs = []
    for start in ed["STARTS"]:
        cal = u["call"](log,task="Apply",now=4,history=feedback[:1],program=start,pairs=pairs[:b])
        out = u["call"](log,task="Apply",now=5,history=feedback,program=start,pairs=pairs[b:])
        rows = [dict(x=x,score=s,gap=v-t) for x,s,(v,t) in
                zip(payload["queries"],cal["scores"]+out["guarded"],pairs,strict=True)]
        jobs.append(dict(fit=list(zip(rows[:a],ys[:a],strict=True)),
                         tune=list(zip(rows[a:b],ys[a:b],strict=True)),queries=rows[b:]))
    log("tasks",[name,pin(jobs),[len(part) for part in (fit,tune,first,second,validation)]])
    return jobs,ys[b:]


def rust(path,req):
    return json.loads(subprocess.check_output([path],input=encode(req),timeout=30,env={}))


def score(job,labels,recipes,log,weeks=None):
    req = dict(**job,recipes=recipes)
    log("registered",[pin(req),recipes])
    out = rust(binary,req)
    review.verify(req,out)
    log("locked",pin(out))
    if weeks is None:
        weeks = [0]*len(labels)
    batch = [SimpleNamespace(day=w,label=y) for w,y in zip(weeks,labels,strict=True)]
    def grade(scores):
        h,e = ed["measure"](batch,scores)
        return dict(hits=int(h*10**6),error=e)
    metrics = {t["id"]:grade(t["scores"]) for t in out["trials"]}
    metrics[18] = grade([row["score"] for row in job["queries"]])
    losses = {t["id"]:t["loss"] for t in out["trials"]}
    losses[18] = out["prior"]
    choice = min((18,)+tuple(recipes),key=losses.get)
    check(out["selected"]==(None if choice==18 else choice))
    return dict(loss=losses,metrics=metrics,selected=choice,
                lookups=sum(t["lookups"] for t in out["trials"]))


def outcome(rows,slate):
    return [r["metrics"][min((18,)+tuple(slate),key=r["loss"].get)] for r in rows]


def total(scores):
    return tuple(sum(s[k] for s in scores) for k in ("hits","error"))


def summary(scores,n):
    h,e = total(scores)
    return dict(hits=h/7000000,brier=e/(7*n*10**8))


def dominates(a,b):
    diff = [(v[0]-u[0],u[1]-v[1]) for u,v in zip(a,b,strict=True)]
    return min(map(min,diff))>=0 and max(map(min,diff))>0


def capacity(tables):
    slates = list(combinations(RECIPES,3))
    values = {k:{s:total(outcome(v,s)) for s in slates} for k,v in tables.items()}
    results,adjacent = {},{}
    for order in permutations(u["domains"]):
        frontier = [BASE]
        counts,edges,connected = [],[],[BASE]
        for depth in range(1,4):
            vec = {s:tuple(values[k][s] for k in order[:depth]) for s in slates}
            parents = {vec[s] for s in frontier}
            frontier = [s for s,row in vec.items() if any(dominates(p,row) for p in parents)]
            counts.append(len(frontier))
            connected = [s for s in frontier if any(len(set(s)&set(parent))==2 and dominates(vec[parent],vec[s])
                                                   for parent in connected)]
            edges.append(len(connected))
        results["-".join(order)] = counts
        adjacent["-".join(order)] = edges
    return dict(editors=len(slates),paths=results,adjacent=adjacent,hit_levels={k:len({v[0] for v in d.values()}) for k,d in values.items()})


def evolve(order,mode,tables,sizes,feedback,log):
    path = [BASE]
    stages = []
    for depth in range(1,4):
        names = order[:depth]
        sources = [dict(feedback[k]) for k in names]
        if mode.startswith("joint"):
            for src,k in zip(sources,names,strict=True):
                src["validation"] = dict(rows=sizes[k],scores=[
                    [(r["metrics"][i]["hits"],r["metrics"][i]["error"]) for i in range(19)]
                    for r in tables[k]])
        req = dict(parent=BASE if mode.endswith("reset") else path[-1],sources=sources)
        children = rust(mutator,req)
        check(children==review.proposals(req))
        log("proposals",[pin(req),children])
        selected = path[-1]
        verdicts = []
        for child in children:
            evidence = [dict(n=sizes[k],starts=list(zip(outcome(tables[k],path[-1]),
                                                       outcome(tables[k],child),strict=True))) for k in names]
            passed = rust(ed["gate"],evidence)
            ed["review"].check_inheritance(evidence,passed)
            log("decision",[pin(evidence),passed])
            verdicts.append(passed)
            if passed and selected==path[-1]:
                selected = tuple(child)
        stages.append(dict(children=children,passes=verdicts,
                           scores={k:summary(outcome(tables[k],selected),sizes[k]) for k in names}))
        path.append(selected)
    return dict(path=path,stages=stages)


def branch(order,tables,sizes,log):
    # A lineage stops at its first failed transition. Each live parent sees
    # exactly the current source prefix and must earn every edge separately.
    frontier = [[BASE]]
    ranks = []
    for depth in range(1,4):
        names = order[:depth]
        next_paths = []
        for path in frontier:
            parent = path[-1]
            options = json.loads(subprocess.check_output([mutator,"--expand"],input=encode(parent),
                                                         timeout=10,env={}))
            check(list(map(tuple,options))==[s for s in combinations(RECIPES,3) if len(set(s)&set(parent))==2])
            log("neighbors",[names,path,pin(options)])
            for option in options:
                child = tuple(option)
                evidence = [dict(n=sizes[k],starts=list(zip(outcome(tables[k],parent),
                                                           outcome(tables[k],child),strict=True))) for k in names]
                passed = rust(ed["gate"],evidence)
                ed["review"].check_inheritance(evidence,passed)
                log("edge",[child,pin(evidence),passed])
                if passed:
                    next_paths.append(path+[child])
        ranks.append(dict(tested=len(frontier)*45,passed=len(next_paths),
                          distinct=len({path[-1] for path in next_paths})))
        log("frontier",[names,ranks[-1],pin(next_paths)])
        frontier = next_paths
    return dict(rounds=ranks,complete=[dict(path=path,stages=[
        {k:dict(before=summary(outcome(tables[k],a),sizes[k]),after=summary(outcome(tables[k],b),sizes[k]))
         for k in order[:i]} for i,(a,b) in enumerate(zip(path,path[1:]),1)]) for path in frontier])


def experiment(old,log):
    versions = {**old["plan"]["versions"],**trial.VERSIONS}
    for path in (here,here.with_name("editor_trial.py"),here.with_name("update_capacity.py"),
                 binary.parents[2]/"Cargo.toml",binary.parents[2]/"Cargo.lock",
                 *(binary.parents[2]/"src/bin"/(f.name+".rs") for f in (binary,mutator,ed["gate"]))):
        versions[str(path.relative_to(trial.ROOT))]=sha256(path.read_bytes()).hexdigest()
    plan = dict(versions=versions,base=BASE,starts=ed["STARTS"],sources=u["domains"],targets=TARGETS,archive_neighbors=45,
                archives={**old["plan"]["archives"],"formd":trial.base.SHA,"orange":orange.SHA256,"hillstrom":hill.SHA256},
                source_search=18,target_budget=3,orders=list(permutations(u["domains"])))
    log("plan",pin(plan))
    log("workers",[sha256(f.read_bytes()).hexdigest() for f in (binary,mutator,ed["gate"])])
    tables, sizes, feedback, baselines = {},{},{},{}
    for k in u["domains"]:
        jobs,ys = prepare(k,log,old)
        sizes[k] = len(ys)
        tables[k] = [score(j,ys,RECIPES,log) for j in jobs]
        feedback[k] = dict(n=len(jobs[0]["tune"]),losses=[[r["loss"][i] for i in range(19)] for r in tables[k]])
        baselines[k] = dict(unchanged=summary(outcome(tables[k],()),len(ys)),
                            fixed=summary(outcome(tables[k],BASE),len(ys)))
    lineages = {mode:{"-".join(order):evolve(order,mode,tables,sizes,feedback,log)
                      for order in plan["orders"]} for mode in ("reset","inherited","joint_reset","joint_inherited")}
    archive = {"-".join(order):branch(order,tables,sizes,log) for order in plan["orders"]}
    lineages["archive"] = {name+"-"+str(i):item for name,entry in archive.items()
                           for i,item in enumerate(entry["complete"])}
    log("freeze",pin(lineages))
    chosen = sorted({s for paths in lineages.values() for row in paths.values() for s in row["path"]})
    targets = {}
    filings = None
    for name in TARGETS:
        blocks = weeks = None
        if name.startswith("formd-"):
            if filings is None:
                filings = panel.load(trial.base,YEARS)
            blocks,weeks = disclosure(filings,int(name.split("-")[1]))
            log("weeks",[name,pin(weeks)])
        jobs,ys = prepare(name,log,old,blocks)
        sizes[name] = len(ys)
        records = {}
        for slate in chosen:
            rows = [score(j,ys,slate,log,weeks) for j in jobs]
            records[slate] = dict(**summary(outcome(rows,slate),len(ys)),
                                  changed=sum(r["selected"]!=18 for r in rows),
                                  lookups=sum(r["lookups"] for r in rows))
            if slate==BASE:
                baselines[name] = dict(unchanged=summary(outcome(rows,()),len(ys)),fixed=records[slate])
        targets[name] = {mode:{order:[records[s] for s in row["path"]] for order,row in paths.items()}
                         for mode,paths in lineages.items()}
    log("target_done",pin(targets))
    diagnostic = capacity(tables)
    for name,entry in archive.items():
        check([r["distinct"] for r in entry["rounds"]]==diagnostic["adjacent"][name])
    return dict(plan=plan,capacity=diagnostic,archive=archive,n=sizes,baselines=baselines,
                lineages=lineages,targets=targets,decision="hold",l5_verified=False,
                accepted_generations=0,production_authorized=False)


if __name__=="__main__":
    prior,folder = map(Path,sys.argv[1:])
    runpy.run_path(str(here.parents[1]/"tests/check_update.py"))["verify"](prior)
    with (folder/"events.jsonl").open("xb") as journal:
        def log(k,v):
            journal.write(encode([k,v])+b"\n")
            journal.flush()
        data = experiment(json.loads((prior/"report.json").read_bytes()),log)
        log("report",pin(data))
        with (folder/"report.json").open("xb") as report:
            report.write(encode(data)+b"\n")
