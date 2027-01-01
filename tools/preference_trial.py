"""Offline action scoring with matched parent/child Qwen and editor ablations."""
from pathlib import Path
import json
import math
import runpy
import subprocess
import sys
import tempfile
import time
import numpy as np

here = Path(__file__).resolve()
scorer = runpy.run_path(str(here.with_name("coupled_score.py")))
a = scorer["api"]
check, encode, digest, sha = [a[k] for k in ("check","encode","digest","sha")]
review = a["ref"]["load"]("NOX/tools/operations/preference_review.py")
worker = a["TRAINER"].with_name("kee-preference")
routes = a["ROUTES"]
fields = ("duration","sold","remaining","investors","entity","sale","fund","unaccredited",
          "duration/remaining","sold/investors","industry/duration")


def text(scope, option):
    k = option["action"]
    if k:
        feature = fields[(k-1)//6]
        if (k-1)%6>=3:
            feature += " by sector"
        tag = f"{feature} {(1+(k-1)%3)*25}%"
    else:
        tag = "industry"
    numbers = ",".join(map(str,option["rank"]))
    return f"SEC {scope} {tag}. Hit/calibration ranks (sum, worst, latest) {numbers}. A good B bad:"


def menu(hist, t, scope, rule):
    task = a["proposal"](hist,t,scope,rule)
    del task["prompt"]
    return task


def unique(task):
    result = {}
    for op in task["options"]:
        prompt = text(task["scope"],op)
        check(result.setdefault(op["action"],prompt)==prompt)
    return dict(sorted(result.items()))


def prepare(hist, window, rule):
    start,end = window
    practice = [menu(hist,t,s,rule) for t in range(start,end) for s in routes]
    variants = [rule]+[op["rule"] for op in practice[0]["options"]]
    tests = [[menu(hist,end,s,v) for s in routes] for v in variants]
    prompts = sorted({p for task in practice+sum(tests,[]) for p in unique(task).values()})
    return practice, tests, prompts


def scores(task, readings):
    return {k:readings[p][0]-readings[p][1] for k,p in unique(task).items()}


def choice(task, readings):
    values = scores(task,readings)
    return min(values,key=lambda k:(-values[k],k))


def records(practice, history):
    tasks = []
    for t in practice:
        ids = list(unique(t))
        row = history[str(t["period"])][t["scope"]]
        tasks.append(dict(actions=ids,reward=[row[k] for k in ids]))
    return tasks


def edit(practice, tasks, readings):
    gains = np.zeros((6,2),dtype=np.int64)
    points = np.zeros(6)
    for t,record in zip(practice,tasks,strict=True):
        v = scores(t,readings)
        reward = dict(zip(record["actions"],record["reward"],strict=True))
        for j,op in enumerate(t["options"]):
            k = op["action"]
            gains[j] += reward[k]
            # Each distinct action gets one vote in the comparison set.
            points[j] += sum((v[k]>s)-(v[k]<s) for s in v.values())/len(v)
    eligible = [j for j,(h,e) in enumerate(gains) if h>0 and e>0]
    return max(eligible,key=lambda j:points[j],default=-1)+1


def decisions(tests, idx, old, new):
    result = {}
    for arm in a["ARMS"]:
        tasks = tests[idx if arm.endswith("new") else 0]
        logits = new if arm.startswith("new") else old
        result[arm] = []
        for task in tasks:
            selected = choice(task,logits)
            check(selected==review.permutation(task,scores(task,logits)))
            result[arm].append(selected)
    return result


def run_model(path, runner, prompts, work, times):
    start = time.monotonic()
    meta,batch = a["readout"](runner,path,[dict(prompt=p) for p in prompts],work)
    times.append([len(prompts),sum(x["tokens"] for x in batch),time.monotonic()-start])
    return meta,dict(zip(prompts,batch,strict=True))


def logits(batch):
    return {p:v["logits"][:2] for p,v in batch.items()}


def actual_loss(practice, raw, edges):
    return review.loss([list(scores(t,raw).values()) for t in practice],edges)


def versions(runner):
    sources = [here, here.with_name("coupled_score.py"), Path(review.__file__),worker,
               a["ROOT"]/"LLM-KEE/src/bin/kee-preference.rs"]
    return {**a["versions"](runner),**{str(p.relative_to(a["ROOT"])):sha(p) for p in sources}}


def run(base, prior, runner, folder, log, times):
    check(sha(base)==a["MODEL"])
    history = a["audit"]["verify"](prior)["history"]
    plan = dict(prior=a["audit"]["REPORT"],history=digest(history),model=a["MODEL"],
                schedule=a["SCHEDULE"],versions=versions(runner),protocol="pairwise-action-v1")
    log("plan",digest(plan))
    rule, previous = [0,1,0,0,0,0],a["norm_hash"](base)
    rounds = []
    with tempfile.TemporaryDirectory(dir=folder) as d:
        current = base
        for i,window in enumerate(a["SCHEDULE"],1):
            practice,tests,prompts = prepare(history,window,rule)
            log("menus",digest([practice,tests,prompts]))
            meta,before = run_model(current,runner,prompts,folder,times)
            check(a["verify"].fingerprint(meta["norm"])==previous)
            old = logits(before)
            log("before",digest(old))
            tasks = records(practice,history)
            idx = edit(practice,tasks,old)
            nxt = tests[idx][0]["rule"]
            log("edit",[idx,nxt,digest(tasks)])
            req = dict(norm=meta["norm"],rows=meta["rows"][:2],tasks=[
                dict(**r,hidden=[before[p]["hidden"] for p in unique(t).values()])
                for r,t in zip(tasks,practice,strict=True)])
            fitted = json.loads(subprocess.check_output([worker],input=encode(req),env={},timeout=60))
            review.review(req,fitted)
            blob = folder/f"g{i}.f32"
            with blob.open("xb") as f:
                f.write(np.asarray(fitted["norm"],dtype="<f4").tobytes())
            candidate = Path(d)/f"g{i}.gguf"
            a["patch"](base,np.fromfile(blob,dtype="<f4"),candidate)
            model = sha(candidate)
            log("trained",[model,sha(blob),digest(fitted["pairs"])])
            fresh,after = run_model(candidate,runner,prompts[::-1],folder,times)
            delta = a["verify"].check_reload(meta,fitted["norm"],fresh,
                       [before[p] for p in prompts],[after[p] for p in prompts])
            new = logits(after)
            edges = fitted["pairs"]
            ce = [actual_loss(practice,raw,edges) for raw in (old,new)]
            check(ce[1]<ce[0])
            actions = decisions(tests,idx,old,new)
            record = dict(year=2022+i,rule=rule,next_rule=nxt,edit=idx,actions=actions,
                          model=model,parent_norm=previous,norm=sha(blob),edges=edges,
                          loss=ce,surrogate=fitted["losses"],delta=delta,old=old,new=new)
            log("cycle",digest(record))
            rounds.append(record)
            print(i,idx,"pairs",sum(map(len,edges)),ce,actions,flush=True)
            if current!=base:
                current.unlink()
            rule,current,previous = nxt,candidate,sha(blob)
    check(versions(runner)==plan["versions"] and sha(base)==a["MODEL"])
    log("freeze",digest(rounds))
    return dict(plan=plan,rounds=rounds,production_authorized=False,l5_verified=False,accepted_generations=0)


if __name__=="__main__":
    base,prior,runner = [Path(v).resolve() for v in sys.argv[1:]]
    folder = Path(tempfile.mkdtemp(prefix="preference.",dir=here.parents[1]/"target"))
    print(folder,flush=True)
    times = []
    with (folder/"journal.jsonl").open("xb") as out:
        def log(k,v):
            out.write(encode([k,v])+b"\n")
            out.flush()
        report = run(base,prior,runner,folder,log,times)
        log("report",digest(report))
    for name,value in (("lineage",report),("times",times)):
        with (folder/(name+".json")).open("xb") as f:
            f.write(encode(value)+b"\n")
