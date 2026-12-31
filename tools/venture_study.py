"""Frozen cross-repository study of public company and product status snapshots."""
import argparse
from collections import Counter
from hashlib import sha256
from importlib.util import module_from_spec, spec_from_file_location
import json
import math
from pathlib import Path
import resource
import subprocess
import sys
import time

HERE = Path(__file__).resolve()
ROOT = HERE.parents[2]
KEE = ROOT / "LLM-KEE"
BENCH = ROOT / "PERFIT-Bench"
SCRIPTS = dict(data="PERFIT-Bench/venture_data.py", graph="LLM-KG/tools/venture_cohorts.py",
               runner="LLM-Runner/tools/decision_pool.py", source="LLM-CLAW/tools/decision_receipt.py",
               gate="PERFITRSI/tools/meta_gate.py", grants="LLM-MemShare/tools/decision_grant.py",
               lineage="LLM-MemShare/tools/strategy_grants.py",
               review="NOX/tools/operations/venture_review.py", bi="BI/scripts/evaluate_offline_bi.py")
NATIVE = [KEE / name for name in ("src/bin/kee-venture.rs", "Cargo.toml", "Cargo.lock")]
BINARY = KEE / "target/release/kee-venture"
ARMS = ("prior", "matched", "parent", "proposed")


def encode(obj):
    return json.dumps(obj, sort_keys=True, allow_nan=False, separators=(",", ":")).encode()


def pin(obj):
    return sha256(encode(obj)).hexdigest()


def check(ok, message):
    if not ok:
        raise ValueError(message)


def manifest():
    files = [HERE, *NATIVE, BENCH/"venture-sources.json", ROOT/"LLM-Runner/tools/repair_pool.py"]
    files.extend(ROOT / p for p in SCRIPTS.values())
    files.extend(ROOT/"BI/scripts"/p for p in ("import_offline_bi.py", "offline_bi_outcomes.py",
                                             "offline_bi_split.py", "offline_bi_baseline.py"))
    return dict(protocol="venture-cohorts/v1", production_authorized=False, rounds=3,
                versions={str(f.relative_to(ROOT)): sha256(f.read_bytes()).hexdigest() for f in files})


