"""Chronological Qwen / heuristic crossover. All annual outcomes are evaluation only."""
from pathlib import Path
import json
import runpy
import sys
import tempfile
import numpy as np

here = Path(__file__).resolve()
d = runpy.run_path(str(here.with_name("duel_trial.py")))
bal = runpy.run_path(str(here.with_name("coupled_balanced.py")))
llm = bal["api"]
v = llm["verify"]
api,t,h,b,m,digest,encode,check = (d[k] for k in ("api","t","h","b","m","digest","encode","check"))
arms = ("heuristic","base","joint")
samples = (1,2,3,4)


def plan(runner):
    files = (here,here.with_name("coupled_balanced.py"),here.with_name("coupled_rotation.py"))
    return dict(duel=d["plan"](),qwen=llm["versions"](runner),base=llm["MODEL"],
                samples=samples,arms=arms,years=api["YEARS"],offset=0,rotations=6,
                source={p.name:llm["sha"](p) for p in files})


def task(first):
    ranks = [[sum(y[k]<row[k] for y in first) for k in (0,1)] for row in first]
    pairs = " ".join(f"{l}:{x},{y}" for l,(x,y) in zip("ABCDEF",ranks,strict=True))
    return dict(prompt=f"SEC. Higher ranks for hits and calibration are better. Rank pairs: {pairs}. Best letter:")


def support(out):
    order = sorted(range(6),key=lambda i:(-out["logits"][i],i))
    return [5-order.index(i) for i in range(6)]


def control(history,ctx=None):
    result = d["call"]("pareto",history,ctx,False)
    check(result==d["call"]("pareto",history,ctx,True))
    return result


class Lane:
    def __init__(self,train,q):
        self.q = q
        self.data = b["sample"](train,q,0)
        self.fit,self.replay = m["Fits"](self.data),h["Replay"](self.data)
        self.parent = t["baseline"]
        self.history = []

    def fetch(self,period,programs,queries=None):
        batch = self.data[period] if queries is None else queries
        a,z = [],[]
        rows = self.fit.fetch(period,batch,programs,queries is not None,a)
        check(rows==self.replay.fetch(period,batch,programs,queries is not None,z) and a==z)
        self.costs.extend(a)
        return rows

    def practice(self,period,edits):
        rows = self.fetch(period,[self.parent,*edits])
        grades = [t["grade"](self.data[period],row[-1]) for row in rows]
        return [[r["hits_micro"]-grades[0]["hits_micro"],grades[0]["error"]-r["error"]]
                for r in grades[1:]]

    def prepare(self,year):
        self.end = 2*year
        self.costs = []
        losses = [m["diagnosis"](self.data[i],self.fetch(i,[self.parent])[0])
                  for i in (self.end-4,self.end-3)]
        self.seeds = h["candidates"]("hybrid",self.parent,losses,False)
        check(self.seeds==h["candidates"]("hybrid",self.parent,losses,True))
        self.first = self.practice(self.end-2,self.seeds)
        self.keep = sorted(sorted(range(6),key=lambda i:self.first[i][::-1],reverse=True)[:3])
        self.losses = losses
        return task(self.first)

    def propose(self,old,joint):
        self.contexts,self.proposals = {},{}
        for arm,bias in zip(arms,(None,support(old),support(joint)),strict=True):
            ctx = dict(parent=self.parent,seeds=self.seeds)
            if bias is not None:
                ctx["support"] = bias
            self.contexts[arm] = ctx
            self.proposals[arm] = control(self.history,ctx)["proposal"]
        return dict(q=self.q,losses=self.losses,first=self.first,kept=self.keep,
                    contexts=self.contexts,proposals=self.proposals,history=digest(self.history))

    def finish(self,queries):
        # All challenger identities and the original shortlist are already locked.
        pool = []
        for p in self.proposals.values():
            if p["program"] not in pool:
                pool.append(p["program"])
        extra = self.practice(self.end-2,pool)
        late = self.practice(self.end-1,[self.seeds[i] for i in self.keep]+pool)
        second = [None]*6
        for i,row in zip(self.keep,late[:3],strict=True):
            second[i] = row
        decisions,frames = {},{}
        for arm in arms:
            j = pool.index(self.proposals[arm]["program"])
            frame = dict(context=self.contexts[arm],first=self.first,second=second,
                         challenge=[extra[j],late[3+j]])
            reply = control([*self.history,frame])
            dec = reply["decisions"][-1]
            check(dec["pair"]==self.proposals[arm]["pair"])
            decisions[arm] = dec
            frames[arm] = frame
            if arm=="joint":
                memory = reply["memory"]
        check(len({x["incumbent"] for x in decisions.values()})==1)
        # Teacher is the best eligible observed seed, never the challenge or annual result.
        label = decisions["joint"]["incumbent"]
        programs = [self.parent]
        for dec in decisions.values():
            if dec["child"] not in programs:
                programs.append(dec["child"])
        rows = self.fetch(self.end,programs,queries)
        pred = {"parent":rows[0][-1]}
        for name,dec in decisions.items():
            pred[name] = rows[programs.index(dec["child"])][-1]
        self.history.append(frames["joint"])
        self.parent = decisions["joint"]["child"]
        return dict(frames=frames,decisions=decisions,memory=memory,label=label,
                    costs=self.costs,lock=digest(pred)),pred


