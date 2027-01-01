"""Chronological offline comparison of self-editing, fixed and reset editors."""
from datetime import date, timedelta
from hashlib import sha256
from importlib.util import module_from_spec, spec_from_file_location
import json
from pathlib import Path
import subprocess
import tempfile
from time import perf_counter_ns

HERE = Path(__file__).resolve()
ROOT = HERE.parents[2]
KEE = ROOT/"LLM-KEE"
WORKER = KEE/"target/release/kee-reflex"
SEEDS = [[int(i == j) for i in range(6)] for j in range(6)]
ARMS = ("recursive", "fixed_outer", "reset", "single")
YEARS = (2023, 2024, 2025)


def load(name):
    spec = spec_from_file_location(Path(name).stem, ROOT/name)
    mod = module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


base = load("PERFIT-Bench/formd_history.py")
panel = load("PERFIT-Bench/formd_panel.py")
review = load("NOX/tools/operations/recursive_review.py")
check = review.require


def encode(v):
    return json.dumps(v, sort_keys=True, separators=(",", ":"), allow_nan=False).encode()


def digest(v):
    return sha256(encode(v)).hexdigest()


def plan():
    files = (HERE, Path(base.__file__), Path(panel.__file__), Path(review.__file__),
             KEE/"src/bin/kee-reflex.rs", KEE/"Cargo.toml", KEE/"Cargo.lock")
    return dict(schema="recursive-formd-dev/v1", years=list(YEARS), archive=base.SHA,
                routes=["all","fund","other"], arms=list(ARMS), seeds=SEEDS, terms=["sum_hits", "sum_brier", "min_hits",
                "min_brier", "last_hits", "last_brier"], proposals=6, history=6,
                versions={str(p.relative_to(ROOT)):sha256(p.read_bytes()).hexdigest() for p in files})


def invoke(req, log, times):
    log("request", [req["kind"], digest(req)])
    t = perf_counter_ns()
    raw = subprocess.check_output([WORKER], input=encode(req), env={}, timeout=60)
    times.append([req["kind"], perf_counter_ns()-t])
    result = json.loads(raw)
    log("locked", digest(result))
    if req["kind"] == "predict":
        review.verify_predictions(req, result)
    else:
        review.verify_revision(req, result)
    log("replayed", digest(result))
    return result


