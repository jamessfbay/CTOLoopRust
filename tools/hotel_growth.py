"""Three rounds of hotel search growth using only measured practice gains."""
import argparse
from pathlib import Path
import runpy
import subprocess
import sys
from types import FunctionType

HERE = Path(__file__).resolve()
compare = runpy.run_path(str(HERE.with_name("hotel_compare.py")))
(TARGET, q, screen, route, hotel, require, digest, sha, MONTHS, editor) = (
    compare[k] for k in ("TARGET", "q", "screen", "route", "hotel", "require",
                         "digest", "sha", "MONTHS", "editor"))
HOTELS = hotel["booking"]["HOTELS"]
GROW = editor["worker"].with_name("kee-stage-growth")
GROW_SRC = compare["p"]["kee"] / "src/bin/kee-stage-growth.rs"
STAGES = range(6)
KEYS = [(name, h) for name in MONTHS for h in range(2)]
UPDATES = ("fixed_stall", "need_fixed")
ARMS = ("frozen", *UPDATES)
POLICY = dict(
    protocol="hotel-growth-hl-v1", arms=ARMS, initial=[0]*6, cold="all four challengers",
    stale="unchanged global ID and minimum previous incumbent gain <= 0",
    growth="all stale for fixed_stall, top two stale for need_fixed",
    preserve="replace last with 4 if expanded and 4 missing",
    need="count strictly larger two-window totals per metric across six previous incumbents",
    need_fixed="descending sum of need ranks",
    tie="lower index", downstream="fixed1 unless stalled, then fixed2",
    feedback="both panels plan before late, then masked Revise, global IDs and contest")


def inputs():
    sources = compare["fingerprints"]()
    for path in (HERE, GROW, GROW_SRC):
        sources[str(path.relative_to(HERE.parents[2]))] = sha(path)
    return dict(sources=sources, archive=hotel["booking"]["SOURCE"], python=sys.version)


def bind(fn, **overrides):
    """Reuse a function with private globals. Never patch the imported workers."""
    return FunctionType(fn.__code__, dict(fn.__globals__, **overrides), fn.__name__,
                        fn.__defaults__, fn.__closure__)


grow = bind(editor["call"], worker=GROW)
contest = bind(editor["contest"], call=grow)


class Receipts(compare["Receipts"]):
    def __init__(self, verify=None, expected=None):
        super().__init__(verify, expected, "hotel-growth-hl.")


def check_pairs(rows, count):
    require(type(rows) is list and len(rows) == count and all(
        type(pair) is list and len(pair) == 2 and
        all(type(x) is int for x in pair) for pair in rows), "expected integer gain pairs")


def inherit(parent, child, frame, late):
    """Retain only the prior incumbent's two windows, even on a changed stage."""
    gains, stale = [], []
    for i, j in enumerate(frame["parent"]):
        windows = [frame["early"][i][j], late[i][j]]
        check_pairs(windows, 2)
        gains.append(windows)
        stale.append(child[i] == parent[i] and min(*windows[0], *windows[1]) <= 0)
    return dict(parent=child, gains=gains, stale=stale)


def need(gains):
    require(type(gains) is list and len(gains) == 6, "expected six prior incumbents")
    for windows in gains:
        check_pairs(windows, 2)
    totals = [[a+b for a, b in zip(*windows)] for windows in gains]
    return [[sum(y[k] > x[k] for y in totals) for k in (0, 1)] for x in totals]


def top(stale, scores):
    return sorted((i for i in STAGES if stale[i]), key=lambda i: (-scores[i], i))[:2]


def strategies(state):
    plans = {}
    for key in KEYS:
        plans[key] = {}
        for arm in UPDATES:
            plan = plans[key][arm] = state[key][arm].copy()
            stale = plan["stale"]
            plan["expand"] = [i for i in STAGES if stale[i]]
            if any(stale) and arm == "need_fixed":
                plan["ranks"] = need(plan["gains"])
                plan["expand"] = top(stale, list(map(sum, plan["ranks"])))
    return plans


