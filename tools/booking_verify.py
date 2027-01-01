"""Verify the frozen local hotel experiment and the chronological execution journal."""
from importlib.util import module_from_spec,spec_from_file_location
from pathlib import Path
import json
import sys

HERE = Path(__file__).resolve()
spec = spec_from_file_location("controls",HERE.with_name("booking_controls.py"))
controls = module_from_spec(spec)
spec.loader.exec_module(controls)
exp = controls.exp
CONTROL_PIN = "524a13510efa2e727f75cca2d40f6361b0e0afb8fe6cad19160cf3f666ee2e2f"
BLIND = ("month","plan","parents","train","cases","train_digest","input_sha256","unique_sources","latest_training")


def verify_log(report, events):
    rows = report["records"]
    exp.require(len(rows)==18 and len(events)==72,"incomplete journal")
    previous = exp.pin(exp.PLAN)
    totals = {key:0 for key in ("worker_us","reviewer_us","wall_us")}
    for i,r in enumerate(rows):
        month = exp.data.FIRST-8+i
        exp.require(r["month"]==month and r["plan"]==exp.pin(exp.PLAN)
                    and r["head"]==exp.pin({k:v for k,v in r.items() if k!="head"}),"report chain")
        exp.require(r["latest_training"]<exp.data.start(month).toordinal(),"training delay")
        rewards,parents = exp.feedback(rows[:i],month)
        exp.require(parents==r["parents"] and len(rewards)==max(0,i-3),"feedback delay")
        expected = [dict(stage="started",body=dict(month=month,previous=previous)),
                    dict(stage="frozen",body={k:r[k] for k in BLIND}),
                    dict(stage="predicted",body=dict(month=month,predictions=r["predictions"]))]
        exp.require(exp.encode(events[4*i:4*i+3])==exp.encode(expected),"journal drift")
        stop = events[4*i+3]
        exp.require(stop["stage"]=="finished" and stop["body"]["head"]==r["head"]
                    and stop["body"]["month"]==month,"unfinished attempt")
        for k in totals:
            value = stop["body"][k]
            exp.require(type(value) is int and value>0,"invalid cost")
            if i>=8:
                totals[k] += value
        previous = r["head"]
    return totals


CONTROL_LOG_PIN = "959b6960b9d2c0f17ff1070eb8f7b1815774c4b27002ef5202cf60a869a8f67d"


def verify_controls(raw):
    exp.require(exp.sha256(raw).hexdigest()==CONTROL_LOG_PIN,"control journal drift")
    entries = [parse(line) for line in raw.splitlines()]
    exp.require(len(entries)==36,"incomplete control journal")
    for i in range(18):
        (a,frame),(b,prediction) = entries[2*i:2*i+2]
        exp.require((a,b)==("frozen","predicted")
                    and frame["month"]==prediction["month"]==exp.data.FIRST-8+i
                    and set(frame)==set(BLIND) and set(prediction)=={"month","predictions"},
                    "control journal order")


def parse(raw):
    doc = json.loads(raw,object_pairs_hook=exp.receipt._unique)
    exp.encode(doc)
    return doc


if __name__=="__main__":
    work = Path(sys.argv[1])
    exp.receipt.verify(controls.FIXTURE.read_bytes(),controls.PIN)
    report = exp.receipt.verify((work/"report.json").read_bytes(),controls.PIN)
    events = [parse(line) for line in (work/"attempts.jsonl").read_bytes().splitlines()]
    print("evaluation costs",verify_log(report,events))
    verify_controls((work/"controls.jsonl").read_bytes())
    sensitivity = exp.receipt.verify((work/"controls.json").read_bytes(),CONTROL_PIN)
    exp.require(sensitivity["original"]==controls.PIN,"control drift")
    print("All 10 months, 8 warmups, policy updates and controls reproduced. Development only.")
