"""Separate G3 development branch. Rotate before selection AND supervision."""
from math import fsum
from pathlib import Path
import json
import runpy
import sys
import tempfile
import numpy as np

rotation = runpy.run_path(str(Path(__file__).with_name("coupled_rotation.py")))
api = rotation["api"]
scorer = runpy.run_path(str(Path(__file__).with_name("coupled_score.py")))
check, sha, digest, review = (api[k] for k in ("check","sha","digest","verify"))


def expand(tasks):
    return [rotation["rotate"](task,k) for task in tasks for k in range(6)]


def pool(frames, outputs):
    check(len(outputs)==len(frames)>0 and len(frames)%6==0)
    result = []
    for start in range(0,len(frames),6):
        evidence = [[] for _ in range(6)]
        seen = set()
        for frame, out in zip(frames[start:start+6],outputs[start:start+6],strict=True):
            order = tuple(frame["order"])
            check(len(order)==6 and order not in seen and
                  order == tuple((j+order[0])%6 for j in range(6)) and 0<=order[0]<6)
            seen.add(order)
            for i,z in zip(order,out["logits"],strict=True):
                check(np.isfinite(z))
                evidence[i].append(z)
        result.append(dict(logits=[fsum(x)/6 for x in evidence],hidden=[]))
    return result


def augment(tasks, batch, labels):
    examples, ids = [], []
    for i,target in labels:
        for k in range(6):
            idx=i*6+k
            ids.append(idx)
            examples.append(dict(hidden=batch[idx]["hidden"],label=tasks[idx]["order"].index(target)))
    check(0<len(ids)<=64 and np.ptp(np.bincount([x["label"] for x in examples],minlength=6))==0)
    return examples,ids


def branch(base,prior,runner,folder,work):
    lineage = scorer["validate"](base,prior,runner,folder)
    history = api["audit"]["verify"](prior)["history"]
    start,end = api["SCHEDULE"][-1]
    parent = lineage["rounds"][1]
    rule = parent["next_rule"]
    practice = [api["proposal"](history,t,s,rule) for t in range(start,end) for s in api["ROUTES"]]
    old_tasks = [api["proposal"](history,end,s,rule) for s in api["ROUTES"]]
    read = lambda path,frames: api["readout"](runner,path,frames,work)
    with tempfile.TemporaryDirectory(dir=work) as tmp:
        old,new = (Path(tmp)/(k+".gguf") for k in ("old","new"))
        api["patch"](base,np.fromfile(folder/"g2.f32",dtype="<f4"),old)
        check(sha(old)==parent["model"])
        frames = expand(practice+old_tasks)
        meta,raw = read(old,frames)
        n = len(practice)*6
        traces,_,keep,edit = api["supervise"](history,practice,pool(frames[:n],raw[:n]))
        nxt = practice[0]["options"][edit]["rule"]
        next_tasks = [api["proposal"](history,end,s,nxt) for s in api["ROUTES"]]
        more = expand(next_tasks)
        repeat,second = read(old,more)
        check(meta==repeat)
        frames += more
        raw += second
        examples,used = augment(frames,raw,[(i,traces[i]["label"]) for i in keep])
        req = dict(kind="fit",norm=meta["norm"],rows=meta["rows"],traces=examples)
        result = api["keejob"](req)
        review.verify_fit(req,result)
        norm = result["norm"]
        with (work/"g3-balanced.f32").open("xb") as f:
            f.write(np.asarray(norm,dtype="<f4").tobytes())
        api["patch"](base,norm,new)
        model_hash = sha(new)
        check(scorer["rebuild"](base,[(folder/"g1.f32").read_bytes(),(folder/"g2.f32").read_bytes(),
              (work/"g3-balanced.f32").read_bytes()])[-1]==model_hash)
        fresh,after = read(new,frames)
        delta = review.check_reload(meta,norm,fresh,raw,after)
    ce = [review.loss([batch[i]["logits"] for i in used],[r["label"] for r in examples])
          for batch in (raw,after)]
    check(ce[1]<ce[0])
    actions,details = {},{}
    for arm in api["ARMS"]:
        batch = after if arm.startswith("new") else raw
        offset = n+(18 if arm.endswith("new") else 0)
        tasks = next_tasks if arm.endswith("new") else old_tasks
        group = frames[offset:offset+18]
        values = batch[offset:offset+18]
        pooled = pool(group, values)
        for k in range(1,6):
            order = [i*6+(j+k)%6 for i in range(3) for j in range(6)]
            check(pool([group[i] for i in order],[values[i] for i in order])==pooled)
        actions[arm] = api["decisions"](tasks,pooled)
        details[arm] = dict(logits=pooled,raw=rotation["summarize"](tasks,values))
    report = dict(parent=parent["model"],model=model_hash,source=digest(lineage),year=2025,
                  rule=rule,next_rule=nxt,edit=edit,traces=traces,used=used,actual_ce=ce,
                  max_logit_delta=delta,actions=actions,details=details,choices=[old_tasks,next_tasks],
                  input_digest=digest(frames), outputs=[[v["logits"] for v in group] for group in (raw,after)],
                  implementation=sha(Path(__file__)),production_authorized=False)
    with (work/"branch.json").open("xb") as f:
        f.write(api["encode"](report)+b"\n")
    print("Balanced branch",edit,ce,actions,flush=True)
    scores = scorer["grade"](dict(rounds=[report]))
    with (work/"scores.json").open("xb") as f:
        f.write(api["encode"](scores)+b"\n")


if __name__=="__main__":
    base, prior, runner, folder = map(Path,sys.argv[1:])
    work = Path(tempfile.mkdtemp(prefix="balanced.", dir=folder))
    print(work,flush=True)
    branch(base,prior,runner,folder,work)
