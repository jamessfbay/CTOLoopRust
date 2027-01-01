"""Retrospective upper bound for the editor gate. Never returns an editor."""
from fractions import Fraction
from functools import cache
from itertools import permutations, product
from math import floor
from pathlib import Path
import json
import runpy
from types import SimpleNamespace

api = runpy.run_path(str(Path(__file__).with_name("editor_trial.py")))
u = api["u"]
ops = [op for n in (1,2) for op in product((-16,-4,-2,2,4,16),repeat=n)]


def table(name):
    record = u["source"](name,lambda *args:None)
    _,pairs,labels,blocks = record
    batch = [SimpleNamespace(day=0,label=y) for y in labels]
    f,t = blocks

    @cache
    def ppm(rule):
        return floor(u["review"].weight([f],rule)*10**6)

    def loss(rule):
        v = Fraction(ppm(rule),10**6)
        return floor(10000*v*(v*t["spread"]-2*t["cross"])/t["count"])

    @cache
    def grade(rule):
        result = u["review"].replay(5,list(enumerate(blocks)),rule,pairs)
        hits,err = api["measure"](batch,result["guarded"])
        return (int(hits*10**6),err)

    sets, signs = [], []
    for parent in map(tuple,api["STARTS"]):
        sign = 1 if ppm(parent)*t["spread"]<10**6*t["cross"] else -1
        # For the seven starts parent length is at most one. The suffix
        # therefore fits, distinct operators cannot collide, and no truncation occurs.
        signs.append(int(sign>0))
        children = [parent+tuple(sign*k for k in op) for op in ops]
        sets.append([(loss(r),r) for r in [parent]+children])
    starts = []
    for options in sets:
        baseline,original = options[0]
        starts.append([grade(r if score<baseline else original) for score,r in options[1:]])
    base_ids = tuple(ops.index(tuple(op)) for op in api["DUAL"])
    def signal(ids):
        totals = [[0,0],[0,0]]
        for sign,row,grades in zip(signs,sets,starts,strict=True):
            i = min(ids,key=lambda j:row[j+1][0])
            h,e = grades[i]
            totals[sign][0] += h
            totals[sign][1] -= e
        return totals

    def verify(ids):
        actual = api["test_source"](name,[list(ops[i]) for i in ids],{name:record},{},lambda *_:None)
        expected = signal(ids)
        for sign in (0,1):
            matched = [x for x,d in zip(actual,signs,strict=True) if d==sign]
            if [sum(x["hits"] for x in matched),-sum(x["error"] for x in matched)]!=expected[sign]:
                raise ValueError("operator replay mismatch")
    for ids in [base_ids,(0,1,2),(41,12,4),(3,27,1)]:
        verify(ids)
    base = signal(base_ids)
    # Even a chooser that could see validation outcomes must still select
    # three distinct operations and keep the first minimum in feedback loss.
    # A first-place operation is reachable iff two other losses are >= it.
    possible = []
    for options,grades in zip(sets,starts,strict=True):
        losses = [x for x,_ in options[1:]]
        possible.append({(h,-e) for loss,(h,e) in zip(losses,grades,strict=True)
                         if sum(other>=loss for other in losses)>=3})
    hit_counts = [len({h for h,v in group}) for group in possible]
    depth = 0
    if max(hit_counts)>1:
        sums = {(0,0)}
        for group in possible:
            sums = {(x+a,y+b) for x,y in sums for a,b in group}
        frontier = {tuple(map(sum,zip(*base,strict=True)))}
        while frontier:
            frontier = {p for p in sums if any(p[0]>q[0] and p[1]>q[1] for q in frontier)}
            depth += int(bool(frontier))
    return dict(distinct_hits=hit_counts,strict_depth=depth), [tuple((x-h,y-e) for (x,y),(h,e) in zip(vals,base,strict=True))
            for vals in map(signal,permutations(range(len(ops)),3))]


def better(before,after):
    gains = [(x-a,y-b) for (a,b),(x,y) in zip(before,after,strict=True)]
    return min(map(min,gains))>=0 and max(map(min,gains))>0


def reachable(order, states):
    # Keep future-domain scores when folding identical outcomes. Dropping
    # those scores would incorrectly merge parents on the next prefix.
    frontier = {((0,0),)*len(order)}
    counts = []
    for n in range(1,len(order)+1):
        parents = {p[:n] for p in frontier}
        frontier = {child for child in states if any(better(p,child[:n]) for p in parents)}
        counts.append(len(frontier))
    return counts


def combine(left,right):
    return tuple((a+x,b+y) for (a,b),(x,y) in zip(left,right,strict=True))


def capacities(tables):
    keys = list(tables)
    rows = list(zip(*(tables[k] for k in keys),strict=True))
    paired = [tuple(zip(*r,strict=True)) for r in rows]
    fixed = [combine(a,b) for a,b in paired]
    over,under = (set(x) for x in zip(*paired,strict=True))
    routed = {combine(a,b) for a in over for b in under}
    def summarize(states):
        paths = {}
        for order in permutations(range(len(keys))):
            points = {tuple(s[i] for i in order) for s in states}
            paths["-".join(keys[i] for i in order)] = reachable(order,points)
        return dict(vectors=len(set(states)),paths=paths)
    counts = {}
    for indices in permutations(range(len(keys))):
        for n in range(1,len(keys)+1):
            subset = indices[:n]
            key = "-".join(sorted(keys[i] for i in subset))
            if key not in counts:
                counts[key] = sum(better(((0,0),)*n,[s[i] for i in subset]) for s in fixed)
    return dict(triples=len(fixed),eligible=counts,fixed=summarize(fixed),routed=summarize(routed),
                development_only=True,accepted_generations=0,production_authorized=False)


if __name__=="__main__":
    datasets = {k:table(k) for k in u["domains"]}
    results = capacities({k:t for k,(_,t) in datasets.items()})
    results["oracle"] = {k:info for k,(info,_) in datasets.items()}
    print(json.dumps(results,sort_keys=True))