def collect(rows):
    train, evaluation, seen = {}, {}, set()
    for test, group, close, mature, key, x, y in rows:
        day = date.fromisoformat(close)
        check(key not in seen and date.fromisoformat(mature)-day == timedelta(days=90))
        check(len(x) == 12 and y in (0, 1) and (int(key[0], 16)<8) == test)
        seen.add(key)
        if test:
            check(day.year in YEARS and (day-date(day.year,1,1)).days == 7*group+6)
            check(mature < str(day.year+1)+"-01-01")
            evaluation.setdefault(day.year, []).append((group, key, x, y))
        else:
            check(group == day.year*2+int(day.month>6))
            start = date(day.year, 7 if group%2 else 1, 1)
            week, offset = divmod((day-start).days, 7)
            check(offset == 6 and 0 <= week < 12)
            check(mature < date((group+1)//2, 1 if group%2 else 7, 1).isoformat())
            train.setdefault(group, []).append((week, key, x, y))
    check(sorted(train) == list(range(4038, 4050)) and sorted(evaluation) == list(YEARS))
    for bank, size in ((train,12),(evaluation,39)):
        for batch in bank.values():
            check(sorted({v[0] for v in batch}) == list(range(size)))
    return train, evaluation


def inputs(train, queries, actions):
    # Dictionary construction uses fitting features only. Unseen categories map to zero.
    codes = [{v:i+1 for i,v in enumerate(sorted(set(col)))}
             for col in zip(*(r[2] for r in train), strict=True)]

    def transform(r):
        return [m.get(v, 0) for m,v in zip(codes, r[2], strict=True)]

    return dict(kind="predict", train=[[transform(r), r[3]] for r in train],
                queries=[transform(r) for r in queries], actions=actions)


def past(train, t):
    return [r for period in range(max(4038, t-8), t) for r in train[period]]


def grade(batch, actions, output):
    labels = [r[3] for r in batch]
    groups = [r[0] for r in batch]
    return {a: review.grade(groups, labels, s) for a,s in zip(actions, output["scores"], strict=True)}


def feedback(grades):
    # Normalize by the common number of slots / examples in each semester.
    anchor = grades[0]
    return [[(item["hits_micro"]-anchor["hits_micro"])*1000//anchor["slots"],
             (anchor["error"]-item["error"])//anchor["n"]] for item in grades.values()]


def select(prior, state, log, times):
    experiments = []
    for seed, policies in zip(SEEDS, state, strict=True):
        runs = {}
        for arm in ARMS:
            parent, paired = policies[arm]
            outer = seed if arm == "fixed_outer" else parent
            req = dict(kind="revise", history=prior, program=parent, outer=outer, paired=paired)
            outcome = invoke(req, log, times)
            runs[arm] = dict(paired=paired, outer=outer, result=outcome)
            if arm != "reset":
                # Failed revisions trigger a different edit family next period.
                policies[arm] = (outcome["next"], arm != "single" and outcome["chosen"] == 0)
        actions = {arm:v["result"]["action"] for arm,v in runs.items()}
        actions.update(parent=runs["recursive"]["result"]["parent_action"],
                       frozen=runs["reset"]["result"]["parent_action"], anchor=0,
                       quarter=max(range(1,67,3), key=lambda k: prior[-2][k][1]+prior[-1][k][1]))
        experiments.append(dict(seed=seed, runs=runs, actions=actions))
    return experiments


def funds(batch):
    return [row[2][0] == "Pooled Investment Fund" for row in batch]


def route(mask, main, other):
    return [a if use else b for use,a,b in zip(mask, main, other, strict=True)]


def development(batch, record, output):
    forecasts = dict(zip(record["active"], output["scores"], strict=True))
    mask = funds(batch)
    require_routes = record["routing"] == digest(mask)
    check(require_routes)
    labels = [v[3] for v in batch]
    weeks = [v[0] for v in batch]
    table, results = {}, {}
    for strategy, left, right in (("all","all","all"), ("split","fund","other")):
        comparisons = []
        for first, second in zip(record["experiments"][left], record["experiments"][right], strict=True):
            check(first["seed"] == second["seed"])
            scores = {}
            for arm,a in first["actions"].items():
                b = second["actions"][arm]
                key = f"{a}/{b}"
                if key not in table:
                    joined = route(mask, forecasts[a], forecasts[b])
                    table[key] = review.grade(weeks, labels, joined)
                scores[arm] = table[key]
            comparisons.append({arm: review.contrast(v, scores["recursive"])
                                for arm,v in scores.items() if arm != "recursive"})
        results[strategy] = comparisons
    return table, results


def run(log, times):
    manifest = plan()
    binary = sha256(WORKER.read_bytes()).hexdigest()
    log("plan", digest(manifest))
    log("binary", binary)
    check(panel.DEV == YEARS)
    train, evaluation = collect(panel.load(base, YEARS))
    history, rounds, pending = {}, [], []
    state = {key: [{arm: (seed, False) for arm in ARMS} for seed in SEEDS]
             for key in manifest["routes"]}
    for t in range(4040,4050):
        req = inputs(past(train,t), train[t], list(range(67)))
        output = invoke(req, log, times)
        history[t] = {"all":feedback(grade(train[t], req["actions"], output))}
        mask = funds(train[t])
        check(any(mask) and not all(mask))
        baseline = output["scores"][0]
        for name, take in (("fund",mask), ("other",[not flag for flag in mask])):
            # Keep the original weekly capacity. Replace only the selected segment.
            scores = [route(take, pred, baseline) for pred in output["scores"]]
            history[t][name] = feedback(grade(train[t], req["actions"], {"scores":scores}))
        log("settled", [t, digest(history[t])])
        if t not in (4045, 4047, 4049):
            continue
        year = (t+1)//2
        prior = {name: [history[k][name] for k in range(t-5,t+1)] for name in state}
        experiments = {name: select(prior[name], policies, log, times)
                       for name, policies in state.items()}
        active = {v for group in experiments.values() for item in group for v in item["actions"].values()}
        batch = evaluation[year]
        req = inputs(past(train,2*year), batch, sorted(active))
        record = dict(year=year, routing=digest(funds(batch)), history=digest(prior), experiments=experiments,
                      features=digest(req["queries"]), train=digest(req["train"]), active=sorted(active))
        log("selected", digest(record))
        output = invoke(req, log, times)
        pending.append((record, output))
        print("locked", year, sorted(active), flush=True)
    log("freeze", digest(pending))
    for record, output in pending:
        table, comparisons = development(evaluation[record["year"]], record, output)
        log("graded", digest(table))
        rounds.append(dict(**record, scores=table, differences=comparisons))
        for kind, items in comparisons.items():
            print(record["year"], kind, "parent deltas", [d["parent"]["hit_delta_micro"] for d in items], flush=True)
    check(manifest == plan() and sha256(WORKER.read_bytes()).hexdigest() == binary)
    return dict(plan=manifest, history=history, rounds=rounds, decision="hold",
                l5_verified=False, production_authorized=False, accepted_generations=0)


if __name__ == "__main__":
    path = Path(tempfile.mkdtemp(prefix="recursive.", dir=HERE.parents[1]/"target"))
    print(path, flush=True)
    times = []
    with (path/"events.jsonl").open("xb") as stream:
        def log(k, v):
            stream.write(encode([k,v])+b"\n")
            stream.flush()
        report = json.loads(encode(run(log, times)))
        log("report", digest(report))
        for name, item in (("report",report),("timing",times)):
            with (path/(name+".json")).open("xb") as f:
                f.write(encode(item)+b"\n")
        print(digest(report))
