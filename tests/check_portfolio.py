"""Offline commitments. Keep timing and remote authorization out of these diagnostics."""
from hashlib import sha256
import json
from pathlib import Path
import sys


def require(ok):
    if not ok:
        raise ValueError("portfolio replay drift")


def check(path):
    lines = (path/"events.jsonl").read_bytes().splitlines(keepends=True)
    require(sha256(b"".join(lines[:1]+lines[2:])).hexdigest()==
            "04f5e9296341c27a9e22b3418ddc4ef362bc6182c1015e87f468ea71f8aa787f")
    project = Path(__file__).resolve().parents[2]
    bins = project/"LLM-KEE/target/release"
    require(json.loads(lines[1])==["binary",[sha256((bins/k).read_bytes()).hexdigest()
                                          for k in ("kee-portfolio","kee-synthesize")]])
    raw = (path/"report.json").read_bytes()
    require(raw.endswith(b"\n") and json.loads(lines[-1])==["report",sha256(raw[:-1]).hexdigest()])
    d = json.loads(raw)
    for k,h in d["plan"]["versions"].items():
        require(sha256((project/k).read_bytes()).hexdigest()==h)
    require(not d["l5_verified"] and not d["production_authorized"]
            and d["decision"]=="hold" and d["accepted_generations"]==0)
    require(len(d["months"])==10 and len(d["history"])==3)
    for m in d["months"]:
        arms = m["decisions"]
        require(all(len(arms["g"+str(i)]["candidates"])==3 for i in range(4)))
        require(all(v["chosen"] in v["candidates"] and v["ties"]["error"]==m["anchor"]["error"]
                    for v in arms.values()))
        require(arms["g3"]["chosen"]==arms["race_transfer"]["chosen"])
    for kind in ("sensitivity","diversity"):
        chains = list(d[kind]["orders"].values())
        require(len(chains)==6 and all(len(chain)==4 for chain in chains))
        count = sum(all(b["hits"]>a["hits"] and b["brier"]<=a["brier"]
                        for a,b in zip(chain,chain[1:])) for chain in chains)
        print(kind,"development chains with three strict hit gains and no Brier regression",count)
    print("Verified fits:",sum(json.loads(line)[0]=="verified" for line in lines))
    print("Decision:",d["decision"])


if __name__=="__main__":
    check(Path(sys.argv[1]))
