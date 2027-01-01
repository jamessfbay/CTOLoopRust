"""Post-hoc controls. Freeze the original ten-round report before use."""
from importlib.util import module_from_spec,spec_from_file_location
from pathlib import Path
import subprocess
import sys
import json
import math

HERE = Path(__file__).resolve()
spec = spec_from_file_location("rounds",HERE.parents[2]/"LLM-Runner/tools/booking_rounds.py")
exp = module_from_spec(spec)
spec.loader.exec_module(exp)
PIN = "df765f433028e7c6acbc8f24c2eb1f6b926eeef0578275af0b41400816d2cc7d"
FIXTURE = HERE.parents[1]/"tests/fixtures/booking-dev-v1.json"


def control(report, groups):
    # Do not add analysis code to the original worker's frozen plan.
    path = exp.ROOT/"BI/services/api/app/booking_allocation.py"
    spec = spec_from_file_location("allocation", path)
    allocation = module_from_spec(spec)
    spec.loader.exec_module(allocation)
    monthly = []
    for i,r in enumerate(report["records"]):
        m = r["month"]
        if m < exp.data.FIRST:
            continue
        train,rows = exp.data.split(groups,m)
        rewards,_ = exp.feedback(report["records"][:i],m)
        raw = exp.frame(train,rows,rewards,m)
        exp.require(exp.sha256(raw).hexdigest()==r["input_sha256"] and exp.pin(rows)==r["evaluation_digest"],"frame")
        out = json.loads(subprocess.check_output([exp.WORKER],input=raw,timeout=20,env={}),
                         object_pairs_hook=exp.receipt._unique)
        exp.require(exp.pin(out)==r["predictions"],"prediction")
        days,hotels,labels = [v.day for v in rows],[v.features[0] for v in rows],[v.label for v in rows]
        ref = [v[0][0] for v in out["scores"]]
        base = allocation.fixed_hotel_slots(days,hotels,labels,ref,ref)
        for h,c in base.items():
            exp.review.close([c["slots"],c["hits"]],[r["daily"]["baseline"]["by_hotel"][h][k] for k in ("slots","hits")])
        monthly.append(allocation.fixed_hotel_slots(days,hotels,labels,ref,[v[2] for v in out["scores"]]))
    return {h:{k:math.fsum(d[h][k] for d in monthly) for k in ("slots","hits")} for h in ("City","Resort")}


def sensitivity(groups, log):
    """Refit every stage using one row per full source digest, including warmup."""
    distinct = {m:list({r.source:r for r in rows}.values()) for m,rows in groups.items()}
    records = []
    def event(stage,body):
        log.write(exp.encode([stage,body])+b"\n")
        log.flush()
    for m in range(exp.data.FIRST-8,exp.data.PERIODS[-1]+1):
        row = exp.process(distinct,records,m,event)
        exp.require(row["cases"]==row["unique_sources"],"duplicate")
        records.append(row)
    return dict(heads=[r["head"] for r in records],
                aggregate=exp.summary.summarize(records[8:],exp.interval))


if __name__=="__main__":
    report = exp.receipt.verify(FIXTURE.read_bytes(),PIN)
    groups = exp.data.load()
    fixed = control(report,groups)
    with Path(sys.argv[1]).open("xb") as log:
        unique = sensitivity(groups,log)
    versions = {p.name:exp.sha256(p.read_bytes()).hexdigest() for p in
                (HERE,exp.ROOT/"BI/services/api/app/booking_allocation.py")}
    body = dict(original=PIN,versions=versions,fixed=fixed,unique=unique,
                production_authorized=False,development=True,l5_verified=False)
    print(json.dumps(dict(body=body,receipt=exp.pin(body)),sort_keys=True,indent=2))
