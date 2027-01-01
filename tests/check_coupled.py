"""Post-run regression checks. This never issues an acceptance receipt."""
import json
from pathlib import Path
import runpy
import sys
import numpy as np

api = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/coupled_trial.py"))
check, digest = api["check"], api["digest"]


def read(path):
    def load(file):
        return json.loads((path/file).read_bytes())
    r, scores, control = map(load, ("lineage.json","scores.json","control.json"))
    check(digest(r)==scores["lineage"]==control["lineage"])
    check(scores["decision"]=="hold" and scores["accepted_generations"]==0)
    check(all(x["production_authorized"] is False for x in (r,scores,control)))
    check(not list(path.glob("*.gguf")))
    check(len(scores["results"])==6 and len(control["comparisons"])==2)
    for i, record in enumerate(r["rounds"],1):
        check(record["year"]==2022+i and record["actual_ce"][0]>record["actual_ce"][1])
        check(record["norm"]==api["sha"](path/f"g{i}.f32"))
        if i>1:
            parent = r["rounds"][i-2]
            check(parent["next_rule"]==record["rule"] and record["old_norm"]==parent["norm"])
            cmp = control["comparisons"][i-2]
            check(cmp["cycle"]==i and cmp["inherited_edit"]==record["edit"])
            changes, recipes = [],[]
            for j,(frozen,t) in enumerate(zip(cmp["frozen_logits"], record["traces"],strict=True)):
                pick = int(np.argmax(frozen))
                if pick != t["picked"]:
                    changes.append(j)
                    options = t["task"]["options"]
                    if options[pick]["action"] != options[t["picked"]]["action"]:
                        recipes.append(j)
            check(cmp["changed_tokens"]==changes and cmp["changed_recipes"]==recipes)
        for k,route in enumerate(("all","split")):
            item = scores["results"][(i-1)*2+k]
            check(item["year"]==record["year"] and item["route"]==route)
            for arm in api["ARMS"][1:]:
                expected = api["ref"]["review"].contrast(item["scores"]["old_old"],item["scores"][arm])
                check(expected==item["contrasts"][arm])
    check(len(r["rounds"])==3)
    return r["rounds"], scores["results"], control["comparisons"]


if __name__=="__main__":
    first = read(Path(sys.argv[1]))
    if len(sys.argv)==3:
        check(first==read(Path(sys.argv[2])))
    print("Checkpoint inheritance, controls and scores verified. Local hold.")
