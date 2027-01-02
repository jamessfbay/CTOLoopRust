"""Matched offspring of inherited hotel editors on exposed development data."""
import argparse
from itertools import product
from pathlib import Path
import runpy
import subprocess
import sys

HERE = Path(__file__).resolve()
c = runpy.run_path(str(HERE.with_name("hotel_compare.py")))
hotel, q, screen, editor, digest, require, sha = (
    c[k] for k in ("hotel", "q", "screen", "editor", "digest", "require", "sha"))
MONTHS = c["MONTHS"]
KEYS = [(panel, h) for panel in MONTHS for h in range(2)]
ARMS = ("parent", "child", "fixed")
GRAMMAR = dict(width=[1, 2, 4], priority=["hits", "error"],
               tie=["low", "high"], veto=["both_windows", "standard"])
ROOT = dict(width=1, priority="hits", tie="low", veto="both_windows")
FIXED = dict(width=2, priority="hits", tie="low", veto="standard")
ZERO = [0]*6
PREFIX = "hotel-learning."
POLICY = dict(protocol="hotel-learning-1", grammar=GRAMMAR, root=ROOT, fixed=FIXED,
              keys=KEYS, months=MONTHS, arms=ARMS, initial=ZERO, random_seeds=[],
              warmup="old diagnosis with neutral seed context", memory="previous practice only",
              radius="one field, two after a hold", budget="30 twice, two edits, 6+8 contest",
              objective="strict microhits and squared error reduction, no practice regression",
              cost="logical fit work plus attempted candidates, including search replay",
              acceptance="development only; no skips or restarts")


def sources():
    files = c["fingerprints"]()
    files[str(HERE.relative_to(HERE.parents[2]))] = sha(HERE)
    return dict(files=files, python=sys.version, archive=hotel["booking"]["SOURCE"])


def measure(lane, start, warm=False):
    """One rectangular bank for all editors. No targets, sparse or imputed rewards."""
    lane.costs = []
    if warm:
        diagnosis = [[[0, 0]]*6]*2
        periods = (0, 1)
    else:
        diagnosis = editor["diagnosis"](lane)
        periods = (2, 3)
    columns = [editor["call"](kind="Generate", rule=[j]*6, diagnosis=diagnosis)
               for j in range(5)]
    seeds = [s for row in zip(*columns, strict=True) for s in row]
    require(len(seeds) == len(set(map(digest, seeds))) == 30, "seed bank mismatch")
    windows = []
    for period in periods:
        gains = q["measure"](lane, period, seeds)
        require(len(gains) == 30 and all(len(x) == 2 and all(type(y) is int for y in x)
                                         for x in gains), "incomplete practice")
        windows.append([gains[i:i+5] for i in range(0, 30, 5)])
    return dict(start=start, months=[lane.months[i] for i in periods], hotel=lane.q,
                diagnosis=diagnosis, seeds=seeds, early=windows[0], late=windows[1],
                costs=lane.costs.copy())


def revise(rule, bank):
    """Permute Rust's lexicographic priorities. Never bypass its eligibility gates."""
    require(rule.keys() == GRAMMAR.keys() and all(rule[k] in vs for k, vs in GRAMMAR.items()),
            "unknown editor")
    order = list(range(5)) if rule["tie"] == "low" else list(reversed(range(5)))
    step = 1 if rule["priority"] == "hits" else -1
    old = [order.index(j) for j in bank["start"]]

    def arrange(window):
        return [[row[j][::step] for j in order] for row in bank[window]]

    early, late = arrange("early"), arrange("late")
    frame = dict(parent=old, early=early)
    width = rule["width"]
    if width == 4:
        chosen = c["route"]["all_challengers"](frame)["chosen"]
    else:
        chosen = screen["screen"](f"fixed{width}", frame, [])["chosen"]
    # Every editor has the same measurements. Filters only restrict eligibility.
    allowed = []
    for i, j in enumerate(old):
        ids = [k for k in chosen[i] if rule["veto"] == "standard" or
               all(a >= b for a, b in zip(early[i][k], early[i][j], strict=True))]
        allowed.append([late[i][k] if k == j or k in ids else None for k in range(5)])
    local = screen["revise"](frame, allowed)
    require(all(allowed[i][j] is not None for i, j in enumerate(local)), "masked edit")
    child = [order[j] for j in local]
    delta = [0, 0]
    changes = []
    for i, (a, b) in enumerate(zip(bank["start"], child, strict=True)):
        if a == b:
            continue
        x, y = bank["early"][i], bank["late"][i]
        gains = [x[b][k]-x[a][k]+y[b][k]-y[a][k] for k in range(2)]
        require(min(x[a]+y[a]) <= 0 and min(gains) > 0 and
                all(y[b][k] >= y[a][k] for k in range(2)), "unsafe revision")
        changes.append(i)
        delta = [u+v for u, v in zip(delta, gains, strict=True)]
    require(len(changes) <= 2, "excess edits")
    return dict(offspring=child, changes=changes, gain=delta,
                shortlist=[[order[j] for j in row] for row in chosen])


