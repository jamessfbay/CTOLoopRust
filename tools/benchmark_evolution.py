"""Alternating local benchmarks on the pinned public replay. Emit raw ns samples."""
import json
from time import perf_counter_ns

import meta_evolution as evolution
from meta_evolution import opt, ROOT
import search_replay as replay


def measure(reference, optimized, repeats=20):
    expected = reference()
    if optimized() != expected:
        raise ValueError("warmup outputs differ")
    samples = {"reference": [], "optimized": []}
    jobs = (("reference", reference), ("optimized", optimized))
    for i in range(repeats):
        for name, func in (jobs if i % 2 == 0 else reversed(jobs)):
            start = perf_counter_ns()
            actual = func()
            elapsed = perf_counter_ns() - start
            if actual != expected:
                raise ValueError("timed output drift")
            samples[name].append(elapsed)
    return samples


def full_scan(history, days, parent, candidate):
    seen = list(history)
    fixed, rolling = [], []
    for row, a, b in zip(days, parent, candidate, strict=True):
        kind = row["context"]["workingday"]
        fixed.append(replay.choose(history, days[0]["observed_at"], kind, a, b))
        rolling.append(replay.choose(seen, row["observed_at"], kind, a, b))
        seen.append(row)
    return dict(B=parent, D=candidate, fixed=fixed, rolling=rolling)


def benchmark():
    m = evolution.controller()
    engines = replay.NativeEngines(m)
    plan = m.manifest(m.EXAMPLE, engines.versions)
    panel = m._read_control(ROOT / "PERFIT-Bench/results/meta-bike-v1.json")
    if m._digest(plan) != replay.LOCK or m._digest(panel) != m.EXAMPLE:
        raise ValueError("unexpected reference campaign")
    check = m.permission(engines, plan, None, True)
    check()
    m.validate(panel, engines)
    windows = []
    for start, end in zip(panel["windows"], panel["windows"][1:]):
        history = [r for r in panel["records"] if r["settled_at"] < start]
        days = [r for r in panel["records"] if start <= r["observed_at"] < end]
        arms = m.blind(engines, history, [r["context"] for r in days], None)["submissions"]
        windows.append((history, days, arms["parent"]["choices"], arms["candidate"]["choices"]))

    # Use the identical initial neighborhood for each timing sample.
    rows = evolution.history_slice(windows[0][0], len(windows[0][0]) * 20 // 21)
    def learn(cached):
        return opt.optimize(rows, opt.BASE, set(), cached=cached)

    samples = dict(
        optimizer=measure(lambda: learn(False), lambda: learn(True)),
        selector=measure(lambda: [full_scan(*w) for w in windows],
                         lambda: [replay.replay(*w) for w in windows]))
    check()
    return dict(mode="offline", production_authorized=False, panel=m.EXAMPLE,
                campaign=m._digest(evolution.manifest(m, engines, m.EXAMPLE)),
                scope="Optimizer: first neighborhood, 36 edits over three prior folds. "
                      "Selector: all 350 replay days. Includes native process startup and JSON transport. Excludes audit and journal.",
                timing="ns, one warmup per path, alternating order, compare every output",
                samples_ns=samples)


if __name__ == "__main__":
    print(json.dumps(benchmark(), indent=2))
