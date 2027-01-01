"""Offline test of editing the delayed weight update itself. No live claims."""
from hashlib import sha256
from itertools import permutations
import json
from pathlib import Path
import runpy
import subprocess
import sys

here = Path(__file__).resolve()
p = runpy.run_path(str(here.with_name("portfolio_trial.py")))
api, trial, booking = p["api"], p["trial"], p["booking"]
pin, encode = trial.pin, trial.encode
review = trial.load("NOX/tools/operations/update_review.py")
worker = here.parents[1]/"engines/kee-search/target/release/kee-update"
domains = p["sources"]


def call(log, **request):
    log("edit_input", pin(request))
    result = json.loads(subprocess.check_output([worker], input=encode(request), timeout=20, env={}))
    review.verify(request, result)
    log("edit_checked", pin(result))
    return result


def moment(pairs, labels):
    rows = [(y*10000-a, b-a) for (a,b),y in zip(pairs, labels, strict=True)]
    return dict(count=len(rows), cross=sum(u*v for u,v in rows), spread=sum(v*v for u,v in rows))


def pair_fit(payload, bits, log):
    def labelled(rows):
        return [(bits(x), y) for x,y in rows]
    base = api["run_worker"](labelled(payload["train"]), labelled(payload["tune"]),
                             list(map(bits, payload["queries"])), api["cold"], log)
    rival = p["invoke"](payload, p["review"].reference(**payload), [], 3, log)
    return list(zip([10*v for v in base["scores"]], rival["scores"][rival["chosen"]], strict=True))


def source(name, log):
    # The third, test partition plays no role. Subdivide only the original training block.
    if name == "shoppers":
        train, validation, _ = p["shopper"].load()
    else:
        train, validation, _ = p["ops"].split(name, p["operations"].load(name))
    if name == "churn":
        groups = ([], [], [])
        for x,y in train:
            bucket = int(pin(["update-v1", x]), 16) % 5
            groups[max(0,bucket-2)].append((x,y))
        fit, tune, feedback = groups
    else:
        i, j = 3*len(train)//5, 4*len(train)//5
        fit, tune, feedback = train[:i], train[i:j], train[j:]
    def raw(rows):
        return [(list(x.values()), y) for x,y in rows]
    payload = p["inputs"](raw(fit), raw(tune), [x for x,y in raw(feedback+validation)])
    def bits(x):
        return sum(v << (3*i) for i,v in enumerate(x))
    pairs = pair_fit(payload, bits, log)
    n = len(feedback)
    log("locked_source", [name, pin(pairs)])
    ys = [y for _,y in validation]
    middle = n//2
    if name == "churn":
        # Keep identical profiles together in the two robustness blocks.
        ids = sorted(range(n), key=lambda i: pin(feedback[i][0]))
        while middle < n and feedback[ids[middle-1]][0] == feedback[ids[middle]][0]:
            middle += 1
    else:
        ids = list(range(n))
    def block(idx):
        return moment([pairs[i] for i in idx], [feedback[i][1] for i in idx])
    return block(ids), pairs[n:], ys, [block(ids[:middle]), block(ids[middle:])]


def programs(order, stats, log, cache):
    trace, sources = [], []
    for name in order:
        sources.append(stats[name])
        args = dict(task="Search", sources=sources, parent=trace[-1]["program"] if trace else [])
        digest = pin(args)
        if digest not in cache:
            cache[digest], = call(log, **args)
        else:
            log("reuse", digest)
        trace.append(cache[digest])
    return [()] + [tuple(row["program"]) for row in trace], trace


def apply_rules(rules, month, history, pairs, log):
    locked = {}
    for rule in sorted(set(rules)):
        locked[rule] = call(log, task="Apply", pairs=pairs, now=month, history=history, program=rule)
    log("locked_scores", [month, pin([[rule,row] for rule,row in locked.items()])])
    return locked


def cross_checks(records, stats, log, cache):
    results = {}
    for dest in domains:
        _, pairs, labels, blocks = records[dest]
        for order in permutations(k for k in domains if k != dest):
            rules, trace = programs(order, stats, log, cache)
            # Offline partitions, not calendar time. The target supplies one calibration block.
            locked = apply_rules(rules, 5, list(enumerate(blocks)), pairs, log)
            def evaluate(rule, key="scores"):
                scores = locked[rule][key]
                hits = p["ops"].capacity(scores, labels)["expected_hits"]
                loss = sum((s-10000*y)**2 for s,y in zip(scores, labels, strict=True))
                return dict(program=rule, ppm=locked[rule]["ppm" if key=="scores" else "guard_ppm"], n=len(scores), hits=hits,
                            brier=loss/(10**8*len(scores)))
            results["-".join((*order, dest))] = dict(trace=trace, rows=list(map(evaluate,rules)),
                guarded=[evaluate(rule,"guarded") for rule in rules])
    return results


