"""Local, deterministic regression check, with no independence claim."""
from collections import Counter
from hashlib import sha256
import json
from pathlib import Path
import sys


def check(ok):
    if not ok:
        raise ValueError("editor replay changed")


def verify(folder):
    root = Path(__file__).resolve().parents[2]
    binary = root/"CTOLoopRust/engines/kee-search/target/release"
    lines = (folder/"events.jsonl").read_bytes().splitlines(keepends=True)
    check(sha256(b"".join(lines[:1]+lines[2:])).hexdigest() ==
          "23803d1639f6ed5673634ee05c8108a83d132c2703dbd9d2f0aa15f70efc5b1e")
    events = list(map(json.loads,lines))
    check(events[1] == ["worker",[sha256((binary/f).read_bytes()).hexdigest()
                                 for f in ("kee-editor","kee-inherit")]])
    raw = (folder/"report.json").read_bytes()
    check(raw.endswith(b"\n") and events[-1] == ["report",sha256(raw[:-1]).hexdigest()])
    report = json.loads(raw)
    for rel,digest in report["plan"]["versions"].items():
        check(sha256((root/rel).read_bytes()).hexdigest()==digest)
    counts = Counter(k for k,v in events)
    check(counts["registered"]==counts["evaluated"]==700)
    for i,(event,entry) in enumerate(events):
        if event=="registered":
            check(events[i+1][0]=="evaluated" and events[i+1][1][1]["trials"]==entry[1])
    paths = list(report["paths"].values())
    check(len(paths)==6 and report["n"]==23096)
    check(not report["l5_verified"] and not report["production_authorized"]
          and report["accepted_generations"]==0 and report["decision"]=="hold")
    for path in paths:
        for arm in path.values():
            check(len(arm["editors"])==4 and len(arm["probes"])==7)
            check([row["source_evaluations"] for row in arm["trace"]]==[4,8,12])
        check(path["fixed"]["matched"]==path["gated"]["matched"]==path["reset"]["matched"])
    print("Registered slates",counts["registered"],"proposals",3*counts["registered"])
    for arm in paths[0]:
        print(arm,"three direct gains",sum(all(p[arm]["direct"]["strict"]) for p in paths),
              "three matched gains",sum(all(p[arm]["matched"]["strict"]) for p in paths))


if __name__=="__main__":
    verify(Path(sys.argv[1]))
