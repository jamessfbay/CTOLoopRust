"""Reproducible offline optimizer evolution using the NOX full-feedback contract."""
import argparse
import json
import os
from pathlib import Path
import sqlite3
import sys

if __package__:
    from . import meta_optimizer as opt
    from .search_replay import ROOT, LOCK, NativeEngines
else:
    import meta_optimizer as opt
    from search_replay import ROOT, LOCK, NativeEngines


def controller():
    sys.path.insert(0, str(ROOT / "NOX/tools/operations"))
    try:
        import meta_campaign
        return meta_campaign
    finally:
        sys.path.pop(0)


def manifest(m, engines, panel_pin):
    return dict(schema="optimizer-evolution/v1", panel=panel_pin,
                versions=engines.versions, optimizer=m.pin(Path(opt.__file__)),
                evaluator=m.pin(Path(__file__)), rounds=3, rules=6,
                objective="paired hits at 20/21 parent history or less",
                production_authorized=False)


def fit(history, parent, rejected):
    proposal = opt.optimize(history, parent, rejected)
    child = tuple(proposal["schedule"])
    if (proposal["production_authorized"] is not False
            or any(type(i) is not int for i in child)
            or len(child) != len(parent) or len(set(child)) != opt.BUDGET
            or any(i < 0 or i >= 2 * opt.BUDGET for i in child)
            or sum(x != y for x, y in zip(child, parent)) != 1
            or child in rejected):
        raise ValueError("invalid optimizer edit")
    return proposal


def examples(rows):
    return [dict(context=r["context"], rewards=r["rewards"]) for r in rows]


def history_slice(past, size):
    # KEE uses earlier 28-row folds inside each of our three validation folds.
    if size < opt.MIN_ROWS or size > len(past):
        raise ValueError("not enough settled examples")
    rows = past[-size:]
    for n in range(28, max(opt.FOLDS) + 113, 28):
        if max(r["settled_at"] for r in rows[:-n]) >= rows[-n]["observed_at"]:
            raise ValueError("late settlement in inner training split")
    return examples(rows)


def submit(engines, histories, contexts, schedules):
    queries = [dict(context=c) for c in contexts]
    lessons = {size: engines.learner.propose(rows) for size, rows in histories.items()}
    programs = {arm: opt.compile_rules(lessons[size], policy)
                for arm, (size, policy) in schedules.items()}

    def search(item):
        key = item["case"]
        rows = histories[schedules[key][0]]
        result = engines.learner.search(rows, queries, programs[key])
        return dict(case=key, status="ok", result=result, production_authorized=False)

    jobs = engines.runner.run([dict(case=arm) for arm in schedules], search, workers=2)
    results = {}
    for job in jobs:
        arm = job["case"]
        rows = histories[schedules[arm][0]]
        if (job["status"] != "ok" or not engines.audit.verify(
                rows, contexts, programs[arm], job["result"])):
            raise ValueError("independent recomputation failed")
        results[arm] = job["result"]
    if set(results) != set(schedules):
        raise ValueError("incomplete paired search")
    return dict(programs=programs, submissions=results)


def review(m, engines, days, submissions, proposal):
    checks = {}
    blockers = []
    if proposal["score"] <= proposal["parent_score"]:
        blockers.append("no_inner_gain")
    for arm in ("original", "parent", "matched"):
        pair = dict(parent=submissions[arm], candidate=submissions["candidate"])
        score = m.score(engines, dict(submissions=pair), days)
        checks[arm] = score
        if score["gate"]["decision"] != "replicate":
            blockers.append(arm)
    return checks, blockers


