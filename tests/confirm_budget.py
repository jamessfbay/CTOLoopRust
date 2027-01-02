"""Post hoc matched cap curves. Keep the full-budget history fixed."""
from pathlib import Path
import runpy
import sys

audit = runpy.run_path(str(Path(__file__).with_name("check_confirm.py")))
ref,p,u,api,check,digest,read = (audit[k] for k in ("ref","p","u","api","check","digest","read"))
cost = audit["r"]["fork"]["budget"]["cost"]
caps = (1,2,4,8)
arms = ("previous","current")


def prefix(offer, variant, cap):
    raw = variant["raw"]
    frame = raw["frames"]["joint"]
    short = dict(offer, contexts=offer["contexts"][:cap], programs=offer["programs"][:cap])
    late = [frame["second"][i] for i in offer["keep"]] + raw["late"][:cap]
    out = ref["resolve"](short,raw["early"][:cap],late,[])
    start = offer["context"]["parent"]
    child = start if out["veto"] else out["raw"]["decisions"]["joint"]["child"]
    kept = [offer["context"]["seeds"][i] for i in offer["keep"]]
    costs = raw["costs"]
    fixed = sum(x[-1] for x in costs[:3])
    work = fixed + cost(costs[2][1],start,short["programs"]) + cost(costs[-1][1],start,kept+short["programs"])
    if cap==8:
        check(work==sum(x[-1] for x in costs) and dict(out["raw"],costs=costs)==raw)
    return child,work


def compare(source,folder):
    audit["verify"](source,folder)
    train,test = api["collect"](api["panel"].load(api["base"],api["YEARS"]))
    masked = p["b"]["mask"](test)
    pending = []
    totals = {n:[0,0] for n in caps}
    rank = membership = winners = 0
    for year in api["YEARS"]:
        offers = read(folder,f"{year}-plan")["offers"]
        for i,row in enumerate(read(folder,str(year))["batch"]):
            old,new = [offers[a][i] for a in arms]
            rank += old["context"]["support"]!=new["context"]["support"]
            membership += any(z not in old["programs"] for z in new["programs"])
            winners += row["programs"]["current_raw"]!=row["programs"]["previous_raw"]
            choices = {}
            for cap in caps:
                for j,a in enumerate(arms):
                    child,work = prefix(offers[a][i],row["variants"][a],cap)
                    if cap==8:
                        check(child==row["programs"][a])
                    choices[cap,a] = child
                    totals[cap][j] += work
            unique = {digest(child):child for child in choices.values()}
            engine = u["h"]["Replay"](p["b"]["sample"](train,i+1,0))
            stages = engine.fetch(year*2,masked[year],list(unique.values()),True,[])
            preds = {k:z[-1] for k,z in zip(unique,stages,strict=True)}
            pending.append((year,i+1,{k:preds[digest(v)] for k,v in choices.items()}))
    print("Changed ranks, sets, pre-veto winners",rank,membership,winners)
    for cap in caps:
        changes = []
        for year,q,rows in pending:
            x,y = [rows[cap,a] for a in arms]
            if x!=y:
                score = api["review"].contrast(*[p["t"]["grade"](test[year],z) for z in (x,y)])
                changes.append((year,q,score["hit_delta_micro"]/1e6,score["error_drop"]/1e10/len(x)))
        print(cap,totals[cap],changes)


if __name__=="__main__":
    compare(*map(Path,sys.argv[1:]))