def neighbors(parent, radius):
    for values in product(*GRAMMAR.values()):
        rule = dict(zip(GRAMMAR, values, strict=True))
        if 0 < sum(rule[k] != parent[k] for k in GRAMMAR) <= radius:
            yield rule


def evolve(parent, history, stalled):
    """Evaluate editor mutations by their offspring on the previous settled banks."""
    radius = 2 if stalled else 1
    trials = []
    for rule in [parent, *neighbors(parent, radius)]:
        decisions = [revise(rule, bank) for bank in history]
        total = [sum(d["gain"][k] for d in decisions) for k in range(2)]
        trials.append(dict(rule=rule, decisions=decisions, total=total))
    incumbent = trials[0]
    eligible = []
    for idx, trial in enumerate(trials[1:], 1):
        protected = all(a >= b for new, old in zip(trial["decisions"], incumbent["decisions"],
                                                   strict=True)
                        for a, b in zip(new["gain"], old["gain"], strict=True))
        better = all(a > b for a, b in zip(trial["total"], incumbent["total"], strict=True))
        trial.update(protected=protected, strict=better)
        if protected and better:
            eligible.append(idx)
    # The inherited priority and tie rule also arbitrate among its own mutations.
    step = 1 if parent["priority"] == "hits" else -1
    pick = max(eligible, default=0, key=lambda i: (
        trials[i]["total"][::step], i if parent["tie"] == "high" else -i))
    return dict(parent=parent, child=trials[pick]["rule"], history=digest(history),
                radius=radius, trials=trials, pick=pick, attempts=len(trials)-1,
                failed=len(trials)-1-bool(pick), replays=len(history)*len(trials))


def fit_work(costs):
    return sum(row[-1] for row in costs)


def contest_work(receipt):
    return dict(review=fit_work(receipt["review"]["raw"]["costs"]),
                evaluation=fit_work(receipt["evaluation"]))


def lock(lane, idx, bank, rules):
    decisions = {arm: revise(rule, bank) for arm, rule in rules.items()}
    cache = {}

    def evaluate(generator):
        key = tuple(generator)
        if key not in cache:
            receipt, values = editor["contest"](lane, generator)
            require(receipt["seeds"] == [bank["seeds"][5*i+j] for i, j in enumerate(generator)],
                    "contest outside common seed bank")
            cache[key] = receipt, values
        return cache[key]

    start, previous = evaluate(bank["start"])
    records, predictions = {}, {}
    for arm, decision in decisions.items():
        receipt, values = evaluate(decision["offspring"])
        require(contest_work(receipt) == contest_work(start), "unmatched contest budget")
        records[arm] = dict(editor=rules[arm], decision=decision, receipt=receipt, prior=start["lock"])
        predictions[arm] = [previous, values]
    case = dict(idx=idx, months=lane.months, query=digest(lane.data[4]), learner=lane.parent,
                practice=digest(bank), start=start, arms=records, distinct_contests=len(cache))
    return case, predictions


def check_links(search, history, rows, starts, parent, ancestor):
    require(search["parent"] == parent and search["ancestor"] == ancestor and
            search["history"] == digest(history) and
            search["child"] == search["trials"][search["pick"]]["rule"], "spliced search")
    rules = dict(parent=parent, child=search["child"], fixed=FIXED)
    for key, (bank, case, _) in zip(KEYS, rows, strict=True):
        require(case["months"][4] == MONTHS[key[0]][search["generation"]-1] and
                bank["hotel"] == key[1]+1 and case["practice"] == digest(bank) and
                bank["start"] == case["start"]["rule"] == starts[key] and
                case["editors"] == digest(search), "spliced learner")
        for arm, rule in rules.items():
            item = case["arms"][arm]
            require(item["editor"] == rule and item["prior"] == case["start"]["lock"] and
                    item["receipt"]["rule"] == item["decision"]["offspring"], "unmatched editor")


