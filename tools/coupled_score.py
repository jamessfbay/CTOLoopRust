"""Reconstruct model bytes and training decisions before opening annual development scores."""
import hashlib
import json
from pathlib import Path
import runpy
import sys
import numpy as np

api = runpy.run_path(str(Path(__file__).with_name("coupled_trial.py")))
ref, audit, verify = (api[k] for k in ("ref","audit","verify"))
check, sha, digest, encode = (api[k] for k in ("check","sha","digest","encode"))
arms = api["ARMS"]


def rebuild(base, patches):
    """Hash each checkpoint as base[:offset] + 8192-byte payload + untouched suffix."""
    with base.open("rb") as f:
        prefix = hashlib.sha256(f.read(api["OFFSET"]))
        original = f.read(8192)
        norm = np.frombuffer(original,dtype="<f4")
        states = []
        for patch in patches:
            check(len(patch)==8192)
            current = np.frombuffer(patch,dtype="<f4")
            check(np.isfinite(current).all() and np.any(current != norm))
            check(np.all(np.abs(current-norm) <= 0.120001*np.abs(norm)))
            norm = current
            item = prefix.copy()
            item.update(patch)
            states.append(item)
        prefix.update(original)
        while block := f.read(4<<20):
            prefix.update(block)
            for item in states:
                item.update(block)
    check(prefix.hexdigest()==api["MODEL"])
    return [item.hexdigest() for item in states]


def validate(base, prior, runner, folder):
    report = json.loads((folder/"lineage.json").read_bytes())
    events = list(map(json.loads,(folder/"events.jsonl").read_bytes().splitlines()))
    plan = report["plan"]
    hist = audit["verify"](prior)["history"]
    check(plan["versions"] == api["versions"](runner) and plan["prior"]==audit["REPORT"]
          and plan["model"]==api["MODEL"] and plan["history"]==digest(hist)
          and plan["schedule"]==list(map(list,api["SCHEDULE"])) and plan["arms"]==list(arms)
          and plan["routes"]==list(api["ROUTES"]))
    check(not report["l5_verified"] and not report["production_authorized"] and not report["accepted_generations"])
    patches = [(folder/f"g{i}.f32").read_bytes() for i in range(1,4)]
    models = rebuild(base,patches)
    norm, rule = api["norm_hash"](base), [0,1,0,0,0,0]
    journal = [["plan",digest(plan)]]
    for j,(r,(start,end)) in enumerate(zip(report["rounds"],api["SCHEDULE"],strict=True)):
        check(r["year"]==2023+j and r["model"]==models[j] and r["old_norm"]==norm and r["rule"]==rule)
        norm = hashlib.sha256(patches[j]).hexdigest()
        check(r["norm"]==norm and r["max_logit_delta"]>0 and 0<r["updated"]<=2048)
        tasks = [api["proposal"](hist,t,s,rule) for t in range(start,end) for s in api["ROUTES"]]
        outputs = [dict(logits=x["logits"],hidden=[]) for x in r["traces"]]
        check(len(outputs)==len(tasks))
        traces,ex,keep,edit = api["supervise"](hist,tasks,outputs)
        nxt = tasks[0]["options"][edit]["rule"]
        check(r["traces"]==traces and r["used"]==keep and r["edit"]==edit and r["next_rule"]==nxt)
        journal.extend([["practice",digest(tasks)],["inner",digest([traces,edit,nxt])],
                        ["trained",[f"g{j+1}.f32",norm,models[j]]],["cycle",digest(r)]])
        targets = [v["label"] for v in ex]
        actual = [verify.loss([v[i] for i in keep],targets)
                  for v in ([x["logits"] for x in traces],r["reloaded"])]
        check(np.allclose(actual,r["actual_ce"]) and actual[1]<actual[0])
        menus = [[api["proposal"](hist,end,s,p) for s in api["ROUTES"]] for p in (rule,nxt)]
        check(r["choices"]==menus)
        for arm in arms:
            logits = np.asarray(r["logits"][arm])
            check(logits.shape==(3,6) and np.isfinite(logits).all())
            selected = [t["options"][int(i)]["action"]
                        for t,i in zip(menus[int(arm.endswith("new"))], logits.argmax(axis=1), strict=True)]
            check(r["actions"][arm]==selected)
        rule = nxt
    journal.extend([["freeze",digest(report["rounds"])],["restored",api["MODEL"]],["report",digest(report)]])
    check(journal==events)
    return report


def grade(report):
    fit, evaluation = ref["collect"](ref["panel"].load(ref["base"],ref["YEARS"]))
    results = []
    for r in report["rounds"]:
        year, actions = r["year"],r["actions"]
        batch = evaluation[year]
        ids = sorted({v for values in actions.values() for v in values})
        req = ref["inputs"](ref["past"](fit,year*2),batch,ids)
        outputs = ref["invoke"](req,lambda *_:None,[])
        scores = dict(zip(ids,outputs["scores"],strict=True))
        mask = ref["funds"](batch)
        def score(pred):
            return ref["review"].grade([x[0] for x in batch],[x[3] for x in batch],pred)
        for route in ("all","split"):
            table = {}
            for arm,(full,fund,other) in actions.items():
                pred = scores[full] if route=="all" else ref["route"](mask,scores[fund],scores[other])
                table[arm] = score(pred)
            contrasts = {arm:ref["review"].contrast(table["old_old"],table[arm]) for arm in arms[1:]}
            results.append(dict(year=year, route=route, scores=table, contrasts=contrasts))
            print(year,route,[(arm,round(c["hit_delta_micro"]/1e6,3),round(c["error_drop"]/len(batch)/1e4,3))
                              for arm,c in contrasts.items()],flush=True)
    return dict(lineage=digest(report), results=results, decision="hold", accepted_generations=0,
                l5_verified=False, production_authorized=False)


if __name__=="__main__":
    base, prior, runner, folder = map(Path,sys.argv[1:])
    report = validate(base,prior,runner,folder)
    result = grade(report)
    file = folder/"scores.json"
    if file.exists():
        check(file.read_bytes()==encode(result)+b"\n")
    else:
        with file.open("xb") as f:
            f.write(encode(result)+b"\n")
    print("Development only. Independent acceptance 0/3.",digest(result))
