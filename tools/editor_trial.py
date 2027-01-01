"""Compare inherited update operators from identical starting targets, development only."""
from collections import defaultdict
from fractions import Fraction
from types import SimpleNamespace
from hashlib import sha256
from itertools import permutations
import json
from pathlib import Path
import runpy
import subprocess
import sys

here = Path(__file__).resolve()
u = runpy.run_path(str(here.with_name("update_trial.py")))
measure = runpy.run_path(str(here.with_name("update_capacity.py")))["measure"]
trial, booking, pin, encode = (u[k] for k in ("trial","booking","pin","encode"))
review = trial.load("NOX/tools/operations/editor_review.py")
worker = u["worker"].with_name("kee-editor")
gate = worker.with_name('kee-inherit')
APPEND = [[16],[4],[2]]
DUAL = [[16],[4,-4],[-4,4]]
ARMS = {"append":APPEND, "fixed":DUAL, "evolved":DUAL}
STARTS = [[]]+[[i] for i in (-16,-4,-2,2,4,16)]


def edit(stats,parent,editor,evolve,log):
    req = dict(sources=stats,parent=parent,editor=editor,evolve=evolve)
    def invoke():
        raw = encode(req)
        out = json.loads(subprocess.check_output([worker],input=raw,env={},timeout=10))
        review.verify(req,out)
        return out
    slate = invoke()
    log("registered", [pin(req),slate])
    req["registered"] = slate
    row = invoke()
    log("evaluated", [pin(req),row])
    return row


def learn(order,stats,arm,log):
    editor = ARMS[arm]
    parent, trace = [], []
    for i in range(1,4):
        row = edit([stats[k] for k in order[:i]],parent,editor,arm=="evolved",log)
        trace.append(row)
        parent,editor = row["program"],row["editor"]
    return dict(programs=[[]]+[r["program"] for r in trace],
                editors=[ARMS[arm]]+[r["editor"] for r in trace], trace=trace)


def test_source(name, editor, records, cache, log):
    key = pin([name,editor])
    if key in cache:
        log("reuse_source",key)
        return cache[key]
    _,pairs,ys,blocks = records[name]
    children = [tuple(edit([blocks],r,editor,False,log)["program"]) for r in STARTS]
    locked = u["apply_rules"](children,5,list(enumerate(blocks)),pairs,log)
    batch = [SimpleNamespace(label=y,day=0) for y in ys]
    scores = []
    for r in children:
        hits,error = measure(batch,locked[r]["guarded"])
        scores.append(dict(hits=int(hits*10**6),error=error))
    cache[key] = scores
    log("source_test",[key,pin(scores)])
    return scores


def guarded(order,stats,reset,log,records,cache):
    editors, programs, trace = [DUAL],[[]],[]
    for i in range(1,4):
        names = order[:i]
        history = [stats[name] for name in names]
        parent, current = programs[-1],editors[-1]
        row = edit(history,parent,current,False,log)
        mutation = edit(history,parent,DUAL if reset else current,True,log)
        candidate = mutation["editor"]
        log("locked_editors",pin([names,parent,current,candidate]))
        evidence = []
        for name in names:
            left,right = [test_source(name,e,records,cache,log) for e in (current,candidate)]
            evidence.append(dict(n=len(records[name][1]),starts=list(zip(left,right,strict=True))))
        take = json.loads(subprocess.check_output([gate],input=encode(evidence),timeout=10,env={}))
        review.check_inheritance(evidence,take)
        log("inherit",[pin(evidence),take])
        editors.append(candidate if take else current)
        programs.append(row["program"])
        trace.append(dict(**row,mutation=mutation,inherit=take,evidence=evidence))
    return dict(programs=programs,editors=editors,trace=trace)


def challenge(history, month):
    # Require settled source months and exclude current or future outcomes.
    return [[history[month-5], history[month-4]]]


def audit(rows):
    hits = sum((h for h,e in rows), Fraction(0))
    return dict(hits=float(hits),exact=[hits.numerator,hits.denominator],error=sum(e for h,e in rows))


def chain(rows,n):
    scores = [audit(v) for v in rows]
    for s in scores:
        s["brier"] = s["error"]/(n*10**8)
    gains = [Fraction(*b["exact"]) > Fraction(*a["exact"]) and b["error"] < a["error"]
             for a,b in zip(scores,scores[1:])]
    return dict(scores=scores,strict=gains)


