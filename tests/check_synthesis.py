"""Replay commitments and execution invariants. Local regression only."""
from hashlib import sha256
import json
from pathlib import Path
import runpy
import sys

api = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/synthesis_trial.py"))
pin = api["pin"]


def require(ok, what):
    if not ok:
        raise ValueError(what)


def check(work):
    lines = (work/"events.jsonl").read_bytes().splitlines(keepends=True)
    data = json.loads((work/"report.json").read_bytes())
    require(json.loads(lines[0])==["plan",pin(data["plan"])] and
            json.loads(lines[-1])==["report",pin(data)], "report linkage")
    require(sha256(b"".join(lines[1:-1])).hexdigest()=="95d5aefcf4b0c93d97f7a51985d018edbab421fdaf25cd547fb61b58e0a434f0","journal drift")
    require(data["decision"]=="hold" and not any(data[k] for k in
            ("accepted_generations","blind_outcomes_scored","l5_verified","production_authorized")),
            "unsupported claim")
    binary = api["binary"]
    versions = data["plan"]["versions"]
    require(versions.pop(str(binary.relative_to(api["trial"].ROOT)))==
            sha256(binary.read_bytes()).hexdigest(),"binary drift")
    def check_fit(arm):
        require(type(arm["elapsed_ns"]) is int and arm.pop("elapsed_ns")>0,"invalid clock")
        depths = arm["depths"]
        require(len(depths)==len(arm["proposals"])==12 and sum(depths)<=48 and
                all(1<=d<=6 for d in depths),"search budget")
    for seed in (7,17,27):
        rows = [r for r in data["filings"] if r["seed"]==seed]
        require([r["year"] for r in rows]==[2013,2014,2015],"time order")
        boot = rows[0]["bootstrap"]
        check_fit(boot)
        parent,child = [0]*12,boot["credit"]
        for row in rows:
            arms = row["arms"]
            require(arms["parent"]["prior"]==parent and arms["child"]["prior"]==child,"ancestry")
            parent,child = child,arms["child"]["credit"]
            for arm in arms.values():
                check_fit(arm)
                reserve = 0
                for cohort,panel in arm["panels"].items():
                    require(panel["scored"]==(int(cohort[:4])<=2015),"label boundary")
                    if not panel["scored"]:
                        reserve += panel["cases"]
                require(reserve==(8075 if row["year"]==2015 else 0),"reserve size")
    for row in data["hotels"]:
        require(api["screen"](row["validation"])==row["screened"],"transfer screen")
        for arm in row["arms"].values():
            check_fit(arm)
    require(pin(data)=="2451e3a2c05c54da09bdae770a9059ed3f4f24565d937bb44be0ca4905595d2f","result drift")
    for path,digest in versions.items():
        require(sha256((api["trial"].ROOT/path).read_bytes()).hexdigest()==digest,"source drift")
    print("Verified search, parent comparisons, transfer screen and masked windows. Development only.")


if __name__=="__main__":
    check(Path(sys.argv[1]))
