"""Three offline Qwen / editor cycles. No production or external validation."""
import hashlib
import json
import os
from pathlib import Path
import runpy
import shutil
import subprocess
import sys
import tempfile
import time
import numpy as np

HERE = Path(__file__).resolve()
ROOT = HERE.parents[2]
audit = runpy.run_path(str(HERE.parents[1]/"tests/check_recursive_trial.py"))
ref = audit["trial"]
verify = ref["load"]("NOX/tools/operations/coupled_review.py")
check, digest, encode = verify.check, ref["digest"], ref["encode"]
MODEL = "061b54daade076b5d3362dac252678d17da8c68f07560be70818cace6590cb1a"
OFFSET = 5951136
TRAINER = ROOT/"LLM-KEE/target/release/kee-coupled"
ROUTES = ("all","fund","other")
SCHEDULE = ((4042,4046),(4046,4048),(4048,4050))
ARMS = ("old_old","old_new","new_old","new_new")
# The first word is model version, the second is harness version.


def sha(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f,"sha256").hexdigest()


def keejob(req):
    return json.loads(subprocess.check_output([TRAINER],input=encode(req),env={},timeout=30))


def proposal(history, end, scope, program):
    req = dict(kind="menu", rule=program, history=[history[str(t)][scope] for t in (end-2,end-1)])
    options = keejob(req)
    verify.menu(req, options)
    # Represent the weighted editor by the rankings of its proposed actions.
    text = "SEC "+scope+". Maximize hits and calibration. Rank pairs: "
    text += " ".join(f"{letter}:{item['rank'][0]},{item['rank'][1]}" for letter,item in zip("ABCDEF",options,strict=True))
    return dict(period=end, scope=scope, rule=program, options=options,
                history=digest(req["history"]), prompt=text+". Best letter:")


def readout(runner, model, tasks, work):
    raw = ("\n".join(t["prompt"] for t in tasks)+"\n").encode()
    begin = time.monotonic()
    out = subprocess.check_output([runner,model],input=raw,env={"TMPDIR":str(work)},timeout=480)
    meta,*batch = map(json.loads,out.splitlines())
    check(meta["offset"]==OFFSET and len(batch)==len(tasks) and len(meta["norm"])==2048)
    check(all(len(r["hidden"])==2048 and len(r["logits"])==6 and np.isfinite(r["logits"]).all() for r in batch))
    print("Qwen",len(tasks),"prompts",sum(r["tokens"] for r in batch),"tokens",
          round(time.monotonic()-begin,2),"seconds",flush=True)
    return meta,batch


def patch(base, norm, path):
    check(len(norm)==2048 and np.isfinite(norm).all())
    with base.open("rb") as src, path.open("xb") as dest:
        shutil.copyfileobj(src,dest,4<<20)
    check(sha(path)==MODEL)
    with path.open("r+b") as f:
        f.seek(OFFSET)
        f.write(np.asarray(norm,dtype="<f4").tobytes())


def supervise(history, tasks, outputs):
    records, examples, keep = [], [], []
    for j,(task,out) in enumerate(zip(tasks,outputs,strict=True)):
        row = history[str(task["period"])][task["scope"]]
        rewards = [row[op["action"]] for op in task["options"]]
        chosen = int(np.argmax(out["logits"]))
        eligible = [i for i,(h,e) in enumerate(rewards) if h>0 and e>0]
        label = None
        if eligible:
            # Distill the verified action or a strictly better correction.
            if chosen in eligible:
                eligible = [i for i in eligible if all(x>=y for x,y in zip(rewards[i],rewards[chosen],strict=True))]
            label = max(eligible,key=lambda i:(*rewards[i],i==chosen))
            examples.append(dict(hidden=out["hidden"],label=label))
            keep.append(j)
        records.append(dict(task=task, rewards=rewards, picked=chosen, label=label, logits=out["logits"]))
    check(len(keep)>0)
    totals = np.array([r["rewards"] for r in records]).sum(axis=0)
    accepted = [i for i,(h,e) in enumerate(totals) if h>0 and e>0]
    check(accepted)
    # The parent model orders the admissible edits, using its own traces.
    scores = np.array([r["logits"] for r in records]).mean(axis=0)
    edit = max(accepted,key=lambda i:scores[i])
    return records, examples, keep, edit


def decisions(tasks, outputs):
    return [t["options"][int(np.argmax(v["logits"]))]["action"]
            for t,v in zip(tasks, outputs, strict=True)]