def menu(parent, expanded):
    flags = [i in expanded for i in STAGES]
    rows = grow(kind="Menu", parent=parent, stale=flags)
    for i, row in enumerate(rows):
        if flags[i] and 4 not in row:
            row[-1] = 4
        require(parent[i] in row and len(set(row)) == len(row) == 5, "invalid menu")
    return rows


def early(lane, rows):
    diagnosis = editor["diagnosis"](lane)
    columns = [grow(kind="Generate", rule=ids, diagnosis=diagnosis)
               for ids in zip(*rows, strict=True)]
    seeds = [seed for stage in zip(*columns, strict=True) for seed in stage]
    require(len(set(map(digest, seeds))) == 30, "duplicate seed")
    scores = q["measure"](lane, 2, seeds)
    return dict(diagnosis=diagnosis, seeds=seeds, costs=lane.costs.copy(),
                early=[scores[j:j+5] for j in range(0, 30, 5)])


def select(lanes, plans, cold):
    for key, lane in lanes.items():
        cache = {}
        for plan in plans[key].values():
            rows = menu(plan["parent"], plan["expand"])
            tag = digest(rows)
            if tag not in cache:
                cache[tag] = early(lane, rows)
            block = cache[tag]
            frame = dict(parent=[rows[i].index(plan["parent"][i]) for i in STAGES],
                         early=block["early"])
            plan.update(menu=rows, block=block, frame=frame)
            reply = route["all_challengers" if cold else "fixed_stall"](frame)
            plan.update(chosen=reply["chosen"], stalls=reply.get("stalls", []))


def observe(lane, plan):
    block, frame = plan["block"], plan["frame"]
    ids = [(i, j) for i, old in enumerate(frame["parent"])
           for j in sorted([old, *plan["chosen"][i]])]
    require(len(ids) == len(set(ids)), "duplicate late request")
    lane.costs = []
    gains = q["measure"](lane, 3, [block["seeds"][5*i+j] for i, j in ids])
    late = [[None]*5 for i in STAGES]
    for (i, j), pair in zip(ids, gains, strict=True):
        late[i][j] = pair
    return late, block["costs"] + lane.costs


def revise(plan, late):
    local = screen["revise"](plan["frame"], late)
    require(all(late[i][j] is not None for i, j in enumerate(local)), "unobserved edit")
    return [plan["menu"][i][j] for i, j in enumerate(local)]


def lock(lane, idx, offers, state):
    contests, measured, decisions, predictions = {}, {}, {}, {}

    def evaluate(rule):
        if tuple(rule) not in contests:
            contests[tuple(rule)] = contest(lane, rule)
        return contests[tuple(rule)]

    for arm in ARMS:
        parent = child = state[arm]["parent"]
        late, costs = [], []
        if arm != "frozen":
            plan = offers[arm]
            require(parent == plan["parent"], "inheritance mismatch")
            key = digest([plan["menu"], plan["frame"], plan["chosen"]])
            if key not in measured:
                measured[key] = observe(lane, plan)
            late, costs = measured[key]
            child = revise(plan, late)
            state[arm] = inherit(parent, child, plan["frame"], late)
        current, values = evaluate(child)
        prior, previous = evaluate(parent)
        decisions[arm] = dict(late=late, costs=costs, receipt=current,
                              prior=prior["lock"], parent_contest=prior)
        predictions[arm] = [previous, values]
    return dict(idx=idx, months=lane.months, query=digest(lane.data[4]),
                selection=digest(offers), arms=decisions), predictions


def predict(book, groups):
    state = {key: {arm: dict(parent=[0]*6, gains=[], stale=[False]*6) for arm in ARMS}
             for key in KEYS}
    pending = {name: [] for name in MONTHS}
    for gen in range(3):
        stem = f"r{gen+1}"
        plans = strategies(state)
        book.emit(stem+"-strategy", [plans[key] for key in KEYS])
        lanes = {key: compare["FACTORY"][name](groups, MONTHS[name][gen], h)
                 for key in KEYS for name, h in [key]}
        require(all(len(row) == 3 for lane in lanes.values() for row in lane.data[4]),
                "labeled target query")
        select(lanes, plans, gen == 0)
        book.emit(stem+"-selection", [plans[key] for key in KEYS])
        for key, lane in lanes.items():
            name, h = key
            idx = gen*2+h
            case, predictions = lock(lane, idx, plans[key], state[key])
            book.emit(f"{name}-case-{idx}", case)
            pending[name].append((plans[key], case, predictions))
            print("locked", name, idx, flush=True)
    return pending


