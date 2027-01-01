"""Offline development. Never use held answers, send only operator credit across tasks."""
from collections import defaultdict
from hashlib import sha256
import json
from pathlib import Path
import runpy
import subprocess
import sys
from time import perf_counter_ns

here = Path(__file__).resolve()
context = runpy.run_path(str(here.with_name("contrast_trial.py")))
trial = context["trial"]
booking = trial.load("PERFIT-Bench/booking_months.py")
review = trial.load("NOX/tools/operations/synthesis_review.py")
binary = trial.WORKER.with_name("kee-synthesize")
cold = [0]*12
pin, encode = trial.pin, trial.encode


def run_worker(train, tune, queries, credit, log):
    request = dict(train=train,tune=tune,queries=queries,credit=credit)
    raw = encode(request)
    log("request",pin(request))
    start = perf_counter_ns()
    result = json.loads(subprocess.check_output([binary],input=raw,env={},timeout=90))
    elapsed = perf_counter_ns()-start
    log("prediction", pin(result))
    review.verify(request,result)
    log("verified", pin(result))
    path = []
    schedule = []
    node = result["selected"]
    while node:
        entry = result["trials"][node-1]
        path.append(entry["op"])
        schedule.append([entry["op"]//4,len(entry["table"]["bits"])])
        node = entry["from"]
    return dict(schedule=schedule[::-1],program=path[::-1], prior=credit, credit=result["credit"],
                depths=[len(t["table"]["bits"]) for t in result["trials"]],
                proposals=[t["op"] for t in result["trials"]],
                losses=[t["loss"] for t in result["trials"]],
                feature_checks=sum(t["work"] for t in result["trials"]),
                elapsed_ns=elapsed, scores=result["scores"])


def options(row):
    sale = trial.sale(row.masks)
    base = row.masks[sale]
    fields = (0,1,2,4,5,7,12,13,14,15,16,17,25,26)
    def compare(i,x):
        gains = x & ~base
        losses = base & ~x
        mask = sum(((bits>>bit)&1) << (j+shift)
                   for bits,shift in ((gains,0),(losses,14)) for j,bit in enumerate(fields))
        return (mask | ((i==0)<<28) | ((i<sale)<<29) | ((len(row.masks)==2)<<30)
                | ((gains.bit_count()>losses.bit_count())<<31))
    return [compare(i,x) for i,x in enumerate(row.masks) if i!=sale]


def labelled(rows):
    for row in rows:
        y = trial.label(row)
        sale = trial.sale(row.masks)
        if y < 0:
            continue
        for j,x in enumerate(options(row)):
            i = j+int(j>=sale)
            if y in (i,sale):
                yield x,int(i==y)


def choose(batch,scores):
    cursor = 0
    predictions = []
    for r in batch:
        k = len(r.masks)-1
        default = trial.sale(r.masks)
        part = scores[cursor:cursor+k]
        best = max(part)
        j = part.index(best)
        predictions.append(j+int(j>=default) if best>500 and part.count(best)==1 else default)
        cursor += k
    if cursor != len(scores):
        raise ValueError("truncated scores")
    return predictions


def filing_report(batch,predictions,previous):
    groups = defaultdict(list)
    for i,r in enumerate(batch):
        groups[trial.source.group(r.day)[:7]].append(i)
    result = {}
    for name,indices in sorted(groups.items()):
        part = [batch[i] for i in indices]
        exposed = all(r.day.year<=2015 for r in part)
        if any((r.target is not None)!=exposed for r in part):
            raise ValueError("exposed outcome")
        sale = [trial.sale(r.masks) for r in part]
        controls = dict(latest=[0]*len(part),sale_date=sale,
                        parent=[previous[i] for i in indices] if previous is not None else sale)
        answer = [trial.label(r) for r in part] if exposed else None
        chosen = [predictions[i] for i in indices]
        result[name] = trial.bounds.compare(trial.gate,[trial.source.group(r.day) for r in part],
            [len(r.masks) for r in part],controls,chosen,answer)
        result[name].update(cases=len(indices),changes=sum(x!=y for x,y in zip(sale,chosen,strict=True)))
    return result


def filings(log):
    rows = list(context["features"].enrich(trial.base,trial.source,
                                           list(trial.source.load(trial.base))))
    trial.source.inventory(rows)
    if any((r.target is None)!=(r.day.year>2015) for r in rows):
        raise ValueError("mask boundary")
    order = pin([[r.issuer,r.case,r.day.isoformat(),r.choices] for r in rows if r.day.year>=2015])
    if order!="44778f4a98d95212a7b8ff9adcb6d19640e96a2932412413059f4c6743956d54":
        raise ValueError("order")
    log("order",order)
    history = []
    for seed in trial.PLAN["seeds"]:
        # Freeze an additional experimental lineage before the first 2013 fold.
        # Descendants remain hypothetical even when their parents fail the gate.
        bootstrap = [r for r in rows if r.day.year==2011]
        log("bootstrap",seed)
        warm = run_worker(list(labelled(r for r in bootstrap if r.day.month<=6
                                        and context["runner"].sample(seed,r.case))),
                          list(labelled(r for r in bootstrap if r.day.month>6)),[],cold,log)
        del warm["scores"]
        parent,child = cold,warm["credit"]
        prior = cold
        for year in (2013,2014,2015):
            train = list(labelled(r for r in rows if r.day.year<year-1
                                  and context["runner"].sample(seed,r.case)))
            tune = list(labelled(r for r in rows if r.day.year==year-1))
            batch = [r for r in rows if r.day.year==year or (year==2015 and r.day.year>2015)]
            queries = [x for r in batch for x in options(r)]
            log("filing",[seed,year])
            controls = None
            arms = {}
            for arm,credit in (("cold",cold),("inherited",prior),("parent",parent),("child",child)):
                reply = run_worker(train,tune,queries,credit,log)
                predicted = choose(batch,reply.pop("scores"))
                reply["panels"] = filing_report(batch,predicted,controls if arm in ("child","inherited") else None)
                arms[arm] = reply
                controls = predicted
            prior = arms["inherited"]["credit"]
            parent,child = child,arms["child"]["credit"]
            diagnostic = {}
            for key in ("parent","child"):
                scored = [p["comparisons"]["sale_date"] for p in arms[key]["panels"].values() if p["scored"]]
                net = sum(v["wins"]-v["losses"] for v in scored)
                diagnostic[key] = dict(net=net,net_per_million_checks=net*1e6/arms[key]["feature_checks"])
            history.append(dict(seed=seed,year=year,arms=arms,diagnostic=diagnostic,
                                bootstrap=warm if year==2013 else None))
            print("verified filing",seed,year, file=sys.stderr,flush=True)
    return history


def hotel_bits(row):
    hotel,_,_,weekday,month,lead,stay,day,booked = row.features
    flags = ([hotel] + [lead>i for i in (0,1,3,7,14,21,30,45)]
             + [stay>i for i in (1,2,3,5,7)] + [weekday==i for i in range(7)]
             + [month==i for i in range(1,11)] + [booked>=5])
    return sum(int(x)<<i for i,x in enumerate(flags))


def hotel_metrics(batch,scores):
    days = defaultdict(list)
    error = 0
    for r,p in zip(batch,scores,strict=True):
        days[r.day].append((p,r.label))
        error += (p-1000*r.label)**2
    hits = 0.
    slots = 0
    for pairs in days.values():
        k = len(pairs)//10
        if not k:
            continue
        slots += k
        cutoff = sorted(pairs,reverse=True)[k-1][0]
        strict = [v for p,v in pairs if p>cutoff]
        ties = [v for p,v in pairs if p==cutoff]
        hits += sum(strict)+(k-len(strict))*sum(ties)/len(ties)
    return dict(brier=error/(1_000_000*len(batch)),cases=len(batch),slots=slots,hits=hits)


def screen(validation):
    """The screen consumes the full slate. Never charge just the selected fit."""
    reference = validation["cold"]
    eligible = [name for name,v in validation.items() if name.startswith("filing_")
                and v["brier"] <= reference["brier"] and v["hits"] > reference["hits"]
                and v["feature_checks"] <= reference["feature_checks"]]
    return min(eligible,key=lambda k:(-validation[k]["hits"],validation[k]["brier"],k),
               default="cold")


def hotels(source,log):
    data = booking.load()
    history = []
    local = cold
    for month in booking.PERIODS[::4]:
        _,batch = booking.split(data,month)
        tune = data[month-4]
        # Both folds must have been available as of their respective prediction dates.
        train = booking.split(data,month-4)[0]
        sets = [{r.source for r in group} for group in (train,tune,batch)]
        if any(sets[i]&sets[j] for i in range(3) for j in range(i)):
            raise ValueError("overlap")
        log("hotel",[month,pin([sorted(s) for s in sets])])
        def labeled(rows):
            return [(hotel_bits(r),r.label) for r in rows]
        inputs = (labeled(train),labeled(tune),[hotel_bits(r) for r in tune+batch])
        validation = {}
        arms = {}
        for name,credit in dict(cold=cold,local=local,**source).items():
            reply = run_worker(*inputs,credit,log)
            validation[name] = dict(feature_checks=reply["feature_checks"],
                                    **hotel_metrics(tune,reply["scores"][:len(tune)]))
            arms[name] = reply
        choice = screen(validation)
        log("screen",[choice,pin(validation)])
        for reply in arms.values():
            reply.update(hotel_metrics(batch,reply.pop("scores")[len(tune):]))
        local = arms["local"]["credit"]
        history.append(dict(month=str(booking.start(month)),arms=arms,validation=validation,
                            screened=choice,screen_checks=sum(v["feature_checks"] for k,v in arms.items()
                                                              if k!="local")))
        print("verified hotel",month,file=sys.stderr,flush=True)
    return history


def experiment(log):
    versions = dict(trial.VERSIONS)
    for path in (here,here.with_name("contrast_trial.py"),trial.ROOT/"LLM-KEE/src/bin/kee-synthesize.rs",binary):
        versions[str(path.relative_to(trial.ROOT))] = sha256(path.read_bytes()).hexdigest()
    plan = dict(versions=versions,filing=trial.base.SHA,hotel=booking.SOURCE,seeds=trial.PLAN["seeds"],
                trials=12,max_splits=48,months=booking.PERIODS[::4],historical=True)
    log("plan",pin(plan))
    source = filings(log)
    # The final filing program was tuned through 2014. No hotel feedback here.
    transfer = {"filing_"+str(r["seed"]):r["arms"]["inherited"]["credit"]
                for r in source if r["year"]==2015}
    target = hotels(transfer,log)
    return dict(plan=plan,filings=source,hotels=target,decision="hold",accepted_generations=0,
                blind_outcomes_scored=0,l5_verified=False,production_authorized=False)


if __name__=="__main__":
    with Path(sys.argv[1]).open("xb") as stream:
        def write(name,value):
            stream.write(encode([name,value])+b"\n")
            stream.flush()
        result = experiment(write)
        write("report",pin(result))
        print(encode(result).decode())
