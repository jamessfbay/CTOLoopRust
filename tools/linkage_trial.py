"""Historical method development. Only 2015 answers are scored, never authorize a release."""
from hashlib import sha256
import importlib.util
import json
import os
from pathlib import Path
import resource
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[2]
RUNNER = ROOT/"LLM-Runner/tools/linkage_worker.py"
WORKER = ROOT/"LLM-KEE/target/release/kee-linkage"
VERSIONS = {}


def load(rel):
    path = ROOT/rel
    VERSIONS[rel] = sha256(path.read_bytes()).hexdigest()
    spec = importlib.util.spec_from_file_location(path.stem,path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


base = load("PERFIT-Bench/formd_history.py")
source = load("PERFIT-Bench/formd_linkage.py")
gate = load("PERFITRSI/tools/meta_gate.py")
bounds = load("PERFITRSI/tools/linkage_gate.py")
review = load("NOX/tools/operations/linkage_review.py")
for path in (Path(__file__).resolve(),RUNNER,ROOT/"LLM-KEE/src/bin/kee-linkage.rs",
             ROOT/"LLM-KEE/Cargo.toml",ROOT/"LLM-KEE/Cargo.lock"):
    VERSIONS[str(path.relative_to(ROOT))] = sha256(path.read_bytes()).hexdigest()

PLAN = dict(schema="masked-predecessor/dev3",archive=base.SHA,versions=VERSIONS,
            seeds=[7,17,27],parent=[review.ROOT],train=[2011,2014],development=2015,
            preflight=[2016,2017,2018],target="exact previous accession, one answer",
            historical=True,production_authorized=False,l5_verified=False)


def encode(x):
    return json.dumps(x,separators=(",",":"),sort_keys=True,allow_nan=False).encode()


def pin(x):
    return sha256(encode(x)).hexdigest()


def label(r):
    if r.target is None:
        raise ValueError("outcome masked")
    return r.choices.index(r.target) if r.target in r.choices else -1


def sale(q):
    return next((i for i,x in enumerate(q) if x & 1),0)


def evaluate(rows, output, positions, scored):
    batch = [rows[i] for i in positions]
    masks = [r.masks for r in batch]
    groups = [source.group(r.day) for r in batch]
    sizes = list(map(len,masks))
    gold = list(map(label,batch)) if scored else None
    result = []
    for run in output["runs"]:
        child = [run["child"]["predictions"][i] for i in positions]
        controls = dict(latest=[0]*len(batch),sale_date=list(map(sale,masks)),
                        parent=[run["parent"]["predictions"][i] for i in positions])
        report = bounds.compare(gate,groups,sizes,controls,child,gold)
        record = dict(seed=run["seed"],report=report,
                      disagreements={k:sum(a!=b for a,b in zip(v,child,strict=True)) for k,v in controls.items()})
        if scored:
            record["capacity"] = bounds.capacity(masks,groups,controls["parent"],gold)
            record["hits"] = {k:sum(a==b for a,b in zip(v,gold,strict=True))
                              for k,v in dict(**controls,child=child).items()}
        result.append(record)
    return dict(cases=len(batch),absent_target=gold.count(-1) if scored else None,seeds=result)


def run_panel(records, log, inventory, lossless=False):
    expected = [f"{y}-{m:02}" for y in range(2011,2019) for m in (1,7)]
    if list(inventory)!=expected or any(v["cases"]<gate.MIN_CASES or v["groups"]!=13
            or v["smallest"]<gate.MIN_GROUP_CASES for v in inventory.values()):
        raise ValueError("support")
    if any((r.target is None)!=(r.day.year>2015) for r in records):
        raise ValueError("mask boundary")
    train = [dict(case=r.case,year=r.day.year,options=r.masks,label=label(r))
             for r in records if r.day.year<=2014]
    rows = [r for r in records if r.day.year>=2015]
    # Commit to case order and choices before exposing the masked feature arrays.
    order = pin([[r.issuer,r.case,r.day.isoformat(),r.choices] for r in rows])
    payload = dict(parent=PLAN["parent"],seeds=PLAN["seeds"],train=train,queries=[r.masks for r in rows])
    if lossless:
        payload["lossless"] = True
    log("frozen",dict(order=order,input=pin(payload),binary=sha256(WORKER.read_bytes()).hexdigest()))
    answer = subprocess.check_output([sys.executable,"-IB",RUNNER],env={},input=encode(payload),timeout=90)
    output = json.loads(answer)
    log("predicted",pin(output))
    reference = review.Reference(train)
    review.verify(payload,output,reference,encode)
    log("verified",pin(output))
    panels = {}
    for cohort in expected[8:]:
        indices = [i for i,r in enumerate(rows) if source.group(r.day).startswith(cohort)]
        panels[cohort] = evaluate(rows,output,indices,cohort.startswith("2015"))
    held = [k for k,v in panels.items() if any(s["report"]["decision"]=="hold" for s in v["seeds"])]
    report = dict(plan=PLAN,inventory=inventory,train=len(train),order=order,input=pin(payload),
                  predictions=pin(output),search=output["search"],rules=[dict(seed=r["seed"],
                  parent=r["parent"]["rules"],child=r["child"]["rules"]) for r in output["runs"]],
                  panels=panels,held=held,decision="hold" if held else "requires_independent_review",
                  blind_outcomes_scored=0,accepted_generations=0,production_authorized=False,l5_verified=False)
    return report


def run(log):
    log("plan",pin(PLAN))
    records = list(source.load(base))
    inventory = source.inventory(records)
    original = [r._replace(masks=tuple(x & 4095 for x in r.masks)) for r in records]
    control = run_panel(original,log,inventory)
    if (control["input"]!="b1d04fc8e7de9652e93e62df7cf2a3fbf2cfd2909ac527f46cb8bd64a53d5f73"
            or control["predictions"]!="28bce94204bb56856e60ec9a654d27833de5aae1acda799582f5f0390ec7d84e"):
        raise ValueError("original run changed")
    log("control",pin(control))
    expanded = run_panel(records,log,inventory)
    if expanded["predictions"]!=control["predictions"]:
        raise ValueError("feature control drift")
    log("expanded",pin(expanded))
    veto = run_panel(records,log,inventory,True)
    for first,second in zip(control["rules"],veto["rules"],strict=True):
        if first["parent"]!=second["parent"]:
            raise ValueError("baseline drift")
    result = dict(original=control,expanded=expanded,training_veto=veto,production_authorized=False,
                  l5_verified=False,accepted_generations=0)
    log("report",pin(result))
    return result


def main(path):
    started = time.monotonic_ns()
    with path.open("xb") as stream:
        def log(name,value):
            stream.write(encode([name,value])+b"\n")
            stream.flush()
            os.fsync(stream.fileno())
        completed = False
        try:
            result = run(log)
            print(encode(result).decode())
            completed = True
        finally:
            cost = {}
            for name,part in (("review",resource.RUSAGE_SELF),("workers",resource.RUSAGE_CHILDREN)):
                usage = resource.getrusage(part)
                cost[name+"_us"] = round((usage.ru_utime+usage.ru_stime)*1e6)
            log("finished" if completed else "failed",dict(**cost,wall_us=(time.monotonic_ns()-started)//1000))


if __name__=="__main__":
    main(Path(sys.argv[1]))
