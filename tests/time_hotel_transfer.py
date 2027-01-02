"""Paired timing of Rust practice with frozen G3 offers and fresh worker processes."""
from pathlib import Path
from statistics import median
from time import perf_counter_ns
import runpy
import sys

m = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/prefix_transfer.py"))
t,audit,read,check,p,digest = (m[k] for k in ("t","audit","read","check","p","digest"))


class Timed(t["Hotel"]):
    def fetch(self,period,programs,queries=None):
        # Only retain the single parent prediction already computed in this run.
        stages = [v["stages"] for v in p["t"]["fit"](self.train[period],self.data[period],programs,[],[])]
        if period==2 and programs==[self.parent,*self.seeds]:
            self.cache[2,digest(programs)] = stages
        return stages


def one(lane,offer,packed):
    lane.cache.clear()
    started = perf_counter_ns()
    lane.prompt()
    if packed:
        selected = m["evaluate"](lane,offer)[0]
    else:
        selected = audit["resolve"](lane,offer,False)
        selected = dict(raw=selected[0],veto=selected[1])
    elapsed = perf_counter_ns()-started
    return selected,elapsed/1e9


def bench(folder):
    frozen,records,_,_ = audit["receipt"](folder)
    groups = t["booking"]["load"]()
    lanes = [Timed(groups,t["targets"][i//2],i%2) for i in range(6)]
    offers = [read(folder,f"offers-{i}")["g3"] for i in range(6)]
    times = []
    for repeat in range(3):
        pairs = []
        for i,lane in enumerate(lanes):
            packed_first = bool((i+repeat)%2)
            pair = {}
            for flag in (packed_first,not packed_first):
                selected,pair[flag] = one(lane,offers[i],flag)
                raw = records[i]["results"]["g3"]["full"]
                check(dict(selected["raw"],costs=raw["costs"])==raw)
                check(selected["veto"]==records[i]["results"]["g3"]["veto"][0])
            pairs.append((pair[False],pair[True]))
        totals = [sum(v) for v in zip(*pairs,strict=True)]
        print(repeat,totals,sum(x>y for x,y in pairs),flush=True)
        times.append(totals)
    base,packed = map(median,zip(*times,strict=True))
    print("Median seconds",base,packed,"fraction saved",1-packed/base,frozen)


if __name__=="__main__":
    bench(Path(sys.argv[1]))
