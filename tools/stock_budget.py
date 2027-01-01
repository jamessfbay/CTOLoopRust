"""Local UCI Online Retail weekly replenishment simulation. Sales proxy demand."""
from collections import defaultdict
from datetime import date
import hashlib
from io import BytesIO
from itertools import product
import json
from pathlib import Path
import re
import subprocess
import tempfile
from zipfile import ZipFile

from python_calamine import CalamineWorkbook

here = Path(__file__).resolve()
root = here.parents[2]
worker = root/"LLM-KEE/target/release/kee-stock"
checksum = "f5385cbb54bbebf7196389109c6b0621faab0c304e3702548165e71c84aede8b"


def digest(value):
    return hashlib.sha256(json.dumps(value,sort_keys=True).encode()).hexdigest()


archives = {
    2011: ("retail.zip","Online Retail.xlsx",date(2010,12,6),checksum),
    2010: ("retail-ii.zip","online_retail_II.xlsx",date(2009,12,7),
           "572e36277c2390fbfde10664750731e0a86f55e33470d91919085f0408e67bfb"),
}


def panel(year):
    name,member,origin,expected = archives[year]
    raw = (root/"PERFIT-Bench/data"/name).read_bytes()
    if hashlib.sha256(raw).hexdigest()!=expected:
        raise ValueError("retail archive drift")
    with ZipFile(BytesIO(raw)) as archive:
        workbook = CalamineWorkbook.from_filelike(BytesIO(archive.read(member)))
    data = defaultdict(lambda:[0]*51)
    stream = workbook.get_sheet_by_index(0,load_merged_cells=False).iter_rows()
    next(stream)
    for invoice,code,_,qty,stamp,price,_,_ in stream:
        if str(invoice).startswith("C") or qty<=0 or price<=0:
            continue
        sku = str(int(code)) if isinstance(code,float) and code.is_integer() else str(code)
        if not re.fullmatch(r"[0-9]{5}[A-Za-z]*",sku):
            continue
        week = (stamp.date()-origin).days//7
        if 0<=week<51:
            if int(qty)!=qty:
                raise ValueError("fractional demand")
            data[sku][week] += int(qty)
    # Eligibility is set once at the end of week 20. Keep later zero-sale weeks.
    active = [k for k,v in data.items() if sum(x>0 for x in v[:20])>=12]
    keys = sorted(active,key=lambda k:(-sum(data[k][:20]),k))[:100]
    if len(keys)!=100:
        raise ValueError("insufficient coverage")
    return [data[k] for k in keys]


def simulate(data,start,end,rule,penalty):
    width,scale,safety = rule
    demand = missed = holding = stockouts = 0
    for series in data:
        stock = 0
        for t in range(start,end):
            past = series[t-width:t]
            # Integer-ceiling of scale/4 * mean + safety/2 * mean absolute deviation.
            num = scale*sum(past)*width+2*safety*sum(abs(width*x-sum(past)) for x in past)
            order = max(0,-(-num//(4*width**2))-stock)
            stock += order
            demand += series[t]
            missed += max(0,series[t]-stock)
            stockouts += int(series[t]>stock)
            stock = max(0,stock-series[t])
            holding += stock
    return dict(demand=demand,missed=missed,stockouts=stockouts,holding=holding,
                cost=holding+penalty*missed)


def run(out,year):
    def save(name,value):
        with (out/name).open("x") as f:
            json.dump(value,f,sort_keys=True,indent=2)
    grid = list(product((2,4,8,12),(3,4,5,6),(0,1,2,3)))
    prefix = [(4,4,0),(4,4,1),(8,4,1),(12,4,1)]
    rules = prefix+sorted(set(grid)-set(prefix),key=digest)
    plan = dict(year=year,source=archives[year][3],rules=rules,primary=4,caps=[1,4,16,64],penalties=[2,4,8],
                versions={f.name:hashlib.sha256(f.read_bytes()).hexdigest()
                          for f in (worker,here,root/"LLM-KEE/src/bin/kee-stock.rs")})
    save("plan.json",plan)
    data = panel(year)
    train = [row[:32] for row in data]
    selected = []
    for penalty in plan["penalties"]:
        costs = [simulate(train,20,32,rule,penalty)["cost"] for rule in rules]
        for cap in plan["caps"]:
            req = dict(demand=train,rules=rules[:cap],penalty=penalty)
            verified = json.loads(subprocess.check_output([worker],input=json.dumps(req).encode(),env={},timeout=15))
            if verified!=costs[:cap]:
                raise ValueError("stock replay mismatch")
            best = verified.index(min(verified))
            selected.append(dict(penalty=penalty,cap=cap,rule=rules[best],validation=verified[best]))
    lock = digest([plan,train,selected])
    save("freeze.json",dict(frozen=lock,selected=selected))
    rows = [dict(**s,**simulate(data,32,51,s["rule"],s["penalty"])) for s in selected]
    baseline = [simulate([sku],32,51,prefix[0],4)["cost"] for sku in data]
    for row in rows:
        if row["penalty"]==4:
            by_sku = [simulate([sku],32,51,row["rule"],4)["cost"] for sku in data]
            if sum(by_sku)!=row["cost"]:
                raise ValueError("SKU aggregation drift")
            savings = [b-c for b,c in zip(baseline,by_sku,strict=True)]
            row.update(improved=sum(v>0 for v in savings),worse=sum(v<0 for v in savings),
                       saving_excluding_best=sum(savings)-max(savings))
    save("results.json",dict(frozen=lock,year=year,results=rows,production_authorized=False,independent=False,
                             accepted_generations=0,l5_verified=False))
    print(lock)


if __name__=="__main__":
    out = Path(tempfile.mkdtemp(prefix="stock-budget.",dir=here.parents[1]/"target"))
    print(out,flush=True)
    for year in archives:
        d = out/str(year)
        d.mkdir()
        run(d,year)