def cycle(year, window, rule, history, base, old, runner, folder, log):
    start,end = window
    practice = [proposal(history,t,scope,rule) for t in range(start,end) for scope in ROUTES]
    old_tasks = [proposal(history,end,scope,rule) for scope in ROUTES]
    log("practice",digest(practice))
    meta,batch = readout(runner,old,practice+old_tasks,folder)
    n = len(practice)
    records,examples,keep,edit = supervise(history,practice,batch[:n])
    new_rule = practice[0]["options"][edit]["rule"]
    new_tasks = [proposal(history,end,scope,new_rule) for scope in ROUTES]
    log("inner",digest([records,edit,new_rule]))
    # Evaluate the parent model under the altered harness before training.
    repeat,old_new = readout(runner,old,new_tasks,folder)
    check(repeat==meta)
    req = dict(kind="fit",norm=meta["norm"],rows=meta["rows"],traces=examples)
    fitted = keejob(req)
    verify.verify_fit(req,fitted)
    norm = fitted["norm"]
    name = f"g{year-2022}.f32"
    blob = np.array(norm,dtype="<f4").tobytes()
    with (folder/name).open("xb") as f:
        f.write(blob)
    candidate = folder/f"model-{year}.gguf"
    patch(base,np.fromfile(folder/name,dtype="<f4"),candidate)
    model_hash = sha(candidate)
    log("trained",[name,sha(folder/name),model_hash])
    fresh,after = readout(runner,candidate,practice+old_tasks+new_tasks,folder)
    delta = verify.check_reload(meta,norm,fresh,batch+old_new,after)
    labels = [x["label"] for x in examples]
    losses = [verify.loss([group[i]["logits"] for i in keep], labels) for group in (batch,after)]
    check(losses[1] < losses[0])
    logits = {arm:[v["logits"] for v in values] for arm,values in zip(ARMS,
              (batch[n:],old_new,after[n:n+3],after[n+3:]), strict=True)}
    actions = {arm:decisions(new_tasks if arm.endswith("new") else old_tasks,
                            [dict(logits=x) for x in scores]) for arm,scores in logits.items()}
    record = dict(year=year, rule=rule, next_rule=new_rule, edit=edit, traces=records, used=keep,
                  model=model_hash, old_norm=verify.fingerprint(meta["norm"]), norm=sha(folder/name),
                  choices=[old_tasks,new_tasks], logits=logits, actions=actions, max_logit_delta=delta,
                  actual_ce=losses, surrogate_ce=fitted["losses"], updated=int(np.count_nonzero(
                  np.asarray(meta["norm"],dtype="<f4")!=np.asarray(norm,dtype="<f4"))),
                  reloaded=[r["logits"] for r in after[:n]])
    log("cycle",digest(record))
    print(year, "edit", edit, "traces",len(keep),"CE",losses, actions,flush=True)
    return candidate,record


def versions(runner):
    files = [HERE,Path(verify.__file__),ROOT/"LLM-Runner/tools/qwen_readout.cpp",
             ROOT/"LLM-KEE/src/bin/kee-coupled.rs",TRAINER,ref["WORKER"]]
    return {**{str(p.relative_to(ROOT)):sha(p) for p in files},"runner":sha(runner)}


def train(base, prior, runner, folder, log):
    check(sha(base)==MODEL)
    versions_before = versions(runner)
    history = audit["verify"](prior)["history"]
    plan = dict(model=MODEL, prior=audit["REPORT"], history=digest(history), schedule=SCHEDULE,
                routes=ROUTES, arms=ARMS, versions=versions_before)
    log("plan",digest(plan))
    current, rule = base, [0,1,0,0,0,0]
    rounds = []
    for y,window in enumerate(SCHEDULE,2023):
        old = current
        current,r = cycle(y,window,rule,history,base,old,runner,folder,log)
        check(r["old_norm"] == (rounds[-1]["norm"] if rounds else norm_hash(base)))
        if old != base:
            old.unlink()
        rule = r["next_rule"]
        rounds.append(r)
    log("freeze",digest(rounds))
    # Verify restoration under the original model, not just its file digest.
    meta,rollback = readout(runner,base,rounds[0]["choices"][0],folder)
    check(verify.fingerprint(meta["norm"])==rounds[0]["old_norm"])
    check(np.allclose([r["logits"] for r in rollback],rounds[0]["logits"]["old_old"],rtol=0,atol=1e-4))
    check(sha(base)==MODEL and versions_before==versions(runner))
    current.unlink()
    log("restored",MODEL)
    return dict(plan=plan, rounds=rounds, l5_verified=False, accepted_generations=0, production_authorized=False)


def norm_hash(base):
    with base.open("rb") as f:
        f.seek(OFFSET)
        return hashlib.sha256(f.read(8192)).hexdigest()


if __name__=="__main__":
    base, prior, runner = [Path(p).resolve() for p in sys.argv[1:]]
    folder = Path(tempfile.mkdtemp(prefix="joint.",dir=HERE.parents[1]/"target"))
    print(folder,flush=True)
    with (folder/"events.jsonl").open("xb") as out:
        def log(k,v):
            out.write(encode([k,v])+b"\n")
            out.flush()
        result = train(base,prior,runner,folder,log)
        log("report",digest(result))
        with (folder/"lineage.json").open("xb") as f:
            f.write(encode(result)+b"\n")
