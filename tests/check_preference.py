"""Compare local reproductions and diagnose action collapse without annual labels."""
import json
from pathlib import Path
import runpy
import sys

api = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/preference_score.py"))
t, check, digest = api["t"], api["check"], api["digest"]


def coverage(tests, r):
    # Index 0 is the parent program. Indices 1..6 are all proposed edits,
    # including alternatives the practice filter may have rejected.
    menus = [[sorted(t["unique"](task)) for task in group] for group in tests]
    choices = {side:[[t["choice"](task,r[side]) for task in group] for group in tests]
               for side in ("old","new")}
    check(len(menus)==7 and all(len(group)==3 for group in menus))
    i = r["edit"]
    for side, rows in choices.items():
        check(rows[0]==r["actions"][side+"_old"] and rows[i]==r["actions"][side+"_new"])
    return dict(year=r["year"], edit=i, parent=menus[0], selected=menus[i], choices=choices,
                distinct_decisions=len({tuple(row) for rows in choices.values() for row in rows}),
                model_changes=sum(x!=y for x,y in zip(choices["old"],choices["new"],strict=True)),
                new_candidates=[sorted(set(new)-set(old)) for new,old in zip(menus[i],menus[0],strict=True)])


def inspect(prior, folder):
    def read(name):
        return json.loads((folder/(name+".json")).read_bytes())

    report, scores, control = map(read, ("lineage","scores","control"))
    check(scores["lineage"] == control["lineage"] == digest(report))
    check(scores["decision"]=="hold" and not scores["l5_verified"] and
          not scores["production_authorized"] and scores["accepted_generations"]==0)
    history = json.loads((prior/"report.json").read_bytes())["history"]
    check(digest(history) == report["plan"]["history"])
    rows = []
    for r,w in zip(report["rounds"],t["a"]["SCHEDULE"],strict=True):
        _,tests,_ = t["prepare"](history,w,r["rule"])
        result = coverage(tests,r)
        rows.append(result)
        print(r["year"],"unique action triples",result["distinct_decisions"],
              "model changes across 7 programs",result["model_changes"],
              "new candidates",result["new_candidates"])
    api["save"](folder/"coverage.json",dict(lineage=digest(report),rounds=rows))
    return (report["rounds"],scores["results"],control["comparisons"],control["logits"],rows)


if __name__=="__main__":
    prior, first, *others = map(Path,sys.argv[1:])
    baseline = inspect(prior,first)
    for folder in others:
        check(inspect(prior,folder)==baseline)
    print("Checked local runs:",1+len(others))
