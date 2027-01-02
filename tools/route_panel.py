"""Additional chronological panel for the offline hotel trial."""
from pathlib import Path
import runpy

if __name__ == "__main__":
    raise SystemExit("Retired experiment. Use tools/route_trial.py for offline hotel evaluation.")

here = Path(__file__).resolve()
r = runpy.run_path(str(here.with_name("screen_trial.py")))
q,e,t,p,read,check,digest = (r[k] for k in ("q","e","t","p","read","check","digest"))
months = (2017*12+1,2017*12+4,2017*12+5)
excluded = set(months).union(t["targets"])
practice = ((2016*12+5,2016*12+6),(2016*12+7,2016*12+8),(2016*12+10,2016*12+11))
arms = (*r["arms"], "fixed_stall", "expand", "local_tie")


class Panel(t["Hotel"]):
    def __init__(self,groups,target,hotel):
        self.q = hotel+1
        self.parent = p["t"]["baseline"]
        pair = practice[months.index(target)]
        check(pair[1]+4<=target and not excluded.intersection(pair))
        diagnostic = sorted(k for k in groups if k<pair[0] and k not in excluded)[-2:]
        check(len(diagnostic)==2)
        self.months = [*diagnostic,*pair,target]
        self.train,self.data,self.cache = {},{},{}
        for pos,month in enumerate(self.months):
            eligible,queries = t["booking"]["split"](groups,month)
            train = []
            for prior in sorted(groups):
                if prior+4<=month and prior not in excluded:
                    train.extend(t["build"](groups[prior],hotel,prior,True))
            check(train and {v[1] for v in train}=={x.line for x in eligible if x.features[0]==hotel}
                  -{x.line for k in excluded for x in groups[k]})
            if pos<4:
                check(all(z.settled<t["booking"]["start"](target).toordinal() for z in queries))
            self.train[pos] = train
            self.data[pos] = t["build"](queries,hotel,month,pos<4)
            check(all(sum(v[0]==w for v in self.data[pos])>=10 for w in range(4)))
