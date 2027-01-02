"""Measure the first practice window directly from the local booking archive."""
from pathlib import Path
import runpy

if __name__ == "__main__":
    raise SystemExit("Retired experiment. Use tools/screen_trial.py for offline hotel evaluation.")

here = Path(__file__).resolve()
review = runpy.run_path(str(here.parents[1]/"tests/check_stage_editor.py"))
e,t,p,digest,check,read = (review[k] for k in ("e","t","p","digest","check","read"))
m = e["m"]
methods = ("fixed", "ridge")


def measure(lane,period,candidates):
    batch = [lane.parent,*candidates]
    grades = [v for j in range(0,len(batch),8) for v in m["fit"](lane,period,batch[j:j+8])]
    return m["gains"](grades[0],grades[1:])


def early(lane):
    d = e["diagnosis"](lane)
    variants = [e["call"](kind="Generate",rule=[j]*6,diagnosis=d) for j in range(5)]
    seeds = [v for stage in zip(*variants,strict=True) for v in stage]
    check(len(set(map(digest,seeds)))==30)
    rows = measure(lane,2,seeds)
    return dict(diagnosis=d,early=[rows[i:i+5] for i in range(0,30,5)],costs=lane.costs.copy())
