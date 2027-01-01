"""Compare fixed and selected feature sets on historical development only."""
from hashlib import sha256
import importlib.util
import json
from pathlib import Path
import subprocess
import sys

spec = importlib.util.spec_from_file_location("linkage",Path(__file__).with_name("linkage_trial.py"))
trial = importlib.util.module_from_spec(spec)
spec.loader.exec_module(trial)
features = trial.load("PERFIT-Bench/formd_contrast.py")
review = trial.load("NOX/tools/operations/contrast_review.py")
runner = trial.load("LLM-Runner/tools/linkage_worker.py")
binary = trial.WORKER.with_name("kee-contrast")
encode, pin = trial.encode,trial.pin


def run_arm(rows,arm,log):
    select = arm=="select"
    bits = 27 if select else int(arm)
    train = [dict(year=r.day.year,case=r.case,label=trial.label(r),options=[m & ((1<<bits)-1) for m in r.masks])
             for r in rows if r.day.year<=2014]
    batch = [r for r in rows if r.day.year>=2015]
    queries = [[m & ((1<<bits)-1) for m in r.masks] for r in batch]
    controls = list(map(trial.sale,queries))
    output = []
    for seed in trial.PLAN["seeds"]:
        sampled = [{k:r[k] for k in ("year","label","options")} for r in train if runner.sample(seed,r["case"])]
        request = dict(train=sampled,queries=queries,select=select)
        log("fit",[arm,seed,pin(request)])
        reply = json.loads(subprocess.check_output([binary],input=encode(request),timeout=45,env={}))
        log("predictions",pin(reply))
        review.verify(sampled,queries,reply,encode,select)
        log("reproduced",pin(reply))
        output.append((seed,reply))
    panels = {}
    partitions = {}
    for i,r in enumerate(batch):
        partitions.setdefault(trial.source.group(r.day)[:7],[]).append(i)
    for cohort,idx in sorted(partitions.items()):
        answers = [trial.label(batch[i]) for i in idx] if cohort.startswith("2015") else None
        sizes = [len(queries[i]) for i in idx]
        groups = [trial.source.group(batch[i].day) for i in idx]
        baseline = [controls[i] for i in idx]
        comparisons = dict(latest=[0]*len(idx),sale_date=baseline,parent=baseline)
        panels[cohort] = [dict(seed=s,**trial.bounds.compare(trial.gate,groups,sizes,comparisons,
            [reply["predictions"][i] for i in idx],answers)) for s,reply in output]
    return dict(panels=panels,search=[dict(seed=s,policy=r["policy"],trials=r["trials"]) for s,r in output],
                decision="hold" if any(s["decision"]=="hold" for panel in panels.values() for s in panel)
                else "requires_independent_review")


def experiment(log):
    versions = dict(trial.VERSIONS)
    for path in (Path(__file__).resolve(),trial.ROOT/"LLM-KEE/src/bin/kee-contrast.rs"):
        versions[str(path.relative_to(trial.ROOT))]=sha256(path.read_bytes()).hexdigest()
    plan = dict(versions=versions,archive=trial.base.SHA,train=[2011,2014],development=2015,
                masked=[2016,2017,2018],seeds=trial.PLAN["seeds"],arms=["12","15","27","select"],parent="first_sale_then_latest")
    log("plan",pin(plan))
    log("binary",sha256(binary.read_bytes()).hexdigest())
    original = list(trial.source.load(trial.base))
    inventory = trial.source.inventory(original)
    rows = list(features.enrich(trial.base,trial.source,original))
    if (any((r.target is None)!=(r.day.year>2015) for r in rows)
        or any(r._replace(masks=tuple(x&32767 for x in r.masks))!=old
               for r,old in zip(rows,original,strict=True))):
        raise ValueError("panel drift")
    order = pin([[r.issuer,r.case,r.day.isoformat(),r.choices] for r in rows if r.day.year>=2015])
    if order!="44778f4a98d95212a7b8ff9adcb6d19640e96a2932412413059f4c6743956d54":
        raise ValueError("case order changed")
    log("freeze",order)
    arms = {str(k):run_arm(rows,k,log) for k in plan["arms"]}
    result = dict(plan=plan,inventory=inventory,order=order,arms=arms,blind_outcomes_scored=0,
                  accepted_generations=0,l5_verified=False,production_authorized=False)
    log("report",pin(result))
    return result


if __name__=="__main__":
    with Path(sys.argv[1]).open("xb") as stream:
        def write(name,value):
            stream.write(encode([name,value])+b"\n")
            stream.flush()
        report = experiment(write)
        print(encode(report).decode())
