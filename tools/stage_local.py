"""Post hoc attribution: use the same property or require agreement across both."""
import argparse
from pathlib import Path
import runpy
import tempfile

here = Path(__file__).resolve()
review = runpy.run_path(str(here.parents[1]/"tests/check_stage_editor.py"))
e,t,p,digest,read,check = (review[k] for k in ("e","t","p","digest","read","check"))


def run(source,folder):
    def save(tag,obj):
        with (folder/(tag+".json")).open("xb") as f:
            f.write(p["encode"](obj)+b"\n")
    review["verify"](source)
    source_digest = read(source,"freeze")
    groups = t["booking"]["load"]()
    methods = ("local","consensus")
    cfg = dict(protocol="stage-local-1",source=source_digest,methods=methods,sha=t["llm"]["sha"](here))
    save("plan",cfg)
    previous = {k:[[0]*6,[0]*6] for k in methods}
    pending,locks = [],[]
    for gen,month in enumerate(t["targets"],1):
        for h in range(2):
            tag = f"g{gen}-{h}"
            base = read(source,tag)
            # The opposite transfer direction measured this property's practice.
            scores = [read(source,f"g{gen}-{1-i}-proposal")["source"]["scores"] for i in (h,1-h)]
            decisions,pred = {},{}
            for method in methods:
                old = previous[method][h]
                edits = [e["call"](kind="Revise",rule=old,scores=s) for s in scores]
                check(edits==[review["revise"](old,s) for s in scores])
                new = edits[0] if method=="local" else [
                    a if a==b else old[i] for i,(a,b) in enumerate(zip(*edits,strict=True))]
                for suffix,rule in (("parent",old),("child",new)):
                    arm = method+"_"+suffix
                    lane = t["Hotel"](groups,month,h)
                    decisions[arm],pred[arm] = e["contest"](lane,rule)
                    check(decisions[arm]["review"]["raw"]["costs"]==base["batch"]["child"]["review"]["raw"]["costs"])
                    check(base["query"]==digest(lane.data[4]))
                previous[method][h] = new
            save(tag,decisions)
            locks.append(digest(decisions))
            pending.append((month,h,pred,tag))
    seal = digest([cfg,locks])
    save("freeze",seal)
    grades = []
    for month,h,pred,tag in pending:
        batch = t["build"](groups[month],h,month,True)
        decisions = read(folder,tag)
        check(all(digest(v)==decisions[a]["lock"] for a,v in pred.items()))
        rows = {a:p["t"]["grade"](batch,v) for a,v in pred.items()}
        for method in methods:
            parent,child = [rows[method+"_"+k] for k in ("parent","child")]
            g = t["api"]["review"].contrast(parent,child)
            print(tag,method,decisions[method+"_child"]["rule"],g["hit_delta_micro"]/1e6,
                  g["error_drop"]/1e10/len(batch),flush=True)
        grades.append(rows)
    save("results",dict(grades=grades,freeze=seal,independent=False,accepted_generations=0))
    print(seal)


if __name__=="__main__":
    cli = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    cli.add_argument("source", type=Path, help="stage editor run to verify")
    args = cli.parse_args()
    out = Path(tempfile.mkdtemp(prefix="stage-local.",dir=here.parents[1]/"target"))
    print(out,flush=True)
    run(args.source,out)
