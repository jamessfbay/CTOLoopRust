"""Rebuild SEC decisions after a practice-window ranking change. Local research only."""
from pathlib import Path
import json
import runpy
import subprocess
import sys
import tempfile

import numpy as np

here = Path(__file__).resolve()
audit = runpy.run_path(str(here.parents[1] / "tests/check_forked.py"))
trial, p, u, llm, api, check, digest, bal, read = (
    audit[k] for k in ("trial","p","u","llm","api","check","digest","bal","read"))
worker = p["trainer"].with_name("kee-recency")


def rank(e):
    # Both rankings receive the same two-period qualification flags.
    frame = e["frames"]["joint"]
    i = e["decisions"]["joint"]["incumbent"]
    target = [0,0] if i is None else [
        x+y for x,y in zip(frame["first"][i],frame["second"][i],strict=True)]
    req = dict(early=e["early"],late=e["late"],incumbent=target,eligible=e["eligible"],guard=True)
    picks = json.loads(subprocess.check_output([worker],input=p["encode"](req),env={},timeout=10))
    for weight,index in enumerate(picks,1):
        scores = [[x+weight*y for x,y in zip(a,b,strict=True)]
                  for a,b in zip(e["early"],e["late"],strict=True)]
        check(index==trial["select"](scores,e["eligible"],True))
    check(len(picks)==2 and picks[0]==e["pick"])
    return picks[1]


def rerank(prop,e):
    index = rank(e)
    if index==e["pick"]:
        return e
    check(index is not None and e["eligible"][index])
    frame = dict(e["frames"]["joint"],context=prop["contexts"][index],
                 challenge=[e["early"][index],e["late"][index]])
    reply = u["control"]([frame])
    dec = reply["decisions"][0]
    check(dec["take"] and dec["child"]==prop["programs"][index])
    return dict(e,pick=index,frames=dict(joint=frame),decisions=dict(joint=dec),
                memory=trial["add_memory"](prop["memory"],reply["memory"]))


def child(e):
    return e["decisions"]["joint"]["child"]


def compare(lane,proposals,reference,queries):
    start,costs = lane.parent,lane.costs.copy()
    evidence,programs = {},{"start":start}
    for arm,prop in proposals.items():
        lane.parent,lane.costs = start,costs.copy()
        equal,_ = trial["settle"](lane,prop,True,None)
        # Exclude the empty annual lock returned by the practice-only call.
        equal.pop("lock")
        recent = rerank(prop,equal)
        programs[arm+"_equal"],programs[arm+"_recent"] = child(equal),child(recent)
        evidence[arm] = dict(equal=equal,recent=recent)
    # Restore the original trajectory separately, including its own starting program.
    programs["original_start"],programs["original"] = (
        reference["frames"]["joint"]["context"]["parent"],child(reference))
    unique = []
    for program in programs.values():
        if program not in unique:
            unique.append(program)
    lane.costs = []
    rows = lane.fetch(lane.end,unique,queries)
    preds = {k:rows[unique.index(program)][-1] for k,program in programs.items()}
    check(digest([preds["original_start"],preds["original"]])==reference["lock"])
    lane.parent = programs["current_recent"]
    return dict(evidence=evidence,annual_costs=lane.costs,lock=digest(preds)),preds


