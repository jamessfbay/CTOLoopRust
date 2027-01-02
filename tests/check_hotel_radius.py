"""Recompute the expanded trial in original candidate order without packing."""
from pathlib import Path
import runpy
import sys

z = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/hotel_radius.py"))
audit, t, check, read, digest, arms, ref, p = (z[k] for k in ("audit","t","check","read","digest","arms","ref","p"))


def verify(reference,folder):
    cfg = read(folder,"plan")
    freeze,original,_,_ = audit["receipt"](reference)
    check(cfg["reference"]==freeze and cfg["arms"]==list(arms) and cfg["cap"]==8)
    check(cfg["method"]=="one-rate-per-stage")
    for f in (z["here"],z["here"].with_name("prefix_transfer.py")):
        check(t["llm"]["sha"](f)==cfg["files"][f.name])
    logs = read(folder,"logits")
    prompts = read(folder,"prompts")
    records = [read(folder,f"record-{i}") for i in range(6)]
    seal = digest([cfg,prompts,logs,list(map(digest,records))])
    check(read(folder,"freeze")==seal)
    pooled = {a:t["bal"]["pool"](prompts,[dict(logits=v) for v in arr])
              for a,arr in zip(arms[1:],logs,strict=True)}
    groups = t["booking"]["load"]()
    tasks,pending = [],[]
    for i,r in enumerate(records):
        lane = audit["Review"](groups,t["targets"][i//2],i%2)
        tasks.append(z["prepare"](lane))
        check(lane.months==r["windows"]==original[i]["months"])
        pred = {}
        for arm in arms:
            item = r["decisions"][arm]
            rank = list(range(5,-1,-1)) if arm=="fixed" else t["u"]["support"](pooled[arm][i])
            ctx = dict(parent=lane.parent,seeds=lane.seeds,support=rank)
            contexts,programs = ref["shortlist"](ctx,ref["empty"]())
            offer = dict(context=ctx,contexts=contexts,programs=programs,memory=ref["empty"](),
                         first=lane.first,keep=lane.keep)
            check(offer==item["offer"])
            raw,veto,child,_ = audit["resolve"](lane,offer,False)
            actual = item["review"]["raw"]
            check(dict(raw,costs=actual["costs"])==actual and veto==item["review"]["veto"])
            # Practice work excludes the final evaluation call in the trace.
            costs = actual["costs"]
            check([x[0] for x in costs]==[0,1,2,2,3,3,4])
            check(sum(x[-1] for x in costs if x[0]<4)==item["work"])
            pred[arm] = lane.fetch(4,[child])[0][-1]
        check(digest(pred)==r["lock"] and digest(lane.data[4])==original[i]["query"])
        pending.append(pred)
    check(t["bal"]["expand"](tasks)==prompts)
    results = []
    for i,pred in enumerate(pending):
        labels = t["build"](groups[t["targets"][i//2]],i%2,t["targets"][i//2],True)
        results.append({a:p["t"]["grade"](labels,pred[a]) for a in arms})
    check(read(folder,"results")==dict(frozen=seal,grades=results,independent=False,accepted_generations=0))
    print("Verified",len(results)*len(arms),"comparisons",seal)


if __name__=="__main__":
    verify(*map(Path,sys.argv[1:]))
