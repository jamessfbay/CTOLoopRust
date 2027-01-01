"""Check replay commitments and distinguish editor diversity from action diversity."""
from hashlib import sha256
from itertools import product
from pathlib import Path
import json
import runpy
import sys
import numpy as np

trial = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/recursive_trial.py"))
check, digest = trial["check"], trial["digest"]
REPORT = "195e7ffd9009470e2c6e2a1b9a33a8d2661dbad896f91cc2abbdbf3c39cf5f8f"
LOG = "67b58de0d89d2fd78a170f9b4b2884bd71b2d2c698f34f7d046077ec99305bf2"


def verify(folder):
    r = json.loads((folder/"report.json").read_bytes())
    lines = (folder/"events.jsonl").read_bytes().splitlines(keepends=True)
    events = list(map(json.loads, lines))
    times = json.loads((folder/"timing.json").read_bytes())
    check(digest(r) == REPORT and events[-1] == ["report", REPORT])
    check(r["plan"] == trial["plan"]() and events[0] == ["plan", digest(r["plan"])])
    check(events[1] == ["binary", sha256(trial["WORKER"].read_bytes()).hexdigest()])
    check(sha256(b"".join(lines[:1]+lines[2:])).hexdigest() == LOG)
    check(r["decision"] == "hold" and not r["l5_verified"] and not r["accepted_generations"]
          and not r["production_authorized"])
    freeze, = [i for i,(k,v) in enumerate(events) if k == "freeze"]
    check([key for key,_ in events[freeze+1:]] == ["graded"]*3+["report"])
    check([v for k,v in events if k == "graded"] == [digest(item["scores"]) for item in r["rounds"]])
    requests = [v[0] for k,v in events if k == "request"]
    check(requests == [k for k,t in times if type(t) is int and t > 0])
    check(requests.count("predict") == 13 and requests.count("revise") == 216)
    for i, (k, v) in enumerate(events):
        if k == "request":
            check(i < freeze and events[i+1][0] == "locked"
                  and events[i+2] == ["replayed", events[i+1][1]])
    for name in r["plan"]["routes"]:
        policies = [{arm: (seed, False) for arm in trial["ARMS"]} for seed in trial["SEEDS"]]
        counts = [0, 0, 0, 0, 0]
        for record in r["rounds"]:
            end = 2*record["year"]
            history = [r["history"][str(i)][name] for i in range(end-6,end)]
            for p, item in zip(policies, record["experiments"][name], strict=True):
                for arm in trial["ARMS"]:
                    rule, paired = p[arm]
                    outer = item["seed"] if arm == "fixed_outer" else rule
                    run = item["runs"][arm]
                    check(run["paired"] == paired and run["outer"] == outer)
                    v = run["result"]
                    trial["review"].verify_revision(dict(history=history, program=rule, outer=outer, paired=paired),v)
                    if arm != "reset":
                        p[arm] = (v["next"], arm != "single" and v["chosen"] == 0)
                    if arm == "recursive":
                        anchor = v["outcomes"][0]
                        opts = {v["paths"][j][-1] for j,x in enumerate(v["outcomes"])
                                if x[0] > anchor[0] and x[1] > anchor[1]}
                        counts[min(2,len(opts))] += 1
                        counts[3] += len(opts) > 1 and outer != item["seed"]
                        counts[4] += v["action"] != item["actions"]["fixed_outer"]
        print(name, "no eligible action / one / multiple / multiple with changed outer / different pick", counts)
    for kind in ("all", "split"):
        for arm in ("parent","fixed_outer","reset","single","anchor"):
            diffs = [v[arm] for t in r["rounds"] for v in t["differences"][kind]]
            print(kind, arm, "both better / unchanged / both worse",
                  sum(d["both"] for d in diffs),
                  sum(d["hit_delta_micro"] == d["error_drop"] == 0 for d in diffs),
                  sum(d["hit_delta_micro"] < 0 and d["error_drop"] < 0 for d in diffs))
    return r


def capacity(r):
    # Diagnostic on past development feedback only. Never send winners to KEE.
    h = np.array([r["history"][str(i)]["all"] for i in range(4040,4050)], dtype=np.int64)
    metrics = np.array([np.column_stack((a+b,np.minimum(a,b),b)) for a,b in zip(h[:-1], h[1:], strict=True)])
    ranks = np.sign(metrics[:,:,None,:]-metrics[:,None,:,:]).sum(axis=2)
    rules = np.array(list(product(range(4), repeat=6))[1:])
    seed, = np.flatnonzero((rules == trial["SEEDS"][1]).all(axis=1))
    choices = (rules @ ranks.transpose(0,2,1)).argmax(axis=2).T
    result = []
    for start in (0,2,4):
        path = choices[:,start:start+5]
        scores = h[np.arange(start+2,start+6),path[:,:4]].sum(axis=1)
        valid = (scores > scores[seed]).all(axis=1)
        result.append((int(valid.sum()), len(set(path[valid,-1])), int((path[valid,-1] != path[seed,-1]).sum())))
    check(result[0] == (0,0,0))
    print("4095 rules: improving / distinct outputs / improving with changed output", result)


if __name__ == "__main__":
    capacity(verify(Path(sys.argv[1])))
