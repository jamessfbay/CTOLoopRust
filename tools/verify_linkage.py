"""Verify the pinned, local development replay including its event order."""
from hashlib import sha256
import importlib.util
import json
from pathlib import Path
import sys

spec = importlib.util.spec_from_file_location("trial", Path(__file__).with_name("linkage_trial.py"))
trial = importlib.util.module_from_spec(spec)
spec.loader.exec_module(trial)
EXPECTED = "c9f0465cbec53da88f159391dc97524a5344245389146d94cc6f8b2bd025cf55"


def verify(raw, journal):
    data = json.loads(raw)
    if raw != trial.encode(data)+b"\n" or trial.pin(data) != EXPECTED:
        raise ValueError("report drift")
    binary = sha256(trial.WORKER.read_bytes()).hexdigest()
    events = [["plan",trial.pin(trial.PLAN)]]
    for name, marker in (("original","control"),("expanded","expanded"),("training_veto",None)):
        run = data[name]
        if run["plan"] != trial.PLAN:
            raise ValueError("source or plan drift")
        events.extend([["frozen",dict(binary=binary,input=run["input"],order=run["order"])],
                       ["predicted",run["predictions"]],["verified",run["predictions"]]])
        if marker:
            events.append([marker,trial.pin(run)])
    events.append(["report",EXPECTED])
    lines = journal.splitlines()
    if len(lines) != len(events)+1:
        raise ValueError("incomplete replay")
    status, timing = json.loads(lines[-1])
    if (status != "finished" or not isinstance(timing,dict)
            or set(timing) != {"review_us","workers_us","wall_us"}
            or any(type(v) is not int or v < 0 for v in timing.values())):
        raise ValueError("invalid completion")
    events.append([status,timing])
    if journal != b"".join(trial.encode(row)+b"\n" for row in events):
        raise ValueError("journal drift")


if __name__ == "__main__":
    directory = Path(sys.argv[1])
    raw = (directory/"report.json").read_bytes()
    journal = (directory/"events.jsonl").read_bytes()
    verify(raw,journal)
    print("Reproduced hold",EXPECTED,"in",directory)
