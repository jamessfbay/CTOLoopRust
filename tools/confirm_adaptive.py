"""Development replay only. Stop after four challenges if a crossover qualifies."""
from pathlib import Path
import runpy
import sys

r = runpy.run_path(str(Path(__file__).with_name("confirm_trial.py")))
p,u,api,check,digest,read,fork = (r[k] for k in ("p","u","api","check","digest","read","fork"))
ref = runpy.run_path(str(p["reviewer"].with_name("confirm_review.py")))


def evaluate(lane, offer):
    start = lane.parent
    check(start==offer["context"]["parent"] and lane.seeds==offer["context"]["seeds"])
    check(lane.first==offer["first"] and lane.keep==offer["keep"])
    edits = offer["programs"]
    check(1<=len(edits)<=8)
    kept = [lane.seeds[i] for i in lane.keep]
    early,late,replies = [],[],[]
    for offset in (0,4):
        chunk = edits[offset:offset+4]
        early.extend(lane.practice(lane.end-2,chunk))
        late.extend(lane.practice(lane.end-1,chunk if offset else kept+chunk))
        second = [None]*6
        for i,v in zip(lane.keep,late[:3],strict=True):
            second[i] = v
        for j in range(offset,len(early)):
            frame = dict(context=offer["contexts"][j],first=lane.first,second=second,
                         challenge=[early[j],late[j+3]])
            replies.append((frame,u["control"]([frame])))
        eligible = [reply["decisions"][0]["take"] for _,reply in replies]
        if any(eligible) or len(early)==len(edits):
            break
    totals = [list(map(sum,zip(a,b,strict=True))) for a,b in zip(early,late[3:],strict=True)]
    pick = fork["select"](totals,eligible,True)
    frame,reply = replies[pick or 0]
    outcome = dict(frames=dict(joint=frame),decisions=dict(joint=reply["decisions"][0]),
                   memory=fork["add_memory"](offer["memory"],reply["memory"]),pick=pick)
    truncated = dict(offer,contexts=offer["contexts"][:len(early)])
    independent = ref["resolve"](truncated,early,late,lane.costs)
    check(all(independent["raw"][k]==v for k,v in outcome.items()))
    veto = r["veto"](outcome)
    check(veto==independent["veto"])
    return outcome,veto,len(early),sum(z[-1] for z in lane.costs)


def run(folder):
    plan = read(folder,"plan")
    records = [read(folder,str(y)) for y in api["YEARS"]]
    check(digest([plan,list(map(digest,records))])==read(folder,"freeze"))
    train,_ = api["collect"](api["panel"].load(api["base"],api["YEARS"]))
    for arm in ("previous","current"):
        total,actual,early = 0,0,0
        for year,rec in zip(api["YEARS"],records,strict=True):
            proposal = read(folder,f"{year}-plan")
            check(digest(proposal)==rec["proposal"])
            fixed,used,stops = 0,0,0
            for q,(offer,row) in enumerate(zip(proposal["offers"][arm],rec["batch"],strict=True),1):
                lane = u["Lane"](train,q)
                lane.parent = offer["context"]["parent"]
                lane.prepare(year)
                outcome,veto,count,work = evaluate(lane,offer)
                # Compare only after the stopping decision. A mismatch invalidates
                # reuse of the original descendant checkpoints and predictions.
                expected = row["variants"][arm]
                check(veto==expected["veto"] and all(expected["raw"][k]==v for k,v in outcome.items()))
                fixed += sum(x[-1] for x in expected["raw"]["costs"])
                used += work
                stops += count<len(offer["programs"])
            total += fixed
            actual += used
            early += stops
            print(arm,year,stops,fixed,used,flush=True)
        print(arm,"stopped",early,"fixed",total,"adaptive",actual,"saved",1-actual/total,flush=True)


if __name__=="__main__":
    run(Path(sys.argv[1]))