def hotel_pairs(data, month, log):
    payload, batch = p["hotel"](data, month)
    train, tune = booking.split(data, month-4)
    def labelled(rows):
        return [(api["hotel_bits"](r),r.label) for r in rows]
    base = api["run_worker"](labelled(train), labelled(tune), [api["hotel_bits"](r) for r in batch],
                             api["cold"], log)
    rival = p["invoke"](payload, p["review"].reference(**payload), [], 3, log)
    pairs = list(zip([10*v for v in base["scores"]], rival["scores"][rival["chosen"]], strict=True))
    return pairs, batch


def strictly_better(a,b):
    return b["hits"] > a["hits"] and b["brier"] < a["brier"]


def experiment(log):
    versions = dict(trial.VERSIONS)
    for path in (here, here.with_name("portfolio_trial.py"), here.with_name("synthesis_trial.py"),
                 here.with_name("contrast_trial.py"), worker.parents[2]/"src/bin/kee-update.rs",
                 trial.ROOT/"LLM-KEE/src/bin/kee-synthesize.rs", trial.ROOT/"LLM-KEE/src/bin/kee-portfolio.rs"):
        versions[str(path.relative_to(trial.ROOT))] = sha256(path.read_bytes()).hexdigest()
    plan = dict(versions=versions, archives={**p["operations"].DIGESTS,"shoppers":p["shopper"].SHA256,
                "hotel":booking.SOURCE}, orders=list(permutations(domains)), lag=4, budget=3,
                hotel=booking.PERIODS, purpose="development only")
    log("plan", pin(plan))
    log("workers", [sha256(f.read_bytes()).hexdigest() for f in (worker, api["binary"], p["worker"])])
    records = {name:source(name,log) for name in domains}
    stats = {k:[m,moment(pairs,y)] for k,(m,pairs,y,_) in records.items()}
    cache = {}
    cross = cross_checks(records, stats, log, cache)
    paths = {"-".join(order):programs(order,stats,log,cache) for order in plan["orders"]}
    rules = sorted({rule for chain,_ in paths.values() for rule in chain})
    data = booking.load()
    memory, anchor, results = [], [], {rule:[] for rule in rules}
    guarded = {rule:[] for rule in rules}
    for month in booking.PERIODS:
        pairs, batch = hotel_pairs(data, month, log)
        history = [(m,row) for m,row in memory if m+plan["lag"]<=month]
        locked = apply_rules(rules,month,history,pairs,log)
        anchor.append(p["measure"](batch,[a for a,b in pairs]))
        for rule,row in locked.items():
            guarded[rule].append(dict(**p["measure"](batch,row["guarded"]),ppm=row["guard_ppm"],support=row["support"]))
            results[rule].append(dict(**p["measure"](batch,row["scores"]),ppm=row["ppm"]))
        memory.append((month,moment(pairs,[r.label for r in batch])))
        log("feedback",pin(memory[-1]))
    summary = {rule:dict(program=rule,**p["summarize"](rows)) for rule,rows in results.items()}
    chains = {}
    for key,(chain,trace) in paths.items():
        rows = [summary[k] for k in chain]
        gains = [strictly_better(a,b) for a,b in zip(rows,rows[1:])]
        safe = [dict(program=k, **p["summarize"](guarded[k])) for k in chain]
        chains[key] = dict(trace=trace, rows=rows, strict=gains, guarded=safe,
                           guarded_strict=[strictly_better(a,b) for a,b in zip(safe,safe[1:])])
    uncached = sum(row["comparisons"] for item in [*chains.values(),*cross.values()] for row in item["trace"])
    costs = dict(uncached=uncached, cached=sum(row["comparisons"] for row in cache.values()),
                 searches=len(cache), proposals=sum(len(row["trials"]) for row in cache.values()))
    return dict(plan=plan, costs=costs, sources=stats, cross=cross, paths=chains, anchor=p["summarize"](anchor),
                monthly=[dict(program=k, rows=v, guarded=guarded[k]) for k,v in results.items()], baseline=summary[()],
                guarded_gains=sum(all(c["guarded_strict"]) for c in chains.values()),
                three_gains=sum(all(c["strict"]) for c in chains.values()), decision="hold",
                accepted_generations=0, production_authorized=False, l5_verified=False)


if __name__ == "__main__":
    with Path(sys.argv[1]).open("xb") as journal:
        def log(k,v):
            journal.write(encode([k,v])+b"\n")
            journal.flush()
        raw = encode(experiment(log))
        log("report", sha256(raw).hexdigest())
        sys.stdout.buffer.write(raw+b"\n")
