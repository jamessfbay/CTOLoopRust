"""Verify the exact local capacity report, never an acceptance test for L5."""
import json
from pathlib import Path
import sys


def verify(report):
    def require(ok):
        if not ok:
            raise ValueError("editor capacity drift")
    require(report["development_only"] and not report["production_authorized"]
            and report["accepted_generations"]==0)
    require(report["triples"]==42*41*40 and report["eligible"]["bank-churn-shoppers"]==630)
    for name, depth in [("bank",0),("shoppers",0),("churn",2)]:
        item = report["oracle"][name]
        require(item["strict_depth"]==depth and len(item["distinct_hits"])==7)
        require(sum(n>1 for n in item["distinct_hits"])==(3 if name=="churn" else 0))
    for mode, first, second in [("fixed",51,2),("routed",126,24)]:
        paths = report[mode]["paths"]
        require(len(paths)==6)
        for order,counts in paths.items():
            require(counts==([first,second,0] if order.startswith("churn-") else [0,0,0]))


if __name__=="__main__":
    verify(json.loads(Path(sys.argv[1]).read_bytes()))
    print("Verified 68,880 ordered editors and the per-start upper bound, development only")
