"""One-step development ablation on the fixed pooled trajectory. No further model training."""
from itertools import combinations
import json
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import numpy as np

here = Path(__file__).resolve()
p = runpy.run_path(str(here.with_name("pooled_trial.py")))
u,api,check,digest,llm = (p[k] for k in ("u","api","check","digest","llm"))
worker = p["trainer"].with_name("kee-interaction")
key = u["d"]["oracle"]["key"]


def proposals(lane, original, memory):
    # Capture scores from the same first-window fits, without adding model calls.
    period = lane.end-2
    programs = [lane.parent,*lane.seeds]
    scores = [row[-1] for row in lane.fit.memo[(period,False,digest(programs))]]
    parent = key(lane.parent)
    changes = [{(i,j) for i,row in enumerate(key(seed)) for j,x in enumerate(row)
                if x!=parent[i][j]} for seed in lane.seeds]
    pairs = []
    contexts = {}
    for a,b in combinations(range(6),2):
        if changes[a]&changes[b]:
            continue
        order = [a,b]+[k for k in range(6) if k not in (a,b)]
        ctx = dict(parent=lane.parent,seeds=lane.seeds,support=[5-order.index(k) for k in range(6)])
        if u["d"]["oracle"]["propose"](ctx,dict(votes=[0]*6,synergy=[[0]*6]*6),True)["pair"]==[a,b]:
            pairs.append([a,b])
            contexts[a,b] = ctx
    support = original["contexts"]["joint"]["support"]
    votes = memory["votes"]
    prior = [support[a]+support[b]+votes[a]+votes[b]+memory["synergy"][a][b] for a,b in pairs]
    check(pairs[prior.index(max(prior))]==original["proposals"]["joint"]["pair"])
    req = dict(scores=scores,gains=lane.first,allowed=pairs,prior=prior)
    reply = json.loads(subprocess.check_output([worker],input=p["encode"](req),timeout=15))
    diff = np.asarray(scores[1:],dtype=np.int64)-scores[0]
    terms = -2*(diff@diff.T)
    check(reply["terms"]==[int(terms[a,b]) for a,b in pairs])
    for arm in ("additive","interaction"):
        gains = np.array([np.add(lane.first[a],lane.first[b]) for a,b in pairs])
        if arm=="interaction":
            gains[:,1] += reply["terms"]
        rank = (gains[:,None,:]>gains[None,:,:]).sum(axis=1)
        idx = max(range(len(rank)),key=lambda j:(min(rank[j]),sum(rank[j]),prior[j]))
        check(reply[arm]==pairs[idx])
    picks = [original["proposals"]["joint"]["pair"],reply["additive"],reply["interaction"]]
    # Reuse the unmodified two-window gate. A fresh controller forces each locked
    # legal pair, with no extra history vote. History was included in prior above.
    lane.contexts = {k:contexts[tuple(pair)] for k,pair in zip(u["arms"],picks,strict=True)}
    lane.proposals = {k:u["control"]([],ctx)["proposal"] for k,ctx in lane.contexts.items()}
    check([v["pair"] for v in lane.proposals.values()]==picks)
    return dict(request=digest(req),allowed=pairs,prior=prior,picks=picks,terms=reply["terms"])


def run(folder,out):
    def load(name):
        return json.loads((folder/name).read_bytes())
    def save(name,data):
        with (out/name).open("xb") as f:
            f.write(p["encode"](data)+b"\n")
    records = [load(f"g{i}.json") for i in range(4)]
    frozen = load("freeze.json")
    check(digest([load("plan.json"),records])==frozen)
    plan = dict(source=frozen,mode="fixed-history-development",
                hashes={x.name:llm["sha"](x) for x in (here,worker,p["kee"]/"src/bin/kee-interaction.rs")})
    save("plan.json",plan)
    train,test = api["collect"](api["panel"].load(api["base"],api["YEARS"]))
    masked = p["b"]["mask"](test)
    locks, pending = [],[]
    for i,year in enumerate(api["YEARS"],1):
        source = load(f"g{i}-proposals.json")
        check(digest(source)==records[i]["proposal"] and source["year"]==year)
        lanes,attempts = [],[]
        for j,(q,orig) in enumerate(zip(p["samples"],source["proposals"],strict=True)):
            lane = u["Lane"](train,q)
            lane.parent = orig["contexts"]["joint"]["parent"]
            lane.prepare(year)
            check(lane.first==orig["first"] and lane.seeds==orig["contexts"]["joint"]["seeds"])
            mem = records[i-1]["evidence"][j]["memory"] if i>1 else dict(votes=[0]*6,synergy=[[0]*6]*6)
            attempts.append(proposals(lane,orig,mem))
            lanes.append(lane)
        save(f"g{i}-picks.json",attempts)
        evidence = []
        for lane,reference,trial in zip(lanes,records[i]["evidence"],attempts,strict=True):
            e,pred = lane.finish(masked[year])
            check(e["decisions"]["heuristic"]==reference["decisions"]["joint"])
            evidence.append(e)
            pending.append((year,lane.q,trial,e,pred))
        save(f"g{i}.json",evidence)
        locks.append(digest([attempts,evidence]))
        print(year,"locked",flush=True)
    save("freeze.json",digest([plan,locks]))
    results = []
    for year,q,trial,e,pred in pending:
        check(e["lock"]==digest(pred))
        scores = [p["t"]["grade"](test[year],pred[k]) for k in u["arms"]]
        ref,add,new = scores
        contrast = api["review"].contrast
        results.append(dict(year=year,q=q,picks=trial["picks"],vs_pooled=contrast(ref,new),
                            vs_additive=contrast(add,new),additive_vs_pooled=contrast(ref,add)))
    save("results.json",dict(frozen=digest([plan,locks]),results=results,independent=False,
                             accepted_generations=0,l5_verified=False,production_authorized=False))


if __name__=="__main__":
    out = Path(tempfile.mkdtemp(prefix="interaction.",dir=here.parents[1]/"target"))
    print(out,flush=True)
    run(Path(sys.argv[1]),out)
