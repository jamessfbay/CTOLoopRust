"""Actually execute only the prompt rows required by the cascade and compare to the dense batch."""
from pathlib import Path
import runpy
import sys
import tempfile
from time import monotonic

here = Path(__file__).resolve()
report = runpy.run_path(str(here.with_name("report_route.py")))
z,read,check = (report[k] for k in ("z","read","check"))
q,llm = z["q"],z["q"]["llm"]


def run(base,runner,source,folder):
    cfg = read(source,"plan")
    check(llm["sha"](base)==llm["MODEL"]==cfg["model"])
    check(llm["sha"](runner)==cfg["files"][runner.name])
    setup = read(folder,"plan")
    check(setup==z["settings"](source,setup["extra"]))
    (z["panel"] if setup["extra"] else q)["load"](source)
    _,plans,_ = report["read_trial"](folder)
    prompts = read(source,"prompts")
    raw = read(source,"logits")
    ids = [6*((i-2)*6+j)+k for i in range(2,6) for j in plans[i]["cascade"]["demand"] for k in range(6)]
    check(len(ids)==len(set(ids)) and all(0<=j<144 for j in ids))
    if not ids:
        print("No demand")
        return
    with tempfile.TemporaryDirectory(dir=here.parents[1]/"target") as tmp:
        start = monotonic()
        meta,rows = llm["readout"](runner,base,[prompts[j] for j in ids],Path(tmp))
        elapsed = monotonic()-start
    check(z["p"]["v"].fingerprint(meta["norm"])==llm["norm_hash"](base))
    check(z["p"]["logits"](rows)==[raw[j] for j in ids])
    print("Exact sparse replay",folder,len(ids),sum(row["tokens"] for row in rows),elapsed)


if __name__=="__main__":
    run(*map(Path,sys.argv[1:]))
