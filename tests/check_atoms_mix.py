"""Check a completed G2/G3 study and re-derive its paired development deltas."""
from collections import Counter
from hashlib import sha256
import json
from pathlib import Path
import runpy
import sys

study = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/atoms_g2_mix.py"))
check, robust, a = (study[k] for k in ("check", "robust", "a"))


def verify(folder):
    r = json.loads((folder/"report.json").read_bytes())
    events = [json.loads(row) for row in (folder/"events.jsonl").read_bytes().splitlines()]
    check(a["pin"](r) == "d603ce29b00a370265780d0ebe17bd9e75d7f5741713bc46eab964fcad988ae2")
    check(events[-1] == ["report", a["pin"](r)] and events[0][0] == "plan")
    check(events[0][1][-1] == [sha256(p.read_bytes()).hexdigest() for p in
          (study["here"], study["here"].with_name("atoms_folds.py"), robust["here"], a["worker"])])
    tally = Counter(k for k, _ in events)
    check(tally == Counter(plan=1, fit=20, trained=20, locked=99, extension=1,
                           extension_locked=24, freeze=1, development_locked=4, report=1))
    ext = r["extension"]
    ids = events[0][1][2]
    check([v[1] for k,v in events if k == "fit"] == ids+[r["parent"]]+ext["ids"])
    charges = [v[1] for k,v in events if k == "trained"]
    check(sum(charges[:11]) == r["scans"] <= robust["CAP"])
    check(sum(charges[11:]) == ext["scans"] <= robust["CAP"])
    for w, pool in r["scores"].items():
        rows = {k: pool[str(k)] for k in ids}
        check(study["folds"]["omit_one"](r["parent"], rows) == r["decisions"][w])
    scores = {k: ext["scores"][str(k)] for k in ext["ids"]}
    check(scores[ext["parent"]] == r["scores"]["1"][str(ext["parent"])])
    check(robust["choose"](ext["parent"], scores) == ext["champion"])
    check(study["folds"]["omit_one"](ext["parent"], scores) == ext["omissions"])
    check(events[-6] == ["freeze", [r["parent"],ext["parent"],ext["champion"],a["pin"](scores)]])
    check(all(k == "development_locked" for k,v in events[-5:-1]))
    path = [r["parent"], ext["parent"], ext["champion"]]
    for i,panel in enumerate(ext["panels"]):
        old,new = (panel["scores"][str(k)] for k in path[i:i+2])
        check(old["n"] == new["n"] and panel["bucket"] == i+4)
        check(panel["contrast"]["delta"] == [(new["hits_micro"]-old["hits_micro"])/1e6,
                                            (old["error"]-new["error"])/old["n"]/1e12])
    check(not r["accepted_generations"] and not r["production_authorized"])
    print("Conditional path and development scores verified. Hold.")


if __name__ == "__main__":
    verify(Path(sys.argv[1]))
