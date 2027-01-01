"""Development only. Warm up on 2021 feedback, compare three updates to direct parents."""
from pathlib import Path
import json
import runpy
import subprocess
import sys
import tempfile
import numpy as np

here = Path(__file__).resolve()
u = runpy.run_path(str(here.with_name("unified_trial.py")))
llm, bal, api, v, t, b, check, encode, digest, samples = (
    u[k] for k in ("llm","bal","api","v","t","b","check","encode","digest","samples"))
kee = here.parents[2]/"LLM-KEE"
trainer = kee/"target/release/kee-pooled"
reviewer = here.parents[2]/"NOX/tools/operations/pooled_review.py"
review = runpy.run_path(str(reviewer))


def plan(runner):
    files = (here, trainer, kee/"src/bin/kee-pooled.rs", reviewer)
    return dict(protocol="pooled-dev-1", inherited=u["plan"](runner), warmup=2022,
                base_arm="immediate preceding model, shared joint history",
                source={p.name:llm["sha"](p) for p in files})


def warmup(lane):
    program = lane.proposals["joint"]["program"]
    early = lane.practice(lane.end-2,[program])[0]
    late = lane.practice(lane.end-1,[lane.seeds[i] for i in lane.keep]+[program])
    second = [None]*6
    for i,row in zip(lane.keep,late[:-1],strict=True):
        second[i] = row
    frame = dict(context=lane.contexts["joint"],first=lane.first,second=second,
                 challenge=[early,late[-1]])
    decision = u["control"]([frame])["decisions"][0]
    check(decision["pair"]==lane.proposals["joint"]["pair"])
    return dict(frames=dict(joint=frame),decisions=dict(joint=decision),costs=lane.costs)


def logits(batch):
    return [row["logits"] for row in batch]


def fit(meta, raw, evidence):
    tasks = []
    for i,e in enumerate(evidence):
        group = raw[i*6:i*6+6]
        frame = e["frames"]["joint"]
        tasks.append(dict(hidden=[o["hidden"] for o in group],logits=logits(group),
                          pair=e["decisions"]["joint"]["pair"],first=frame["first"],
                          second=frame["second"],challenge=frame["challenge"]))
    req = dict(norm=meta["norm"],rows=meta["rows"],tasks=tasks)
    reply = json.loads(subprocess.check_output([trainer],input=encode(req),timeout=30))
    review["review"](req,reply)
    return req,reply


def execute(base,runner,folder,tmp):
    def save(name,data):
        with (folder/name).open("xb") as f:
            f.write(encode(data)+b"\n")

    def read(model,prompts):
        return llm["readout"](runner,model,prompts,tmp)

    cfg = plan(runner)
    check(llm["sha"](base)==llm["MODEL"] and list(api["YEARS"])==[2023,2024,2025])
    save("plan.json",cfg)
    train,testing = api["collect"](api["panel"].load(api["base"],api["YEARS"]))
    queries = b["mask"](testing)
    model = previous = base
    norms = [llm["norm_hash"](base)]
    rounds,pending = [],[]
    for gen,year in enumerate([2022,*api["YEARS"]]):
        if gen<=1:  # Warmup history must not give either arm extra proposals.
            lanes = [u["Lane"](train,q) for q in samples]
        prompts = bal["expand"]([lane.prepare(year) for lane in lanes])
        meta,raw = read(model,prompts)
        prior,old = read(previous,prompts) if gen else (meta,raw)
        check(v.fingerprint(meta["norm"])==norms[gen])
        check(v.fingerprint(prior["norm"])==norms[max(gen-1,0)])
        if gen==0:
            rollback = (prompts[:1],raw[0]["logits"])
        proposals = [lane.propose(a,z) for lane,a,z in zip(
            lanes,bal["pool"](prompts,old),bal["pool"](prompts,raw),strict=True)]
        proposal = dict(year=year,prompts=prompts,previous=logits(old),current=logits(raw),
                        proposals=proposals,norm=norms[gen],previous_norm=norms[max(gen-1,0)])
        save(f"g{gen}-proposals.json",proposal)
        if gen:
            evidence,preds = zip(*(lane.finish(queries[year]) for lane in lanes),strict=True)
            pending.append(preds)
        else:
            evidence = [warmup(lane) for lane in lanes]
        record = dict(year=year,proposal=digest(proposal),evidence=evidence)
        if gen<3:
            req,reply = fit(meta,raw,evidence)
            norm = reply["norm"]
            snapshot = folder/f"g{gen+1}.f32"
            with snapshot.open("xb") as f:
                f.write(np.asarray(norm,dtype="<f4").tobytes())
            new = tmp/f"g{gen+1}.gguf"
            llm["patch"](base,norm,new)
            fresh,after = read(new,prompts)
            delta = v.check_reload(meta,norm,fresh,raw,after)
            losses = [review["loss"](np.array(logits(batch)).reshape(-1,6,6),req["tasks"])
                      for batch in (raw,after)]
            check(losses[1]<losses[0])
            norms.append(llm["sha"](snapshot))
            record.update(fit_input=digest(req),fit_output=digest(reply),edges=reply["edges"],
                          loss=losses,next_norm=norms[-1],reload=logits(after),
                          delta=delta,next_model=llm["sha"](new))
            previous,model = model,new
        save(f"g{gen}.json",record)
        rounds.append(record)
        print(year,"completed",record.get("loss"),flush=True)
    lock = digest([cfg,rounds])
    save("freeze.json",lock)
    restored,rows = read(base,rollback[0])
    check(v.fingerprint(restored["norm"])==norms[0] and llm["sha"](base)==llm["MODEL"])
    check(np.allclose(rows[0]["logits"],rollback[1],atol=1e-4,rtol=0))
    check(plan(runner)==cfg)
    results = []
    for rec,batch in zip(rounds[1:],pending,strict=True):
        year = rec["year"]
        for q,e,pred in zip(samples,rec["evidence"],batch,strict=True):
            check(digest(pred)==e["lock"])
            grades = {k:t["grade"](testing[year],x) for k,x in pred.items()}
            result = {name:api["review"].contrast(grades[k],grades["joint"]) for name,k in
                      (("program","parent"),("heuristic","heuristic"),("previous","base"))}
            results.append(dict(year=year,q=q,n=len(testing[year]),**result))
    save("results.json",dict(frozen=lock,results=results,restored=True,decision="hold",
         independent=False,l5_verified=False,accepted_generations=0,production_authorized=False))


if __name__=="__main__":
    base,runner = map(lambda s:Path(s).resolve(),sys.argv[1:])
    folder = Path(tempfile.mkdtemp(prefix="pooled.",dir=here.parents[1]/"target"))
    print(folder,flush=True)
    with tempfile.TemporaryDirectory(dir=folder) as tmp:
        execute(base,runner,folder,Path(tmp))
