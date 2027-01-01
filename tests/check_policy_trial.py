"""Local replay only. Each proposal must be registered before grading."""
from collections import Counter
from itertools import product
from pathlib import Path
import runpy
import sys

here = Path(__file__).resolve()
audit = runpy.run_path(str(here.with_name("check_shift.py")))
p = runpy.run_path(str(here.parents[1]/"tools/policy_trial.py"))
check,pin = audit["check"],audit["pin"]


def verify(folder):
    events,r = audit["journal"](folder,"0a7284dcdb977e1927fc90f571777afede241db2bc3f84a6b027d80289ec8299")
    counts = Counter(k for k,v in events)
    check(counts["freeze"]==1 and counts["register"]==counts["model"]==counts["locked"]==126)
    check(counts["source"]==3 and counts["target"]==15)
    frozen = False
    for i,(k,v) in enumerate(events):
        if k=="register":
            check(events[i+1][0]=="model" and events[i+2][0]=="locked")
            if frozen:
                check(v[0] in r["frozen"] and events[i+2][1][1]==v[0])
        if k=="source":
            check(not frozen and v[1]==pin(r["sources"][v[0]]))
        if k=="freeze":
            check(v==pin([r["paths"],r["frozen"]]))
            frozen=True
        if k=="target":
            check(frozen and v[1]==pin(r["targets"][v[0]]["scores"]))
    stats=r["sources"]
    tables={n:{s:p["total"](p["choose"](row,s)) for s in product(range(27),repeat=3)}
            for n,row in stats.items()}
    for order in r["plan"]["orders"]:
        name="-".join(order)
        check(r["capacity"][name]==p["capacity"](order,tables))
        for mode in ("reset","inherit"):
            check(pin(r["paths"][mode][name])==pin(p["learn"](order,tables,stats,mode=="inherit")))
    return r


if __name__=="__main__":
    print("Reachable development portfolios",verify(Path(sys.argv[1]))["capacity"])
