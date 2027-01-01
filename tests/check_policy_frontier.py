"""Verify source lineage, identical budgets and transfer outcomes."""
from hashlib import sha256
import json
from pathlib import Path
import runpy
import sys

here = Path(__file__).resolve()
frontier = runpy.run_path(str(here.parents[1]/"tools/policy_frontier.py"))
p = frontier["p"]
pin,check = p["pin"],p["check"]


def verify(folder,dest):
    prior = runpy.run_path(str(here.with_name("check_policy_trial.py")))["verify"](folder)
    lines = (dest/"events.jsonl").read_bytes()
    check(sha256(lines).hexdigest()=="2e5962b80b9aff66ee486aee5db50bdaf8e7f0f126f971ad3062efab620e5a47")
    events = list(map(json.loads,lines.splitlines()))
    r = json.loads((dest/"report.json").read_bytes())
    plan = r["plan"]
    check(events[0]==["freeze",pin(plan)] and events[-1]==["report",pin(r)])
    check(plan["parent"]==pin(prior) and plan["code"]==sha256(frontier["here"].read_bytes()).hexdigest())
    check(pin(plan["paths"])==pin(frontier["explore"](prior)))
    check(not r["l5_verified"] and not r["production_authorized"] and r["decision"]=="hold"
          and r["accepted_generations"]==0)
    check(set(prior["targets"])==set(r["targets"]))
    chains = [v["path"] for v in plan["paths"].values() if len(v["path"])==4]
    check(len(chains)==2 and chains[0]==chains[1])
    for name,rows in r["targets"].items():
        base = prior["targets"][name]
        check(rows["original"]==base["original"] and rows["n"]==base["n"])
        for s,v in zip(plan["frozen"],rows["scores"],strict=True):
            if s in prior["frozen"]:
                check(v==base["scores"][prior["frozen"].index(s)])
    for name,t in prior["sources"].items():
        values = [p["total"](p["choose"](t,s)) for s in chains[0]]
        wins = [h2>h1 and e2<e1 for (h1,e1),(h2,e2) in zip(values,values[1:])]
        print(name,"strict source gains",wins)
    gains = []
    for name,t in r["targets"].items():
        seq = [t["scores"][plan["frozen"].index(s)] for s in chains[0]]
        if all(y["hits"]>x["hits"] and y["brier"]<x["brier"] for x,y in zip(seq,seq[1:])):
            gains.append(name)
    print("Transfer groups with three consecutive gains",gains,"independent 0/3, hold")
    return r


if __name__=="__main__":
    verify(*map(Path,sys.argv[1:]))
