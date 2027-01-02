"""Screen using only early gains and observed feedback from previous generations."""
import json
from pathlib import Path
import runpy
import subprocess

here = Path(__file__).resolve()
if __name__ == "__main__":
    runpy.run_path(str(here.with_name("hotel_compare.py")))["main"]("screen")
    raise SystemExit

q = runpy.run_path(str(here.with_name("screen_readout.py")))
e,t,p,read,check,digest = (q[k] for k in ("e","t","p","read","check","digest"))
worker = e["worker"].with_name("kee-screen")
arms = ["frozen","full"]+[a+str(k) for k in (1,2) for a in q["methods"]]


def screen(arm, frame, history):
    if arm not in arms[2:]:
        raise ValueError("unsupported screen")
    name = arm[:-1]
    req = dict(mode=name, k=int(arm[-1]), current=frame,
               history=history if name == "ridge" else [])
    return json.loads(subprocess.check_output([worker], input=p["encode"](req), env={}, timeout=10))


def observe(lane,block,frame,chosen):
    d = block["diagnosis"]
    parent = frame["parent"]
    seeds = [e["call"](kind="Generate",rule=[j]*6,diagnosis=d) for j in range(5)]
    ids = [(i,j) for i in range(6) for j in sorted([parent[i],*chosen[i]])]
    check(len(ids)==len(set(ids)))
    lane.costs = []
    gains = q["measure"](lane,3,[seeds[j][i] for i,j in ids])
    late = [[None]*5 for _ in range(6)]
    for (i,j),v in zip(ids,gains,strict=True):
        late[i][j] = v
    return late,block["costs"]+lane.costs


def revise(frame,late):
    # Unobserved alternatives are ineligible. Duplicate the incumbent so
    # their delta is exactly zero, never treat a missing measurement as a loss.
    scores = []
    for a,b,old in zip(frame["early"],late,frame["parent"],strict=True):
        check(b[old] is not None)
        scores.append([[x,y] if y is not None else [a[old],b[old]] for x,y in zip(a,b,strict=True)])
    rule = e["call"](kind="Revise",rule=frame["parent"],scores=scores)
    check(rule==q["review"]["revise"](frame["parent"],scores))
    return rule
