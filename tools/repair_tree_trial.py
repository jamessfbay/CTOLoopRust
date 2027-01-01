"""Forward development only. The reserved years contribute no labels to this study."""
import csv
from datetime import date
import gzip
from hashlib import sha256
import io
import json
from pathlib import Path
import runpy
import subprocess
import sys

here = Path(__file__).resolve()
check = runpy.run_path(str(here.parents[1]/"tests/check_synthesis.py"))
api = check["api"]
trial = api["trial"]
source = trial.source
context = api["context"]
pin, encode = trial.pin, trial.encode
require = check["require"]
worker = api["binary"].with_name("kee-repair-tree")
review = trial.load("NOX/tools/operations/repair_tree_review.py")
cuts = (250000,500000,750000)


def load_rows():
    rows = list(context["features"].enrich(trial.base,source,list(source.load(trial.base))))
    source.inventory(rows)
    require(all((r.target is None)==(r.day.year>2015) for r in rows),"label boundary")
    needed = {k for r in rows for k in (r.case,*r.choices)}
    info = {}
    with gzip.open(io.BytesIO(trial.base.verified(trial.base.FILE)), "rt",encoding="utf-8-sig",newline="") as f:
        for row in csv.DictReader(f,strict=True):
            if row["filing_date"]>="2019-01-01":
                break
            key = source.fingerprint(row["accession_number"])
            if key in needed:
                require(key not in info,"duplicate filing")
                info[key] = date.fromisoformat(row["filing_date"]),row["first_sale_yet_to_occur"]=="true"
    require(info.keys()==needed,"missing filing")
    return rows,info


def features(r,info):
    parent = trial.sale(r.masks)
    ref = r.masks[parent]
    day,pending = info[r.choices[parent]]
    query,not_sold = info[r.case]
    require(query==r.day and day<query,"date drift")
    pairs = []
    for i,(key,x) in enumerate(zip(r.choices,r.masks,strict=True)):
        when,early = info[key]
        require(when<query,"future filing")
        if i==parent:
            continue
        gap = abs((when-day).days)
        flags = (i==0,i<parent,len(r.choices)==2,when==day,gap<=7,350<=gap<=370,
                 bool(x&ref&1),not_sold and early,not_sold and pending,when<day)
        pairs.append((x&~ref) | ((ref&~x)<<27) | sum(int(f)<<(54+j) for j,f in enumerate(flags)))
    return pairs


