"""Exploratory, read-only queue projection replay on exposed hotel cases."""
import argparse
from itertools import combinations, groupby
import json
from pathlib import Path
import runpy
import subprocess

HERE = Path(__file__).resolve()
contrast = runpy.run_path(str(HERE.with_name("hotel_contrast.py")))
x = contrast["learning"]
c, editor, require, digest, sha = (x[k] for k in ("c", "editor", "require", "digest", "sha"))
ref = editor["ref"]
grade = c["p"]["t"]["grade"]
work = c["hotel"]["duel"]["c"]["work"]
WORKER = editor["worker"].with_name("kee-queue-guard")
SOURCE = c["p"]["kee"] / "src/bin/kee-queue-guard.rs"
REVIEW = contrast["REVIEW"]
RUN = c["TARGET"] / "hotel-learning.g2afcn78"
ANCHORS = contrast["ANCHORS"]
EXPECTED = "1675ffefc9c44489a4b61545d69be2ce8b2cab6d39373bceabf478c5ac561e2a"
PERIODS = (2, 3)


def history():
    book = c["Receipts"](RUN, ANCHORS["seal"], x["PREFIX"])
    files = book.manifest
    require(files["results.json"] == ANCHORS["results"] and
            {p.name for p in RUN.iterdir()} == {*files, "seal.json"}, "wrong manifest")
    # Keep grades outside selection. Verify their bytes and parse them after the freeze.
    data = {}
    for name in files:
        if name != "results.json":
            data[name] = json.loads(book.read(name), object_pairs_hook=c["unique_object"])
    frozen = {k: v for k, v in files.items() if k not in ("freeze.json", "results.json")}
    require(digest(frozen) == data["freeze.json"] == ANCHORS["freeze"], "wrong freeze")
    require(digest(data["plan.json"]) == digest(dict(policy=x["POLICY"], inputs=x["sources"]())),
            "historical source drift")
    return book, data


def fingerprints():
    return {p.name: sha(c["regular"](p)) for p in
            (HERE, HERE.with_name("hotel_contrast.py"), WORKER, SOURCE, REVIEW)}


def reference(parent, child, groups):
    """Sort each weekly slice independently and compare its three cutoff classes."""
    require(len(parent) == len(child) == len(groups) > 0 and groups == sorted(groups)
            and all(type(g) is int and 0 <= g < 2**32 for g in groups), "invalid groups")
    require(all(type(v) is int and 0 <= v <= 100000 for v in parent + child), "invalid scores")
    result = []
    for _, stream in groupby(groups):
        size = len(list(stream))
        require(size >= 10, "undersized week")
        start = len(result)
        a, b = parent[start:start+size], child[start:start+size]
        k = size // 10
        ca, cb = sorted(a)[-k], sorted(b)[-k]
        if all((v < ca, v > ca) == (w < cb, w > cb) for v, w in zip(a, b, strict=True)):
            result.extend(a)
            continue
        pivot = min(99999, max(1, ca))
        for v, w in zip(a, b, strict=True):
            result.append(min(v, pivot-1) if w < cb else max(v, pivot+1) if w > cb else pivot)
    return result


def project(parent, child, groups, inspect):
    expected = reference(parent, child, groups)
    payload = c["encode"](dict(parent=parent, child=child, groups=groups))
    scores = json.loads(subprocess.check_output([WORKER], input=payload, env={}, timeout=10))
    require(type(scores) is list and all(type(s) is int for s in scores) and scores == expected,
            "Rust projection mismatch")
    check = inspect(child, scores, list(map(str, groups)))
    require(check["queue_changes"] == 0 and check["moved_slots"] == [0, 1] and
            contrast["queue"](groups, child) == contrast["queue"](groups, scores),
            "changed fractional queue")
    return scores


