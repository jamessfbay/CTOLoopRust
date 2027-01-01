"""Offline reproducibility audit, including all rejected proposals."""
from collections import Counter
from pathlib import Path
from hashlib import sha256
import json
import math
import runpy
import sys

here = Path(__file__).resolve()
api = runpy.run_path(str(here.parents[1]/"tools/atoms_pair.py"))
a = api["a"]
check,pin = a["check"],a["pin"]


def read(folder,expected):
    raw = (folder/"report.json").read_bytes()
    report = json.loads(raw)
    lines = (folder/"events.jsonl").read_bytes().splitlines(keepends=True)
    log = list(map(json.loads,lines))
    # Exclude only the platform-specific worker hash, matched separately.
    journal = b"".join(row for row,event in zip(lines,log,strict=True) if event[0]!="worker")
    wanted = ("58fc62bd60561edd7c0d2b0b2888109e8b6590259b0eb8c2e1adba949e660477" if "plan" in report
              else "01e44d53a57ea36d38dd14fe7a0d54350f907381a092800a850aabb9dfe5648d")
    check(sha256(journal).hexdigest()==wanted)
    check(log[-1]==["report",pin(report)] and pin(report)==expected)
    check(report["decision"]=="hold" and not report["l5_verified"] and
          report["accepted_generations"]==0 and not report["production_authorized"])
    timing = json.loads((folder/"timing.json").read_bytes())
    check([(t["label"],t["policy"]) for t in timing]==[(v[0],v[1]) for k,v in log if k=="fit"])
    for t in timing:
        check(all(math.isfinite(t[k]) and t[k]>=0 for k in ("worker_cpu","host_fit_cpu")))
    freeze, = [idx for idx,(k,_) in enumerate(log) if k=="freeze"]
    for i,(k,v) in enumerate(log):
        if k=="fit":
            check(log[i+1][0]=="trained")
            if i<freeze:
                check(log[i+2][0]=="locked")
        if k in ("graded","blind","panel_locked"):
            check(i>freeze)
        if k in ("selected","proposals","reset"):
            check(i<freeze)
    return report,log


def verify(folder):
    r,events = read(folder,"f3231d521f3ad5486a09129cfaa389ade8ac51f6e9ddc277f9efe32e149ba4e1")
    check(events[0]==["plan",pin(r["plan"])])
    check(events[1]==["worker",sha256(a["worker"].read_bytes()).hexdigest()])
    for path,digest in r["plan"]["versions"].items():
        check(sha256((a["root"]/path).read_bytes()).hexdigest()==digest)
    check(sum(r["sizes"])==8387900 and len(r["sizes"])==7)
    count = Counter(k for k,v in events)
    check(count["fit"]==90 and count["panel_locked"]==count["graded"]==6)
    check(["freeze",pin([r["records"],r["path"],r["resets"],r["policies"]])] in events)
    for i in range(3):
        for reset in (False,True):
            parent = 0 if reset else r["path"][i]
            winner = r["resets"][i]["winner"] if reset else r["path"][i+1]
            t = r["resets"][i]["scores"] if reset else r["records"][i]
            opts = [parent]+[parent^(1<<j) for j in range(12)]
            check(set(map(int,t))==set(opts))
            check((["reset",[i,opts]] if reset else ["proposals",[i,parent,opts]]) in events)
            check(a["select"](parent,{int(k):v for k,v in t.items()})==winner)
            check(all(v["n"]==r["sizes"][i+1] for v in t.values()))
        for panels in r["panels"].values():
            check(["graded",pin(panels[i])] in events)
            check(all(v["n"]==r["sizes"][i+4] for v in panels[i].values()))
    return r


