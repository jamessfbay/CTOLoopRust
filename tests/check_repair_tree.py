"""Local regression digests. No independent custody or release claim."""
from hashlib import sha256
import json
from pathlib import Path
import sys


def require(ok):
    if not ok:
        raise ValueError("replay drift")


def verify(folder,name,count,digest):
    data = json.loads((folder/(name+".json")).read_bytes())
    lines = (folder/(name+".jsonl")).read_bytes().splitlines(keepends=True)
    parsed = [json.loads(line) for line in lines]
    if name=="filing":
        worker = Path(__file__).resolve().parents[2]/"LLM-KEE/target/release/kee-repair-tree"
        require(parsed[1]==["binary",sha256(worker.read_bytes()).hexdigest()])
        del lines[1]
        require(data["blind_outcomes_scored"]==data["accepted_generations"]==0)
    require(sha256(b"".join(lines)).hexdigest()==digest)
    encoded = json.dumps(data,separators=(",",":"),sort_keys=True,allow_nan=False).encode()
    require(parsed[-1]==["report",sha256(encoded).hexdigest()])
    require(data["decision"]=="hold" and not data["production_authorized"] and not data["l5_verified"])
    require(sum(e[0]=="verified" for e in parsed)==count)
    return data


def check(folder):
    filings = verify(folder,"filing",6,"46040f07c1e2d94abc9b719de07bb655371129f6e752a7f4fd694c8b59ad767b")
    hotels = verify(folder,"hotel",50,"423adf00594d8ad3594c387d7afc5fd34752866c2f19ccb39fed8d44231f185f")
    for variant in ("raw","retain","veto"):
        full = [p if variant=="raw" else p[variant] for r in filings["results"]
                for a in r["arms"] for p in a["programs"]]
        changes = []
        for p in full:
            wins,losses = (sum(panel["parent"][k] for panel in p["development"])
                           for k in ("wins","losses"))
            if wins>losses:
                changes.append(p["predictions"])
        print(variant, "distinct outputs",len({p["predictions"] for p in full}),
              "net positive distinct outputs",len(set(changes)),
              "optimistic windows",sum(sum(p["eligible"]) for p in full),"/",6*len(full))
    print("Hotel selections:",[row["selected"] for row in hotels["history"]])
    print("Feature checks including evaluation:",hotels["evaluation_checks"])


if __name__=="__main__":
    check(Path(sys.argv[1]))
