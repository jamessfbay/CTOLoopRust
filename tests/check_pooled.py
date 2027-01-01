"""Compare two local end-to-end runs including all evidence and raw readouts."""
import json
from pathlib import Path
import runpy
import sys
import numpy as np

trial = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/pooled_trial.py"))
check, digest, llm, review = (trial[k] for k in ("check","digest","llm","review"))


def recompute(folder):
    api, b, t, bal, u = (trial[k] for k in ("api","b","t","bal","u"))
    train, test = api["collect"](api["panel"].load(api["base"],api["YEARS"]))
    masked = b["mask"](test)
    results = []
    for i,year in enumerate([2022,*api["YEARS"]]):
        rec = json.loads((folder/f"g{i}.json").read_bytes())
        proposal = json.loads((folder/f"g{i}-proposals.json").read_bytes())
        if i<=1:
            lanes = [u["Lane"](train,q) for q in trial["samples"]]
        prompts = bal["expand"]([lane.prepare(year) for lane in lanes])
        check(prompts==proposal["prompts"])
        def pool(which):
            return bal["pool"](prompts,[dict(logits=row) for row in proposal[which]])
        entries = [lane.propose(x,y) for lane,x,y in zip(lanes,pool("previous"),pool("current"),strict=True)]
        check(entries==proposal["proposals"])
        tasks = []
        for lane,e in zip(lanes,rec["evidence"],strict=True):
            if i:
                observed,pred = lane.finish(masked[year])
                check(observed==e)
                grades = {k:t["grade"](test[year],v) for k,v in pred.items()}
                scores = {key:api["review"].contrast(grades[k],grades["joint"]) for key,k in
                          (("program","parent"),("heuristic","heuristic"),("previous","base"))}
                results.append(dict(year=year,q=lane.q,n=len(test[year]),**scores))
            else:
                check(trial["warmup"](lane)==e)
            tasks.append(dict(e["frames"]["joint"],pair=e["decisions"]["joint"]["pair"]))
        if i<3:
            loss = [review["loss"](np.asarray(out).reshape(4,6,6),tasks)
                    for out in (proposal["current"],rec["reload"])]
            check(loss==rec["loss"])
    check(results==json.loads((folder/"results.json").read_bytes())["results"])


def audit(base, runner, folder, repeat):
    check(not folder.samefile(repeat))

    def read(name):
        path, rerun = folder/name, repeat/name
        check(not path.samefile(rerun) and path.read_bytes()==rerun.read_bytes())
        if name.endswith(".json"):
            return json.loads(path.read_bytes())
        return path.read_bytes()

    plan = read("plan.json")
    check(digest(plan)==digest(trial["plan"](runner)) and llm["sha"](base)==llm["MODEL"])
    records = [read(f"g{i}.json") for i in range(4)]
    report = read("results.json")
    check(report["frozen"]==read("freeze.json")==digest([plan,records]))
    check(report["decision"]=="hold" and report["restored"] is True and report["accepted_generations"]==0)
    check(all(report[k] is False for k in ("independent","production_authorized","l5_verified")))
    check(len(report["results"])==12)
    hashes = trial["bal"]["scorer"]["rebuild"](base,[read(f"g{i}.f32") for i in range(1,4)])
    norms = [llm["norm_hash"](base)]+[llm["sha"](folder/f"g{i}.f32") for i in range(1,4)]
    check(len(set(norms))==4)
    rows = []
    for i,r in enumerate(records):
        p = read(f"g{i}-proposals.json")
        check(r["proposal"]==digest(p) and p["year"]==r["year"]==2022+i)
        check(p["norm"]==norms[i] and p["previous_norm"]==norms[max(0,i-1)])
        if i<3:
            check(r["next_model"]==hashes[i] and r["next_norm"]==norms[i+1])
            check(r["loss"][0]>r["loss"][1])
        counts = dict(year=r["year"],rank_changes=0,pair_changes=0,child_changes=0,
                      wins_previous=0,wins_program=0,wins_heuristic=0)
        conflicts = 0
        for j,(q,a,e) in enumerate(zip(trial["samples"],p["proposals"],r["evidence"],strict=True)):
            check(a["q"]==q)
            for s in range(6):
                check(p["prompts"][6*j+s]["order"]==[(s+k)%6 for k in range(6)])
            for key,frame in e["frames"].items():
                check(frame["context"]==a["contexts"][key] and frame["first"]==a["first"])
                check(e["decisions"][key]["pair"]==a["proposals"][key]["pair"])
            if i<3:
                pair = e["decisions"]["joint"]["pair"]
                task = dict(e["frames"]["joint"],pair=pair)
                edges = review["edges"](task)
                check(edges==r["edges"][j])
                conflicts += int(all([6,k] in edges for k in pair) or all([k,6] in edges for k in pair))
            if i:
                score = report["results"][4*(i-1)+j]
                check(score["year"]==r["year"] and score["q"]==q)
                for arm in ("program","previous","heuristic"):
                    counts["wins_"+arm] += int(score[arm]["both"])
                for name,items,k in (("rank",a["contexts"],"support"),("pair",a["proposals"],"pair"),
                                     ("child",e["decisions"],"child")):
                    counts[name+"_changes"] += int(items["base"][k]!=items["joint"][k])
                if q==4:
                    counts["cases"] = score["n"]
                    counts["full_previous"] = score["previous"]
        if i<3:
            counts["next_training_loss"] = r["loss"]
            counts["preferences"] = sum(map(len,r["edges"]))
            counts["mean_conflicts"] = conflicts
        rows.append(counts)
    recompute(folder)
    return dict(protocol=plan["protocol"],frozen=report["frozen"],rounds=rows,
                local_replay_matched=True,decision="hold",production_authorized=False,
                independent=False,accepted_generations=0,l5_verified=False)


if __name__=="__main__":
    print(json.dumps(audit(*map(lambda a:Path(a).resolve(),sys.argv[1:])),indent=2))