def predict(book, groups):
    starts = {key: ZERO for key in KEYS}
    parent, stalled, ancestor = ROOT, False, digest(ROOT)
    history = []
    pending = []
    for gen in range(3):
        stem = f"g{gen+1}"
        lanes = {key: c["FACTORY"][key[0]](groups, MONTHS[key[0]][gen], key[1]) for key in KEYS}
        require(all(len(row) == 3 for lane in lanes.values() for row in lane.data[4]),
                "labeled query")
        if gen == 0:
            history = [measure(lanes["old", h], ZERO, warm=True) for h in range(2)]
            book.emit("warmup", history)
        require(max(b["months"][-1] for b in history) < min(l.months[2] for l in lanes.values()),
                "current practice in search")
        cutoff = hotel["booking"]["start"](min(l.months[4] for l in lanes.values())).toordinal()
        require(all(x.settled < cutoff for b in history for m in b["months"] for x in groups[m]),
                "unsettled search history")
        search = evolve(parent, history, stalled)
        search.update(ancestor=ancestor, generation=gen+1,
                      history_work=sum(fit_work(b["costs"]) for b in history))
        book.emit(stem+"-editors", search)
        rules = dict(parent=parent, child=search["child"], fixed=FIXED)
        banks = [measure(lanes[key], starts[key]) for key in KEYS]
        book.emit(stem+"-practice", banks)
        rows = []
        for key, bank in zip(KEYS, banks, strict=True):
            panel, h = key
            case, predictions = lock(lanes[key], 2*gen+h, bank, rules)
            case["editors"] = digest(search)
            book.emit(f"{stem}-{panel}-{h}", case)
            rows.append((bank, case, predictions))
        check_links(search, history, rows, starts, parent, ancestor)
        starts = {key: case["arms"]["child"]["decision"]["offspring"]
                  for key, (_, case, _) in zip(KEYS, rows, strict=True)}
        pending.append((search, rows))
        history = banks
        parent, stalled, ancestor = search["child"], not search["pick"], digest(search)
        print("locked", stem, "mutation", search["pick"], "of", search["attempts"], flush=True)
    return pending


def rejected(receipt):
    raw = receipt["review"]["raw"]
    decision = raw["decisions"]["joint"]
    retained = (decision["take"] or decision["incumbent"] is not None) and not receipt["review"]["veto"]
    return 14-int(retained)


def work(rows, arm, search):
    # Charge a standalone comparison even when identical contests share cached fits.
    acquisition = sum(fit_work(bank["costs"]) for bank, _, _ in rows)
    contests = [r for _, case, _ in rows for r in (case["start"], case["arms"][arm]["receipt"])]
    review = sum(contest_work(r)["review"] for r in contests)
    evaluation = sum(contest_work(r)["evaluation"] for r in contests)
    edits = 24*len(rows)
    discarded = edits-sum(len(case["arms"][arm]["decision"]["changes"]) for _, case, _ in rows)
    attempts = edits+14*len(contests)
    failed = discarded+sum(map(rejected, contests))
    current = acquisition+review+evaluation
    history = search["history_work"] if arm == "child" else 0
    mutations = replays = search_rejects = 0
    if arm == "child":
        mutations, replays = search["attempts"], search["replays"]
        search_rejects = search["failed"]+sum(
            24-len(d["changes"]) for trial in search["trials"] for d in trial["decisions"])
    candidates = attempts+mutations+24*replays
    return dict(acquisition=acquisition, review=review, evaluation=evaluation,
                current_fit=current, prior_fit=history, fit=current+history,
                mutations=mutations, search_edits=24*replays, search_rejected=search_rejects,
                current_candidates=attempts, current_rejected=failed, candidates=candidates,
                rejected=failed+search_rejects, matched_units=current+attempts,
                units=current+history+candidates)


def difference(a, b):
    return dict(microhits=b["hits_micro"]-a["hits_micro"], error_reduction=a["error"]-b["error"])