def rules(bank, parent):
    start = tuple(bank["start"])
    edits = []
    for i, old in enumerate(start):
        a, b = bank["early"][i], bank["late"][i]
        if min(a[old] + b[old]) > 0:
            continue
        for j in range(5):
            if all(b[j][k] >= b[old][k] and a[j][k]+b[j][k] > a[old][k]+b[old][k]
                   for k in (0, 1)):
                edits.append((i, j))

    def value(rule):
        return tuple(sum(bank[w][i][j][k]-bank[w][i][start[i]][k]
                         for i, j in enumerate(rule) for w in ("early", "late")) for k in (0, 1))

    configs = [()] + [(e,) for e in edits]
    configs.extend((a, b) for a, b in combinations(edits, 2) if a[0] != b[0])
    candidates = []
    for config in configs:
        rule = list(start)
        for i, j in config:
            rule[i] = j
        candidates.append(tuple(rule))
    return list(dict.fromkeys([tuple(parent), start, *sorted(candidates, key=value, reverse=True)]))


def batches(parent, crosses):
    yield [parent]
    programs = list(crosses.values())
    for i in range(0, len(programs), 8):
        yield programs[i:i+8]


def pack(lane, bank, parent, limit):
    options = rules(bank, parent)
    retained, crosses = {}, {}
    for rule in options:
        seeds = [bank["seeds"][5*i+j] for i, j in enumerate(rule)]
        ctx = dict(parent=lane.parent, seeds=seeds, support=[5, 4, 3, 2, 1, 0])
        contexts, programs = ref["shortlist"](ctx, ref["empty"]())
        require(len(programs) == 8, "incomplete shortlist")
        trial = crosses | {digest(p): p for p in programs}
        if len(trial)+len(retained)+1 > 28:
            continue
        cost = sum(work(len(lane.train[t]), batch) for t in PERIODS
                   for batch in batches(lane.parent, trial))
        if cost <= limit:
            retained[rule] = (contexts, programs, seeds)
            crosses = trial
    require(tuple(parent) in retained and tuple(bank["start"]) in retained, "missing anchor rule")
    return retained, crosses, len(options)


def measure(lane, crosses):
    windows = []
    for t in PERIODS:
        grades = [g for batch in batches(lane.parent, crosses) for g in editor["m"]["fit"](lane, t, batch)]
        windows.append(dict(zip(crosses, editor["m"]["gains"](grades[0], grades[1:]), strict=True)))
    return windows


def resolve(lane, bank, rule, entry, windows, anchors):
    contexts, programs, seeds = entry
    first, second = ([bank[w][i][j] for i, j in enumerate(rule)] for w in ("early", "late"))
    keep = sorted(sorted(range(6), key=lambda i: first[i][::-1], reverse=True)[:3])
    offer = dict(contexts=contexts, first=first, keep=keep, memory=ref["empty"]())
    early, late = ([window[digest(p)] for p in programs] for window in windows)
    review = ref["resolve"](offer, early, [second[i] for i in keep]+late, lane.costs.copy())
    raw = review["raw"]
    require(c["hotel"]["veto"](raw) == review["veto"], "veto mismatch")
    c["hotel"]["check_crossover"](lane.parent, seeds, programs, raw)
    for receipt in anchors:
        if tuple(receipt["rule"]) == rule:
            # Replace only the cost ledger for comparison to the two original standalone contests.
            original = receipt["review"]
            replay = dict(review, raw=dict(raw, costs=original["raw"]["costs"]))
            require(seeds == receipt["seeds"] and replay == original, "sealed contest drift")
    decision = raw["decisions"]["joint"]
    child = contrast["executed"](dict(review=review), lane.parent)
    i = decision["incumbent"]
    if review["veto"] or child == lane.parent:
        delta = [[0, 0], [0, 0]]
    elif decision["take"]:
        delta = raw["frames"]["joint"]["challenge"]
    else:
        delta = [first[i], second[i]]
    return dict(program=child, delta=delta, veto=review["veto"])


def total(delta):
    return tuple(map(sum, zip(*delta, strict=True)))


def passes(delta):
    return min(total(delta)) > 0 and min(delta[1]) >= 0


def choose(trials, parent):
    old = trials[parent]["delta"]
    eligible = []
    for rule, trial in trials.items():
        delta = trial["delta"]
        relative = [[a-b for a, b in zip(new, prior, strict=True)]
                    for new, prior in zip(delta, old, strict=True)]
        if passes(relative) and min(total(delta)) > 0:
            eligible.append(rule)
    return max(eligible, key=lambda r: total(trials[r]["delta"]), default=parent)


