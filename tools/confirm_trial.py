"""Chronological practice confirmation and selective supervision, development only."""
from pathlib import Path
import json
import runpy
import subprocess
import sys
import tempfile
from time import monotonic
import numpy as np

here = Path(__file__).resolve()
audit = runpy.run_path(str(here.parents[1]/"tests/check_forked.py"))
fork,p,u,llm,api,check,digest,bal,read = (
    audit[k] for k in ("trial","p","u","llm","api","check","digest","bal","read"))
worker = p["trainer"].with_name("kee-confirm")


def veto(e):
    frame,decision = e["frames"]["joint"],e["decisions"]["joint"]
    req = {k:frame[k] for k in ("first","second","challenge")}
    req.update({k:decision[k] for k in ("incumbent","take")})
    actual = json.loads(subprocess.check_output([worker],input=p["encode"](req),env={},timeout=10))
    i = req["incumbent"]
    check(actual is (not req["take"] and i is not None and min(req["second"][i])<=0))
    return actual


def contest(lane,offers,reference,archive,query):
    start,initial = lane.parent,lane.costs.copy()
    variants,programs = {},dict(start=start)
    for arm,offer in offers.items():
        lane.parent,lane.costs = start,initial.copy()
        e,_ = fork["settle"](lane,offer,True,None)
        e.pop("lock")
        rejected = veto(e)
        variants[arm] = dict(raw=e,veto=rejected)
        programs[arm+"_raw"] = lane.parent
        programs[arm] = start if rejected else lane.parent
    lane.parent,lane.costs = start,[]
    # Independent audit batch. Nothing from this retest enters either learner.
    probe = None
    if archive is not None:
        check(archive!=start)
        gains = [lane.practice(period,[archive])[0] for period in (lane.end-2,lane.end-1)]
        probe = dict(program=archive,gains=gains,costs=lane.costs)
    programs["original_start"] = reference["frames"]["joint"]["context"]["parent"]
    programs["original"] = reference["decisions"]["joint"]["child"]
    unique = list({digest(v):v for v in programs.values()}.values())
    lane.costs = []
    stages = lane.fetch(lane.end,unique,query)
    pred = {key:stages[unique.index(v)][-1] for key,v in programs.items()}
    check(digest([pred["original_start"],pred["original"]])==reference["lock"])
    lane.parent = programs["current"]
    return dict(variants=variants,programs=programs,probe=probe,annual=lane.costs,lock=digest(pred)),pred


def supervision(batch):
    # Keep complete groups of six rotations. Do not create synthetic labels.
    return [i for i,row in enumerate(batch) if not row["variants"]["current"]["veto"]]


def subset(rows,indices):
    return [rows[6*i+j] for i in indices for j in range(6)]


