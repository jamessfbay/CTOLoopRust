"""Three inherited generator edits with paired cross-property evaluation."""
import argparse
from pathlib import Path
import json
import runpy
import subprocess
import tempfile
from time import monotonic

here = Path(__file__).resolve()
m = runpy.run_path(str(here.with_name("prefix_transfer.py")))
t, p, check, digest, ref, read = (m[k] for k in ("t","p","check","digest","ref","read"))
worker = p["trainer"].with_name("kee-stage-editor")
zero = [0]*6
arms = ("frozen","parent","child","reset")


def call(**job):
    return json.loads(subprocess.check_output([worker],input=p["encode"](job),env={},timeout=10))


def diagnosis(lane):
    lane.costs = []
    lane.end = 4
    return [t["u"]["m"]["diagnosis"](lane.data[i],lane.fetch(i,[lane.parent])[0]) for i in (0,1)]


def source(lane):
    d = diagnosis(lane)
    by_op = [call(kind="Generate",rule=[op]*6,diagnosis=d) for op in range(5)]
    candidates = [prog for stage in zip(*by_op,strict=True) for prog in stage]
    check(len(set(map(digest,candidates)))==30)
    def measure(period):
        batch = [lane.parent,*candidates]
        grades = [v for i in range(0,len(batch),8) for v in m["fit"](lane,period,batch[i:i+8])]
        return m["gains"](grades[0],grades[1:])
    delta = list(map(list,zip(measure(2),measure(3),strict=True)))
    return dict(diagnosis=d,scores=[delta[i:i+5] for i in range(0,30,5)],costs=lane.costs.copy())


def contest(lane,rule):
    d = diagnosis(lane)
    seeds = call(kind="Generate",rule=rule,diagnosis=d)
    ctx = dict(parent=lane.parent,seeds=seeds,support=[5,4,3,2,1,0])
    contexts,edits = ref["shortlist"](ctx,ref["empty"]())
    check(len(edits)==8)
    # Score all six singles in both windows so the work is matched even when
    # the shortlisted indices differ. Hide the extra scores from selection.
    def measure(period):
        grades = [g for block in ([lane.parent,*seeds],edits) for g in m["fit"](lane,period,block)]
        return m["gains"](grades[0],grades[1:])
    early = measure(2)
    first = early[:6]
    keep = sorted(sorted(range(6),key=lambda i:first[i][::-1],reverse=True)[:3])
    late = measure(3)
    offer = dict(contexts=contexts,first=first,keep=keep,memory=ref["empty"]())
    replay = ref["resolve"](offer,early[6:],[late[i] for i in keep]+late[6:],lane.costs.copy())
    raw = replay["raw"]
    check(t["r"]["veto"](raw)==replay["veto"])
    t["check_crossover"](lane.parent, seeds, edits, raw)
    child = lane.parent if replay["veto"] else raw["decisions"]["joint"]["child"]
    lane.costs = []
    scores = lane.fetch(4,[child])[0][-1]
    return dict(rule=rule,diagnosis=d,seeds=seeds,review=replay,lock=digest(scores),
                evaluation=lane.costs.copy()),scores


def run(out):
    def save(name,obj):
        with (out/(name+".json")).open("xb") as f:
            f.write(p["encode"](obj)+b"\n")
    start = monotonic()
    files = [here,worker,p["kee"]/"src/bin/kee-stage-editor.rs",t["here"],here.with_name("prefix_transfer.py"),
             t["archive"],p["t"]["worker"],t["r"]["worker"],p["reviewer"].with_name("confirm_review.py")]
    def hashes():
        return {z.name:t["llm"]["sha"](z) for z in files}
    cfg = dict(protocol="stage-editor-1",files=hashes(),archive=t["booking"]["SOURCE"],targets=t["targets"],
               source="opposite property",arms=arms,ranking="index",cap=8,initial=zero)
    save("plan",cfg)
    groups = t["booking"]["load"]()
    records,pending = [],[]
    previous = [zero,zero]
    for gen,target in enumerate(t["targets"],1):
        for h in (0,1):
            data = source(t["Hotel"](groups,target,1-h))
            def revise(rule):
                return call(kind="Revise",rule=rule,scores=data["scores"])
            rules = dict(frozen=zero,parent=previous[h],child=revise(previous[h]),reset=revise(zero))
            tag = f"g{gen}-{h}"
            proposal = dict(target=target,hotel=h,source=data,rules=rules)
            save(tag+"-proposal",proposal)
            batch = {}
            preds = {}
            for a in arms:
                lane = t["Hotel"](groups,target,h)
                batch[a],preds[a] = contest(lane,rules[a])
            check(len({digest(e["review"]["raw"]["costs"]) for e in batch.values()})==1)
            record = dict(proposal=digest(proposal),months=lane.months,query=digest(lane.data[4]),batch=batch)
            save(tag,record)
            previous[h] = rules["child"]
            records.append(digest(record))
            pending.append((target,h,record,preds))
            print(tag,rules["parent"],"->",rules["child"],flush=True)
    check(hashes()==cfg["files"])
    freeze = digest([cfg,records])
    save("freeze",freeze)
    grades = []
    for target,h,record,pred in pending:
        labels = t["build"](groups[target],h,target,True)
        check(record["query"]==digest([v[:3] for v in labels]))
        check(all(digest(pred[a])==record["batch"][a]["lock"] for a in arms))
        grades.append({a:p["t"]["grade"](labels,pred[a]) for a in arms})
    save("results",dict(freeze=freeze,grades=grades,independent=False,accepted_generations=0,
                        production_authorized=False))
    print(freeze,monotonic()-start)


if __name__=="__main__":
    argparse.ArgumentParser(description=__doc__, allow_abbrev=False).parse_args()
    folder = Path(tempfile.mkdtemp(prefix="stage-editor.",dir=here.parents[1]/"target"))
    print(folder,flush=True)
    run(folder)
