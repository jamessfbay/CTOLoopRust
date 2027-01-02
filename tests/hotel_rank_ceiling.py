"""Exhaust the six-seed rank space, without feeding annual labels to the selector."""
from itertools import combinations, permutations
from pathlib import Path
import runpy
import sys

m = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/prefix_transfer.py"))
t,audit,read,check,p,digest = (m[k] for k in ("t","audit","read","check","p","digest"))
ref = m["ref"]


def enumerate_rankings(lane):
    ctx = dict(parent=lane.parent,seeds=lane.seeds)
    memory = ref["empty"]()
    legal = {}
    for pair in combinations(range(6),2):
        order = list(pair)+[x for x in range(6) if x not in pair]
        forced = dict(ctx,support=[5-order.index(x) for x in range(6)])
        proposal = ref["duel"]["propose"](forced,memory,True)
        if proposal["pair"]==list(pair):
            legal[pair] = (forced,proposal["program"])
    programs = [v[1] for v in legal.values()]
    check(len(programs)==len(set(map(digest,programs)))>=8)
    kept = [lane.seeds[i] for i in lane.keep]
    def practice(period,edits):
        return [row for block in t["fork"]["budget"]["batches"](edits) for row in lane.practice(period,block)]
    early = practice(2,programs)
    late = practice(3,kept+programs)
    scores = dict(zip(legal,zip(early,late[3:],strict=True),strict=True))
    reachable = {}
    for support in permutations(range(6)):
        pairs = sorted(legal,key=lambda pair:-sum(support[k] for k in pair))[:8]
        offer = dict(contexts=[legal[k][0] for k in pairs],first=lane.first,keep=lane.keep,memory=memory)
        trial = ref["resolve"](offer,[scores[k][0] for k in pairs],late[:3]+[scores[k][1] for k in pairs],[])
        selected = lane.parent if trial["veto"] else trial["raw"]["decisions"]["joint"]["child"]
        reachable[digest(selected)] = selected
    return len(legal),reachable


def run(folder):
    frozen,records,_,_ = audit["receipt"](folder)
    groups = t["booking"]["load"]()
    pending = []
    for i,r in enumerate(records):
        month,h = t["targets"][i//2],i%2
        lane = t["Hotel"](groups,month,h)
        lane.prompt()
        n,children = enumerate_rankings(lane)
        check(all(digest(row["programs"][0]) in children for row in r["results"].values()))
        predictions = [z[-1] for batch in t["fork"]["budget"]["batches"](list(children.values()))
                       for z in lane.fetch(4,batch)]
        base = digest(r["results"]["base"]["programs"][0])
        pending.append((month,h,n,base,dict(zip(children,predictions,strict=True))))
    lock = digest(pending)
    for i,(month,h,n,base,pred) in enumerate(pending):
        labels = t["build"](groups[month],h,month,True)
        grades = {k:p["t"]["grade"](labels,v) for k,v in pred.items()}
        check(grades[base]==read(folder,"results")["rows"][i]["grades"]["base"][0])
        def depth(parent):
            return max((1+depth(k) for k,g in grades.items()
                        if t["api"]["review"].contrast(grades[parent],g)["both"]),default=0)
        print(i,n,len(grades),depth(base))
    print("Local diagnostic only",frozen,lock)


if __name__=="__main__":
    run(Path(sys.argv[1]))