def run(base,runner,folder,out,tmp):
    started = monotonic()
    timing = []
    def save(name,data):
        with (out/(name+".json")).open("xb") as f:
            f.write(p["encode"](data)+b"\n")

    def readout(model,prompts,role):
        begin = monotonic()
        meta,rows = llm["readout"](runner,model,prompts,tmp)
        timing.append(dict(role=role,seconds=monotonic()-begin,tokens=sum(row["tokens"] for row in rows)))
        check(p["v"].fingerprint(meta["norm"])==llm["norm_hash"](model))
        return meta,rows

    source = audit["verify"](folder)
    cfg = read(folder,"plan")
    check(llm["sha"](base)==llm["MODEL"] and digest(p["plan"](runner))==digest(cfg["inherited"]))
    for f in (fork["budget"]["here"],fork["x"]["here"],fork["x"]["worker"]):
        check(cfg["files"][f.name]==llm["sha"](f))
    files = (here,audit["here"],worker,p["kee"]/"src/bin/kee-confirm.rs")
    hashes = {f.name:llm["sha"](f) for f in files}
    plan = dict(protocol="confirm-1",source=source,guard=True,cap=8,files=hashes,
                confirm="single only, late both positive",omit="vetoed group",archive="audit only")
    save("plan",plan)
    warm = read(folder,"guard-2022")
    check(not any(veto(e) for e in warm["evidence"]))
    model = tmp/"warm.gguf"
    llm["patch"](base,np.fromfile(folder/"guard-2022.f32",dtype="<f4"),model)
    check(llm["norm_hash"](model)==warm["next_norm"])
    previous = base
    train,test = api["collect"](api["panel"].load(api["base"],api["YEARS"]))
    masked = p["b"]["mask"](test)
    locks,pending = [],[]
    lanes = [u["Lane"](train,q) for q in p["samples"]]
    memories,archives = [fork["empty"]() for _ in lanes],[None]*4
    for year in api["YEARS"]:
        ref = read(folder,f"guard-{year}")
        prompts = bal["expand"]([lane.prepare(year) for lane in lanes])
        offers,logits,norms = {},{},{}
        for arm,path in (("previous",previous),("current",model)):
            meta,raw = readout(path,prompts,f"{year}-{arm}")
            norms[arm] = llm["norm_hash"](path)
            logits[arm] = p["logits"](raw)
            offers[arm] = [fork["propose"](lane,row,memory) for lane,row,memory in
                           zip(lanes,bal["pool"](prompts,raw),memories,strict=True)]
        if year==2023:
            check(offers["current"]==read(folder,"guard-2023-plan")["proposals"])
        proposal = dict(year=year,prompts=prompts,offers=offers,norms=norms,logits=logits)
        save(f"{year}-plan",proposal)
        batch = []
        for i,lane in enumerate(lanes):
            pair = {arm:group[i] for arm,group in offers.items()}
            check(len(pair["previous"]["programs"])==len(pair["current"]["programs"]))
            row,pred = contest(lane,pair,ref["evidence"][i],archives[i],masked[year])
            current = row["variants"]["current"]
            if year==2023:
                check(pred["current_raw"]==pred["original"])
            archives[i] = row["programs"]["current_raw"] if current["veto"] else None
            # Preserve measured practice feedback even when promotion was denied.
            memories[i] = current["raw"]["memory"]
            pending.append((year,lane.q,row,pred))
            batch.append(row)
        indices = supervision(batch)
        record = dict(proposal=digest(proposal),batch=batch,retained=indices)
        if year<2025:
            winners = [batch[i]["variants"]["current"]["raw"] for i in indices]
            edges = [p["review"]["edges"](dict(e["frames"]["joint"],pair=e["decisions"]["joint"]["pair"]))
                     for e in winners]
            previous = model
            if any(edges):
                req,reply = p["fit"](meta,subset(raw,indices),winners)
                norm = reply["norm"]
                path = out/f"{year}.f32"
                with path.open("xb") as f:
                    f.write(np.asarray(norm,dtype="<f4").tobytes())
                model = tmp/f"{year}.gguf"
                llm["patch"](base,norm,model)
                fresh,after = readout(model,prompts,f"{year}-reload")
                delta = p["v"].check_reload(meta,norm,fresh,raw,after)
                losses = [p["review"]["loss"](np.array(p["logits"](subset(rows,indices))).reshape(-1,6,6),
                                              req["tasks"]) for rows in (raw,after)]
                check(losses[1]<losses[0] and llm["norm_hash"](model)==llm["sha"](path))
                record.update(delta=delta,loss=losses,fit_input=digest(req),fit_output=digest(reply),
                              reload=p["logits"](after))
            record.update(next_norm=llm["norm_hash"](model),edges=edges)
        save(str(year),record)
        locks.append(digest(record))
        print(year,"locked",indices,record.get("loss"),flush=True)
    check(hashes=={f.name:llm["sha"](f) for f in files} and llm["sha"](base)==llm["MODEL"])
    frozen = digest([plan,locks])
    save("freeze",frozen)
    results = []
    for year,q,row,pred in pending:
        check(row["lock"]==digest(pred))
        grades = {k:p["t"]["grade"](test[year],vals) for k,vals in pred.items()}
        def contrast(key,other="current"):
            return dict(api["review"].contrast(grades[key],grades[other]),changed=pred[key]!=pred[other])
        work = {k:sum(x[-1] for x in e["raw"]["costs"]) for k,e in row["variants"].items()}
        results.append(dict(year=year,q=q,n=len(test[year]),work=work,
                            trajectory=contrast("original"),direct=contrast("previous"),
                            raw_model=contrast("previous_raw","current_raw"),
                            gate=contrast("current_raw"),program=contrast("start")))
    save("results",dict(frozen=frozen,results=results,independent=False,accepted_generations=0,
                        decision="hold",production_authorized=False,l5_verified=False))
    save("timing",dict(elapsed=monotonic()-started,calls=timing))


if __name__=="__main__":
    base,runner,folder = [Path(arg).resolve() for arg in sys.argv[1:]]
    out = Path(tempfile.mkdtemp(prefix="confirm.",dir=here.parents[1]/"target"))
    print(out,flush=True)
    with tempfile.TemporaryDirectory(dir=out) as tmp:
        run(base,runner,folder,out,Path(tmp))
