"""Offline hotel transfer with a four-month delayed, single-prior routing decision."""
import contextlib
from hashlib import sha256
import json
from pathlib import Path
import runpy
import sys

here = Path(__file__).resolve()
check = runpy.run_path(str(here.parents[1]/"tests/check_synthesis.py"))
api = check["api"]
pin, encode = api["pin"],api["encode"]
booking, bits = api["booking"],api["hotel_bits"]


def select(previous):
    if previous is None:
        return "cold"
    references = (previous["cold"],previous["local"])
    eligible = [name for name,v in previous.items() if name.startswith("filing_") and
                all(v["hits"]>r["hits"] and v["brier"]<=r["brier"]
                    and v["feature_checks"]<=r["feature_checks"] for r in references)]
    return min(eligible,key=lambda n:(-previous[n]["hits"],previous[n]["brier"],
                                       previous[n]["feature_checks"],n),default="cold")


def simulate(base_dir,log):
    with contextlib.redirect_stdout(sys.stderr):
        check["check"](base_dir)
    base = json.loads((base_dir/"report.json").read_bytes())
    transfer = {"filing_"+str(r["seed"]):r["arms"]["inherited"]["credit"]
                for r in base["filings"] if r["year"]==2015}
    data = booking.load()
    history = {}
    log("policy",[sha256(here.read_bytes()).hexdigest(),pin(transfer),booking.SOURCE])
    for month in booking.PERIODS:
        _,batch = booking.split(data,month)
        train,tune = booking.split(data,month-4)
        ids = [{r.source for r in rows} for rows in (train,tune,batch)]
        if any(ids[i]&ids[j] for i in range(3) for j in range(i)):
            raise ValueError("overlapping rows")
        past = history.get(month-4)
        selected = select(past["arms"] if past else None)
        local = past["arms"]["local"]["credit"] if past else api["cold"]
        priors = dict(cold=api["cold"],local=local,**transfer)
        log("route",[month,selected,pin(priors[selected]),pin(past),pin([sorted(x) for x in ids])])
        inputs = ([(bits(r),r.label) for r in train],[(bits(r),r.label) for r in tune],
                  [bits(r) for r in batch])
        # Execute the decision first. Separate the extra evaluation arms and
        # report all of them, even for identical priors or model predictions.
        replies = {}
        for name in [selected]+[k for k in priors if k!=selected]:
            fit = api["run_worker"](*inputs,priors[name],log)
            del fit["elapsed_ns"]
            replies[name] = fit
        for fit in replies.values():
            predictions = fit.pop("scores")
            fit["predictions"] = pin(predictions)
            fit.update(api["hotel_metrics"](batch,predictions))
        history[month] = dict(date=str(booking.start(month)),selected=selected,arms=replies)
        log("scored",pin(history[month]))
        print("verified",booking.start(month),selected,file=sys.stderr,flush=True)
    def totals(name):
        metrics = [h["arms"][h["selected"] if name=="route" else name] for h in history.values()]
        count = sum(m["cases"] for m in metrics)
        return dict(checks=sum(m["feature_checks"] for m in metrics),cases=count,
                    slots=sum(m["slots"] for m in metrics),hits=sum(m["hits"] for m in metrics),
                    brier=sum(m["brier"]*m["cases"] for m in metrics)/count)
    summary = {k:totals(k) for k in ("route","cold","local",*transfer)}
    return dict(history=list(history.values()),summary=summary,decision="hold",
                evaluation_checks=sum(v["checks"] for k,v in summary.items() if k!="route"),
                production_authorized=False,l5_verified=False)


if __name__=="__main__":
    with Path(sys.argv[2]).open("xb") as stream:
        def log(name,value):
            stream.write(encode([name,value])+b"\n")
            stream.flush()
        result = simulate(Path(sys.argv[1]),log)
        log("report",pin(result))
        print(encode(result).decode())
