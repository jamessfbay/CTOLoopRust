"""Validate an offline feature search journal and its frozen transfer results."""
from collections import Counter
from hashlib import sha256
import json
from pathlib import Path
import sys


def check(ok):
    if not ok:
        raise ValueError("feature replay mismatch")


def pin(item):
    return sha256(json.dumps(item,sort_keys=True,separators=(",",":"),allow_nan=False).encode()).hexdigest()


def audit_paths(report):
    lineages = report["lineages"]
    complete = {}
    attempted = 0
    for name,entry in report["archive"].items():
        order = name.split("-")
        active = 1
        check([r["distinct"] for r in entry["rounds"]]==report["capacity"]["adjacent"][name])
        for r in entry["rounds"]:
            check(r["tested"]==45*active and r["distinct"]<=r["passed"]<=r["tested"])
            attempted += r["tested"]
            active = r["passed"]
        check(active==len(entry["complete"]))
        for i,item in enumerate(entry["complete"]):
            complete[f"{name}-{i}"] = item
            path = item["path"]
            check(len(path)==4 and path[0]==report["plan"]["base"])
            prior = {}
            for j,(a,b,stage) in enumerate(zip(path[:-1],path[1:],item["stages"],strict=True),1):
                check(len(set(a)&set(b))==2 and set(stage)==set(order[:j]))
                strict = False
                for domain,step in stage.items():
                    old,new = step["before"],step["after"]
                    if domain in prior:
                        check(old==prior[domain])
                    dh = new["hits"]-old["hits"]
                    de = old["brier"]-new["brier"]
                    check(min(dh,de)>=0)
                    strict |= min(dh,de)>0
                    prior[domain] = new
                check(strict)
    check(attempted==1485 and complete==lineages["archive"] and len(complete)==4)
    check(len({tuple(r["path"][-1]) for r in complete.values()})==2)


def verify(folder):
    root = Path(__file__).resolve().parents[2]
    binary = root/"CTOLoopRust/engines/kee-search/target/release"
    lines = (folder/"events.jsonl").read_bytes().splitlines(keepends=True)
    check(sha256(b"".join(lines[:1]+lines[2:])).hexdigest()=="03ddd6e9325b37c3ff173b5a25890d1c33a1745f4eb88a4c95777f30529b9ffc")
    events = list(map(json.loads,lines))
    check(events[1]==["workers",[sha256((binary/f).read_bytes()).hexdigest()
                                for f in ("kee-features","kee-revise","kee-inherit")]])
    raw = (folder/"report.json").read_bytes()
    check(raw.endswith(b"\n") and events[-1]==["report",sha256(raw[:-1]).hexdigest()])
    report = json.loads(raw)
    plan = report["plan"]
    check(events[0]==["plan",pin(plan)])
    for rel,digest in plan["versions"].items():
        check(sha256((root/rel).read_bytes()).hexdigest()==digest)
    counts = Counter(k for k,v in events)
    check(counts["registered"]==counts["locked"] and counts["edge"]==1485)
    check(counts["freeze"]==counts["target_done"]==1 and counts["weeks"]==3)
    frozen = False
    for i,(key,value) in enumerate(events):
        if key=="freeze":
            check(value==pin(report["lineages"]))
            frozen = True
        if key=="tasks":
            check(value[0] in plan["targets" if frozen else "sources"])
            check(value[2][-1]==report["n"][value[0]])
        if key=="registered":
            check(events[i+1][0]=="locked")
            check(len(value[1])==(3 if frozen else 18))
        if key in ("proposals","edge","decision","frontier"):
            check(not frozen)
    check(events[-2]==["target_done",pin(report["targets"])])
    audit_paths(report)
    check(set(report["targets"])==set(plan["targets"]))
    for name,arms in report["targets"].items():
        seen = {}
        for mode,paths in report["lineages"].items():
            for order,item in paths.items():
                for slate,row in zip(item["path"],arms[mode][order],strict=True):
                    check(seen.setdefault(tuple(slate),row)==row)
        check(seen[tuple(plan["base"])]==report["baselines"][name]["fixed"])
        original = report["baselines"][name]["unchanged"]
        wins = sum(a["hits"]>original["hits"] and a["brier"]<original["brier"]
                   for a in seen.values())
        check(len(seen)==10 and wins==0)
        for path in arms["archive"].values():
            end = path[-1]
            if name in ("formd-2023","formd-2024"):
                check(end["hits"]<original["hits"] and end["brier"]>original["brier"])
            else:
                check(end["changed"]==0 and all(end[k]==v for k,v in original.items()))
        print(name,report["n"][name],"wins over unchanged",wins,"distinct portfolios",len(seen),
              "strict three-step gains",sum(all(b["hits"]>a["hits"] and b["brier"]<a["brier"]
              for a,b in zip(path,path[1:])) for path in arms["archive"].values()))
    check(not report["l5_verified"] and not report["production_authorized"]
          and report["accepted_generations"]==0 and report["decision"]=="hold")
    print("Verified",counts["registered"],"jobs. Independent generations 0/3. Hold.")
    return report


if __name__=="__main__":
    verify(Path(sys.argv[1]))
