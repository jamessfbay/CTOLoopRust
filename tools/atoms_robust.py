"""Exploratory replay with a hard cap on training histogram scans per round."""
from contextlib import closing
from hashlib import sha256
from pathlib import Path
import json
import runpy
import sys
import tempfile
import time

import duckdb
import numpy as np

here = Path(__file__).resolve()
pair = runpy.run_path(str(here.with_name("atoms_pair.py")))
a = pair["a"]
check, encode, pin = (a[k] for k in ("check", "encode", "pin"))
CAP = 99_953_568


def schedule(parent, costs, cap=CAP):
    # Reserve the full parent charge even on a cache hit.
    left = cap - costs[parent]
    check(left >= 0 and all(v > 0 for v in costs.values()))
    ids = [parent]
    for k in sorted(costs, key=lambda x: (costs[x], x)):
        if k != parent and costs[k] <= left:
            ids.append(k)
            left -= costs[k]
    return ids


def choose(parent, scores):
    def worst(k):
        gains = []
        for base, row in zip(scores[parent], scores[k], strict=True):
            check(base["n"] == row["n"])
            gains.extend([(row["hits_micro"]-base["hits_micro"])/max(1, base["hits_micro"]),
                          (base["error"]-row["error"])/max(1, base["error"])])
        return min(gains)
    return max([parent]+list(scores), key=worst)


def blend(base, proposed, weight):
    check(weight in (1, 2, 3))
    return ((4-weight)*base + weight*proposed + 2)//4


def fallback(parent, ids, folds, models, cache, log):
    # Only the stalled final round may interpolate already fitted candidates.
    results = {0: cache[parent]}
    old = [a["predict"](fold, parent, models[parent]) for fold in folds]
    for k in ids:
        if k == parent:
            continue
        for j, fold in enumerate(folds):
            pred = a["predict"](fold, k, models[k])
            for w in (1, 2, 3):
                s = blend(old[j], pred, w)
                log("mix_locked", [k, w, j, sha256(s.tobytes()).hexdigest()])
                results.setdefault(4*k+w, []).append(a["grade"](s, fold["conversion"]))
    winner = choose(0, results)
    return dict(winner=winner, scores=results)


def run(db, prior, log, timing):
    log("plan", [pin(prior), CAP, sha256(here.read_bytes()).hexdigest(),
                 sha256(pair["here"].read_bytes()).hexdigest(), sha256(a["worker"].read_bytes()).hexdigest()])
    a["data"]["attach"](db)
    fit, rules = a["partition"](db, "0")
    folds = [a["partition"](db, "search"+str(i), rules)[0] for i in range(3)]
    chain, rounds, cache, models = [0], [], {}, {}
    for i in range(3):
        start = time.process_time()
        parent = chain[-1]
        options = [parent]+[parent ^ (1 << j) for j in range(12)]
        costs = {k: 24*66*len(np.unique(a["pack"](fit, k))) for k in options}
        ids = schedule(parent, costs)
        log("schedule", [i, costs, ids])
        fresh = [k for k in ids if k not in cache]
        for k in fresh:
            m = a["train"](fit, "conversion", k, log, timing["fits"])
            check(m["scans"] == costs[k])
            models[k] = m
            cache[k] = []
            for j, fold in enumerate(folds):
                s = a["predict"](fold, k, m)
                log("locked", [k, j, sha256(s.tobytes()).hexdigest()])
                row = dict(**a["grade"](s, fold["conversion"]), scans=m["scans"])
                if str(k) in prior["resets"][j]["scores"]:
                    check(row == prior["resets"][j]["scores"][str(k)])
                cache[k].append(row)
        scores = {k: cache[k] for k in ids}
        child = choose(parent, scores)
        chain.append(child)
        rounds.append(dict(parent=parent, costs=costs, ids=ids, fresh=fresh, child=child,
                           charged=sum(costs[k] for k in ids), actual=sum(costs[k] for k in fresh)))
        timing["round_host_cpu"].append(time.process_time()-start)
        log("selected", [rounds[-1], pin(scores)])
        print("Budgeted", chain, "scans", rounds[-1]["actual"], flush=True)
    check(chain[-1] == chain[-2])
    start = time.process_time()
    mix = fallback(parent, ids, folds, models, cache, log)
    timing["blend_host_cpu"] = time.process_time()-start
    partner, weight = divmod(mix["winner"], 4)
    print("Blend partner, quarter weight", partner, weight, flush=True)
    del folds
    log("freeze", pin([chain, rounds, cache, mix]))
    needed = set(chain) | ({partner} if weight else set())
    visits = {k: a["train"](fit, "visit", k, log, timing["fits"]) for k in sorted(needed)}
    panels = []
    for i, (u, v) in enumerate(zip(chain[:-1], chain[1:], strict=True)):
        block, g = pair["evaluate"](db, i+3, rules)
        panel = {}
        for label, fitted in (("conversion", models), ("visit", visits)):
            scores, deletions = {}, {}
            for k in sorted({u, v}):
                s = a["predict"](block, k, fitted[k])
                log("panel_locked", [i, label, k, sha256(s.tobytes()).hexdigest()])
                row = dict(**a["grade"](s, block[label]), scans=fitted[k]["scans"])
                if str(k) in prior["panels"][label][i]:
                    check(row == prior["panels"][label][i][str(k)])
                scores[k] = row
                deletions[k] = pair["delete_groups"](s, block[label], g)
            delta = pair["contrast"](scores[u], scores[v], deletions[u], deletions[v])
            panel[label] = dict(scores=scores, contrast=delta)
            print(i+1, label, delta, flush=True)
            if i == 2 and weight:
                s = blend(a["predict"](block, u, fitted[u]),
                          a["predict"](block, partner, fitted[partner]), weight)
                log("blend_locked", [label, sha256(s.tobytes()).hexdigest()])
                row = a["grade"](s, block[label])
                removed = pair["delete_groups"](s, block[label], g)
                change = pair["contrast"](scores[u], row, deletions[u], removed)
                panel[label]["blend"] = dict(score=row, contrast=change)
                print("Blend", label, change, flush=True)
        log("graded", pin(panel))
        panels.append(panel)
    return dict(chain=chain, rounds=rounds, search=cache, panels=panels, cap=CAP, mix=mix,
                parent=pin(prior), decision="hold", accepted_generations=0,
                l5_verified=False, production_authorized=False)


if __name__ == "__main__":
    source, folder = map(Path, sys.argv[1:])
    prior = json.loads((source/"report.json").read_bytes())
    check(pin(prior) == "f3231d521f3ad5486a09129cfaa389ade8ac51f6e9ddc277f9efe32e149ba4e1")
    tempfile.tempdir = str(folder.resolve())
    timing = dict(fits=[], round_host_cpu=[])
    with (folder/"events.jsonl").open("xb") as stream:
        def log(k, v):
            stream.write(encode([k, v])+b"\n")
            stream.flush()
        with tempfile.TemporaryDirectory(dir=folder) as d:
            with closing(duckdb.connect(config={"temp_directory": d, "memory_limit": "2GB", "threads": 4})) as db:
                result = run(db, prior, log, timing)
        # JSON keys for field masks become strings on disk.
        result = json.loads(encode(result))
        log("report", pin(result))
        for name, item in (("report", result), ("timing", timing)):
            with (folder/(name+".json")).open("xb") as dst:
                dst.write(encode(item)+b"\n")
