"""Verify frozen checkpoints, then score historical data and replay a frozen model."""
import hashlib
import json
import math
from pathlib import Path
import runpy
import sys

t = runpy.run_path(str(Path(__file__).with_name("preference_trial.py")))
a, scorer, review = t["a"], t["scorer"], t["review"]
check, digest, encode = a["check"], a["digest"], a["encode"]


def validate(base, prior, runner, folder):
    report = json.loads((folder/"lineage.json").read_bytes())
    history = a["audit"]["verify"](prior)["history"]
    plan = dict(prior=a["audit"]["REPORT"], history=digest(history), model=a["MODEL"],
                schedule=a["SCHEDULE"], versions=t["versions"](runner), protocol="pairwise-action-v1")
    check(encode(report["plan"]) == encode(plan))
    check(report["l5_verified"] is False and report["production_authorized"] is False
          and report["accepted_generations"] == 0)
    journal = [["plan", digest(plan)]]
    patches = [(folder/f"g{i}.f32").read_bytes() for i in range(1,4)]
    models = scorer["rebuild"](base, patches)
    norm, rule = a["norm_hash"](base), [0,1,0,0,0,0]
    for i, (r, window) in enumerate(zip(report["rounds"], a["SCHEDULE"], strict=True)):
        check(r["year"] == 2023+i and r["rule"] == rule and r["parent_norm"] == norm)
        norm = hashlib.sha256(patches[i]).hexdigest()
        check(r["norm"] == norm and r["model"] == models[i] and math.isfinite(r["delta"]) and r["delta"] > 0)
        practice, tests, prompts = t["prepare"](history, window, rule)
        old, new = r["old"], r["new"]
        for raw in (old, new):
            check(sorted(raw) == prompts)
            check(all(len(v)==2 and all(map(math.isfinite,v)) for v in raw.values()))
        tasks = t["records"](practice, history)
        edges = [review.pairs(task) for task in tasks]
        idx = t["edit"](practice, tasks, old)
        rule = tests[idx][0]["rule"]
        check(r["edges"] == edges and r["edit"] == idx and r["next_rule"] == rule)
        losses = [t["actual_loss"](practice, raw, edges) for raw in (old, new)]
        check(losses == r["loss"] and losses[1] < losses[0])
        steps = r["surrogate"]
        check(2 <= len(steps) <= 25 and all(math.isfinite(v) for v in steps)
              and all(x > y for x,y in zip(steps[:-1],steps[1:],strict=True)))
        check(t["decisions"](tests, idx, old, new) == r["actions"])
        journal.extend([["menus", digest([practice, tests, prompts])], ["before", digest(old)],
                        ["edit", [idx, rule, digest(tasks)]], ["trained", [models[i], norm, digest(edges)]],
                        ["cycle", digest(r)]])
    journal.extend([["freeze", digest(report["rounds"])], ["report", digest(report)]])
    check(journal == list(map(json.loads,(folder/"journal.jsonl").read_bytes().splitlines())))
    return report, history


def control(base, runner, folder, report, history):
    prompts = sorted({p for r in report["rounds"] for p in r["old"]}, reverse=True)
    meta, batch = t["run_model"](base, runner, prompts, folder, [])
    frozen = t["logits"](batch)
    initial = report["rounds"][0]
    check(a["verify"].fingerprint(meta["norm"]) == initial["parent_norm"])
    diff = max(abs(v-frozen[p][k]) for p,row in initial["old"].items() for k,v in enumerate(row))
    check(diff <= 1e-4)
    comparisons = []
    for i, (r, window) in enumerate(zip(report["rounds"], a["SCHEDULE"], strict=True)):
        practice, tests, _ = t["prepare"](history, window, r["rule"])
        idx = t["edit"](practice, t["records"](practice,history), frozen)
        changed = sum(t["choice"](x,r["old"]) != t["choice"](x,frozen) for x in practice)
        choices = [t["choice"](x,frozen) for x in tests[0]]
        if i == 0:
            check(not changed and idx == r["edit"] and choices == r["actions"]["old_old"])
        item = dict(year=r["year"], inherited_edit=r["edit"], frozen_edit=idx,
                    practice=len(practice), changed=changed, frozen_actions=choices)
        comparisons.append(item)
        print(item, flush=True)
    check(a["sha"](base)==a["MODEL"] and t["versions"](runner)==report["plan"]["versions"])
    return dict(lineage=digest(report), max_reorder_delta=diff, comparisons=comparisons, logits=frozen)


def save(path, value):
    payload = encode(value)+b"\n"
    if path.exists():
        check(path.read_bytes()==payload)
    else:
        with path.open("xb") as f:
            f.write(payload)


if __name__=="__main__":
    base, prior, runner, folder = [Path(v).resolve() for v in sys.argv[1:]]
    report, history = validate(base, prior, runner, folder)
    result = scorer["grade"](report)
    save(folder/"scores.json", result)
    save(folder/"control.json", control(base, runner, folder, report, history))
    print("Development only. Independent acceptance 0/3.", digest(result))
