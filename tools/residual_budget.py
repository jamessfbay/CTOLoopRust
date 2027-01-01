"""Replay all adaptation stages at a fixed fraction of available development labels."""
import contextlib
from hashlib import sha256
import io
import json
from pathlib import Path
import runpy
import tempfile

HERE = Path(__file__).resolve()
stress = runpy.run_path(str(HERE.with_name("residual_stress.py")))
trial, review, api, check, digest, encode = (stress[k] for k in
    ("trial", "review", "api", "check", "digest", "encode"))
GRID = [(q, i) for q in (1, 2, 3, 4) for i in range(4 if q < 4 else 1)]


def plan():
    return dict(protocol="residual-budget-dev/v1", prior=trial["plan"](), grid=GRID,
                source={p.name: sha256(p.read_bytes()).hexdigest()
                        for p in (HERE, HERE.with_name("residual_stress.py"))},
                modes=["raw", "blend", "guarded"], independent=False)


def sample(train, quarters, offset):
    check((quarters, offset) in GRID)
    return {period: stress["subset"](batch, offset, quarters) for period, batch in train.items()}


def mask(testing):
    return {y: [(week, key, fields) for week, key, fields, _ in rows] for y, rows in testing.items()}


def blend(parent, child, quarters):
    check(type(quarters) is int and 1 <= quarters <= 4)
    return [((4-quarters)*a + quarters*b + 2)//4 for a, b in zip(parent, child, strict=True)]


def guarded(scores):
    # Choose the smoother readout only for simultaneous aggregate practice gains.
    return all(sum(row[k] for row in scores) > 0 for k in ("hit_delta_micro", "error_drop"))


def replay(data, queries, record, q):
    year, idx = record["year"], record["selected"]
    programs = [record["programs"][j] for j in (0, idx)]
    history = []
    for period in (2*year-2, 2*year-1, 2*year):
        annual = period == 2*year
        rows = queries[year] if annual else data[period]
        frame = api["inputs"](api["past"](data, period), rows, [])
        # Independent NumPy implementation of the two selected Rust programs.
        pair = review["fit"](dict(train=frame["train"], queries=frame["queries"], programs=programs))
        parent, raw = [v["stages"][-1] for v in pair]
        smooth = blend(parent, raw, q)
        if not annual:
            grades = [trial["grade"](rows, v) for v in (parent, raw, smooth)]
            history.append((api["review"].contrast(grades[0], grades[1]),
                            api["review"].contrast(grades[1], grades[2])))
    check([sum(a[k] for a, _ in history) for k in ("hit_delta_micro", "error_drop")]
          == record["practice"][idx])
    check([digest(parent), digest(raw)] == [record["fingerprints"][j] for j in (0, idx)])
    use_blend = guarded([b for _, b in history])
    return dict(parent=parent, raw=raw, blend=smooth, guarded=smooth if use_blend else raw), use_blend


def trajectory(data, queries, q, offset):
    journal, timing = [], []
    with contextlib.redirect_stdout(io.StringIO()):
        rounds = trial["campaign"](data, queries, journal, timing)
    pending, selected = [], []
    for r in rounds:
        predictions, decision = replay(data, queries, r, q)
        pending.append(predictions)
        selected.append(decision)
    return dict(q=q, offset=offset, inventory=digest(data), count=sum(map(len, data.values())),
                journal=journal, rounds=rounds, use_blend=selected, locked=digest(pending)), pending


def score(record, pending, testing):
    check(record["locked"] == digest(pending))
    rows = []
    for r, preds in zip(record["rounds"], pending, strict=True):
        year = r["year"]
        grades = {k: trial["grade"](testing[year], v) for k, v in preds.items()}
        deltas = {k: api["review"].contrast(grades["parent"], grades[k])
                  for k in ("raw", "blend", "guarded")}
        rows.append(dict(year=year, edited=r["selected"] != 0, **deltas))
    return rows


def main():
    folder = Path(tempfile.mkdtemp(prefix="budget.", dir=HERE.parents[1]/"target"))
    print(folder, flush=True)

    def save(name, obj):
        with (folder/name).open("xb") as f:
            f.write(encode(obj)+b"\n")

    cfg = plan()
    save("plan.json", cfg)
    train, testing = api["collect"](api["panel"].load(api["base"], api["YEARS"]))
    queries = mask(testing)
    frozen, batches = [], []
    for q, offset in GRID:
        record, pending = trajectory(sample(train, q, offset), queries, q, offset)
        save(f"q{q}-{offset}.json", record)
        print(q, offset, record["count"], [r["selected"] for r in record["rounds"]], flush=True)
        frozen.append(record)
        batches.append(pending)
    check(cfg == plan())
    lock = digest([cfg, frozen])
    save("freeze.json", lock)
    results = [score(r, p, testing) for r, p in zip(frozen, batches, strict=True)]
    save("results.json", dict(frozen=lock, results=results, accepted_generations=0, decision="hold",
                              production_authorized=False, l5_verified=False))
    for i, year in enumerate(api["YEARS"]):
        cells = [result[i] for result in results[:-1]]
        print(year, "edits", sum(c["edited"] for c in cells),
              {m: sum(c[m]["both"] for c in cells) for m in cfg["modes"]})


if __name__ == "__main__":
    main()
