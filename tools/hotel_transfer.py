"""Settled booking windows and deterministic hotel fits for the stage editor."""
from datetime import date
import hashlib
from itertools import combinations
import json
from pathlib import Path
import runpy
import subprocess

if __name__ == "__main__":
    raise SystemExit("Retired experiment. Use tools/hotel_compare.py for offline hotel evaluation.")

here = Path(__file__).resolve()
duel = runpy.run_path(str(here.with_name("duel_trial.py")))
api, check, digest = (duel[k] for k in ("api", "check", "digest"))
kee = here.parents[2] / "LLM-KEE"
worker = kee / "target/release/kee-confirm"
reviewer = here.parents[2] / "NOX/tools/operations/confirm_review.py"
ref = runpy.run_path(str(reviewer))
p = dict(duel, kee=kee, trainer=worker, reviewer=reviewer)
archive = here.parents[2]/"PERFIT-Bench/booking_months.py"
booking = runpy.run_path(str(archive))
targets = (2016*12+9, 2017*12, 2017*12+3)
arms = ("fixed",)


def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def read(folder, name):
    return json.loads((folder / (name + ".json")).read_bytes())


def check_crossover(parent, seeds, edits, raw):
    # With empty memory and fixed index ranks, ties follow combination order.
    # NOX reports the first pair when no crossover qualifies.
    slot = raw["pick"] if raw["pick"] is not None else 0
    pairs = sorted(combinations(range(6), 2), key=sum)[:8]
    check(len(edits) == len(pairs) and 0 <= slot < len(pairs))
    pair = pairs[slot]
    decision = raw["decisions"]["joint"]
    check(decision["pair"] == list(pair))
    check(decision["take"] is (raw["pick"] is not None))
    check(raw["frames"]["joint"]["challenge"] == [raw["early"][slot], raw["late"][slot]])

    # Verify the merge as a fresh fixed proposal. Never reorder observations
    # or pass NOX's internal pair rankings into the Rust duel context.
    order = [*pair, *(i for i in range(6) if i not in pair)]
    current = dict(parent=parent, seeds=[seeds[i] for i in order])
    result = duel["call"]("fixed", [], current, False)
    check(result == duel["call"]("fixed", [], current, True))
    check(result["proposal"] == dict(pair=[0, 1], program=edits[slot]))

    # kee-confirm checks the incumbent and take flag in original stage order.
    incumbent = decision["incumbent"]
    fallback = parent if incumbent is None else seeds[incumbent]
    check(decision["child"] == (edits[slot] if decision["take"] else fallback))


def veto(e):
    frame,decision = e["frames"]["joint"],e["decisions"]["joint"]
    req = {k:frame[k] for k in ("first","second","challenge")}
    req.update({k:decision[k] for k in ("incumbent","take")})
    actual = json.loads(subprocess.check_output([worker],input=p["encode"](req),env={},timeout=10))
    i = req["incumbent"]
    check(actual is (not req["take"] and i is not None and min(req["second"][i])<=0))
    return actual


# Namespace consumed by stage_editor and the existing independent review helpers.
r = dict(worker=worker, veto=veto)
u = dict(m=duel["m"])
llm = dict(sha=sha)
bal = None


def build(rows, hotel, month, labeled):
    result = []
    for x in rows:
        if x.features[0]!=hotel:
            continue
        day = date.fromordinal(x.day)
        check(day.year*12+day.month-1==month)
        _,lead_bin,stay_bin,weekday,arrival,lead,stay,dom,bookday = x.features
        fields = (lead_bin,stay_bin,weekday,arrival,lead,stay,dom,bookday,
                  lead//7, min(4,stay), int(weekday>=5), int(bookday>=5))
        row = (min((day.day-1)//7,3),x.line,fields)
        result.append((*row,x.label) if labeled else row)
    return sorted(result)


def schedule(groups, target):
    check(target in targets)
    windows = sorted(m for m in groups if m+4<=target and m not in targets)[-4:]
    check(len(windows)==4)
    return windows+[target]


class Hotel:
    def __init__(self, groups, target, hotel):
        self.q = hotel+1
        self.parent = p["t"]["baseline"]
        self.months = schedule(groups,target)
        self.data, self.train, self.cache = {}, {}, {}
        for pos,m in enumerate(self.months):
            cutoff = booking["start"](m).toordinal()
            train = []
            for old in sorted(groups):
                if old in targets or old+4>m:
                    continue
                check(all(x.day<=x.settled<cutoff for x in groups[old]))
                train.extend(build(groups[old],hotel,old,True))
            check(train)
            self.train[pos] = train
            if pos<4:
                check(all(x.settled<booking["start"](target).toordinal() for x in groups[m]))
            self.data[pos] = build(groups[m],hotel,m,pos<4)
            check(all(sum(row[0]==w for row in self.data[pos])>=10 for w in range(4)))

    def fetch(self, period, programs, queries=None):
        # Each position in this lane has exactly one immutable query population.
        check(queries is None and 1<=len(programs)<=8)
        train,batch = self.train[period],self.data[period]
        key = (period,digest(programs))
        self.costs.append([period,len(train),len(programs),duel["c"]["work"](len(train),programs)])
        if key not in self.cache:
            req = api["inputs"](train,batch,[])
            actual = p["t"]["fit"](train,batch,programs,[],[])
            expected = p["b"]["review"]["fit"](dict(train=req["train"],queries=req["queries"],programs=programs))
            check(actual==expected)
            self.cache[key] = [v["stages"] for v in actual]
        return self.cache[key]

    def practice(self, period, edits):
        rows = self.fetch(period, [self.parent, *edits])
        grades = [p["t"]["grade"](self.data[period], row[-1]) for row in rows]
        return [[g["hits_micro"] - grades[0]["hits_micro"], grades[0]["error"] - g["error"]]
                for g in grades[1:]]


def grade(groups, pending):
    result = []
    for month,hotel,record,pred in pending:
        check(record["lock"]==digest(pred))
        labels = build(groups[month],hotel,month,True)
        check(record["query"]==digest([v[:3] for v in labels]))
        grades = {a:[p["t"]["grade"](labels,v) for v in pred[a]] for a in arms}
        result.append(dict(month=month,hotel=hotel,n=len(labels),grades=grades))
    return result
