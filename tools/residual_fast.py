"""Run the unblended editor with feedback reuse on the development grid."""
from pathlib import Path
import runpy
import tempfile

here = Path(__file__).resolve()
c = runpy.run_path(str(here.with_name("residual_carry.py")))
b, api, digest, encode, check = (c[k] for k in ("b","api","digest","encode","check"))


def main():
    folder = Path(tempfile.mkdtemp(prefix="fast.",dir=here.parents[1]/"target"))
    print(folder, flush=True)

    def save(name, value):
        with (folder/name).open("xb") as f:
            f.write(encode(value)+b"\n")

    config = dict(engine=c["plan"](), arm="raw", source=c["hashlib"].sha256(here.read_bytes()).hexdigest())
    save("plan.json",config)
    train, testing = api["collect"](api["panel"].load(api["base"],api["YEARS"]))
    queries = b["mask"](testing)
    frozen, pending, timings = [], [], []
    for q,offset in b["GRID"]:
        data = b["sample"](train,q,offset)
        records, pred, times = c["experiment"](data,queries,4)
        item = dict(q=q,offset=offset,inventory=digest(data),raw=records)
        save(f"q{q}-{offset}.json",item)
        frozen.append(item)
        pending.append(pred)
        timings.append(times)
    check(config["engine"]==c["plan"]())
    lock = digest([config,frozen])
    save("freeze.json",lock)
    save("timing.json",timings)
    scores = [c["score"](item["raw"],p,testing) for item,p in zip(frozen,pending,strict=True)]
    save("results.json",dict(frozen=lock,results=scores,decision="hold",accepted_generations=0,
                             production_authorized=False,l5_verified=False))
    print("Scored",sum(map(len,scores)),"development comparisons. No promotion.")


if __name__=="__main__":
    main()
