"""Local ABBA comparison of the adaptive arm on previously used masked inputs."""
import json
from pathlib import Path
from statistics import median
import runpy

module = runpy.run_path(str(Path(__file__).with_name("contrast_trial.py")))
trial = module["trial"]
bench = trial.load("LLM-Runner/tools/contrast_benchmark.py")


def run():
    original = list(trial.source.load(trial.base))
    trial.source.inventory(original)
    records = list(module["features"].enrich(trial.base,trial.source,original))
    train = [r for r in records if r.day.year<=2014]
    batch = [r for r in records if r.day.year>=2015]
    if any(r.target is not None for r in batch if r.day.year>=2016):
        raise ValueError("mask drift")
    pairs = []
    for seed in trial.PLAN["seeds"]:
        request = dict(select=True,queries=[r.masks for r in batch],
                       train=[dict(year=r.day.year,label=trial.label(r),options=r.masks)
                              for r in train if module["runner"].sample(seed,r.case)])
        pairs.append(dict(seed=seed,**bench.paired(module["binary"],request,trial.encode,module["review"])))
    if trial.pin([[p["seed"],p["input"],p["output"]] for p in pairs])!="d0343c8ed1cc42e5c735f44f9dfc9a11bf37ca560807b03b5b4d7705006f2c61":
        raise ValueError("reference mismatch")
    times = {}
    for mode in ("reference","optimized"):
        runs = [r for pair in pairs for r in pair["runs"] if r["mode"]==mode]
        times[mode] = {stage+"_median_ms":median(r[stage+"_ns"] for r in runs)/1e6
                       for stage in ("worker","review")}
    return dict(replay_only=True,production_authorized=False,l5_verified=False,pairs=pairs,summary=times)


if __name__=="__main__":
    print(json.dumps(run(),allow_nan=False,sort_keys=True))
