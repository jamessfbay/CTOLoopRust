"""Fixed-parent, fixed-readout SEC development replay. Change only the challenger cap."""
import json
from pathlib import Path
import runpy
import sys
import tempfile

here = Path(__file__).resolve()
x = runpy.run_path(str(here.with_name("interaction_trial.py")))
p,u,api,digest,check = (x[k] for k in ("p","u","api","digest","check"))
caps = (0,1,2,4,8,15)


def select(decisions,gains,cap):
    best = None
    for j,dec in enumerate(decisions[:cap]):
        if dec["take"] and (best is None or gains[j]>gains[best]):
            best = j
    return best


def batches(edits):
    # One parent plus at most seven edits per actual worker invocation.
    return [edits[j:j+7] for j in range(0,len(edits),7)]


def practice(lane, period, edits):
    rows = [item for chunk in batches(edits) for item in lane.practice(period,chunk)]
    return rows,lane.costs[-1][1]


def cost(n,parent,edits):
    return sum(u["d"]["c"]["work"](n,[parent,*chunk]) for chunk in batches(edits))


def run(folder,out):
    def load(name):
        return json.loads((folder/name).read_bytes())
    def save(name,data):
        with (out/name).open("xb") as f:
            f.write(p["encode"](data)+b"\n")
    records = [load(f"g{i}.json") for i in range(4)]
    source = load("freeze.json")
    check(source==digest([load("plan.json"),records]))
    plan = dict(caps=caps,source=source,mode="fixed_joint_parent",rank="hits_then_error",
                hashes={f.name:p["llm"]["sha"](f) for f in (here,x["here"],x["worker"],u["d"]["worker"])})
    save("plan.json",plan)
    train,test = api["collect"](api["panel"].load(api["base"],api["YEARS"]))
    masked = p["b"]["mask"](test)
    pending,locks = [],[]
    for i,year in enumerate(api["YEARS"],1):
        prop = load(f"g{i}-proposals.json")
        check(digest(prop)==records[i]["proposal"] and prop["year"]==year)
        for j,(q,orig,ref) in enumerate(zip(p["samples"],prop["proposals"],records[i]["evidence"],strict=True)):
            lane = u["Lane"](train,q)
            lane.parent = orig["contexts"]["joint"]["parent"]
            lane.prepare(year)
            check(lane.first==orig["first"] and lane.seeds==orig["contexts"]["joint"]["seeds"])
            mem = records[i-1]["evidence"][j]["memory"] if i>1 else dict(votes=[0]*6,synergy=[[0]*6]*6)
            ranking = x["proposals"](lane,orig,mem)
            pairs = [pair for _,pair in sorted(zip(ranking["prior"],ranking["allowed"]),key=lambda v:-v[0])]
            contexts,programs = [],[]
            for pair in pairs:
                order = pair+[k for k in range(6) if k not in pair]
                ctx = dict(parent=lane.parent,seeds=lane.seeds,support=[5-order.index(k) for k in range(6)])
                proposal = u["control"]([],ctx)["proposal"]
                check(proposal["pair"]==pair and proposal["program"] not in programs)
                contexts.append(ctx)
                programs.append(proposal["program"])
            tag = f"{year}-{q}"
            save(tag+"-proposals.json",dict(pairs=pairs,programs=programs))
            fixed = sum(row[-1] for row in lane.costs)
            early,n1 = practice(lane,lane.end-2,programs)
            kept = [lane.seeds[k] for k in lane.keep]
            late,n2 = practice(lane,lane.end-1,kept+programs)
            second = [None]*6
            for k,val in zip(lane.keep,late[:3],strict=True):
                second[k] = val
            decisions,gains = [],[]
            for ctx,a,b in zip(contexts,early,late[3:],strict=True):
                frame = dict(context=ctx,first=lane.first,second=second,challenge=[a,b])
                decisions.append(u["control"]([frame])["decisions"][0])
                gains.append([m+n for m,n in zip(a,b,strict=True)])
            check(decisions[0]==ref["decisions"]["joint"])
            inc = decisions[0]["incumbent"]
            fallback = lane.parent if inc is None else lane.seeds[inc]
            chosen,work,children = [],[],[]
            for cap in caps:
                best = select(decisions,gains,cap)
                chosen.append(best)
                children.append(fallback if best is None else programs[best])
                work.append(fixed+cost(n1,lane.parent,programs[:cap])+cost(n2,lane.parent,kept+programs[:cap]))
            check(children[1]==ref["decisions"]["joint"]["child"])
            check(work[-1]==sum(r[-1] for r in lane.costs))
            one,_ = practice(lane,lane.end-2,programs[:1])
            shortlist,_ = practice(lane,lane.end-1,kept+programs[:1])
            check(one==early[:1] and shortlist==late[:len(kept)+1])
            unique = [lane.parent]
            for child in children:
                if child not in unique:
                    unique.append(child)
            pred = [r[-1] for r in lane.fetch(lane.end,unique,masked[year])]
            ids = [unique.index(child) for child in children]
            annual = [u["d"]["c"]["work"](lane.costs[-1][1],[lane.parent,child]) for child in children]
            lock = dict(year=year,q=q,pairs=pairs,programs=programs,gains=gains,decisions=decisions,
                        chosen=chosen,work=work,annual=annual,indices=ids,predictions=digest(pred))
            save(tag+".json",lock)
            pending.append((lock,pred))
            locks.append(digest(lock))
        print(year,"locked",flush=True)
    frozen = digest([plan,locks])
    save("freeze.json",frozen)
    results = []
    for lock,pred in pending:
        year = lock["year"]
        check(digest(pred)==lock["predictions"])
        scores = [p["t"]["grade"](test[year],y) for y in pred]
        for k,cap in enumerate(caps):
            ids = lock["indices"]
            new = scores[ids[k]]
            contrast = api["review"].contrast
            results.append(dict(year=year,q=lock["q"],cap=cap,n=new["n"],actual=min(cap,len(lock["pairs"])),
                                work=lock["work"][k],annual=lock["annual"][k],changed=ids[1]!=ids[k],
                                vs_one=contrast(scores[ids[1]],new),vs_parent=contrast(scores[0],new)))
    save("results.json",dict(frozen=frozen,results=results,independent=False,l5_verified=False,
                             accepted_generations=0,production_authorized=False))


if __name__=="__main__":
    out = Path(tempfile.mkdtemp(prefix="challenge-budget.",dir=here.parents[1]/"target"))
    print(out,flush=True)
    run(Path(sys.argv[1]),out)