def run(m, engines, panel, plan, db, check):
    check()
    if engines.learner is not opt:
        raise ValueError("native KEE learner required")
    if plan != manifest(m, engines, m._digest(panel)):
        raise ValueError("panel or code does not match plan")
    m.validate(panel, engines)
    db.execute("CREATE TABLE IF NOT EXISTS journal(campaign TEXT,phase TEXT,body TEXT NOT NULL,"
               "PRIMARY KEY(campaign,phase))")
    lock = m._digest(plan)
    previous = m.checkpoint(db, lock, "freeze", plan)
    parent = opt.BASE
    rejected = {parent}  # Never count a return to an earlier program as a new generation.
    generation = streak = 0
    rounds = []
    for i, (start, end) in enumerate(zip(panel["windows"], panel["windows"][1:]), 1):
        check()
        past = [r for r in panel["records"] if r["settled_at"] < start]
        days = [r for r in panel["records"] if start <= r["observed_at"] < end]
        size = len(past)
        for _ in range(generation):
            size = size * 20 // 21
        reduced = size * 20 // 21
        histories = {n: history_slice(past, n) for n in sorted({len(past), size, reduced})}
        proposal = fit(histories[reduced], parent, rejected)
        expected = opt.optimize(histories[reduced], parent, rejected, cached=False)
        if m.canonical(proposal) != m.canonical(expected):
            raise ValueError("optimizer proposal differs from replay")
        child = tuple(proposal["schedule"])
        schedules = dict(original=(len(past), opt.BASE), parent=(size, parent),
                         matched=(reduced, parent), candidate=(reduced, child))
        prediction = submit(engines, histories, [r["context"] for r in days], schedules)
        check()
        blind = m.checkpoint(db, lock, f"blind-{i}", dict(
            previous=previous, cases=m._digest([r["case"] for r in days]),
            inputs=m._digest(past), schedules=schedules, proposal=proposal, **prediction))
        checks, blockers = review(m, engines, days, prediction["submissions"], proposal)
        check()
        row = dict(attempt=i, start=start, end=end, previous=previous, blind=blind,
                   parent=list(parent), proposal=proposal,
                   history={arm: n for arm, (n, _) in schedules.items()},
                   comparisons=checks, blockers=blockers, production_authorized=False)
        rejected.add(child)
        if blockers:
            streak = 0
        else:
            parent = child
            generation += 1
            streak += 1
        row.update(generation=generation, streak=streak, incumbent=list(parent))
        previous = m.checkpoint(db, lock, f"review-{i}", row)
        rounds.append(dict(**row, receipt=previous))
    check()
    if engines.learner is not opt:
        raise ValueError("native KEE learner required")
    if plan != manifest(m, engines, m._digest(panel)):
        raise ValueError("study changed during replay")
    return dict(plan=plan, campaign=lock, rounds=rounds, offline_generations=generation,
                three_consecutive=streak == 3, mode="offline", production_authorized=False,
                l5_verified=False, release="not_requested", public_fixture=plan["panel"] == m.EXAMPLE)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--panel", type=Path, help="external panel, requires explicit grants")
    parser.add_argument("--pin")
    parser.add_argument("--grants", type=Path)
    parser.add_argument("--freeze", action="store_true")
    parser.add_argument("--lock")
    parser.add_argument("--journal", type=Path)
    parser.add_argument("--check", type=Path)
    args = parser.parse_args()
    if os.getenv("NODE_ENV") == "production" or os.getenv("NOX_DEPLOY_LEARNING") == "1":
        parser.error("offline only")
    m = controller()
    engines = NativeEngines(m)
    fixture = args.panel is None
    if fixture and (args.pin or args.grants):
        parser.error("provide --panel for a custom input")
    if not fixture and (not args.pin or (not args.freeze and not args.grants)):
        parser.error("external input requires --pin and review grants")
    if fixture and m._digest(m.manifest(m.EXAMPLE, engines.versions)) != LOCK:
        parser.error("reference implementation changed")
    plan = manifest(m, engines, m.EXAMPLE if fixture else args.pin)
    lock = m._digest(plan)
    if args.freeze:
        print(m.canonical(dict(plan=plan, lock=lock)))
        return
    if args.lock != lock:
        parser.error("supply the reviewed --lock from --freeze")
    check = m.permission(engines, plan, args.grants, fixture)
    check()
    panel = m._read_control(args.panel or ROOT / "PERFIT-Bench/results/meta-bike-v1.json")
    with sqlite3.connect(args.journal or ":memory:") as db:
        result = run(m, engines, panel, plan, db, check)
    if args.check:
        if m.canonical(m._read_control(args.check)) != m.canonical(result):
            parser.error("report does not match replay")
        print("Verified offline replay. No production authority.")
    else:
        print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