def paired(folder,first):
    r,events = read(folder,"16e2e3dcdabc16be6ea3cfb834e180214e5ba6e833d46104506e4033cf2a08b9")
    check(events[0]==["plan",[pin(first),sha256(api["here"].read_bytes()).hexdigest(),128]])
    check(r["parent"]==pin(first) and r["chains"]["single"]==first["path"])
    check(["freeze",pin([r["chains"],r["records"]])] in events)
    for i,trial in enumerate(r["records"]):
        parent = r["chains"]["dual"][i]
        opts = [parent]+[parent^(1<<j) for j in range(12)]
        check(set(map(int,trial))==set(opts) and ["proposals",[i,parent,opts]] in events)
        check(api["choose"](parent,trial)==r["chains"]["dual"][i+1])
        check(["graded",pin(r["panels"][i])] in events)
    for k,chain in r["chains"].items():
        for label in api["labels"]:
            successes = []
            for i,panel in enumerate(r["panels"]):
                rec = panel[label]
                x,y = [rec["scores"][str(j)] for j in chain[i:i+2]]
                delta = rec["contrasts"][k]
                check(delta["delta"]==[(y["hits_micro"]-x["hits_micro"])/1e6,
                                        (x["error"]-y["error"])/x["n"]/1e12])
                successes.append(a["better"](x,y))
            print(k,label,"paired development gains",successes)
    print("Independent acceptance 0/3. Hold.")
    return r


def budgeted(folder, first):
    robust = runpy.run_path(str(api["here"].with_name("atoms_robust.py")))
    r = json.loads((folder/"report.json").read_bytes())
    log = list(map(json.loads, (folder/"events.jsonl").read_bytes().splitlines()))
    timing = json.loads((folder/"timing.json").read_bytes())
    check(log[0] == ["plan", [pin(first), robust["CAP"], sha256(robust["here"].read_bytes()).hexdigest(),
                               sha256(api["here"].read_bytes()).hexdigest(), sha256(a["worker"].read_bytes()).hexdigest()]])
    check(log[-1] == ["report", pin(r)] and pin(r) == "a6655f08fb825fcf803af9ef687b60458cc1fd232ef8277e3c82be2efd2d066c")
    check(pin(log[1:]) == "d40a7575e785feaa8e01ee311b2cee3d9a21b2358a2a53ae18fbd63583205a15")
    check(r["parent"] == pin(first) and r["cap"] == robust["CAP"] and r["decision"] == "hold"
          and not r["l5_verified"] and not r["accepted_generations"] and not r["production_authorized"])
    check([(v["label"], v["policy"]) for v in timing["fits"]] == [(v[0],v[1]) for k,v in log if k=="fit"])
    check(len(timing["round_host_cpu"]) == 3)
    times = timing["round_host_cpu"] + [timing["blend_host_cpu"]]
    times += [v[t] for v in timing["fits"] for t in ("worker_cpu","host_fit_cpu")]
    check(all(math.isfinite(t) and t >= 0 for t in times))
    cached = set()
    for i, trial in enumerate(r["rounds"]):
        parent, child = r["chain"][i:i+2]
        costs = {int(k):v for k,v in trial["costs"].items()}
        check(set(costs) == {parent} | {parent ^ (1<<j) for j in range(12)})
        ids = robust["schedule"](parent, costs)
        fresh = [k for k in ids if k not in cached]
        check(ids == trial["ids"] and fresh == trial["fresh"])
        check(sum(costs[k] for k in ids) == trial["charged"] <= r["cap"])
        check(sum(costs[k] for k in fresh) == trial["actual"])
        scores = {k:r["search"][str(k)] for k in ids}
        check(all(len(rows)==3 and all(v["scans"]==costs[k] for v in rows) for k,rows in scores.items()))
        check(robust["choose"](parent, scores) == child == trial["child"])
        cached.update(fresh)
    check(cached == set(map(int,r["search"])))
    mix = {int(k):v for k,v in r["mix"]["scores"].items()}
    check(set(mix) == {0} | {4*k+w for k in ids if k!=parent for w in (1,2,3)})
    check(robust["choose"](0, mix) == r["mix"]["winner"])
    print("Scan cap, cached fits and blended proposals verified. Independent acceptance 0/3.")


if __name__ == "__main__":
    check(2 <= len(sys.argv) <= 4)
    first = verify(Path(sys.argv[1]))
    if len(sys.argv) >= 3:
        paired(Path(sys.argv[2]), first)
    if len(sys.argv) == 4:
        budgeted(Path(sys.argv[3]), first)
