"""Compare three editor policies with the same proposal limit on historical development data."""
from hashlib import sha256
from pathlib import Path
import json
import runpy
import subprocess
import tempfile
from time import monotonic_ns

here = Path(__file__).resolve()
c = runpy.run_path(str(here.with_name("residual_carry.py")))
t,b,api,digest,encode,check = [c[k] for k in ("t","b","api","digest","encode","check")]
ref = t["reviewer"].with_name("rewrite_review.py")
oracle = runpy.run_path(str(ref))
worker = t["worker"].with_name("kee-rewrite")
modes = ("raw","spread","credit","cross")


def plan():
    files = [here,ref,worker,t["root"]/"LLM-KEE/src/bin/kee-rewrite.rs"]
    return dict(version="rewrite-dev-v1",prior=c["plan"](),modes=modes,
                files={p.name:sha256(p.read_bytes()).hexdigest() for p in files},
                proposals=6,practice=2,diagnosis=2,steps=6,fields=11,
                independent=False,annual_feedback=False)


def diagnosis(batch, stages):
    grades = [t["grade"](batch,s) for s in stages]
    return [[a["hits_micro"]-z["hits_micro"],z["error"]-a["error"]]
            for a,z in zip(grades[:-1],grades[1:],strict=True)]


def propose(mode, parent, losses, history):
    if mode=="raw":
        errors = [[e for _,e in fold] for fold in losses]
        result = t["submit"](dict(kind="Expand",parent=parent,failures=errors),[],[])
        check(result==b["review"]["expand"](parent,errors))
        return result
    req = dict(mode=mode,parent=parent,losses=losses,history=history)
    edits = json.loads(subprocess.check_output([worker],input=encode(req),env={},timeout=30))
    check(edits==oracle["propose"](**req))
    return edits


class Fits:
    """Reuse identical requests only within a single sample, charge each arm in full."""
    def __init__(self,data):
        self.data = data
        self.memo = {}

    def fetch(self, period, batch, programs, annual, costs):
        n = len(api["past"](self.data,period))
        key = (period,annual,digest(programs))
        costs.append([period,n,len(programs),c["work"](n,programs)])
        if key not in self.memo:
            self.memo[key] = c["fit"](self.data,period,batch,programs,[],[],[])
        return self.memo[key]


def trajectory(fits, queries, mode):
    train = fits.data
    state, history, cache, reports, predictions = t["baseline"], [], {}, [], []
    for year in api["YEARS"]:
        end = year*2
        costs, losses, = [], []
        for i in (end-4,end-3):
            if i in cache:
                program, stages = cache[i]
                check(program==state)
            else:
                check(year==api["YEARS"][0])
                stages, = fits.fetch(i,train[i],[state],False,costs)
            losses.append(diagnosis(train[i],stages))
        edits = propose(mode,state,losses,history)
        programs = [state,*edits]
        check(len(set(map(digest,programs)))==len(programs)==7)
        panels, curves = [], {}
        for i in (end-2,end-1):
            curves[i] = fits.fetch(i,train[i],programs,False,costs)
            panels.append([t["grade"](train[i],s[-1]) for s in curves[i]])
        gains = [[sum(v[j]["hits_micro"]-v[0]["hits_micro"] for v in panels),
                  sum(v[0]["error"]-v[j]["error"] for v in panels)] for j in range(7)]
        idx = c["controller"]("Advance",quarters=4,parent=[state],edits=edits,gains=gains)["selected"]
        child = programs[idx]
        history.append(dict(parent=state,edits=edits,gains=gains[1:]))
        cache = {i:(child,rows[idx]) for i,rows in curves.items()}
        annual = fits.fetch(end,queries[year],[state,child] if idx else [state],True,costs)
        pair = [annual[0][-1],annual[-1][-1]]
        reports.append(dict(year=year,parent=state,child=child,selected=idx,losses=losses,
                            edits=edits,gains=gains,costs=costs,lock=digest(pair)))
        predictions.append(pair)
        state = child
    return reports,predictions


def evaluate(runs, predictions, testing):
    scores = []
    for item, outputs in zip(runs,predictions,strict=True):
        result = {}
        for mode in modes:
            result[mode] = c["score"](item[mode],outputs[mode],testing)
            for year,r,p,z in zip(api["YEARS"],result[mode],outputs[mode],outputs["raw"],strict=True):
                grade = lambda v:t["grade"](testing[year],v[-1])
                r["against_raw"] = api["review"].contrast(grade(z),grade(p))
        scores.append(result)
    return scores


def main():
    folder = Path(tempfile.mkdtemp(prefix="rewrite.",dir=here.parents[1]/"target"))
    print(folder,flush=True)

    def save(name,value):
        with (folder/name).open("xb") as stream:
            stream.write(encode(value)+b"\n")

    cfg = plan()
    save("plan.json",cfg)
    train,testing = api["collect"](api["panel"].load(api["base"],api["YEARS"]))
    queries = b["mask"](testing)
    runs, predictions = [], []
    for q,offset in b["GRID"]:
        start = monotonic_ns()
        fits = Fits(b["sample"](train,q,offset))
        run = dict(q=q,offset=offset,inventory=digest(fits.data))
        outputs = {}
        for mode in modes:
            run[mode],outputs[mode] = trajectory(fits,queries,mode)
        save(f"q{q}-{offset}.json",run)
        runs.append(run)
        predictions.append(outputs)
        print(q,offset,len(fits.memo),"fits",round((monotonic_ns()-start)/1e9,2),"s",flush=True)
    check(cfg==plan())
    lock = digest([cfg,runs])
    save("freeze.json",lock)
    scores = evaluate(runs,predictions,testing)
    save("results.json",dict(frozen=lock,results=scores,decision="hold",accepted_generations=0,
                             production_authorized=False,l5_verified=False))
    for mode in modes:
        print(mode,[sum(x[mode][j]["contrast"]["both"] for x in scores[:-1]) for j in range(3)])


if __name__=="__main__":
    main()