def summary(pending, grades):
    def describe(rows):
        n = sum(g["frozen"][1]["n"] for _, _, g in rows)
        slots = sum(g["frozen"][1]["slots"] for _, _, g in rows)
        arms = {}
        for arm in ARMS:
            hits = error = prior_hits = prior_error = wins = losses = work = 0
            parent_work = 0
            for plan, case, grade in rows:
                record = case["arms"][arm]
                receipt = record["receipt"]
                prior = record["parent_contest"]
                work += sum(x[-1] for x in record["costs"] + receipt["review"]["raw"]["costs"]
                            + receipt["evaluation"])
                parent_work += sum(x[-1] for x in prior["review"]["raw"]["costs"] + prior["evaluation"])
                a, b = grade[arm]
                prior_hits += a["hits_micro"]
                hits += b["hits_micro"]
                prior_error += a["error"]
                error += b["error"]
                dh, de = b["hits_micro"] - a["hits_micro"], a["error"] - b["error"]
                wins += min(dh, de) > 0
                losses += max(dh, de) < 0
            arms[arm] = dict(hits=hits/1e6, brier=error/(n*10**10), work=work,
                             parent_hits=prior_hits/1e6, parent_brier=prior_error/(n*10**10),
                             parent_work=parent_work, delta_hits=(hits-prior_hits)/1e6,
                             error_reduction=prior_error-error, wins=wins, losses=losses)
        return dict(bookings=n, slots=slots, arms=arms)

    panels, combined = {}, []
    for name, items in pending.items():
        rows = [(plan, case, g) for (plan, case, _), g in zip(items, grades[name], strict=True)]
        combined.extend(rows)
        rounds = [dict(month=hotel["booking"]["start"](month).isoformat()[:7],
                       **describe(rows[2*i:2*i+2])) for i, month in enumerate(MONTHS[name])]
        panels[name] = dict(rounds=rounds, total=describe(rows))
    return dict(panels=panels, combined=describe(combined))


def execute(verify=None, expected=None):
    require((verify is None) == (expected is None), "replay requires an external seal")
    provenance = inputs()
    book = Receipts(verify, expected)
    print(book.path, "policy", digest(POLICY), flush=True)
    book.emit("plan", dict(policy=POLICY, policy_hash=digest(POLICY), inputs=provenance,
                           months=MONTHS, hotels=HOTELS, order=KEYS))
    groups = hotel["booking"]["load"]()
    pending = predict(book, compare["masked"](groups))
    require(inputs() == provenance, "input drift before freeze")
    freeze = book.checkpoint()
    book.emit("freeze", freeze)
    print("prediction freeze", freeze, flush=True)
    grades = {name: [compare["grade"](groups, case, pred) for _, case, pred in items]
              for name, items in pending.items()}
    report = summary(pending, grades)
    totals = report["combined"]
    require((totals["bookings"], totals["slots"]) == (14102, 1391), "wrong population")
    book.emit("results", dict(freeze=freeze, summary=report, grades=grades,
                              independent=False, production_authorized=False, accepted_generations=0))
    require(inputs() == provenance, "input drift after grading")
    seal = book.seal()
    print("verified" if verify else "sealed", seal, flush=True)
    for arm, row in totals["arms"].items():
        print(arm, row)
    return book.path, seal


def main():
    cli = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    cli.add_argument("--verify", type=Path, help="recompute and compare all receipts")
    cli.add_argument("--expect-seal", help="independently retained seal, required for replay")
    args = cli.parse_args()
    try:
        execute(args.verify, args.expect_seal)
    except (ValueError, TypeError, KeyError, OSError, OverflowError, RecursionError,
            subprocess.SubprocessError) as exc:
        cli.error(str(exc))


if __name__ == "__main__":
    main()