def execute(base,runner,folder,out,tmp):
    def save(name,data):
        with (out/(name+".json")).open("xb") as f:
            f.write(p["encode"](data)+b"\n")
    source = audit["verify"](folder)
    cfg = read(folder,"plan")
    check(llm["sha"](base)==llm["MODEL"] and digest(p["plan"](runner))==digest(cfg["inherited"]))
    for path in (trial["budget"]["here"],trial["x"]["here"],trial["x"]["worker"]):
        check(cfg["files"][path.name]==llm["sha"](path))
    files = (here,audit["here"],worker,p["kee"]/"src/bin/kee-recency.rs")
    hashes = {f.name:llm["sha"](f) for f in files}
    plan = dict(protocol="recency-1",source=source,weights=[1,2],guard=True,cap=8,files=hashes)
    save("plan",plan)
    # Reuse warmup and the first update only if every decision is unchanged.
    for year in (2022,2023):
        ref = read(folder,f"guard-{year}")
        for e in ref["evidence"]:
            check(rank(e)==e["pick"])
    train,test = api["collect"](api["panel"].load(api["base"],api["YEARS"]))
    masked = p["b"]["mask"](test)
    pending,locks = [],[]
    lanes = [u["Lane"](train,q) for q in p["samples"]]
    memories = [trial["empty"]() for _ in lanes]
    models = [base]
    for year in (2022,2023):
        model = tmp/f"{year}.gguf"
        llm["patch"](base,np.fromfile(folder/f"guard-{year}.f32",dtype="<f4"),model)
        check(llm["norm_hash"](model)==read(folder,f"guard-{year}")["next_norm"])
        models.append(model)
    for gen,year in enumerate(api["YEARS"],1):
        ref,ref_plan = [read(folder,f"guard-{year}"+tail) for tail in ("","-plan")]
        prompts = bal["expand"]([lane.prepare(year) for lane in lanes])
        offers,logits,norms = {},{},{}
        for arm,model in (("previous",models[gen-1]),("current",models[gen])):
            meta,raw = llm["readout"](runner,model,prompts,tmp)
            norms[arm] = llm["norm_hash"](model)
            check(p["v"].fingerprint(meta["norm"])==norms[arm])
            logits[arm] = p["logits"](raw)
            offers[arm] = [trial["propose"](lane,row,memory) for lane,row,memory in
                           zip(lanes,bal["pool"](prompts,raw),memories,strict=True)]
        if year<=2024:
            check(prompts==ref_plan["prompts"] and offers["current"]==ref_plan["proposals"])
            check(norms["current"]==ref_plan["norm"] and logits["current"]==ref_plan["logits"])
        proposal = dict(year=year,prompts=prompts,offers=offers,logits=logits,norms=norms)
        save(str(year)+"-plan",proposal)
        batch = []
        for j,lane in enumerate(lanes):
            paired = {k:items[j] for k,items in offers.items()}
            check(len(paired["current"]["programs"])==len(paired["previous"]["programs"]))
            row,preds = compare(lane,paired,ref["evidence"][j],masked[year])
            if year<=2024:
                check(preds["current_equal"]==preds["original"])
            batch.append(row)
            pending.append((year,lane.q,row,preds))
        winners = [r["evidence"]["current"]["recent"] for r in batch]
        memories = [e["memory"] for e in winners]
        record = dict(proposal=digest(proposal),batch=batch)
        if year==2024:
            req,reply = p["fit"](meta,raw,winners)
            norm = reply["norm"]
            path = out/"update.f32"
            with path.open("xb") as f:
                f.write(np.asarray(norm,dtype="<f4").tobytes())
            new = tmp/"update.gguf"
            llm["patch"](base,norm,new)
            fresh,after = llm["readout"](runner,new,prompts,tmp)
            delta = p["v"].check_reload(meta,norm,fresh,raw,after)
            losses = [p["review"]["loss"](np.asarray(p["logits"](z)).reshape(4,6,6),req["tasks"])
                      for z in (raw,after)]
            check(losses[1]<losses[0] and llm["norm_hash"](new)==llm["sha"](path))
            record.update(next_norm=llm["sha"](path),delta=delta,loss=losses,edges=reply["edges"],
                          fit_input=digest(req),fit_output=digest(reply),reload=p["logits"](after))
            models.append(new)
        save(str(year),record)
        locks.append(digest(record))
        print(year,"locked",record.get("loss"),flush=True)
    check(llm["sha"](base)==llm["MODEL"] and hashes=={f.name:llm["sha"](f) for f in files})
    freeze = digest([plan,locks])
    save("freeze",freeze)
    results = []
    for year,q,row,preds in pending:
        check(digest(preds)==row["lock"])
        grades = {k:p["t"]["grade"](test[year],v) for k,v in preds.items()}
        def contrast(old,new="current_recent"):
            return dict(api["review"].contrast(grades[old],grades[new]),changed=preds[old]!=preds[new])
        work = {k:sum(c[-1] for c in v["recent"]["costs"]) for k,v in row["evidence"].items()}
        results.append(dict(year=year,q=q,n=len(test[year]),work=work,
                            trajectory=contrast("original"),ranking=contrast("current_equal"),
                            previous_ranking=contrast("previous_equal","previous_recent"),
                            model=contrast("previous_recent"),equal_model=contrast("previous_equal","current_equal"),
                            program=contrast("start")))
    save("results",dict(frozen=freeze,results=results,decision="hold",independent=False,
                        accepted_generations=0,l5_verified=False,production_authorized=False))


if __name__=="__main__":
    base,runner,folder = [Path(arg).resolve() for arg in sys.argv[1:]]
    out = Path(tempfile.mkdtemp(prefix="recency.",dir=here.parents[1]/"target"))
    print(out,flush=True)
    with tempfile.TemporaryDirectory(dir=out) as tmp:
        execute(base,runner,folder,out,Path(tmp))