def guard(lane, incumbent, candidate, inspect):
    delta = []
    for t in PERIODS:
        a, b = (stages[-1] for stages in lane.fetch(t, [incumbent, candidate]))
        rows = lane.data[t]
        projected = project(a, b, [r[0] for r in rows], inspect)
        old = grade(rows, a)
        delta.append(editor["m"]["gains"](old, [grade(rows, projected)])[0])
    return passes(delta), delta


def ledger(bank, anchors, costs, refits, targets, control):
    """Charge logical program fits, including cache hits and failed projections."""
    fit = x["fit_work"]
    review_limit = sum(x["contest_work"](r)["review"] for r in anchors)
    target_limit = sum(fit(r["evaluation"]) for r in anchors)
    require(fit(costs) <= review_limit, "packing overrun")
    groups = dict(cross_review=costs, projection=refits, target=targets, fixed_control=control)
    review = fit(costs)+fit(refits)
    acquisition = fit(bank["costs"])
    return dict(acquisition=acquisition, **{key: fit(rows) for key, rows in groups.items()},
                review_limit=review_limit, target_limit=target_limit,
                fit=acquisition+review+fit(targets), limit=acquisition+review_limit+target_limit,
                replay_including_control=review+fit(targets)+fit(control),
                breach=review > review_limit or fit(targets) > target_limit,
                **{key+"_fits": sum(row[2] for row in rows) for key, rows in groups.items()})


def predict_case(lane, bank, case, inspect):
    start = case["start"]
    parent, fixed = (case["arms"][a]["receipt"] for a in ("parent", "fixed"))
    require(case["practice"] == digest(bank) and start["rule"] == bank["start"] and
            bank["hotel"] == lane.q and bank["months"] == lane.months[2:4] and
            case["months"] == lane.months and case["learner"] == lane.parent and
            all(len(r) == 3 for r in lane.data[4]) and case["query"] == digest(lane.data[4]),
            "bank or query mismatch")
    anchors = (start, parent)
    incumbent = tuple(parent["rule"])
    limit = sum(x["contest_work"](r)["review"] for r in anchors)
    retained, crosses, count = pack(lane, bank, incumbent, limit)
    lane.costs = []
    windows = measure(lane, crosses)
    trials = {rule: resolve(lane, bank, rule, entry, windows, anchors)
              for rule, entry in retained.items()}
    choice = choose(trials, incumbent)
    old, new = trials[incumbent]["program"], trials[choice]["program"]
    costs, lane.costs = lane.costs, []
    changed = choice != incumbent
    passed, delta = guard(lane, old, new, inspect) if changed else (True, [])
    refits, lane.costs = lane.costs, []
    a = lane.fetch(4, [old])[0][-1]
    require(digest(a) == parent["lock"], "parent prediction drift")
    b = lane.fetch(4, [new])[0][-1] if passed and changed else a
    weeks = [row[0] for row in lane.data[4]]
    projected = project(a, b, weeks, inspect)
    targets, lane.costs = lane.costs, []
    control = lane.fetch(4, [contrast["executed"](fixed, lane.parent)])[0][-1]
    require(digest(control) == fixed["lock"], "fixed prediction drift")
    budget = ledger(bank, anchors, costs, refits, targets, lane.costs)
    selected = choice if passed else incumbent
    kept_edits = sum(a != b for a, b in zip(selected, bank["start"], strict=True))
    used_cross = digest(trials[selected]["program"]) in crosses
    attempts = dict(edits=24, rejected_edits=24-kept_edits,
                    rules=count, skipped=count-len(trials), retained=len(trials),
                    rejected_retained=len(trials)-1, vetoes=sum(t["veto"] for t in trials.values()),
                    crosses=len(crosses), rejected_crosses=len(crosses)-int(used_cross),
                    challenges=int(changed), failed=int(not passed))
    audit = dict(parent=incumbent, proposed=choice, selected=selected, passed=passed,
                 projection_delta=delta, attempts=attempts, work=budget,
                 queue=inspect(a, projected, list(map(str, weeks))))
    return dict(parent=a, projected=projected, fixed=control), audit


