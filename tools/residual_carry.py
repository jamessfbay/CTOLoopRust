"""Chronological experiment with bounded inherited mixtures and cached diagnosis."""
import hashlib
import json
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
from time import monotonic_ns

here = Path(__file__).resolve()
b = runpy.run_path(str(here.with_name("residual_budget.py")))
t, api, digest, encode, check = (b[k] for k in ("trial","api","digest","encode","check"))
worker = t["worker"].with_name("kee-carry")
source = t["root"]/"LLM-KEE/src/bin/kee-carry.rs"
reviewer = t["reviewer"].with_name("carry_review.py")
ref = runpy.run_path(str(reviewer))
arms = ("raw","carry")


def plan():
    return dict(protocol="carry-formd-dev/1",prior=b["plan"](),arms=arms,
                hashes={f.name:hashlib.sha256(f.read_bytes()).hexdigest()
                        for f in (here,source,reviewer,worker)}, annual_labels=False)


def controller(kind, **kwargs):
    reply = json.loads(subprocess.check_output([worker],input=encode(dict(kind=kind,**kwargs)),
                                               env={},timeout=60))
    check(reply == ref[kind.lower()](**kwargs))
    return reply


def groups(programs):
    unique = []
    for program in programs:
        if program not in unique:
            unique.append(program)
    # Keep the six related variants in one worker request for prefix sharing.
    return [unique[max(0,len(unique)-8):]] + ([unique[:-8]] if len(unique)>8 else [])


def work(train_count, programs):
    prefixes = {tuple(tuple(op) for op in p[:k]) for p in programs for k in range(1,7)}
    return 11*len(prefixes)*train_count


def fit(data, period, batch, programs, costs, journal, timing):
    prior = api["past"](data,period)
    outputs = {}
    for chunk in groups(programs):
        check(1 <= len(chunk) <= 8)
        rows = t["fit"](prior,batch,chunk,journal,timing)
        costs.append([period,len(prior),len(chunk),work(len(prior),chunk)])
        for p,row in zip(chunk,rows,strict=True):
            outputs[digest(p)] = row["stages"]
    return [outputs[digest(p)] for p in programs]


def failures(batch, stages):
    losses = [sum((100000*r[3]-v)**2 for r,v in zip(batch,stage,strict=True)) for stage in stages]
    result = [y-x for x,y in zip(losses[:-1],losses[1:],strict=True)]
    check(result == ref["errors"](batch,stages))
    return result


def experiment(data, queries, weight):
    state = [t["baseline"]]
    cached, records, pending, timing = {}, [], [], []
    for year in api["YEARS"]:
        start = monotonic_ns()
        end = year*2
        errors, costs, journal = [], [], []
        for period in (end-4,end-3):
            if period in cached:
                ident, stages = cached[period]
                check(ident == digest(state))
                journal.append(["reuse",period,ident,digest(stages)])
            else:
                check(year == api["YEARS"][0] and len(state)==1)
                stages, = fit(data,period,data[period],state,costs,journal,timing)
            errors.append(failures(data[period],stages))
        edits = t["submit"](dict(kind="Expand",parent=state[-1],failures=errors),journal,timing)
        check(edits == b["review"]["expand"](state[-1],errors))
        journal.append(["registered",digest([state,edits])])
        practice, curves = [], {}
        for period in (end-2,end-1):
            batch = data[period]
            out = fit(data,period,batch,state+edits,costs,journal,timing)
            mix = controller("Combine",quarters=weight,members=out[:-6],edits=out[-6:])
            curves[period] = [mix["parent"], *mix["children"]]
            practice.append([t["grade"](batch,z[-1]) for z in curves[period]])
        gains = [[sum(v[i]["hits_micro"]-v[0]["hits_micro"] for v in practice),
                  sum(v[0]["error"]-v[i]["error"] for v in practice)] for i in range(7)]
        decision = controller("Advance",quarters=weight,parent=state,edits=edits,gains=gains)
        idx, child = decision["selected"],decision["lineage"]
        journal.append(["locked",digest(practice),digest(decision)])
        cached = {period:(digest(child),paths[idx]) for period,paths in curves.items()}
        # Discard all unused annual fits. Never prune practice proposals from the cost.
        programs = state + ([child[-1]] if idx else [])
        out = fit(data,end,queries[year],programs,costs,journal,timing)
        mix = controller("Combine",quarters=weight,members=out[:len(state)],edits=out[len(state):])
        pair = [mix["parent"][-1],(mix["children"][0] if idx else mix["parent"])[-1]]
        records.append(dict(year=year,parent=state,child=child,selected=idx,errors=errors,
                            edits=edits,gains=gains,journal=journal,costs=costs,lock=digest(pair)))
        pending.append(pair)
        state = child
        timing.append(["round",monotonic_ns()-start])
    return records,pending,timing


def score(records,pending,testing):
    results = []
    for r,pair in zip(records,pending,strict=True):
        check(r["lock"]==digest(pair))
        first,last = [t["grade"](testing[r["year"]],p) for p in pair]
        results.append(dict(year=r["year"],contrast=api["review"].contrast(first,last),
                            scans=sum(x[-1] for x in r["costs"]),n=first["n"]))
    return results


def main():
    folder = Path(tempfile.mkdtemp(prefix="carry.",dir=here.parents[1]/"target"))
    print(folder,flush=True)

    def save(name,value):
        with (folder/name).open("xb") as f:
            f.write(encode(value)+b"\n")

    cfg = plan()
    save("plan.json",cfg)
    train,testing = api["collect"](api["panel"].load(api["base"],api["YEARS"]))
    queries = b["mask"](testing)
    runs, outputs, times = [], [], []
    for q,offset in b["GRID"]:
        data = b["sample"](train,q,offset)
        item = dict(q=q,offset=offset,inventory=digest(data))
        pending = {}
        for arm in arms:
            item[arm],pending[arm],timing = experiment(data,queries,4 if arm=="raw" else q)
            times.append([q,offset,arm,timing])
        if q==4:
            check(item["raw"]==item["carry"])
        save(f"q{q}-{offset}.json",item)
        runs.append(item)
        outputs.append(pending)
        print(q,offset,[[r["selected"] for r in item[a]] for a in arms],flush=True)
    check(cfg==plan())
    save("timing.json",times)
    lock = digest([cfg,runs])
    save("freeze.json",lock)
    results = [{a:score(item[a],p[a],testing) for a in arms}
               for item,p in zip(runs,outputs,strict=True)]
    save("results.json",dict(frozen=lock,results=results,decision="hold",
                             accepted_generations=0,production_authorized=False,l5_verified=False))
    for a in arms:
        print(a,[sum(v[a][i]["contrast"]["both"] for v in results[:-1]) for i in range(3)])


if __name__=="__main__":
    main()