def summarize(search, rows, grades):
    def pool(group):
        group = tuple(group)
        return {key: sum(g[key] for g in group) for key in ("n", "slots", "hits_micro", "error")}

    base = pool(g["parent"][0] for g in grades)
    arms = {}
    for arm in ARMS:
        require(all(g[arm][0] == g["parent"][0] and
                    (g[arm][1]["n"], g[arm][1]["slots"]) == (g[arm][0]["n"], g[arm][0]["slots"])
                    for g in grades), "unmatched grade")
        total = pool(g[arm][1] for g in grades)
        gain = difference(base, total)
        charges = work(rows, arm, search)
        hits = gain["microhits"]/1e6
        reduction = gain["error_reduction"]/(base["n"]*10**10)
        efficiency = {}
        for key in ("fit", "matched_units", "units"):
            cost = charges[key]
            efficiency[key] = dict(hits_per_million=hits*1e6/cost,
                                   hits_per_million_per_case=hits*1e6/cost/len(rows),
                                   hits_per_million_per_booking=hits*1e6/cost/base["n"],
                                   brier_reduction_per_million=reduction*1e6/cost)
        arms[arm] = dict(total=total, gain=gain, hits=total["hits_micro"]/1e6,
                         brier=total["error"]/(base["n"]*10**10), delta_hits=hits,
                         delta_hits_per_case=hits/len(rows), brier_reduction=reduction,
                         work=charges, efficiency=efficiency, cases=len(rows))
    require(len({a["work"]["matched_units"] for a in arms.values()}) == 1, "unmatched work")
    paired = {}
    for other in ("parent", "fixed"):
        deltas = [difference(g[other][1], g["child"][1]) for g in grades]
        delta = difference(arms[other]["total"], arms["child"]["total"])
        paired[other] = dict(delta=delta, delta_hits=delta["microhits"]/1e6,
                             brier_reduction=delta["error_reduction"]/(base["n"]*10**10),
                             gained_microhits=sum(max(0, d["microhits"]) for d in deltas),
                             lost_microhits=sum(max(0, -d["microhits"]) for d in deltas),
                             cases=deltas, wins=sum(min(d.values()) > 0 for d in deltas),
                             losses=sum(max(d.values()) < 0 for d in deltas))
    return dict(start=base, arms=arms, paired=paired)


def improves(a, b):
    """Both observations positive. Compare ratios by cross multiplication."""
    if min(*a["gain"].values(), *b["gain"].values()) <= 0:
        return False
    left = b["gain"]["microhits"]*a["work"]["units"]
    right = a["gain"]["microhits"]*b["work"]["units"]
    return (left > right and left*a["cases"] > right*b["cases"] and
            left*a["total"]["n"] > right*b["total"]["n"])


def gates(rounds, searches):
    require(len(rounds) == len(searches) == 3, "incomplete chain")
    previous = rounds[0]["arms"]["parent"]
    parent, ancestor = ROOT, digest(ROOT)
    intact = True
    for gen, (report, search) in enumerate(zip(rounds, searches, strict=True), 1):
        require(search["parent"] == parent and search["ancestor"] == ancestor and
                search["generation"] == gen and search["child"] == search["trials"][search["pick"]]["rule"],
                "spliced editor")
        arms = report["arms"]
        child = arms["child"]
        checks = dict(changed=search["child"] != parent, prior_chain=intact,
                      successive_efficiency=improves(previous, child),
                      paired_efficiency=improves(arms["parent"], child))
        for other, result in report["paired"].items():
            checks[other+"_strict"] = min(result["delta"].values()) > 0
            checks[other+"_no_case_regression"] = all(min(d.values()) >= 0 for d in result["cases"])
        intact = all(checks.values())
        report.update(checks=checks, hold=not intact)
        previous, parent, ancestor = child, search["child"], digest(search)


def execute(verify=None, expected=None):
    require((verify is None) == (expected is None), "replay requires an external seal")
    provenance = sources()
    book = c["Receipts"](verify, expected, PREFIX)
    print(book.path, flush=True)
    book.emit("plan", dict(policy=POLICY, inputs=provenance))
    groups = hotel["booking"]["load"]()
    pending = predict(book, c["masked"](groups))
    require(len(pending) == 3 and all(len(rows) == 4 for _, rows in pending), "incomplete freeze")
    require(sources() == provenance, "input drift before freeze")
    freeze = book.checkpoint()
    book.emit("freeze", freeze)
    print("prediction freeze", freeze, flush=True)
    reports, all_grades = [], []
    for search, rows in pending:
        grades = [c["grade"](groups, case, predictions) for _, case, predictions in rows]
        all_grades.append(grades)
        reports.append(summarize(search, rows, grades))
    gates(reports, [search for search, _ in pending])
    require([sum(r["start"][k] for r in reports) for k in ("n", "slots")] == [14102, 1391],
            "wrong development population")
    book.emit("results", dict(freeze=freeze, rounds=reports, grades=all_grades,
                              independent=False, production_authorized=False,
                              actual_compute_microdollars=None, accepted_generations=0))
    require(sources() == provenance, "input drift during grading")
    seal = book.seal()
    print("verified" if verify else "sealed", seal, flush=True)
    for i, report in enumerate(reports, 1):
        print("G", i, "hold", report["hold"], "vs parent", report["paired"]["parent"]["delta"])
    return book.path, seal


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    cli.add_argument("--verify", type=Path)
    cli.add_argument("--expect-seal")
    args = cli.parse_args()
    try:
        execute(args.verify, args.expect_seal)
    except (ValueError, OSError, KeyError, subprocess.SubprocessError) as exc:
        cli.error(str(exc))
