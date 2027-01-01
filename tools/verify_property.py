"""Validate the frozen paired replays and an optional externally supplied journal digest."""
import importlib.util
from pathlib import Path
import sys

HERE = Path(__file__).resolve()
spec = importlib.util.spec_from_file_location("experiment", HERE.parents[2]/"LLM-Runner/tools/booking_property.py")
experiment = importlib.util.module_from_spec(spec)
spec.loader.exec_module(experiment)
e = experiment.e
journal = experiment.module("LLM-CLAW/tools/property_journal.py")
PIN = "e6a7b35b13eaca34eb4af6c40befa026add011ca6f991901ff0dd95b26a261c0"


def verify(work, expected_digest=None):
    report = e.receipt.verify((work/"report.json").read_bytes(), PIN)
    for name in ("raw","distinct"):
        panel = report[name]
        e.require(panel["plan"]["versions"]==experiment.versions and
                  panel["plan"]["base"]==e.pin(e.PLAN),"source drift")
        e.require(panel["aggregate"]==experiment.summary.summarize(panel["records"][8:],e.interval),
                  "paired metrics drift")
    return journal.verify(report,(work/"journal.jsonl").read_bytes(),e.receipt._unique,expected_digest)


if __name__=="__main__":
    print(verify(Path(sys.argv[1]),*sys.argv[2:]))
