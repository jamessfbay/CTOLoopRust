"""Audit every generated filing program against all controls, with labels masked."""
import contextlib
import json
from pathlib import Path
import runpy
import sys

import numpy as np

check = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tests/check_synthesis.py"))
api = check["api"]
trial = api["trial"]
require = check["require"]


def alternatives(queries, fit):
    x = np.asarray(queries,dtype=np.int64)
    states = [np.full_like(x,500)]
    for node in fit["trials"]:
        table = node["table"]
        index = np.zeros_like(x)
        for b in table["bits"]:
            index = (index<<1) | ((x>>b)&1)
        score = states[node["from"]]+np.asarray(table["steps"])[index]
        states.append(np.clip(score,0,1000))
    require(states[fit["selected"]].tolist()==fit["scores"],"selected path")
    return states[1:]


def inspect(work):
    with contextlib.redirect_stdout(sys.stderr):
        check["check"](work)
    records = json.loads((work/"report.json").read_bytes())
    events = [json.loads(row) for row in (work/"events.jsonl").read_bytes().splitlines()]
    evidence = {v:events[i+1][1] for i,(kind,v) in enumerate(events) if kind=="request"}
    context = api["context"]
    rows = list(context["features"].enrich(trial.base,trial.source,list(trial.source.load(trial.base))))
    trial.source.inventory(rows)
    batch = [r for r in rows if r.day.year>=2015]
    queries = [x for r in batch for x in api["options"](r)]
    reserved = [r for r in batch if r.day.year>=2016]
    require(len(reserved)==8075 and all(r.target is None for r in reserved)
            and batch[-len(reserved):]==reserved,"reserved partition")
    windows = {}
    for i,r in enumerate(reserved):
        group = trial.source.group(r.day)
        windows.setdefault(group[:7],{})[i] = group
    sale = [trial.sale(r.masks) for r in reserved]
    capacity = trial.load("PERFITRSI/tools/contrast_capacity.py")
    all_changed = {}
    results = []
    for row in records["filings"]:
        if row["year"]!=2015:
            continue
        seed = row["seed"]
        train = list(api["labelled"](r for r in rows if r.day.year<=2013
                                     and context["runner"].sample(seed,r.case)))
        tune = list(api["labelled"](r for r in rows if r.day.year==2014))
        def replay(arm):
            request = dict(train=train,tune=tune,queries=queries,credit=row["arms"][arm]["prior"])
            fit = api["review"].reference(request)
            require(evidence[trial.pin(request)]==trial.pin(fit),"unpinned trajectory")
            return fit
        parent = api["choose"](batch,replay("parent")["scores"])[-len(reserved):]
        candidates = alternatives(queries,replay("child"))
        signatures = {k:set() for k in ("parent","sale_date","latest")}
        clear = []
        per_window = dict.fromkeys(windows,0)
        for state in candidates:
            answers = api["choose"](batch,state.tolist())[-len(reserved):]
            panels = api["filing_report"](reserved,answers,parent)
            require(all(not v["scored"] for v in panels.values()),"unexpected score")
            for name,v in panels.items():
                per_window[name] += int(v["decision"]=="eligible_to_score")
            clear.append(sum(v["decision"]=="eligible_to_score" for v in panels.values()))
            for k,control in (("parent",parent),("sale_date",sale),("latest",[0]*len(sale))):
                signatures[k].add(tuple((i,v) for i,v in enumerate(answers) if v!=control[i]))
            for i,ans in enumerate(answers):
                if ans != sale[i] and ans != parent[i] and ans!=0:
                    all_changed.setdefault(i,set()).add(ans)
        bounds = {k:capacity.inspect(trial.gate,windows,s)["windows"] for k,s in signatures.items()}
        results.append(dict(seed=seed,bounds=bounds,eligible_per_window=per_window,eligible_window_counts=clear))
    return dict(by_seed=results,scored=False,production_authorized=False,l5_verified=False,
                cases_with_alternative_distinct_from_all_controls=len(all_changed))


if __name__=="__main__":
    print(trial.encode(inspect(Path(sys.argv[1]))).decode())
