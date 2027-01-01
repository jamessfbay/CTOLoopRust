"""Local forked SEC replay. Only settled practice can change the selector or model."""
from pathlib import Path
import runpy
import sys
import tempfile
import numpy as np

here = Path(__file__).resolve()
budget = runpy.run_path(str(here.with_name("challenge_budget.py")))
x, p, u, api, digest, check = (budget[k] for k in ("x","p","u","api","digest","check"))
llm, bal = p["llm"], p["bal"]
arms = ("hits", "guard", "adaptive")
cap = 8


def select(gains, allowed, guard):
    # Guard the incumbent at each doubling of the candidate budget.
    best = None
    for stop in (1, 2, 4, cap):
        contenders = [j for j, ok in enumerate(allowed[:stop]) if ok]
        if contenders:
            pick = max(contenders, key=gains.__getitem__)
            if not guard or best is None or all(a>b for a,b in zip(gains[pick],gains[best],strict=True)):
                best = pick
    return best


def vote(early, late):
    # Rank with the first window only. The next window supplies out-of-time feedback.
    picks = [select(early, [True]*len(early), guard) for guard in (False,True)]
    a,b = [late[i] for i in picks]
    return sum((y>x)-(y<x) for x,y in zip(a,b,strict=True))


def empty():
    return dict(votes=[0]*6, synergy=[[0]*6 for _ in range(6)])


def add_memory(left, right):
    def add(a,b):
        return [x+y for x,y in zip(a,b,strict=True)]
    return dict(votes=add(left["votes"],right["votes"]),
                synergy=[add(a,b) for a,b in zip(left["synergy"],right["synergy"],strict=True)])


def propose(lane, output, memory):
    ctx = dict(parent=lane.parent, seeds=lane.seeds, support=u["support"](output))
    first = u["d"]["oracle"]["propose"](ctx,memory,True)
    orig = dict(contexts=dict(joint=ctx), proposals=dict(joint=first))
    ranking = x["proposals"](lane,orig,memory)
    ordered = sorted(zip(ranking["prior"], ranking["allowed"],strict=True),key=lambda r:-r[0])
    contexts,programs = [],[]
    for _,pair in ordered[:cap]:
        order = pair+[k for k in range(6) if k not in pair]
        forced = dict(ctx,support=[5-order.index(k) for k in range(6)])
        trial = u["control"]([],forced)["proposal"]
        check(trial["pair"]==pair and trial["program"] not in programs)
        contexts.append(forced)
        programs.append(trial["program"])
    check(programs[0]==first["program"])
    return dict(q=lane.q, context=ctx, memory=memory, contexts=contexts, programs=programs,
                first=lane.first, keep=lane.keep)


def settle(lane, proposal, guard, queries):
    programs = proposal["programs"]
    early,_ = budget["practice"](lane,lane.end-2,programs)
    kept = [lane.seeds[i] for i in lane.keep]
    later,_ = budget["practice"](lane,lane.end-1,kept+programs)
    late = later[3:]
    second = [None]*6
    for i,row in zip(lane.keep,later[:3],strict=True):
        second[i] = row
    frames, replies, gains = [],[],[]
    for ctx,a,b in zip(proposal["contexts"],early,late,strict=True):
        frame = dict(context=ctx,first=lane.first,second=second,challenge=[a,b])
        frames.append(frame)
        replies.append(u["control"]([frame]))
        gains.append([m+n for m,n in zip(a,b,strict=True)])
    decisions = [r["decisions"][0] for r in replies]
    check(len({d["incumbent"] for d in decisions})==1)
    eligible = [d["take"] for d in decisions]
    pick = select(gains,eligible,guard)
    # With no winner, train on the rejected first proposal and inherit the original finalist.
    index = 0 if pick is None else pick
    decision = decisions[index]
    check(decision["take"]==(pick is not None))
    memory = add_memory(proposal["memory"],replies[index]["memory"])
    child = decision["child"]
    pred = []
    if queries is not None:
        programs_to_fit = [lane.parent] if child==lane.parent else [lane.parent,child]
        rows = lane.fetch(lane.end,programs_to_fit,queries)
        pred = [rows[0][-1],rows[-1][-1]]
    lane.parent = child
    return dict(frames=dict(joint=frames[index]),decisions=dict(joint=decision),memory=memory,
                vote=vote(early,late),early=early,late=late,eligible=eligible,pick=pick,
                costs=lane.costs,lock=digest(pred)),pred


