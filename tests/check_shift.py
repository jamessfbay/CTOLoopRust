"""Local deterministic regression and historical choice audit."""
from collections import Counter
from hashlib import sha256
import json
from pathlib import Path
import sys

root = Path(__file__).resolve().parents[2]


def pin(obj):
    return sha256(json.dumps(obj,separators=(",",":"),sort_keys=True,allow_nan=False).encode()).hexdigest()


def check(ok):
    if not ok:
        raise ValueError("transfer replay mismatch")


def journal(folder,digest):
    raw = (folder/"events.jsonl").read_bytes().splitlines(keepends=True)
    check(sha256(b"".join(raw[:1]+raw[2:])).hexdigest()==digest)
    events = list(map(json.loads,raw))
    data = (folder/"report.json").read_bytes()
    check(data.endswith(b"\n") and events[-1]==["report",sha256(data[:-1]).hexdigest()])
    r = json.loads(data)
    check(events[0]==["plan",pin(r["plan"])] and events[1][0]=="workers")
    for group in (r["plan"]["versions"],events[1][1]):
        for rel,h in group.items():
            check(sha256((root/rel).read_bytes()).hexdigest()==h)
    check(r["decision"]=="hold" and r["accepted_generations"]==0 and
          not r["l5_verified"] and not r["production_authorized"])
    return events,r


def totals(records):
    hotels = [row for k,row in records.items() if k.startswith("hotel-")]
    n = sum(row["n"] for row in hotels)
    check(n==23096 and len(hotels)==10)
    for k in hotels[0]["metrics"]:
        m = [r["metrics"][k] for r in hotels]
        hits = sum(r["hits"] for r in m)
        brier = sum(r["brier"]*row["n"] for r,row in zip(m,hotels,strict=True))/n
        print(k,round(hits,3),round(brier,8),sum(r["changed"] for r in m))


def verify(folder):
    events,r = journal(folder,"5d5b6fbb9edc8d8357115513a3e7cc303a499d483986f017ce7b222982a87d0d")
    counts = Counter(k for k,v in events)
    check(counts["registered"]==counts["locked"]==210)
    check(counts["graded"]==counts["batch"]==len(r["records"])==15)
    for i,(k,v) in enumerate(events):
        if k=="registered":
            check(events[i-1][0]=="slate" and events[i+1][0]=="locked")
        if k=="batch":
            row = r["records"][v[0]]
            check(events[i+1]==["graded",[v[0],pin(row["metrics"])]])
            check(len(row["audit"])==7)
            for pool in ("add","1-6-7","6-7-13"):
                for j,level in enumerate(("loss","joint","stable")):
                    changed = 0
                    for evidence in row["audit"]:
                        data = evidence[pool]
                        options = [idx for idx,(saving,hit,stable) in enumerate(data["evidence"])
                                   if saving>0 and (j==0 or hit>0) and (j<2 or stable)]
                        choice = max(options,key=lambda idx:data["evidence"][idx][0],default=None)
                        check(choice==data["choices"][j])
                        changed += choice is not None
                    check(row["metrics"][pool+"_"+level]["changed"]==changed)
    return r


if __name__=="__main__":
    totals(verify(Path(sys.argv[1]))["records"])