def execute(base,runner,folder,tmp):
    def save(name,data):
        with (folder/name).open("xb") as f:
            f.write(encode(data)+b"\n")
    cfg = plan(runner)
    check(llm["sha"](base)==cfg["base"])
    save("plan.json",cfg)
    train,testing = api["collect"](api["panel"].load(api["base"],api["YEARS"]))
    queries = b["mask"](testing)
    lanes = [Lane(train,q) for q in samples]
    rounds,pending = [],[]
    model = base
    initial = llm["norm_hash"](base)
    def read(model,frames):
        return llm["readout"](runner,model,frames,tmp)
    for gen,year in enumerate(api["YEARS"],1):
        prompts = bal["expand"]([lane.prepare(year) for lane in lanes])
        meta,raw = read(model,prompts)
        check(v.fingerprint(meta["norm"])==(rounds[-1]["norm"] if rounds else initial))
        original = raw if model==base else read(base,prompts)[1]
        if gen==1:
            rollback = (prompts[:1],raw[0]["logits"])
        proposals = [lane.propose(a,z) for lane,a,z in zip(lanes,bal["pool"](prompts,original),
                                                           bal["pool"](prompts,raw),strict=True)]
        def logits(out):
            return [r["logits"] for r in out]
        proposal = dict(year=year,prompts=prompts,base=logits(original),current=logits(raw),
                        proposals=proposals,parent_norm=v.fingerprint(meta["norm"]))
        save(f"g{gen}-proposals.json",proposal)
        evidence,preds = zip(*(lane.finish(queries[year]) for lane in lanes),strict=True)
        pending.append(preds)
        labels = [(i,e["label"]) for i,e in enumerate(evidence) if e["label"] is not None]
        check(bool(labels))
        examples,ids = bal["augment"](prompts,raw,labels)
        req = dict(kind="fit",norm=meta["norm"],rows=meta["rows"],traces=examples)
        fitted = llm["keejob"](req)
        v.verify_fit(req,fitted)
        norm = fitted["norm"]
        snapshot = folder/f"g{gen}.f32"
        with snapshot.open("xb") as f:
            f.write(np.asarray(norm,dtype="<f4").tobytes())
        new = tmp/f"g{gen}.gguf"
        llm["patch"](base,norm,new)
        fresh,after = read(new,prompts)
        delta = v.check_reload(meta,norm,fresh,raw,after)
        ce = [v.loss([batch[i]["logits"] for i in ids],[x["label"] for x in examples])
              for batch in (raw,after)]
        check(ce[1]<ce[0])
        record = dict(year=year,proposal=digest(proposal),evidence=evidence,ce=ce,
                      examples=len(ids),norm=llm["sha"](snapshot),reload=logits(after),
                      delta=delta,model=llm["sha"](new))
        save(f"g{gen}.json",record)
        rounds.append(record)
        print(year,"verified",len(ids),ce,flush=True)
        if model!=base:
            model.unlink()
        model = new
    lock = digest([cfg,rounds])
    save("freeze.json",lock)
    restored,rows = read(base,rollback[0])
    check(v.fingerprint(restored["norm"])==initial and llm["sha"](base)==cfg["base"])
    check(np.allclose(rows[0]["logits"],rollback[1],atol=1e-4,rtol=0))
    check(plan(runner)==cfg)
    results = []
    for rec,batch in zip(rounds,pending,strict=True):
        year = rec["year"]
        for q,e,pred in zip(samples,rec["evidence"],batch,strict=True):
            check(digest(pred)==e["lock"])
            grades = {k:t["grade"](testing[year],x) for k,x in pred.items()}
            result = {k:api["review"].contrast(grades[k],grades["joint"]) for k in ("parent","heuristic","base")}
            results.append(dict(year=year,q=q,n=len(testing[year]),**result))
    save("results.json",dict(frozen=lock,results=results,restored=True,decision="hold",
         independent=False,l5_verified=False,accepted_generations=0,production_authorized=False))


if __name__=="__main__":
    base,runner = map(lambda s:Path(s).resolve(),sys.argv[1:])
    folder = Path(tempfile.mkdtemp(prefix="unified.",dir=here.parents[1]/"target"))
    print(folder,flush=True)
    with tempfile.TemporaryDirectory(dir=folder) as tmp:
        execute(base,runner,folder,Path(tmp))
