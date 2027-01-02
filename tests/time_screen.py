"""Time complete Rust replay paths, including first-window search and masked fitting."""
from pathlib import Path
from statistics import median
from time import monotonic
import runpy
import sys

here = Path(__file__).resolve()
r = runpy.run_path(str(here.parents[1]/"tools/screen_trial.py"))
e,q,t,p,read,check,digest = (r[k] for k in ("e","q","t","p","read","check","digest"))


class Timed(t["Hotel"]):
    def fetch(self,period,programs,queries=None):
        self.costs.append([period,len(self.train[period]),len(programs),
                           t["u"]["d"]["c"]["work"](len(self.train[period]),programs)])
        return [x["stages"] for x in p["t"]["fit"](self.train[period],self.data[period],programs,[],[])]


def run(source,folder):
    cases = [read(folder,f"case-{i}") for i in range(6)]
    check(digest([r["plan"](source),list(map(digest,cases))])==read(folder,"freeze"))
    groups = t["booking"]["load"]()
    lanes = [Timed(groups,month,h) for month in t["targets"] for h in range(2)]
    trials = ("frozen","full","fixed1","ridge1")
    times = {a:[] for a in trials}
    for repeat in range(3):
        for arm in trials[repeat:]+trials[:repeat]:
            rules,history = [[0]*6,[0]*6],[]
            begin = monotonic()
            for g in range(3):
                measured = []
                for h in range(2):
                    idx = g*2+h
                    lane = lanes[idx]
                    if arm!="frozen":
                        b = q["early"](lane)
                        frame = dict(parent=rules[h],early=b["early"])
                        if g==0 or arm=="full":
                            keep = [[k for k in range(5) if k!=old] for old in rules[h]]
                        else:
                            keep = r["screen"](arm,frame,history,None)["chosen"]
                        late,_ = r["observe"](lane,b,frame,keep)
                        rules[h] = r["revise"](frame,late)
                        measured.append(dict(frame=frame,late=late))
                    receipt,_ = e["contest"](lane,rules[h])
                    check(receipt==cases[idx]["arms"][arm]["receipt"])
                history.extend(measured)
            times[arm].append(monotonic()-begin)
            print(repeat,arm,times[arm][-1],flush=True)
    print("Median", {k:median(v) for k,v in times.items()})


if __name__=="__main__":
    run(*map(Path,sys.argv[1:]))