def labels(row,xs,weighted):
    label = trial.label(row)
    parent = trial.sale(row.masks)
    # For a correct incumbent, distribute its one unit across every rival.
    if label==parent:
        return [(x,0,1024//len(xs) if weighted else 1024) for x in xs]
    if label<0:
        return []
    return [(xs[label-int(label>parent)],1,1024)]


def choose(batch,scores,cut):
    out = []
    offset = 0
    for row in batch:
        k = len(row.choices)-1
        span = scores[offset:offset+k]
        require(len(span)==k,"short reply")
        best = max(span)
        old = trial.sale(row.masks)
        j = span.index(best)
        out.append(j+int(j>=old) if best>cut and span.count(best)==1 else old)
        offset += k
    require(offset==len(scores),"long reply")
    return out


def prior(rows,base,seed,evidence):
    # Reconstruct the immediate development predecessor from its pinned trajectory.
    arm = next(r for r in base["filings"] if r["year"]==2015 and r["seed"]==seed)["arms"]["child"]
    request = dict(train=list(api["labelled"](r for r in rows if r.day.year<=2013
                                and context["runner"].sample(seed,r.case))),
                   tune=list(api["labelled"](r for r in rows if r.day.year==2014)),
                   queries=[x for r in rows if r.day.year>=2015 for x in api["options"](r)],
                   credit=arm["prior"])
    reply = api["review"].reference(request)
    require(evidence[pin(request)]==pin(reply),"parent drift")
    return api["choose"]([r for r in rows if r.day.year>=2015],reply["scores"])


def objective(batch,predicted):
    wins = losses = 0
    for row,chosen in zip(batch,predicted,strict=True):
        require(row.day.year==2014,"only tune on 2014")
        old = trial.sale(row.masks)
        y = trial.label(row)
        wins += chosen==y and old!=y
        losses += chosen!=y and old==y
    return wins,losses


def region(tree,depth,x):
    path = 1
    for _ in range(depth):
        if tree["split"] is None:
            break
        bit,left,right = tree["split"]
        direction = (x>>bit)&1
        tree = right if direction else left
        path = path*2+direction
    return path


def witnessed(tree,arrays,depth,tune,decisions,evaluation,proposals,parent):
    """Require earlier correct switches with no observed harm in that region."""
    def key(row,choice):
        sale = trial.sale(row.masks)
        return region(tree,depth,arrays[row.case][choice-int(choice>sale)])
    positive,negative = set(),set()
    for row,j in zip(tune,decisions,strict=True):
        require(row.day.year==2014,"veto scope")
        old = trial.sale(row.masks)
        if j==old:
            continue
        actual = trial.label(row)
        if actual==j:
            positive.add(key(row,j))
        elif actual==old:
            negative.add(key(row,j))
    allowed = positive-negative
    output = []
    for r,j,previous in zip(evaluation,proposals,parent,strict=True):
        sale = trial.sale(r.masks)
        require(r.day.year>=2015,"overlapping calibration")
        output.append(j if previous==sale and j!=sale and key(r,j) in allowed else previous)
    return output


def summary(evaluation,prediction,parent):
    panels = api["filing_report"](evaluation,prediction,parent)
    reserved = [p for p in panels.values() if not p["scored"]]
    require(len(reserved)==6 and sum(p["cases"] for p in reserved)==8075,"masked cases")
    return dict(predictions=pin(prediction),development=[p["comparisons"] for p in panels.values() if p["scored"]],
                eligible=[p["decision"]=="eligible_to_score" for p in reserved],
                upper_bounds=[[p["comparisons"][k]["max_wins"]
                               for k in ("parent","sale_date","latest")] for p in reserved])


def fit(rows,arrays,seed,weighted,parent,log):
    train = [entry for r in rows if r.day.year<=2013 and context["runner"].sample(seed,r.case)
             for entry in labels(r,arrays[r.case],weighted)]
    tune = [r for r in rows if r.day.year==2014]
    evaluation = [r for r in rows if r.day.year>=2015]
    start = sum(len(r.choices)-1 for r in tune)
    query = [x for r in tune+evaluation for x in arrays[r.case]]
    request = dict(train=train,queries=query)
    log("request",[seed,weighted,pin(request)])
    reply = json.loads(subprocess.check_output([worker],input=encode(request),env={},timeout=60))
    log("prediction",pin(reply))
    review.verify(request,reply)
    log("verified",pin(reply))
    programs = []
    for depth,scores in zip((3,5,7,9),reply["predictions"],strict=True):
        for cut in cuts:
            decisions = choose(tune,scores[:start],cut)
            wins,losses = objective(tune,decisions)
            picks = choose(evaluation,scores[start:],cut)
            guarded = witnessed(reply["tree"],arrays,depth,tune,decisions,evaluation,picks,parent)
            programs.append(dict(depth=depth,cut=cut,tune_wins=wins,tune_losses=losses,
                                 choices=picks,guarded=guarded))
    # Strict selection on tuning, retaining first-sale on a tie with no improvement.
    shortlist = [i for i,p in enumerate(programs) if p["tune_losses"]==0 and p["tune_wins"]>0]
    selected = max(shortlist,key=lambda i:programs[i]["tune_wins"],default=None)
    log("selected",[selected,pin(programs)])
    return dict(weighted=weighted,selected=selected,checks=reply["work"],programs=programs)


def experiment(base_dir,log):
    import contextlib
    with contextlib.redirect_stdout(sys.stderr):
        check["check"](base_dir)
    base = json.loads((base_dir/"report.json").read_bytes())
    entries = [json.loads(line) for line in (base_dir/"events.jsonl").read_bytes().splitlines()]
    evidence = {x:entries[i+1][1] for i,(kind,x) in enumerate(entries) if kind=="request"}
    plan = dict(archive=trial.base.SHA,years=[2011,2012,2013],tune=2014,development=2015,
                seeds=trial.PLAN["seeds"],cuts=cuts,versions=dict(trial.VERSIONS))
    for path in (here,here.with_name("synthesis_trial.py"),here.with_name("contrast_trial.py"),
                 trial.ROOT/"LLM-KEE/src/bin/kee-repair-tree.rs"):
        plan["versions"][str(path.relative_to(trial.ROOT))] = sha256(path.read_bytes()).hexdigest()
    log("plan",pin(plan))
    log("binary",sha256(worker.read_bytes()).hexdigest())
    rows,info = load_rows()
    evaluation = [r for r in rows if r.day.year>=2015]
    order = pin([[r.issuer,r.case,r.day.isoformat(),r.choices] for r in evaluation])
    require(order==entries[1][1],"case order")
    arrays = {r.case:features(r,info) for r in rows}
    log("cases",[order,pin(arrays)])
    result = []
    for seed in plan["seeds"]:
        parent = prior(rows,base,seed,evidence)
        log("parent",pin(parent))
        arms = [fit(rows,arrays,seed,weighted,parent,log) for weighted in (False,True)]
        for arm in arms:
            for program in arm["programs"]:
                proposed = program.pop("choices")
                keep = [j if old==trial.sale(r.masks) else old
                        for r,j,old in zip(evaluation,proposed,parent,strict=True)]
                program.update(summary(evaluation,proposed,parent))
                program["retain"] = summary(evaluation,keep,parent)
                program["veto"] = summary(evaluation,program.pop("guarded"),parent)
        result.append(dict(seed=seed,arms=arms))
        print("checked",seed,file=sys.stderr,flush=True)
    return dict(plan=plan,results=result,decision="hold",blind_outcomes_scored=0,
                production_authorized=False,l5_verified=False,accepted_generations=0)


if __name__=="__main__":
    with Path(sys.argv[2]).open("xb") as stream:
        def log(name,data):
            stream.write(encode([name,data])+b"\n")
            stream.flush()
        result = experiment(Path(sys.argv[1]),log)
        log("report",pin(result))
        print(encode(result).decode())