def experiment(old,log):
    versions = dict(old["plan"]["versions"])
    for path in (here, here.with_name("update_capacity.py"), worker.parents[2]/"src/bin/kee-editor.rs",
                 worker.parents[2]/"src/bin/kee-inherit.rs", worker.parents[2]/"Cargo.lock", worker.parents[2]/"Cargo.toml",
                 trial.ROOT/"NOX/tools/operations/editor_review.py"):
        versions[str(path.relative_to(trial.ROOT))] = sha256(path.read_bytes()).hexdigest()
    plan = dict(versions=versions, sources=old["sources"], archives=old["plan"]["archives"],
                arms=ARMS, starts=STARTS, periods=booking.PERIODS, orders=list(permutations(u["domains"])),
                budget=3, lag=4, access="reused development months")
    log("plan",pin(plan))
    log("worker",[sha256(b.read_bytes()).hexdigest() for b in (worker,gate)])
    records = {k:u["source"](k,log) for k in u["domains"]}
    for name,(m,pairs,ys,_) in records.items():
        if [m,u["moment"](pairs,ys)] != plan["sources"][name]:
            raise ValueError("source drift")
    cache = {}
    paths = {}
    for order in plan["orders"]:
        key = "-".join(order)
        paths[key] = {arm:learn(order,plan["sources"],arm,log) for arm in ARMS}
        for reset in (False,True):
            paths[key]["reset" if reset else "gated"] = guarded(order,plan["sources"],reset,log,records,cache)
        # The append arm must reproduce every original accepted or held step.
        if paths[key]["append"]["programs"] != [r["program"] for r in old["paths"][key]["rows"]]:
            raise ValueError("baseline mismatch")
    log("locked_lineages",pin(paths))
    editors = {pin(ed):ed for path in paths.values() for arm in path.values() for ed in arm["editors"]}
    rules = {tuple(r) for path in paths.values() for arm in path.values() for r in arm["programs"]}
    data = booking.load()
    memory, results, probes = {}, defaultdict(list), defaultdict(list)
    n = 0
    for month in range(booking.FIRST-5,booking.FIRST):
        pairs, batch = u["hotel_pairs"](data,month,log)
        memory[month] = u["moment"](pairs,[r.label for r in batch])
    for month in booking.PERIODS:
        pairs,batch = u["hotel_pairs"](data,month,log)
        # The original guarded learner starts collecting feedback in September.
        history = [(k,memory[k]) for k in sorted(memory) if booking.FIRST<=k<=month-4]
        context = challenge(memory,month)
        picked = {}
        for digest in sorted(editors):
            picked[digest] = [tuple(edit(context,target,editors[digest],False,log)["program"])
                              for target in STARTS]
        log("locked_probes",[month,pin(context),pin(picked)])
        active = rules.union(r for rs in picked.values() for r in rs)
        locked = u["apply_rules"](active,month,history,pairs,log)
        scores = {r:measure(batch,item["guarded"]) for r,item in locked.items()}
        for r in rules:
            results[r].append(scores[r])
        for digest,children in picked.items():
            for j,r in enumerate(children):
                probes[digest,j].append(scores[r])
        memory[month] = u["moment"](pairs,[r.label for r in batch])
        log("scored_month",[month,pin(memory[month])])
        n += len(batch)
    for key,arms in paths.items():
        for name,arm in arms.items():
            arm["direct"] = chain([results[tuple(r)] for r in arm["programs"]],n)
            ids = list(map(pin,arm["editors"]))
            arm["probes"] = [chain([probes[i,j] for i in ids],n) for j in range(len(STARTS))]
            arm["matched"] = chain([[pair for j in range(len(STARTS)) for pair in probes[i,j]]
                                    for i in ids],n*len(STARTS))
            if name=="append":
                for a,b in zip(arm["direct"]["scores"],old["paths"][key]["guarded"],strict=True):
                    if abs(a["hits"]-b["hits"])>1e-9 or a["brier"]!=b["brier"]:
                        raise ValueError("reference score drift")
    return dict(plan=plan,paths=paths,n=n,editor_count=len(editors),probe_calls=len(editors)*len(STARTS)*len(booking.PERIODS),
                source_calls=len(cache)*len(STARTS),
                decision="hold",production_authorized=False,l5_verified=False,accepted_generations=0)


if __name__ == "__main__":
    folder = Path(sys.argv[1])
    runpy.run_path(str(here.parents[1]/"tests/check_update.py"))["verify"](folder)
    old = json.loads((folder/"report.json").read_bytes())
    with Path(sys.argv[2]).open("xb") as journal:
        def log(k,v):
            journal.write(encode([k,v])+b"\n")
            journal.flush()
        raw = encode(experiment(old,log))
        log("report",sha256(raw).hexdigest())
        with Path(journal.name).with_name("report.json").open("xb") as report:
            report.write(raw+b"\n")
