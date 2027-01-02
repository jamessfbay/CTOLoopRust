"""Replay the full trial from recorded logits and the pinned booking archive."""
from pathlib import Path
import runpy
import sys

t = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/hotel_transfer.py"))
api, p, u, bal, ref, check, digest, read, arms, booking = (
    t[k] for k in ("api","p","u","bal","ref","check","digest","read","arms","booking"))


class Review(t["Hotel"]):
    def fetch(self, period, programs, queries=None):
        train = self.train[period]
        prefix = sum(len({digest(v[:j]) for v in programs}) for j in range(1,7))
        self.costs.append([period,len(train),len(programs),11*len(train)*prefix])
        missing = [v for v in programs if (period,digest(v)) not in self.cache]
        if missing:
            req = api["inputs"](train,self.data[period],[])
            batch = p["b"]["review"]["fit"](dict(train=req["train"],queries=req["queries"],programs=missing))
            for v,z in zip(missing,batch,strict=True):
                self.cache[period,digest(v)] = z["stages"]
        return [self.cache[period,digest(v)] for v in programs]


def resolve(lane,offer,split):
    programs = offer["programs"]
    kept = [lane.seeds[k] for k in lane.keep]
    lane.costs = lane.fixed_costs.copy()
    if split:
        early = lane.practice(2,programs[:4])
        late = lane.practice(3,kept+programs[:4])
        first = ref["resolve"](dict(offer,contexts=offer["contexts"][:4]),early,late,[])
        if not any(first["raw"]["eligible"]):
            early += lane.practice(2,programs[4:])
            late += lane.practice(3,programs[4:])
    else:
        early = lane.practice(2,programs[:7])+lane.practice(2,programs[7:])
        late = lane.practice(3,kept+programs[:4])+lane.practice(3,programs[4:])
    locked = dict(offer,contexts=offer["contexts"][:len(early)])
    replay = ref["resolve"](locked,early,late,lane.costs)
    raw = replay["raw"]
    child = lane.parent if replay["veto"] else raw["decisions"]["joint"]["child"]
    return raw,replay["veto"],child,sum(x[-1] for x in lane.costs)


def receipt(folder):
    cfg = read(folder,"plan")
    check(cfg["protocol"]=="hotel-transfer-1" and cfg["targets"]==list(t["targets"]))
    check(cfg["archive"]==booking["SOURCE"] and cfg["arms"]==list(arms))
    check(cfg["stop"]==4 and cfg["cap"]==8)
    files = [t["here"], t["archive"], Path(t["adaptive"]["__file__"]), t["r"]["here"],
             t["fork"]["here"], p["reviewer"].with_name("confirm_review.py")]
    check(all(cfg["files"][f.name]==t["llm"]["sha"](f) for f in files))
    prompts = read(folder,"prompts")
    logits = [read(folder,a) for a in arms[1:]]
    records = [read(folder,f"record-{i}") for i in range(6)]
    frozen = digest([cfg,prompts,logits,list(map(digest,records))])
    check(frozen==read(folder,"freeze"))
    check(all(digest(read(folder,f"offers-{i}"))==row["offers"] for i,row in enumerate(records)))
    return frozen,records,prompts,logits


def verify(source,confirm,folder):
    cfg = read(folder,"plan")
    check(cfg["source"]==read(confirm,"freeze") and cfg["norms"]==t["lineage"](source,confirm)[1])
    frozen,records,prompts,logits = receipt(folder)
    pooled = {a:bal["pool"](prompts,[dict(logits=v) for v in arr])
              for a,arr in zip(arms[1:],logits,strict=True)}
    groups = booking["load"]()
    tasks,pending = [],[]
    for i,row in enumerate(records):
        month,h = t["targets"][i//2],i%2
        lane = Review(groups,month,h)
        check(row["months"]==lane.months and row["hotel"]==h)
        for j,m in enumerate(lane.months):
            train,queries = booking["split"](groups,m)
            banned = {x.line for k in t["targets"] for x in groups[k]}
            check([x[1] for x in lane.train[j]]!=[])
            check({x[1] for x in lane.train[j]}=={x.line for x in train if x.features[0]==h}-banned)
            check({x[1] for x in lane.data[j]}=={x.line for x in queries if x.features[0]==h})
        tasks.append(lane.prompt())
        offers = read(folder,f"offers-{i}")
        predictions = {}
        for arm in arms:
            rank = list(reversed(range(6))) if arm=="fixed" else u["support"](pooled[arm][i])
            ctx = dict(parent=lane.parent,seeds=lane.seeds,support=rank)
            contexts,programs = ref["shortlist"](ctx,ref["empty"]())
            offer = dict(q=h+1,context=ctx,contexts=contexts,programs=programs,memory=ref["empty"](),
                         first=lane.first,keep=lane.keep)
            check(offer==offers[arm])
            raw,flag,child,work = resolve(lane,offer,False)
            fast,skip,chosen,used = resolve(lane,offer,True)
            outcome = {k:fast[k] for k in ("frames","decisions","memory","pick")}
            check(row["results"][arm]==dict(full=raw,adaptive=outcome,veto=[flag,skip],
                  tested=len(fast["early"]),programs=[child,chosen],work=[work,used]))
            predictions[arm] = [lane.fetch(4,[prog])[0][-1] for prog in (child,chosen)]
        pending.append((month,h,row,predictions))
        print("Checked",month,h,flush=True)
    check(bal["expand"](tasks)==prompts)
    grades = t["grade"](groups,pending)
    check(read(folder,"results")==dict(frozen=frozen,rows=grades,independent=False,
                                        accepted_generations=0,production_authorized=False))
    print("Verified",sum(g["n"] for g in grades),frozen)
    report(grades,records)


def report(grades,records):
    for i,a in enumerate(arms):
        rows = [r["results"][a] for r in records]
        cost = [sum(r["work"][k] for r in rows) for k in (0,1)]
        print(a,"early",sum(r["tested"]==4 for r in rows),"work",cost,
              "changed",sum(r["programs"][0]!=r["programs"][1] for r in rows))
        for old,j in ([(arms[i-1],0)] if i else [])+[(a,1)]:
            gains = [api["review"].contrast(v["grades"][old][0],v["grades"][a][j]) for v in grades]
            print(old,"to",a,j,[(k,g["hit_delta_micro"]/1e6,g["error_drop"]/1e10/grades[k]["n"])
                                 for k,g in enumerate(gains) if g["hit_delta_micro"] or g["error_drop"]])


if __name__=="__main__":
    verify(*map(Path,sys.argv[1:]))