def predict(masked, data, inspect):
    pending = []
    for gen in (1, 2, 3):
        banks = data[f"g{gen}-practice.json"]
        for (panel, h), bank in zip(x["KEYS"], banks, strict=True):
            month = x["MONTHS"][panel][gen-1]
            lane = c["FACTORY"][panel](masked, month, h)
            case = data[f"g{gen}-{panel}-{h}.json"]
            require(case["idx"] == 2*(gen-1)+h, "case order mismatch")
            scores, audit = predict_case(lane, bank, case, inspect)
            key = [gen, panel, h, month, case["query"]]
            pending.append((key, scores, audit))
    return pending


def freeze(pending):
    require(len(pending) == 12, "incomplete replay")
    return digest([[*key, scores["parent"], scores["projected"], audit["passed"]]
                   for key, scores, audit in pending])


def metrics(rows, scores):
    result = grade(rows, scores)
    weights = contrast["queue"]([r[0] for r in rows], scores)
    residual = [s-100000*r[3] for r, s in zip(rows, scores, strict=True)]
    require(sum(weights) == result["slots"], "wrong capacity")
    return dict(result, residual=sum(residual),
                queue_error=sum(w*d*d for w, d in zip(weights, residual, strict=True)),
                queue_residual=sum(w*d for w, d in zip(weights, residual, strict=True)))


def pool(values):
    totals = {k: sum(v[k] for v in values) for k in
              ("n", "slots", "hits_micro", "error", "residual", "queue_error", "queue_residual")}
    n, slots = totals["n"], totals["slots"]
    require((n, slots) == (14102, 1391), "wrong population")
    return dict(n=n, slots=slots, hits=totals["hits_micro"]/1e6, error=totals["error"],
                brier=totals["error"]/(n*10**10), residual=totals["residual"]/(n*100000),
                queue_brier=float(totals["queue_error"]/(slots*10**10)),
                queue_residual=float(totals["queue_residual"]/(slots*100000)))


def report(groups, pending, historical):
    by_arm = {name: [] for name in ("parent", "projected", "fixed")}
    cases = []
    for i, (key, scores, audit) in enumerate(pending):
        gen, panel, h, month, query = key
        rows = c["hotel"]["build"](groups[month], h, month, True)
        require(digest([r[:3] for r in rows]) == query, "labeled query drift")
        for name in by_arm:
            result = metrics(rows, scores[name])
            if name != "projected":
                original = historical["grades"][gen-1][i % 4][name][1]
                require(all(result[k] == v for k, v in original.items()), "control grade drift")
            by_arm[name].append(result)
        delta = {name: x["difference"](by_arm[name][-1], by_arm["projected"][-1])
                 for name in ("parent", "fixed")}
        cases.append(dict(case=key[:3], **audit, delta=delta))
    totals = {name: pool(values) for name, values in by_arm.items()}
    counts = {field: {k: sum(row[field][k] for row in cases) for k in cases[0][field]}
              for field in ("attempts", "work")}
    return dict(totals=totals, cases=cases, **counts, hold=True, independent=False,
                production_authorized=False, accepted_generations=0)


def execute():
    inputs = fingerprints()
    book, data = history()
    inspect = runpy.run_path(str(REVIEW))["inspect_pair"]
    groups = c["hotel"]["booking"]["load"]()
    pending = predict(c["masked"](groups), data, inspect)
    require(fingerprints() == inputs and history()[1] == data, "input drift before grading")
    lock = freeze(pending)
    print("pregrade", lock, flush=True)
    require(lock == EXPECTED, "pregrade prediction drift")
    historical = json.loads(book.read("results.json"), object_pairs_hook=c["unique_object"])
    require(historical["freeze"] == ANCHORS["freeze"], "results mismatch")
    result = report(groups, pending, historical)
    require(fingerprints() == inputs and history()[1] == data and
            sha(c["regular"](RUN / "results.json")) == ANCHORS["results"], "input drift during grading")
    return dict(pregrade=lock, sources=inputs, seal=ANCHORS["seal"], **result)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.parse_args()
    try:
        print(json.dumps(execute(), sort_keys=True))
    except (KeyError, ValueError, OSError, subprocess.SubprocessError) as exc:
        parser.error(str(exc))
