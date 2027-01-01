"""Audit the whole filed search space against an already frozen replay."""
from collections import Counter, defaultdict
from hashlib import sha256
import json
from pathlib import Path
import runpy
import sys

scope = runpy.run_path(str(Path(__file__).with_name("contrast_trial.py")))
trial = scope["trial"]
review = scope["review"]
index = trial.load("LLM-KG/tools/contrast_index.py")
capacity = trial.load("PERFITRSI/tools/contrast_capacity.py")


def run(directory):
    lines = (directory/"events.jsonl").read_bytes().splitlines(keepends=True)
    if sha256(b"".join(lines[2:-1])).hexdigest()!="9a0cffef7be1df8133fb25b9e5360376942f9ac917f7df15d0738cb0de4d5b9a":
        raise ValueError("fit history drift")
    report = json.loads((directory/"report.json").read_bytes())
    if trial.pin(report)!="7a200ac68c2b9cd9fa7996e2528586e52a47027cd033610d3e2ad8726b7c944c":
        raise ValueError("report drift")
    events = [json.loads(line) for line in lines]
    fits = {x[1][1]:(x[1][2],events[i+1][1]) for i,x in enumerate(events)
            if x[0]=="fit" and x[1][0]=="select"}
    source = trial.source
    rows = list(scope["features"].enrich(trial.base,source,list(source.load(trial.base))))
    source.inventory(rows)
    train = [r for r in rows if r.day.year<=2014]
    batch = [r for r in rows if r.day.year>=2015]
    if trial.pin([[r.issuer,r.case,r.day.isoformat(),r.choices] for r in batch])!=report["order"]:
        raise ValueError("order")
    windows = defaultdict(dict)
    for i,r in enumerate(batch):
        if r.day.year>=2016:
            if r.target is not None:
                raise ValueError("label exposed")
            group = source.group(r.day)
            windows[group[:7]][i] = group
    queries = [r.masks for r in batch]
    masked = set().union(*windows.values())
    pooled = Counter()
    audits = []
    for arm in report["arms"]["select"]["search"]:
        seed = arm["seed"]
        sampled = [dict(year=r.day.year,label=trial.label(r),options=r.masks)
                   for r in train if scope["runner"].sample(seed,r.case)]
        if trial.pin(dict(train=sampled,queries=queries,select=True))!=fits[seed][0]:
            raise ValueError("fit input drift")
        grid = defaultdict(list)
        for mask,s,p,_,_ in arm["trials"]:
            grid[mask].append((s,p))
        signatures = Counter()
        predictions = list(map(trial.sale,queries))
        for mask,policies in grid.items():
            counts = review.estimate(dict(r,options=[x&mask for x in r["options"]]) for r in sampled)
            keys = [review.accepted(counts,p) for p in policies]
            signatures.update(index.signatures(queries,mask,keys))
            if arm["policy"][0]==mask:
                selected = keys[policies.index(tuple(arm["policy"][1:]))]
                for i,j in next(iter(index.signatures(queries,mask,[selected]))):
                    predictions[i]=j
        if trial.pin(dict(trials=arm["trials"],policy=arm["policy"],predictions=predictions))!=fits[seed][1]:
            raise ValueError("predictor disagreement")
        restricted = {tuple(pair for pair in sig if pair[0] in masked) for sig in signatures}
        audits.append(dict(seed=seed,policies=sum(signatures.values()),distinct=len(signatures),
                           unchanged=signatures[()],**capacity.inspect(trial.gate,windows,restricted)))
        pooled.update(restricted)
    return dict(per_seed=audits,**capacity.inspect(trial.gate,windows,pooled))


if __name__=="__main__":
    print(json.dumps(run(Path(sys.argv[1])),sort_keys=True))
