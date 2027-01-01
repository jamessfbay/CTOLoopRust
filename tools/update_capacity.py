"""Post-hoc feasibility only. Never select or emit a deployable program here."""
from collections import defaultdict
from fractions import Fraction
from functools import cache
from itertools import product
import json
from math import isclose
from pathlib import Path
import runpy
import sys

ROOT = Path(__file__).resolve().parents[1]
OPS = (-16, -4, -2, 2, 4, 16)
RULES = [r for length in range(4) for r in product(OPS, repeat=length)]


@cache
def distance(a, b):
    if not a or not b:
        return len(a)+len(b)
    return min(distance(a[:-1], b)+1, distance(a, b[:-1])+1,
               distance(a[:-1], b[:-1])+(a[-1] != b[-1]))


def measure(batch, scores):
    """Exact expected hits with uniform daily cutoff ties, and squared error sum."""
    days = defaultdict(list)
    error = 0
    for row, score in zip(batch, scores, strict=True):
        days[row.day].append((score, row.label))
        error += (row.label*10000-score)**2
    hits = Fraction(0)
    for day in days.values():
        remaining = len(day)//10
        if remaining:
            cutoff = sorted(day, reverse=True)[remaining-1][0]
            top = [y for s,y in day if s > cutoff]
            tied = [y for s,y in day if s == cutoff]
            hits += sum(top)+Fraction((remaining-len(top))*sum(tied), len(tied))
    return hits, error


def replay(folder):
    runpy.run_path(str(ROOT/"tests/check_update.py"))["verify"](folder)
    old = json.loads((folder/"report.json").read_bytes())
    study = runpy.run_path(str(ROOT/"tools/update_trial.py"))
    booking = study["booking"]
    data = booking.load()
    history = []
    results = {key:defaultdict(list) for key in ("scores", "guarded")}
    for index, month in enumerate(booking.PERIODS):
        pairs, batch = study["hotel_pairs"](data, month, lambda *_: None)
        mature = [entry for entry in history if entry[0]+4 <= month]
        # Compare all rules on the same two forecasts. Run only the audit reference.
        locked = {r:study["review"].replay(month, mature, r, pairs) for r in RULES}
        measured = {}
        for key, rows in results.items():
            for r, forecast in locked.items():
                scores = tuple(forecast[key])
                if scores not in measured:
                    measured[scores] = measure(batch, scores)
                rows[r].append(measured[scores])
        for item in old["monthly"]:
            for key, name in [("scores","rows"), ("guarded","guarded")]:
                prior = item[name][index]
                h, e = results[key][tuple(item["program"])][-1]
                if e != prior["error"] or not isclose(h, prior["hits"], rel_tol=0, abs_tol=1e-10):
                    raise ValueError("disagreement with locked development replay")
        history.append((month, study["moment"](pairs, [r.label for r in batch])))
    return {k:{r:(sum(h for h,e in v), sum(e for h,e in v)) for r,v in rows.items()}
            for k,rows in results.items()}


def count(values):
    def better(a,b):
        return values[b][0]>values[a][0] and values[b][1]<values[a][1]
    wins = [r for r in RULES if better((),r)]
    def chains(allowed):
        paths = [((),)]
        totals = []
        for _ in range(3):
            paths = [path+(r,) for path in paths for r in wins
                     if better(path[-1],r) and allowed(path[-1],r)]
            totals.append(len(paths))
        unique = {tuple(values[r] for r in path) for path in paths}
        def accelerating(path, i):
            deltas = [(b[i]-a[i])*(1 if i==0 else -1) for a,b in zip(path,path[1:])]
            return deltas[0]<deltas[1]<deltas[2]
        return dict(paths=totals, distinct_metric_paths=len(unique),
                    hit_increments_increasing=sum(accelerating(t,0) for t in unique),
                    loss_reductions_increasing=sum(accelerating(t,1) for t in unique),
                    both_increments_increasing=sum(accelerating(t,0) and accelerating(t,1)
                                                   for t in unique))
    return dict(append=chains(lambda a,b: len(b)==len(a)+1 and b[:-1]==a),
                one=chains(lambda a,b: distance(a,b)<=1),
                two=chains(lambda a,b: distance(a,b)<=2),
                any=chains(lambda a,b: True))


if __name__ == "__main__":
    report = {k:count(v) for k,v in replay(Path(sys.argv[1])).items()}
    print(json.dumps(dict(rules=len(RULES), development_only=True, accepted_generations=0,
                          production_authorized=False, results=report), indent=2))
