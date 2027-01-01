"""Criteo development only. Cross-profile, not chronological or independently blind."""
from contextlib import closing
from hashlib import sha256
import json
from pathlib import Path
import resource
import runpy
import subprocess
import sys
import tempfile
import time
import duckdb
import numpy as np

here = Path(__file__).resolve()
root = here.parents[2]
worker = here.parents[1]/"engines/kee-search/target/release/kee-atoms"
adapter = root/"PERFIT-Bench/criteo_data.py"
reviewer = root/"NOX/tools/operations/atoms_review.py"
data = runpy.run_path(str(adapter))
audit = runpy.run_path(str(reviewer))
columns = tuple(f"f{i}" for i in range(12))
scale = 1000000


def check(ok):
    if not ok:
        raise ValueError("atom replay mismatch")


def encode(x):
    return json.dumps(x,sort_keys=True,separators=(",",":"),allow_nan=False).encode()


def pin(x):
    return sha256(encode(x)).hexdigest()


def cuts(x,parts):
    check(len(x)>0)
    z = np.sort(x)
    return z[(np.arange(1,parts)*len(z)-1)//parts]


def learn_field(x):
    vals,freq = np.unique(x,return_counts=True)
    mode = vals[freq.argmax()]
    rest = x[x!=mode]
    return cuts(x,8),mode,cuts(rest,7) if len(rest) else None


def project(x,rule):
    ordinary,mode,other = rule
    raw = np.searchsorted(ordinary,x).astype(np.uint8)
    if other is None:
        return raw,raw
    split = np.where(x==mode,7,np.searchsorted(other,x)).astype(np.uint8)
    return raw,split


def partition(db,part,rules=None):
    # Compact arrays only in memory. Records never contain assignment or exposure.
    if part.startswith("search"):
        fold = int(part[-1])
        check(fold in range(3))
        predicate = "split IN (1,2) AND hash("+",".join(reversed(columns))+", 719) % 3 = "+str(fold)
    else:
        bucket = int(part)
        check(bucket in (0,3,4,5))
        predicate = f"split={bucket}"
    rows = db.execute("SELECT "+",".join(columns)+", conversion::UTINYINT AS y, visit::UTINYINT AS v FROM ads WHERE "+predicate).fetchnumpy()
    if rules is None:
        check(part=="0")
        rules = [learn_field(rows[k]) for k in columns]
    fields = [project(rows[k],r) for k,r in zip(columns,rules,strict=True)]
    return dict(fields=fields,conversion=rows["y"],visit=rows["v"]),rules


def pack(block,policy):
    x = np.zeros(len(block["fields"][0][0]),dtype=np.uint64)
    for i,pair in enumerate(block["fields"]):
        x |= pair[(policy>>i)&1].astype(np.uint64) << (3*i)
    return x


def compress(x,y):
    keys,idx,mass = np.unique(x,return_inverse=True,return_counts=True)
    pos = np.bincount(idx.ravel(),weights=y,minlength=len(keys))
    raw = np.empty(len(keys),dtype=[("key","<u8"),("mass","<u4"),("pos","<u4")])
    raw["key"],raw["mass"],raw["pos"] = keys,mass,pos
    return raw.tobytes()


def cpu():
    r = resource.getrusage(resource.RUSAGE_CHILDREN)
    return r.ru_utime+r.ru_stime


def train(block,label,policy,log,timing):
    t = time.process_time()
    req = compress(pack(block,policy),block[label])
    log("fit",[label,policy,sha256(req).hexdigest()])
    start = cpu()
    m = json.loads(subprocess.check_output([worker],input=req,env={},timeout=90))
    timing.append(dict(policy=policy,label=label,worker_cpu=cpu()-start,
                       host_fit_cpu=time.process_time()-t))
    audit["verify"](req,m)
    log("trained",[pin(m),m["scans"]])
    return m


def predict(block,policy,model):
    fields = [pair[(policy>>i)&1] for i,pair in enumerate(block["fields"])]
    scores = np.full(len(fields[0]),model["mean"],dtype=np.int64)
    for i,j,delta in model["steps"]:
        scores += np.asarray(delta,dtype=np.int64)[8*fields[i]+fields[j]]
        np.clip(scores,0,scale,out=scores)
    return scores


def grade(scores,y):
    slots = len(y)//10
    check(10<=len(y)<=2000000 and len(scores)==len(y))
    cutoff = np.partition(scores,len(y)-slots)[len(y)-slots]
    top,tied = scores>cutoff,scores==cutoff
    h = int(y[top].sum())*scale+(slots-int(top.sum()))*int(y[tied].sum())*scale//int(tied.sum())
    err = int(((y.astype(np.int64)*scale-scores)**2).sum())
    result = dict(n=len(y),positive=int(y.sum()),hits_micro=h,error=err)
    audit["verify_grade"](scores,y,result)
    return result


def better(a,b):
    check(a["n"]==b["n"])
    return b["hits_micro"]>a["hits_micro"] and b["error"]<a["error"]


def select(parent,records):
    passed = [k for k,v in records.items() if better(records[parent],v)]
    return min(passed,key=lambda k:(records[k]["error"],-records[k]["hits_micro"],k),default=parent)


def run(db,log,timing):
    files = (here,adapter,reviewer,worker.parents[2]/"src/bin/kee-atoms.rs",
             worker.parents[2]/"Cargo.lock",worker.parents[2]/"Cargo.toml")
    plan = dict(versions={str(q.relative_to(root)):sha256(q.read_bytes()).hexdigest() for q in files},
                archive=data["SHA256"],fit=0,search=[1,2],folds=3,evaluation=[3,4,5],
                primary="conversion",transfer="visit",steps=24,proposals=12,slots=10)
    log("plan",pin(plan))
    log("worker",sha256(worker.read_bytes()).hexdigest())
    data["attach"](db)
    train_block,rules = partition(db,"0")
    sizes = [len(train_block["conversion"])]
    path,records = [0],[]
    for i in range(3):
        fold,_ = partition(db,"search"+str(i),rules)
        sizes.append(len(fold["conversion"]))
        parent = path[-1]
        options = [parent]+[parent^(1<<j) for j in range(12)]
        log("proposals",[i,parent,options])
        results = {}
        for policy in options:
            model = train(train_block,"conversion",policy,log,timing)
            pred = predict(fold,policy,model)
            log("locked",sha256(pred.tobytes()).hexdigest())
            results[policy] = dict(**grade(pred,fold["conversion"]),scans=model["scans"])
        path.append(select(parent,results))
        records.append({str(k):v for k,v in results.items()})
        log("selected",[i,path[-1],pin(records[-1])])
        print("Round",i+1,"parent",parent,"child",path[-1],flush=True)
        del fold
    # Static all-fields correction and best single edit on each fold are controls.
    resets = []
    for i in range(3):
        fold,_ = partition(db,"search"+str(i),rules)
        options = [0]+[1<<j for j in range(12)]
        log("reset",[i,options])
        results = {}
        for policy in options:
            model = train(train_block,"conversion",policy,log,timing)
            pred = predict(fold,policy,model)
            log("locked",sha256(pred.tobytes()).hexdigest())
            results[policy] = dict(**grade(pred,fold["conversion"]),scans=model["scans"])
        resets.append(dict(winner=select(0,results),scores={str(k):v for k,v in results.items()}))
        del fold
    policies = sorted(set(path+[v["winner"] for v in resets]+[4095]))
    log("freeze",pin([records,path,resets,policies]))
    print("Frozen",path,"reset",[r["winner"] for r in resets],flush=True)
    panel = {}
    for label in ("conversion","visit"):
        models = {k:train(train_block,label,k,log,timing) for k in policies}
        panels = []
        for i in (3,4,5):
            test,_ = partition(db,str(i),rules)
            if label=="conversion":
                sizes.append(len(test[label]))
            forecasts = {k:predict(test,k,m) for k,m in models.items()}
            log("panel_locked",[label,i,[sha256(v.tobytes()).hexdigest() for v in forecasts.values()]])
            scores = {str(k):dict(**grade(v,test[label]),scans=models[k]["scans"]) for k,v in forecasts.items()}
            panels.append(scores)
            log("graded",pin(scores))
            del forecasts,test
        panel[label]=panels
    check(sum(sizes)==8387900)
    return dict(plan=plan,sizes=sizes,path=path,records=records,resets=resets,policies=policies,
                panels=panel,decision="hold",accepted_generations=0,l5_verified=False,
                production_authorized=False)


if __name__=="__main__":
    folder = Path(sys.argv[1]).resolve()
    tempfile.tempdir = str(folder)
    timing = []
    with (folder/"events.jsonl").open("xb") as out:
        def log(k,v):
            out.write(encode([k,v])+b"\n")
            out.flush()
        with tempfile.TemporaryDirectory(dir=folder) as d:
            with closing(duckdb.connect(config={"temp_directory":d,"memory_limit":"2GB","threads":4})) as db:
                db.execute("SET preserve_insertion_order=true")
                r = run(db,log,timing)
        log("report",pin(r))
        for file,item in (("report",r),("timing",timing)):
            with (folder/(file+".json")).open("xb") as dst:
                dst.write(encode(item)+b"\n")