def load(name):
    spec = spec_from_file_location("venture_" + name, ROOT / SCRIPTS[name])
    module = module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def predict(train, queries, parent, tried):
    req = dict(train=[dict(cohort=g, x=x, y=y) for g, _, x, y in train],
               queries=[x for _, _, x, _ in queries], parent=parent, rejected=sorted(tried))
    result = subprocess.run([BINARY], input=encode(req), capture_output=True, env={},
                            timeout=90, check=True)
    reply = json.loads(result.stdout)
    check(reply["production_authorized"] is False and type(reply["candidate"]) is int
          and 1 <= reply["candidate"] <= 9 and reply["candidate"] not in tried
          and reply["budget"] == len(train)*20//21, "invalid candidate")
    for arm in ARMS:
        check(len(reply[arm]) == len(queries) and all(type(p) in (float, int) and
              math.isfinite(p) and 0 <= p <= 1 for p in reply[arm]), "invalid predictions")
    return reply


def support(rows):
    labels = Counter(r[3] for r in rows)
    return dict(total=len(rows), positive_entities=labels[1], negative_entities=labels[0])


def study(name, modules, lock):
    data = modules["data"]
    spec = data.SOURCES[name]
    rows, profile = data.load(name)
    cuts = spec["cuts"]
    target = "product_alive" if name == "ph" else "company_exit"
    prior = pin([lock, name, spec["sha256"]])
    rounds, tried, parent = [], {0}, 0
    for cutoff, stop in zip(cuts, cuts[1:] + [None], strict=True):
        train = [r for r in rows if r[0] < cutoff and r[3] is not None]
        queries = [r for r in rows if cutoff <= r[0] and (stop is None or r[0] < stop)]
        modules["graph"].validate(train, queries, cutoff)
        reply = predict(train, queries, parent, tried)
        # Bind the exact ordered predictions before scoring any query labels.
        blind = pin([prior, cutoff, [r[1] for r in queries], reply])
        metrics, hits = {}, {}
        groups = [str(g) for g, _, _, y in queries if y is not None]
        train_counts, query_counts = support(train), support(queries)
        for arm in ARMS:
            samples = [(key, p, y) for (_, key, _, y), p in zip(queries, reply[arm], strict=True)
                       if y is not None]
            hits[arm] = [int((p >= 0.5) == y) for _, p, y in samples]
            metrics[arm] = modules["bi"].metrics(samples, train_counts, query_counts, False)
        gates = {arm: modules["gate"].evaluate(hits[arm], hits["proposed"], groups)
                 for arm in ARMS[:-1]}
        decision = modules["review"].review(metrics, gates, reply["validation_gain"],
                                             len(train), reply["budget"])
        row = dict(previous=prior, blind=blind, predictions=pin(reply), cutoff=cutoff, stop=stop, train=len(train),
                   test=len(queries), scored=len(groups), support=query_counts, parent=parent, metrics=metrics,
                   gates=gates, decision=decision, production_authorized=False,
                   **{k: v for k, v in reply.items() if k not in ARMS and k!="production_authorized"})
        prior = pin(row)
        rounds.append(dict(row, receipt=prior))
        tried.add(reply["candidate"])
        if decision["offline_decision"] == "replicate":
            parent = reply["candidate"]
    return dict(case=name, target=target, profile=profile, rounds=rounds, status="ok",
                production_authorized=False, source=spec["sha256"])


def verify(body, frozen, modules):
    expected = {row["case"]: row for row in frozen["studies"]}
    check(set(expected) == set(modules["data"].SOURCES) and len(expected)==len(frozen["studies"]),
          "incomplete or duplicated study")
    for case in body["studies"]:
        ref = expected[case["case"]]
        for row, reference in zip(case["rounds"], ref["rounds"], strict=True):
            payload = {k: v for k,v in row.items() if k!="receipt"}
            modules["source"].verify(encode(dict(body=payload, receipt=row["receipt"])), reference["receipt"])
    check(encode(body)==encode(frozen), "report mismatch")


def run(args):
    plan = manifest()
    lock = pin(plan)
    if args.freeze:
        print(json.dumps(dict(plan=plan, lock=lock), indent=2))
        return
    frozen = None
    if args.check:
        raw = args.check.read_bytes()
        frozen = json.loads(raw)
        check(raw == encode(frozen) + b"\n", "expected canonical frozen report")
    check((frozen["lock"] if frozen else args.lock) == lock, "check --freeze and supply reviewed lock")
    expected = sha256(b"".join(p.read_bytes() for p in NATIVE)).hexdigest()
    check(subprocess.check_output([BINARY, "--source-id"], env={}, timeout=10).decode().strip()
          == expected, "rebuild kee-venture")
    modules = {name: load(name) for name in SCRIPTS}
    data = modules["data"]
    if not args.offline:
        for name in data.SOURCES:
            data.acquire(name, refresh=args.refresh)
    started = time.perf_counter()
    items = [dict(case=name) for name in data.SOURCES]
    def timed_study(item):
        start = time.perf_counter()
        result = study(item["case"], modules, lock)
        return dict(result, seconds=time.perf_counter() - start)

    results = modules["runner"].run(items, timed_study, workers=args.workers)
    durations = {}
    for result in results:
        check(result["status"] == "ok", "held source: " + result["case"])
        durations[result["case"]] = result.pop("seconds")
    check(manifest()==plan, "source drift during run")
    # Nothing is exported to shared memory. Absent review grants always deny.
    lineage = {"study": list(data.SOURCES), **{name: [] for name in data.SOURCES}}
    receipts = {name: spec["sha256"] for name,spec in data.SOURCES.items()}
    receipts["study"] = pin(results)
    shared = modules["lineage"].authorize("study",lineage,lambda node:
        modules["grants"].allowed([],node,"review",receipts[node],"venture-review",int(time.time())))
    check(not shared, "unexpected sharing authority")
    body = dict(plan=plan, lock=lock, studies=results, l5_verified=False, production_authorized=False,
                share_authorized=False, mode="retrospective_status_only")
    if frozen is not None:
        verify(body, frozen, modules)
        print("Verified all source pins, predictions, metrics and receipts.")
    else:
        with args.output.open("xb") as f:
            f.write(encode(body)+b"\n")
    unit = 1 if sys.platform == "darwin" else 1024
    print(json.dumps(dict(seconds=time.perf_counter()-started, workers=args.workers, study_seconds=durations,
        controller_peak_rss_bytes=resource.getrusage(resource.RUSAGE_SELF).ru_maxrss*unit,
        largest_child_peak_rss_bytes=resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss*unit)),
        file=sys.stderr)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--freeze", action="store_true")
    mode.add_argument("--lock")
    mode.add_argument("--check", type=Path)
    access = parser.add_mutually_exclusive_group()
    access.add_argument("--offline", action="store_true")
    access.add_argument("--refresh", action="store_true")
    parser.add_argument("--workers", type=int, choices=range(1,5), default=2)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    if bool(args.lock) != bool(args.output):
        parser.error("--lock and --output are required together")
    run(args)
