"""Replay recorded Qwen decisions, challenger histories and masked annual predictions."""
from pathlib import Path
import json
import runpy
import sys
import numpy as np

u = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/unified_trial.py"))
api,bal,check,digest,llm,v,t = (u[k] for k in ("api","bal","check","digest","llm","v","t"))


def read(file):
    return json.loads(file.read_bytes())


def pooled(prompts,rows):
    a = np.asarray(rows)
    check(a.shape==(len(prompts),6) and np.isfinite(a).all())
    return bal["pool"](prompts,[dict(logits=x) for x in rows])


def audit(base,runner,folder):
    plan = read(folder/"plan.json")
    check(digest(plan)==digest(u["plan"](runner)))
    records = [read(folder/f"g{i}.json") for i in (1,2,3)]
    hashes = bal["scorer"]["rebuild"](base,[(folder/f"g{i}.f32").read_bytes() for i in (1,2,3)])
    norm = llm["norm_hash"](base)
    report = read(folder/"results.json")
    check(report["frozen"]==read(folder/"freeze.json")==digest([plan,records]))
    check(report["decision"]=="hold" and report["restored"] is True and report["accepted_generations"]==0)
    check(all(report[k] is False for k in ("independent","production_authorized","l5_verified")))
    train,test = api["collect"](api["panel"].load(api["base"],api["YEARS"]))
    masked = u["b"]["mask"](test)
    lanes = [u["Lane"](train,q) for q in u["samples"]]
    computed,summary = [],[]
    for i,(year,r) in enumerate(zip(api["YEARS"],records,strict=True),1):
        p = read(folder/f"g{i}-proposals.json")
        check(p["year"]==r["year"]==year and r["proposal"]==digest(p))
        check(p["parent_norm"]==norm and r["model"]==hashes[i-1])
        norm = llm["sha"](folder/f"g{i}.f32")
        check(norm==r["norm"] and r["delta"]>1e-5)
        prompts = bal["expand"]([lane.prepare(year) for lane in lanes])
        check(prompts==p["prompts"])
        if i==1:
            check(p["current"]==p["base"])
        proposals = [lane.propose(x,y) for lane,x,y in zip(lanes,pooled(prompts,p["base"]),
                                                        pooled(prompts,p["current"]),strict=True)]
        check(proposals==p["proposals"])
        counts = dict(year=year,cases=len(test[year]),traces=r["examples"],changed_hl=0,
                      changed_base=0,child_hl=0,child_base=0,wins=0,full_win=False)
        used,labels = [],[]
        for j,(lane,e,a) in enumerate(zip(lanes,r["evidence"],proposals,strict=True)):
            observed,pred = lane.finish(masked[year])
            check(observed==e)
            if e["label"] is not None:
                for k in range(6):
                    n = 6*j+k
                    used.append(n)
                    labels.append(prompts[n]["order"].index(e["label"]))
            grades = {k:t["grade"](test[year],z) for k,z in pred.items()}
            gains = {k:api["review"].contrast(grades[k],grades["joint"]) for k in ("parent","heuristic","base")}
            computed.append(dict(year=year,q=lane.q,n=len(test[year]),**gains))
            counts["wins"]+=int(gains["parent"]["both"])
            if lane.q==4:
                counts["full_win"]=bool(gains["parent"]["both"])
            for arm,name in (("heuristic","hl"),("base","base")):
                counts["changed_"+name]+=int(a["proposals"][arm]["program"]!=a["proposals"]["joint"]["program"])
                counts["child_"+name]+=int(e["decisions"][arm]["child"]!=e["decisions"]["joint"]["child"])
        ce = [v.loss([rows[k] for k in used],labels) for rows in (p["current"],r["reload"])]
        check(len(labels)==r["examples"] and ce==r["ce"] and ce[1]<ce[0])
        counts["loss"]=[round(x,5) for x in ce]
        summary.append(counts)
    check(computed==report["results"])
    return dict(protocol="qwen-duel-dev-1",frozen=report["frozen"],rounds=summary,
                model="Qwen3-1.7B-Q8_0",parameters=2048,training_fractions=[25,50,75,100],
                decision="hold",production_authorized=False,independent=False,
                accepted_generations=0,l5_verified=False)


if __name__=="__main__":
    print(json.dumps(audit(*map(lambda a:Path(a).resolve(),sys.argv[1:])),indent=2))
