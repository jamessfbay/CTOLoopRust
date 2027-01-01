"""Summarize frozen work and gains. No retrospective selection or production claims."""
import json
from hashlib import sha256
from pathlib import Path
import runpy
import sys

h = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/halve_trial.py"))
b, check, digest = h["b"], h["check"], h["digest"]


def read(folder, name):
    return json.loads((folder/name).read_bytes())


def extract(folder, expected, reduced=False):
    grid = b["GRID"][:-1] if reduced else b["GRID"]
    items = [read(folder,f"q{q}-{k}.json") for q,k in grid]
    cfg = read(folder,"plan.json")
    check(digest(cfg)==digest(expected))
    r = read(folder,"results.json")
    check(r["frozen"]==read(folder,"freeze.json")==digest([cfg,items]))
    check(r["accepted_generations"]==0 and r["decision"]=="hold")
    check(r["l5_verified"] is False and r["production_authorized"] is False)
    check(len(r["results"])==len(items))
    return r["results"]


def summary(rows,mode):
    small = [row[mode] for row in rows[:12]]
    pool = [z for chain in small for z in chain]
    full = rows[-1][mode] if len(rows)==13 else []
    check(len(pool)==36 and len(full) in (0,3))
    def average(name,items):
        return [round(sum(r[name]["hit_delta_micro"] for r in items)/len(items)/1e6,4),
                round(sum(r[name]["error_drop"] for r in items)/sum(r["n"] for r in items)/1e4,4)]
    return dict(wins=[sum(row[i]["contrast"]["both"] for row in small) for i in range(3)],
                streaks=sum(all(r["contrast"]["both"] for r in row) for row in small),
                parent=average("contrast",pool),against_raw=average("against_raw",pool),
                yearly=[average("against_raw",pool[i::3]) for i in range(3)],
                full_vs_raw=[average("against_raw",[v]) for v in full],
                full_vs_parent=[average("contrast",[v]) for v in full],
                work=sum(x["scans"] for x in pool),full_work=sum(x["scans"] for x in full))


if __name__=="__main__":
    first,second,*extra = map(Path,sys.argv[1:])
    a = extract(first,h["m"]["plan"]())
    z = extract(second,h["plan"]())
    check([row["raw"] for row in a]==[row["raw"] for row in z])
    for rows in (a,z):
        for mode in sorted(rows[0]):
            if mode=="raw" and rows is z:
                continue
            print(mode,json.dumps(summary(rows,mode),sort_keys=True))
    if extra:
        folder, = extra
        path = Path(__file__).resolve().parents[1]/"tools/rewrite_resample.py"
        experiment = runpy.run_path(str(path))
        expected = dict(base=h["plan"](),sha=sha256(path.read_bytes()).hexdigest(),
                        salt=experiment["salt"],modes=experiment["modes"])
        rows = extract(folder,expected,True)
        for mode in expected["modes"]:
            print("resampled",mode,json.dumps(summary(rows,mode),sort_keys=True))
