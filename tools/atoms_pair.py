"""Post-hoc paired search and delete-group sensitivity on development profiles."""
from contextlib import closing
from hashlib import sha256
from pathlib import Path
import json
import runpy
import sys
import tempfile
import duckdb
import numpy as np

here = Path(__file__).resolve()
a = runpy.run_path(str(here.with_name("atoms_trial.py")))
check,encode,pin = (a[k] for k in ("check","encode","pin"))
labels = ("conversion","visit")
groups = 128


def choose(parent,trial):
    # Maximize the smaller relative improvement, considering both outcomes
    # and both measures. Keep the parent if any measure fails to improve.
    def utility(k):
        differences = []
        for y in labels:
            base,v = trial[str(parent)][y],trial[str(k)][y]
            differences.extend([(v["hits_micro"]-base["hits_micro"])/max(1,base["hits_micro"]),
                                (base["error"]-v["error"])/max(1,base["error"])])
        return min(differences)
    return max([parent]+sorted(map(int,trial)),key=utility)


def evaluate(db,bucket,rules):
    check(bucket in (3,4,5))
    cols = a["columns"]
    rows = db.execute("SELECT "+",".join(cols)+", conversion::UTINYINT AS y, visit::UTINYINT AS v, "
                      "hash("+",".join(cols)+", 3971)%128 AS g FROM ads WHERE split="+str(bucket)).fetchnumpy()
    fields = [a["project"](rows[k],rule) for k,rule in zip(cols,rules,strict=True)]
    return dict(fields=fields,conversion=rows["y"],visit=rows["v"]),rows["g"].astype(np.int64)


def delete_groups(s,y,g,parts=groups):
    # Compute the expected top decile from scratch after removing each group.
    _,code = np.unique(s,return_inverse=True)
    code = code.ravel()
    width = int(code.max())+1
    cells = g*width+code
    counts = np.bincount(cells,minlength=parts*width).reshape(parts,width)
    positives = np.bincount(cells,weights=y,minlength=parts*width).reshape(parts,width)
    errors = np.bincount(g,weights=(s/a["scale"]-y)**2,minlength=parts)
    check(np.all(counts.sum(axis=1)>0))
    ans = []
    for i in range(parts):
        n = len(y)-int(counts[i].sum())
        total = counts.sum(axis=0)-counts[i]
        pos = positives.sum(axis=0)-positives[i]
        mass = np.cumsum(total[::-1])
        j = int(np.searchsorted(mass,n//10))
        remaining = n//10-(mass[j-1] if j else 0)
        hits = pos[::-1][:j].sum()+pos[::-1][j]*remaining/total[::-1][j]
        ans.append([hits*len(y)/n,(errors.sum()-errors[i])/n])
    return np.array(ans)


def contrast(parent,child,old,new):
    diff = new-old
    se = np.sqrt((groups-1)/groups*((diff-diff.mean(axis=0))**2).sum(axis=0))
    point = np.array([(child["hits_micro"]-parent["hits_micro"])/1e6,
                      (parent["error"]-child["error"])/parent["n"]/1e12])
    return dict(delta=point.tolist(),lower=(point-1.96*se).tolist(),upper=(point+1.96*se).tolist(),
                positive_deletions=int(((diff[:,0]>0)&(diff[:,1]<0)).sum()))


def run(db,prior,log,timing):
    log("plan",[pin(prior),sha256(here.read_bytes()).hexdigest(),groups])
    a["data"]["attach"](db)
    fit,rules = a["partition"](db,"0")
    path,records = [0],[]
    for i in range(3):
        block,_ = a["partition"](db,"search"+str(i),rules)
        check(len(block["visit"])==prior["sizes"][i+1])
        parent = path[-1]
        options = [parent]+[parent^(1<<j) for j in range(12)]
        log("proposals",[i,parent,options])
        trial = {}
        for policy in options:
            trial[str(policy)] = {}
            for label in labels:
                model = a["train"](fit,label,policy,log,timing)
                s = a["predict"](block,policy,model)
                log("locked",sha256(s.tobytes()).hexdigest())
                result = dict(**a["grade"](s,block[label]),scans=model["scans"])
                if label=="conversion" and str(policy) in prior["records"][i]:
                    check(result==prior["records"][i][str(policy)])
                trial[str(policy)][label] = result
        path.append(choose(parent,trial))
        log("selected",[i,path[-1],pin(trial)])
        records.append(trial)
        print("selected",path,flush=True)
        del block
    chains = dict(single=prior["path"],dual=path)
    ids = sorted(set(prior["path"]+path))
    log("freeze",pin([chains,records]))
    models = {(label,k):a["train"](fit,label,k,log,timing) for label in labels for k in ids}
    panels = []
    for i in range(3):
        block,g = evaluate(db,i+3,rules)
        check(len(g)==prior["sizes"][i+4])
        panel = {}
        for label in labels:
            predictions = {k:a["predict"](block,k,models[label,k]) for k in ids}
            log("blind",[i,label,[sha256(s.tobytes()).hexdigest() for s in predictions.values()]])
            scores,removals = {},{}
            for k,s in predictions.items():
                m = dict(**a["grade"](s,block[label]),scans=models[label,k]["scans"])
                if k in prior["policies"]:
                    check(m==prior["panels"][label][i][str(k)])
                scores[str(k)] = m
                if any(k in chain[i:i+2] for chain in chains.values()):
                    removals[k] = delete_groups(s,block[label],g)
            del predictions
            deltas = {}
            for key,chain in chains.items():
                u,v = chain[i:i+2]
                deltas[key] = contrast(scores[str(u)],scores[str(v)],removals[u],removals[v])
            panel[label] = dict(scores=scores,contrasts=deltas)
        log("graded",pin(panel))
        panels.append(panel)
        print("paired",i+1,flush=True)
        del block
    return dict(parent=pin(prior),chains=chains,records=records,panels=panels,decision="hold",
                l5_verified=False,accepted_generations=0,production_authorized=False)


if __name__=="__main__":
    source,folder = map(Path,sys.argv[1:])
    prior = json.loads((source/"report.json").read_bytes())
    folder = folder.resolve()
    tempfile.tempdir = str(folder)
    timing = []
    with (folder/"events.jsonl").open("xb") as stream:
        def log(k,v):
            stream.write(encode([k,v])+b"\n")
            stream.flush()
        with tempfile.TemporaryDirectory(dir=folder) as d:
            with closing(duckdb.connect(config={"temp_directory":d,"memory_limit":"2GB","threads":4})) as db:
                result = run(db,prior,log,timing)
        log("report",pin(result))
        for file,item in (("report",result),("timing",timing)):
            with (folder/(file+".json")).open("xb") as dst:
                dst.write(encode(item)+b"\n")
