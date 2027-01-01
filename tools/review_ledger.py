"""Bind a local development replay to its complete attempt journal and frozen report."""
from collections import Counter
from importlib.util import module_from_spec, spec_from_file_location
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[1]
spec = spec_from_file_location("factor", ROOT.parent/"LLM-Runner/tools/factor_review.py")
factor = module_from_spec(spec)
spec.loader.exec_module(factor)
v1, require = factor.v1, factor.require
FACTOR_PIN = "cdbd465f2ce3a236a2dce750e1626593608b5165238b277c1a4b3483b7b102ec"


def attempts(report, mode):
    rows = iter(report["results"])
    for i, (year, seed) in enumerate((y,s) for y in factor.branch.years for s in factor.runner.SEEDS):
        if mode == "branch":
            row = next(rows)
            key = {k:v for k,v in row.items() if k not in ("arms","chain")}
            arms = ("branch","greedy") if (year+i%3)%2 else ("greedy","branch")
            for arm in arms:
                result = row["arms"][arm]
                yield dict(key=key, arm=arm), result.pop("timing"), result
        else:
            for arm in factor.order(i, mode=="reverse"):
                row = next(rows)
                key = row["key"]
                require((key["year"],key["seed"],key["arm"]) == (year,seed,arm), "trial order")
                yield dict(key=key), row.pop("timing"), row["outcome"]
    require(next(rows, None) is None, "extra trial")


def check_events(report, events, mode):
    require(mode in ("branch","forward","reverse"), "unknown mode")
    legacy = mode == "branch"
    worker, reviewer, wall = ("worker_us","reviewer_us","wall_us") if legacy else ("worker","reviewer","wall")
    cumulative = "cumulative_us" if legacy else "cumulative"
    spent, cpu = Counter(), Counter()
    require(len(events) == (36 if legacy else 108), "journal length")
    for i,(identity, timing, outcome) in enumerate(attempts(report,mode)):
        arm = identity["arm"] if legacy else identity["key"]["arm"]
        require(set(timing)=={worker,reviewer,wall} and all(type(x) is int and x>=0 for x in timing.values())
                and timing[wall]>0, "invalid measurement")
        cpu[arm] += timing[worker]
        spent[arm] += timing[worker]+timing[reviewer]
        require(spent[arm]<=factor.branch.limit, "budget exceeded")
        start = dict(**identity, status="started")
        end = dict(**identity, status="ok", timing=timing, outcome=outcome, **{cumulative:spent[arm]})
        require(v1.encode(events[2*i:2*i+2])==v1.encode([start,end]), "attempt mismatch")
    if not legacy:
        report["results"].sort(key=lambda r: (r["key"]["year"],r["key"]["seed"],r["key"]["arm"]))
    return cpu, spent


def check(report, events, mode):
    cpu, spent = check_events(report, events, mode)
    pin = factor.HISTORY if mode=="branch" else FACTOR_PIN
    require(report["development"] is True and report["l5_verified"] is False, "scope drift")
    factor.receipt.verify(v1.encode(dict(body=report,receipt=pin)), pin)
    if mode=="branch":
        factor.frozen()
    for arm in sorted(spent):
        print(arm, "worker CPU us", cpu[arm], "total CPU us", spent[arm])
    print(mode, pin, "development only")


if __name__=="__main__":
    mode, report_path, events_path = sys.argv[1:]
    check(factor.parse(Path(report_path).read_bytes()),
          [factor.parse(line) for line in Path(events_path).read_bytes().splitlines()], mode)
