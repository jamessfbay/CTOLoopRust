"""Replay the exact next-cycle prompts with inherited and frozen Qwen weights."""
import json
from pathlib import Path
import runpy
import sys
import tempfile
import numpy as np

scorer = runpy.run_path(str(Path(__file__).with_name("coupled_score.py")))
a = scorer["api"]
check, digest = a["check"], a["digest"]


def control(base, prior, runner, folder):
    lineage = scorer["validate"](base,prior,runner,folder)
    history = a["audit"]["verify"](prior)["history"]
    results = []
    for generation, record in enumerate(lineage["rounds"][1:],1):
        tasks = [v["task"] for v in record["traces"]]
        blob = folder/f"g{generation}.f32"
        with tempfile.TemporaryDirectory(dir=folder) as temp:
            path = Path(temp)/"reloaded.gguf"
            a["patch"](base,np.fromfile(blob,dtype="<f4"),path)
            check(a["sha"](path)==lineage["rounds"][generation-1]["model"])
            meta, inherited = a["readout"](runner,path,tasks,folder)
            check(a["verify"].fingerprint(meta["norm"]) == record["old_norm"])
        _,frozen = a["readout"](runner,base,tasks,folder)
        check(np.allclose([r["logits"] for r in inherited],
                          [r["logits"] for r in record["traces"]],rtol=0,atol=1e-4))
        original,_,_,original_edit = a["supervise"](history,tasks,frozen)
        changed = [i for i,(x,y) in enumerate(zip(original,record["traces"],strict=True))
                   if x["picked"]!=y["picked"]]
        actions = [i for i in changed if tasks[i]["options"][original[i]["picked"]]["action"]
                   !=tasks[i]["options"][record["traces"][i]["picked"]]["action"]]
        result = dict(cycle=generation+1, prompts=len(tasks), changed_tokens=changed,
                      changed_recipes=actions, frozen_edit=original_edit, inherited_edit=record["edit"],
                      frozen_logits=[v["logits"] for v in frozen])
        print("Frozen comparison",generation+1,changed,actions,original_edit,record["edit"],flush=True)
        results.append(result)
    return dict(lineage=digest(lineage), comparisons=results,production_authorized=False)


if __name__=="__main__":
    base, prior, runner, folder = map(Path,sys.argv[1:])
    result = control(base,prior,runner,folder)
    file = folder/"control.json"
    if file.exists():
        check(json.loads(file.read_bytes())==result)
    else:
        with file.open("xb") as f:
            f.write(a["encode"](result)+b"\n")
