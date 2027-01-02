"""Local routing with rank sums, observed Ridge history and strict early stalls."""
import json
from pathlib import Path
import runpy
import subprocess

here = Path(__file__).resolve()
if __name__ == "__main__":
    runpy.run_path(str(here.with_name("hotel_compare.py")))["main"]("route")
    raise SystemExit

panel = runpy.run_path(str(here.with_name("route_panel.py")))
q,r,t,p,e,check,digest,read,arms = (panel[k] for k in
    ("q","r","t","p","e","check","digest","read","arms"))
worker = r["worker"].with_name("kee-route")


def route(*, policy, early, parent, ridge=None):
    if policy not in ("expand", "local_tie"):
        raise ValueError("unsupported route")
    request = dict(policy=policy, early=early, parent=parent, ridge=ridge, readouts=[])
    reply = json.loads(subprocess.check_output([worker], input=p["encode"](request), env={}, timeout=10))
    check(reply["demand"] == [])
    return reply


def all_challengers(frame):
    return dict(chosen=[[j for j in range(5) if j != v] for v in frame["parent"]], demand=[])


def fixed_stall(frame):
    # Widen to two only when no candidate strictly improves both metrics.
    stalls = [i for i, (row, old) in enumerate(zip(frame["early"], frame["parent"], strict=True))
              if not any(a > row[old][0] and b > row[old][1] for a, b in row)]
    two = r["screen"]("fixed2", frame, [])["chosen"]
    return dict(chosen=[ids if i in stalls else ids[:1] for i, ids in enumerate(two)],
                stalls=stalls, demand=[])


def choose(arm, frame, history):
    if arm not in arms[1:]:
        raise ValueError("unsupported updating policy")
    if arm == "full" or not history:
        return all_challengers(frame)
    if arm in r["arms"]:
        return dict(chosen=r["screen"](arm, frame, history)["chosen"], demand=[])
    if arm == "fixed_stall":
        return fixed_stall(frame)
    ridge = None
    if arm == "local_tie":
        ridge = [v[0] for v in r["screen"]("ridge1", frame, history)["chosen"]]
    return route(policy=arm, **frame, ridge=ridge)
