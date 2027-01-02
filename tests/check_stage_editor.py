"""Reconstruct the cross-property learner from booking rows and NOX fits."""
from pathlib import Path
import runpy
import sys

e = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/stage_editor.py"))
t, m, p, ref, read, check, digest = (e[k] for k in ("t","m","p","ref","read","check","digest"))
audit = m["audit"]
Review = audit["Review"]


def generate(rule,diagnosis):
    seeds = []
    for i,op in enumerate(rule):
        bad = min(*diagnosis[0][i],*diagnosis[1][i])<0
        choices = ([0,1,1],[0,1,3],[0,2,2],[0,0,2],[1 if bad or not i else 2,1,2])
        seed = [[0,1,2] for _ in range(6)]
        seed[i] = choices[op if bad or op==4 else op^1]
        seeds.append(seed)
    return seeds


def revise(previous,scores):
    choices = []
    for i,ops in enumerate(scores):
        old = ops[previous[i]]
        if min(*old[0],*old[1])>0:
            continue
        options = []
        for j,(early,late) in enumerate(ops):
            gains = [sum(pair)-sum(base) for pair,base in zip(zip(early,late),zip(*old))]
            if min(gains)>0 and all(x>=y for x,y in zip(late,old[1])):
                options.append((*gains,-i,-j))
        if options:
            choices.append(max(options))
    rule = previous.copy()
    for _,_,a,b in sorted(choices,reverse=True)[:2]:
        rule[-a] = -b
    return rule


def rebuild(lane):
    d = e["diagnosis"](lane)
    scores = [[] for _ in range(6)]
    for j in range(5):
        programs = generate([j]*6,d)
        for i,(a,b) in enumerate(zip(lane.practice(2,programs),lane.practice(3,programs),strict=True)):
            scores[i].append([a,b])
    return d,scores


def verify(folder):
    cfg = read(folder,"plan")
    check(cfg["source"]=="opposite property" and cfg["initial"]==[0]*6 and cfg["cap"]==8)
    check(cfg["protocol"]=="stage-editor-1" and cfg["targets"]==list(t["targets"]))
    check(cfg["arms"]==list(e["arms"]) and cfg["ranking"]=="index" and cfg["archive"]==t["booking"]["SOURCE"])
    for f in (e["here"],e["worker"],p["kee"]/"src/bin/kee-stage-editor.rs",t["here"],
              e["here"].with_name("prefix_transfer.py"),t["archive"],p["t"]["worker"],
              t["r"]["worker"],p["reviewer"].with_name("confirm_review.py")):
        check(cfg["files"][f.name]==t["llm"]["sha"](f))
    groups = t["booking"]["load"]()
    parents = [[0]*6,[0]*6]
    pending,locks = [],[]
    for gen,month in enumerate(t["targets"],1):
        for h in range(2):
            tag = f"g{gen}-{h}"
            plan = read(folder,tag+"-proposal")
            rec = read(folder,tag)
            check(plan["target"]==month and plan["hotel"]==h and rec["proposal"]==digest(plan))
            source = Review(groups,month,1-h)
            d,scores = rebuild(source)
            check(d==plan["source"]["diagnosis"] and scores==plan["source"]["scores"])
            check(e["source"](source)["costs"]==plan["source"]["costs"])
            rules = dict(frozen=e["zero"],parent=parents[h],child=revise(parents[h],scores),
                         reset=revise(e["zero"],scores))
            check(rules==plan["rules"])
            parents[h] = rules["child"]
            lane = Review(groups,month,h)
            check(lane.months==rec["months"] and digest(lane.data[4])==rec["query"])
            target_d = e["diagnosis"](lane)
            check(not set(lane.months[:-1]).intersection(t["targets"]))
            pred = {}
            for a,rule in rules.items():
                b = rec["batch"][a]
                lane.seeds = generate(rule,target_d)
                check(target_d==b["diagnosis"] and b["seeds"]==lane.seeds and b["rule"]==rule)
                ctx = dict(parent=lane.parent,seeds=lane.seeds,support=[5,4,3,2,1,0])
                contexts,programs = ref["shortlist"](ctx,ref["empty"]())
                lane.costs = []
                first = lane.practice(2,lane.seeds)
                keep = sorted(sorted(range(6),key=lambda i:first[i][::-1],reverse=True)[:3])
                lane.keep = keep
                lane.fixed_costs = []
                offer = dict(contexts=contexts,programs=programs,first=first,keep=keep,memory=ref["empty"]())
                raw,veto,child,_ = audit["resolve"](lane,offer,False)
                costs = b["review"]["raw"]["costs"]
                check(dict(raw,costs=costs)==b["review"]["raw"] and veto==b["review"]["veto"])
                e["diagnosis"](lane)
                for period in (2,3):
                    lane.fetch(period,[lane.parent,*lane.seeds])
                    lane.fetch(period,programs)
                check(costs==lane.costs)
                lane.costs = []
                pred[a] = lane.fetch(4,[child])[0][-1]
                check(digest(pred[a])==b["lock"] and lane.costs==b["evaluation"])
            locks.append(digest(rec))
            pending.append((month,h,pred))
            print("Verified",tag,flush=True)
    freeze = digest([cfg,locks])
    check(freeze==read(folder,"freeze"))
    grades = []
    for month,h,pred in pending:
        batch = t["build"](groups[month],h,month,True)
        grades.append({a:p["t"]["grade"](batch,v) for a,v in pred.items()})
    check(read(folder,"results")==dict(freeze=freeze,grades=grades,independent=False,
                                        accepted_generations=0,production_authorized=False))
    print("Verified",freeze)


if __name__=="__main__":
    verify(Path(sys.argv[1]))
