"""Change training membership once, with the same development targets and frozen rules."""
import runpy
from pathlib import Path
from hashlib import sha256
import tempfile

here = Path(__file__).resolve()
h = runpy.run_path(str(here.with_name("halve_trial.py")))
api,check,digest,encode = [h[k] for k in ("api","check","digest","encode")]
salt = "rewrite-replication-v1"
modes = ("raw","halve","hybrid")


def resample(data,q,offset):
    check(q in (1,2,3) and offset in range(4))
    chosen = {}
    for period,rows in data.items():
        order = sorted(range(len(rows)),key=lambda j:digest([salt,rows[j][1]]))
        selected = set(i for rank,i in enumerate(order) if (rank-offset)%4<q)
        chosen[period] = [row for j,row in enumerate(rows) if j in selected]
    return chosen


def main():
    folder = Path(tempfile.mkdtemp(prefix="resample.",dir=here.parents[1]/"target"))
    print(folder,flush=True)
    def save(name,value):
        with (folder/name).open("xb") as f:
            f.write(encode(value)+b"\n")

    cfg = dict(base=h["plan"](),sha=sha256(here.read_bytes()).hexdigest(),salt=salt,modes=modes)
    save("plan.json",cfg)
    train,testing = api["collect"](api["panel"].load(api["base"],api["YEARS"]))
    queries = h["b"]["mask"](testing)
    records, pending = [], []
    for q,offset in h["b"]["GRID"][:-1]:
        data = resample(train,q,offset)
        fit,oracle = h["m"]["Fits"](data),h["Replay"](data)
        item = dict(q=q,offset=offset,inventory=digest(data))
        outputs = {}
        for mode in modes:
            item[mode],outputs[mode] = h["run"](fit,queries,mode,False)
            check((item[mode],outputs[mode])==h["run"](oracle,queries,mode,True))
        save(f"q{q}-{offset}.json",item)
        records.append(item)
        pending.append(outputs)
        print("checked",q,offset,flush=True)
    check(h["plan"]()==cfg["base"])
    lock = digest([cfg,records])
    save("freeze.json",lock)
    results = []
    for item,outputs in zip(records,pending,strict=True):
        result = {}
        for mode in modes:
            result[mode] = h["c"]["score"](item[mode],outputs[mode],testing)
            for i,year in enumerate(api["YEARS"]):
                def grade(arm):
                    return h["t"]["grade"](testing[year],outputs[arm][i][-1])
                result[mode][i]["against_raw"] = api["review"].contrast(grade("raw"),grade(mode))
        results.append(result)
    save("results.json",dict(frozen=lock,results=results,decision="hold",accepted_generations=0,
                             production_authorized=False,l5_verified=False))


if __name__=="__main__":
    main()