def execute(base,runner,out,tmp):
    def save(name,obj):
        with (out/name).open("xb") as f:
            f.write(p["encode"](obj)+b"\n")

    def config():
        files = (here,budget["here"],x["here"],x["worker"])
        return dict(protocol="forked-1", inherited=p["plan"](runner), cap=cap, arms=arms,
                    files={f.name:llm["sha"](f) for f in files})

    cfg = config()
    check(llm["sha"](base)==llm["MODEL"] and list(api["YEARS"])==[2023,2024,2025])
    save("plan.json",cfg)
    train,test = api["collect"](api["panel"].load(api["base"],api["YEARS"]))
    masked = p["b"]["mask"](test)
    locks,pending = [],{}
    for arm in arms:
        model = base
        norm_id = llm["norm_hash"](base)
        balance = 0
        for gen,year in enumerate([2022,*api["YEARS"]]):
            if gen<=1:
                lanes = [u["Lane"](train,q) for q in p["samples"]]
                memories = [empty() for lane in lanes]
            guard = arm=="guard" or (arm=="adaptive" and balance>0)
            prompts = bal["expand"]([lane.prepare(year) for lane in lanes])
            meta,raw = llm["readout"](runner,model,prompts,tmp)
            check(p["v"].fingerprint(meta["norm"])==norm_id)
            proposals = [propose(lane,row,mem) for lane,row,mem in
                         zip(lanes,bal["pool"](prompts,raw),memories,strict=True)]
            plan = dict(arm=arm,year=year,guard=guard,balance=balance,norm=norm_id,
                        prompts=prompts,logits=p["logits"](raw),proposals=proposals)
            tag = f"{arm}-{year}"
            save(tag+"-plan.json",plan)
            evidence,pred = zip(*(settle(lane,prop,guard,masked.get(year)) for lane,prop in
                                  zip(lanes,proposals,strict=True)),strict=True)
            memories = [e["memory"] for e in evidence]
            balance += sum(e["vote"] for e in evidence)
            record = dict(proposal=digest(plan),evidence=evidence,balance=balance)
            if gen:
                pending[year,arm] = (evidence,pred)
            if gen<3:
                req,reply = p["fit"](meta,raw,evidence)
                norm = reply["norm"]
                path = out/(tag+".f32")
                with path.open("xb") as f:
                    f.write(np.asarray(norm,dtype="<f4").tobytes())
                norm_id = llm["sha"](path)
                new = tmp/(tag+".gguf")
                llm["patch"](base,norm,new)
                fresh,after = llm["readout"](runner,new,prompts,tmp)
                delta = p["v"].check_reload(meta,norm,fresh,raw,after)
                losses = [p["review"]["loss"](np.array(p["logits"](rows)).reshape(-1,6,6),req["tasks"])
                          for rows in (raw,after)]
                check(losses[1]<losses[0])
                record.update(loss=losses,fit_input=digest(req),fit_output=digest(reply),
                              next_norm=norm_id,delta=delta,reload=p["logits"](after))
                model = new
            save(tag+".json",record)
            locks.append(digest(record))
            print(tag,"guard",guard,"balance",balance,"loss",record.get("loss"),flush=True)
    check(config()==cfg and llm["sha"](base)==llm["MODEL"])
    lock = digest([cfg,locks])
    save("freeze.json",lock)
    scores = {}
    for (year,arm),(evidence,preds) in pending.items():
        for q,e,pair in zip(p["samples"],evidence,preds,strict=True):
            check(digest(pair)==e["lock"])
            scores[year,q,arm] = [p["t"]["grade"](test[year],v) for v in pair]
    results = []
    contrast = api["review"].contrast
    for (year,q,arm),(parent,child) in scores.items():
        costs = pending[year,arm][0][q-1]["costs"]
        results.append(dict(year=year,q=q,arm=arm,work=sum(row[-1] for row in costs),
                            vs_parent=contrast(parent,child),
                            vs_hits=contrast(scores[year,q,"hits"][1],child),
                            vs_guard=contrast(scores[year,q,"guard"][1],child)))
    save("results.json",dict(frozen=lock,results=results,independent=False,decision="hold",
                             accepted_generations=0,l5_verified=False,production_authorized=False))


if __name__=="__main__":
    base,runner = [Path(arg).resolve() for arg in sys.argv[1:]]
    out = Path(tempfile.mkdtemp(prefix="forked.",dir=here.parents[1]/"target"))
    print(out,flush=True)
    with tempfile.TemporaryDirectory(dir=out) as tmp:
        execute(base,runner,out,Path(tmp))
