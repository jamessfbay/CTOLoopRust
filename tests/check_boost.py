"""Compare the compact search against the original row-wise replay."""
from collections import Counter
from pathlib import Path
import runpy
import sys

api = runpy.run_path(str(Path(__file__).with_name("check_shift.py")))
pin,check = api["pin"],api["check"]


def verify(folder):
    events,r = api["journal"](folder,"3a3ac448bb0166be8346c9976a8cafd096f4b3e98cca7a29ecba34b1f9d0edbb")
    # Original run. The model receipt also contains the changed scan counter.
    same = [e for e in events if e[0] not in ("plan","workers","fitted","report")]
    check(pin(same)=="a90a4e929f380ab16bea260fb71ea4bb1de3b0da573d44e103e6e87fadbb8348")
    records = r["records"]
    projections = {k:{tag:v[tag] for tag in ("n","metrics","choices")} for k,v in records.items()}
    check(pin(projections)=="98e8ad5d1a9f222fd36f7939ef6a2ae93194931219cc15c65e9c0886e67d9ac6")
    counts = Counter(k for k,v in events)
    check(counts["registered"]==counts["locked"]==210)
    check(counts["train"]==counts["fitted"]==30)
    check(len(records)==counts["batch"]==counts["graded"]==15)
    for i,(k,v) in enumerate(events):
        if k=="train":
            check(events[i+1][0]=="fitted")
        if k=="registered":
            check(events[i+1][0]=="locked")
        if k=="batch":
            check(events[i+1]==["graded",[v[0],pin(records[v[0]]["metrics"])]])
    for window in ("short","long"):
        compact = full = 0
        for row in records.values():
            counters = row["scans"][window]
            check(0<counters["scans"]<=counters["unfolded"])
            compact += counters["scans"]
            full += counters["unfolded"]
            for j,level in enumerate(r["plan"]["levels"]):
                changes = sum(v[j] is not None for v in row["choices"][window])
                check(row["metrics"][window+"_"+level]["changed"]==changes)
        print(window,full,compact,round(100*(1-compact/full),2),"% fewer residual scans")
    return r


if __name__=="__main__":
    api["totals"](verify(Path(sys.argv[1]))["records"])
