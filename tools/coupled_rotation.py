"""Post-hoc check for letter sensitivity. Rotate presentation only, never train."""
import json
from pathlib import Path
import runpy
import sys
import tempfile
import numpy as np

api = runpy.run_path(str(Path(__file__).with_name("coupled_trial.py")))
check, sha = api["check"], api["sha"]


def rotate(task, shift):
    prefix, pairs = task["prompt"].split("Rank pairs: ")
    values = pairs.removesuffix(". Best letter:").split()
    check(len(values)==6 and 0<=shift<6)
    order = [(j+shift)%6 for j in range(6)]
    text = " ".join(chr(65+j)+values[v][1:] for j,v in enumerate(order))
    return dict(prompt=prefix+"Rank pairs: "+text+". Best letter:", order=order)


def summarize(tasks, batch):
    check(len(batch)==len(tasks)*6)
    by_scope = {}
    for i,task in enumerate(tasks):
        tokens, edits, actions = [], [], []
        for shift in range(6):
            letter_index = int(np.argmax(batch[i*6+shift]["logits"]))
            edit = (letter_index+shift)%6
            tokens.append(letter_index)
            edits.append(edit)
            actions.append(task["options"][edit]["action"])
        by_scope[task["scope"]] = dict(tokens=tokens, edits=edits, actions=actions)
    return by_scope


if __name__=="__main__":
    base, runner, folder = map(Path, sys.argv[1:])
    lineage = json.loads((folder/"lineage.json").read_bytes())
    last = lineage["rounds"][-1]
    check(sha(base)==api["MODEL"] and sha(runner)==lineage["plan"]["versions"]["runner"])
    check(sha(folder/"g3.f32")==last["norm"])
    tasks = last["choices"][1]
    prompts = [rotate(t,s) for t in tasks for s in range(6)]
    out = dict(lineage=api["digest"](lineage), production_authorized=False)
    with tempfile.TemporaryDirectory(dir=folder) as work:
        model = Path(work)/"final.gguf"
        api["patch"](base, np.fromfile(folder/"g3.f32", dtype="<f4"), model)
        check(sha(model)==last["model"])
        for name, path in (("base",base),("final",model)):
            _, results = api["readout"](runner,path,prompts,folder)
            if name=="final":
                check(np.allclose([r["logits"] for r in results[::6]], last["logits"]["new_new"],
                                  rtol=0,atol=1e-4))
            out[name] = summarize(tasks,results)
            print(name,out[name],flush=True)
    with (folder/"rotation.json").open("xb") as f:
        f.write(api["encode"](out)+b"\n")
