"""Three inherited branches share 79 logical evaluations including parent replays."""
from itertools import product
from pathlib import Path
from hashlib import sha256
import runpy
import sys

here = Path(__file__).resolve()
p = runpy.run_path(str(here.with_name("policy_trial.py")))
check,pin,encode,base = (p[k] for k in ("check","pin","encode","base"))
limit = 79


def search(order,tables,stats):
    frontier = [(base,)]
    rounds = []
    for depth in (1,2,3):
        prefix = order[:depth]
        def vec(s):
            return [tables[n][s] for n in prefix]
        def priority(path):
            return (-sum(tables[n][path[-1]][0]/stats[n]["n"] for n in prefix),
                    sum(tables[n][path[-1]][1]/stats[n]["n"] for n in prefix),path)
        proposals = []
        pools = [list(p["neighbors"](path[-1])) for path in frontier]
        # Cycle through slots before changing rule number, rotate among parents.
        for i in range(limit-len(frontier)):
            parent = i%len(frontier)
            offset = i//len(frontier)
            slot = (offset+parent)%3
            rule = (offset//3+parent*9)%26
            proposals.append((parent,pools[parent][slot*26+rule]))
        check(len(set(proposals))==len(proposals))
        eligible = {}
        for i,s in proposals:
            path = frontier[i]
            if p["better"](vec(path[-1]),vec(s)):
                eligible[s] = min(eligible.get(s,path+(s,)),path+(s,))
        rounds.append(dict(parents=len(frontier),children=len(proposals),distinct=len(eligible),
                           proposal_digest=pin(proposals),scans=limit*sum(stats[n]["scans"] for n in prefix)))
        if not eligible:
            break
        frontier = sorted(eligible.values(),key=priority)[:3]
    return dict(path=frontier[0],rounds=rounds)


def explore(previous):
    stats = previous["sources"]
    tables = {n:{s:p["total"](p["choose"](row,s)) for s in product(range(27),repeat=3)}
              for n,row in stats.items()}
    paths = {}
    for order in previous["plan"]["orders"]:
        name = "-".join(order)
        result = search(order,tables,stats)
        for i,r in enumerate(result["rounds"]):
            check(r["scans"]==previous["paths"]["inherit"][name]["stages"][i]["logical_scans"])
        for i,(before,after) in enumerate(zip(result["path"],result["path"][1:]),1):
            check(p["better"]([tables[k][before] for k in order[:i]],[tables[k][after] for k in order[:i]]))
        paths[name] = result
    return paths


def run(prior,log):
    paths = explore(prior)
    frozen = sorted({s for v in paths.values() for s in v["path"]})
    existing = list(map(tuple,prior["frozen"]))
    missing = sorted(set(frozen)-set(existing))
    plan = dict(parent=pin(prior),code=sha256(here.read_bytes()).hexdigest(),limit=limit,
                paths=paths,frozen=frozen,missing=missing)
    log("freeze",pin(plan))
    print({k:r["path"] for k,r in paths.items()},"additional",missing,flush=True)
    targets = {}
    for name,blocks,days,groups in p["a"]["tasks"]():
        prev = prior["targets"][name]
        new = {}
        if missing:
            old = dict(scans=dict(long=dict(scans=prev["scans"])),metrics=dict(base=prev["original"]))
            extra = p["target"](name,blocks,days,groups,missing,old,log)
            check(extra["n"]==prev["n"])
            new = dict(zip(missing,extra["scores"],strict=True))
        all_scores = dict(zip(existing,prev["scores"],strict=True))
        all_scores.update(new)
        targets[name] = dict(n=prev["n"],original=prev["original"],scores=[all_scores[s] for s in frozen])
        print(name,flush=True)
    return dict(plan=plan,targets=targets,accepted_generations=0,decision="hold",
                l5_verified=False,production_authorized=False)


if __name__=="__main__":
    folder,dest = map(Path,sys.argv[1:])
    verify = runpy.run_path(str(here.parents[1]/"tests/check_policy_trial.py"))["verify"]
    previous = verify(folder)
    with (dest/"events.jsonl").open("xb") as stream:
        def log(k,v):
            stream.write(encode([k,v])+b"\n")
            stream.flush()
        result = run(previous,log)
        log("report",pin(result))
        with (dest/"report.json").open("xb") as output:
            output.write(encode(result)+b"\n")
