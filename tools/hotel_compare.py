"""Offline fixed/stall hotel controls and shared frozen evaluation."""
import argparse
import json
import os
from hashlib import sha256
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve()
ROOT = HERE.parents[1]
TARGET = ROOT / "target"
route = runpy.run_path(str(HERE.with_name("route_trial.py")))
panel, q, screen, hotel, p, editor, digest, read = (
    route[k] for k in ("panel", "q", "r", "t", "p", "e", "digest", "read"))
encode = p["encode"]
sha = hotel["sha"]
MONTHS = {"old": hotel["targets"], "extra": panel["months"]}
FACTORY = {"old": hotel["Hotel"], "extra": panel["Panel"]}
CONTROLS = ("frozen", "fixed1", "fixed2", "fixed_stall")
TRIALS = {"controls": CONTROLS, "screen": tuple(screen["arms"]), "route": panel["arms"]}


def require(ok, message):
    if not ok:
        raise ValueError(message)


def fingerprints(*, routing=False):
    # Include transitive runpy sources, separately imported grader and prebuilt workers.
    paths = {HERE, Path(p["t"]["api"]["review"].__file__)}
    def collect(namespace):
        path = Path(namespace["__file__"])
        if path in paths:
            return
        paths.add(path)
        for obj in namespace.values():
            if isinstance(obj, dict) and "__file__" in obj:
                collect(obj)
    collect(route)
    workers = [screen["worker"], editor["worker"], p["t"]["worker"],
               hotel["worker"], hotel["duel"]["worker"]]
    if routing:
        workers.append(route["worker"])
    for worker in workers:
        paths.update([worker, p["kee"] / "src/bin" / (worker.name + ".rs")])
    return {str(path.relative_to(ROOT.parent)): sha(path) for path in sorted(paths)}


def unique_object(items):
    require(len(items) == len(dict(items)), "duplicate JSON key")
    return dict(items)


def regular(path):
    require(path.is_file() and path.resolve() == path, f"expected local file {path}")
    return path


class Receipts:
    """Only access filenames derived by this implementation, including on replay."""

    def __init__(self, verify=None, expected=None, prefix="hotel-hl."):
        require(TARGET.resolve() == TARGET, "target must be local")
        self.hashes = {}
        self.replay = verify is not None
        if self.replay:
            self.path = Path(os.path.abspath(verify))
            require(self.path.parent == TARGET and self.path.name.startswith(prefix)
                    and self.path.resolve() == self.path, "expected a matching run under target/")
            seal = json.loads(self.read("seal.json"), object_pairs_hook=unique_object)
            require(seal["seal"] == expected == digest(seal["files"]), "unexpected seal")
            self.manifest = seal["files"]
        else:
            require(expected is None, "expected seal only applies to replay")
            TARGET.mkdir(exist_ok=True)
            self.path = Path(tempfile.mkdtemp(prefix=prefix, dir=TARGET))

    def read(self, name):
        raw = regular(self.path / name).read_bytes()
        if self.replay and name != "seal.json":
            require(sha256(raw).hexdigest() == self.manifest.get(name), f"tampered {name}")
        return raw

    def record(self, name, raw):
        require(name not in self.hashes, "duplicate receipt")
        if not self.replay:
            with (self.path / name).open("xb") as f:
                f.write(raw)
        require(self.read(name) == raw, f"replay mismatch {name}")
        self.hashes[name] = sha256(raw).hexdigest()

    def emit(self, stem, data):
        self.record(stem + ".json", encode(data) + b"\n")

    def checkpoint(self, final=False):
        for name, expected in self.hashes.items():
            require(sha(regular(self.path / name)) == expected, f"changed {name}")
        if final or not self.replay:
            require({p.name for p in self.path.iterdir()} == self.hashes.keys(),
                    "unexpected receipt files")
        return digest(self.hashes)

    def seal(self):
        seal = self.checkpoint()
        self.emit("seal", dict(files=self.hashes, seal=seal))
        self.checkpoint(final=True)
        return seal


def lock_case(lane, idx, block, plan, rules, history):
    measured, scores, decisions, predictions = {}, {}, {}, {}

    def evaluate(rule):
        key = tuple(rule)
        if key not in scores:
            scores[key] = editor["contest"](lane, rule)
        return scores[key]

    for arm, parents in rules.items():
        parent = child = parents[idx % 2]
        late, costs = [], []
        if arm != "frozen":
            frame, picks = plan[arm]["frame"], plan[arm]["chosen"]
            key = digest([frame, picks])
            if key not in measured:
                measured[key] = screen["observe"](lane, block, frame, picks)
            late, costs = measured[key]
            history[arm].append(dict(frame=frame, late=late))
            child = screen["revise"](frame, late)
        current, values = evaluate(child)
        prior, previous = evaluate(parent)
        predictions[arm] = [previous, values]
        decisions[arm] = dict(late=late, costs=costs, receipt=current, prior=prior["lock"])
        parents[idx % 2] = child
    record = dict(idx=idx, months=lane.months, query=digest(lane.data[4]),
                  selection=digest(plan), arms=decisions)
    return record, predictions


def predict(book, name, groups, arms):
    rules = {arm: [[0]*6, [0]*6] for arm in arms}
    history = {arm: [] for arm in arms}
    pending = []
    for gen, month in enumerate(MONTHS[name], 1):
        lanes = [FACTORY[name](groups, month, h) for h in range(2)]
        require(all(len(row) == 3 for lane in lanes for row in lane.data[4]), "labeled query")
        blocks = [q["early"](lane) for lane in lanes]
        book.emit(f"{name}-r{gen}-early", blocks)
        # Both properties use only earlier generations for Ridge.
        plans = []
        for h, block in enumerate(blocks):
            offers = {}
            for arm in arms:
                if arm != "frozen":
                    frame = dict(early=block["early"], parent=rules[arm][h])
                    offers[arm] = dict(frame=frame, **route["choose"](arm, frame, history[arm]))
            plans.append(offers)
        book.emit(f"{name}-r{gen}-selection", plans)
        for h, plan in enumerate(plans):
            idx = 2*(gen-1) + h
            case, predictions = lock_case(lanes[h], idx, blocks[h], plan, rules, history)
            book.emit(f"{name}-case-{idx}", case)
            pending.append((plan, case, predictions))
        print(name, "locked round", gen, flush=True)
    return pending


def grade(groups, case, predictions):
    month = case["months"][4]
    batch = hotel["build"](groups[month], case["idx"] % 2, month, True)
    require(digest([row[:3] for row in batch]) == case["query"], "query mismatch")
    grades = {}
    for arm, pair in predictions.items():
        record = case["arms"][arm]
        require([digest(x) for x in pair] == [record["prior"], record["receipt"]["lock"]],
                f"{arm} prediction mismatch")
        grades[arm] = [p["t"]["grade"](batch, scores) for scores in pair]
    return grades


def summarize(rows, arms):
    base = [g["frozen"][1] for _, _, g in rows]
    n = sum(v["n"] for v in base)
    result = dict(bookings=n, slots=sum(v["slots"] for v in base), arms={})
    for arm in arms:
        work = hits = error = wins = losses = 0
        for _, case, grades in rows:
            data = case["arms"][arm]
            receipt = data["receipt"]
            work += sum(c[-1] for c in data["costs"] + receipt["review"]["raw"]["costs"]
                        + receipt["evaluation"])
            parent, child = grades[arm]
            hits += child["hits_micro"]
            error += child["error"]
            dh = child["hits_micro"] - parent["hits_micro"]
            de = parent["error"] - child["error"]
            wins += min(dh, de) > 0
            losses += max(dh, de) < 0
        result["arms"][arm] = dict(
            hits=hits/1e6, delta_hits=(hits-sum(v["hits_micro"] for v in base))/1e6,
            brier=error/(n*10**10), brier_reduction=(sum(v["error"] for v in base)-error)/(n*10**10),
            work=work, wins=wins, losses=losses)
    return result


def report(pending, grades, arms):
    combined, panels = [], {}
    for name, items in pending.items():
        rows = [(plan, case, grades[name][i]) for i, (plan, case, _) in enumerate(items)]
        combined.extend(rows)
        rounds = []
        for i in range(0, 6, 2):
            month = rows[i][1]["months"][4]
            rounds.append(dict(month=hotel["booking"]["start"](month).isoformat()[:7],
                               **summarize(rows[i:i+2], arms)))
        panels[name] = dict(rounds=rounds, total=summarize(rows, arms))
    return dict(panels=panels, combined=summarize(combined, arms))


def masked(groups):
    targets = set().union(*MONTHS.values())
    return {m: [x._replace(label=None) for x in rows] if m in targets else rows
            for m, rows in groups.items()}


def execute(verify=None, expected=None, trial="controls"):
    require((verify is None) == (expected is None), "replay requires an external seal")
    arms = TRIALS[trial]
    book = Receipts(verify, expected, f"hotel-hl-{trial}.")
    print(book.path, flush=True)
    routing = trial == "route"
    sources = fingerprints(routing=routing)
    book.emit("plan", dict(protocol="hotel-hl-v1", trial=trial, arms=arms, months=MONTHS,
                           archive=hotel["booking"]["SOURCE"], sources=sources, python=sys.version))
    groups = hotel["booking"]["load"]()
    practice = masked(groups)
    pending = {name: predict(book, name, practice, arms) for name in MONTHS}
    require(sources == fingerprints(routing=routing), "sources changed before freeze")
    freeze = book.checkpoint()
    book.emit("freeze", freeze)
    print("prediction freeze", freeze, flush=True)
    grades = {name: [grade(groups, case, pred) for _, case, pred in items]
              for name, items in pending.items()}
    summary = report(pending, grades, arms)
    totals = summary["combined"]
    require((totals["bookings"], totals["slots"]) == (14102, 1391), "wrong population")
    book.emit("results", dict(freeze=freeze, arms=arms, grades=grades, summary=summary,
                              independent=False, production_authorized=False, accepted_generations=0))
    require(sources == fingerprints(routing=routing), "sources changed during grading")
    seal = book.seal()
    print("verified" if verify else "sealed", seal)
    for arm in arms:
        print(arm, totals["arms"][arm])
    return book.path, seal


def main(trial="controls"):
    cli = argparse.ArgumentParser(description=f"Offline hotel {trial} trial", allow_abbrev=False)
    if trial == "controls":
        cli.add_argument("--controls-only", action="store_true", help="default and only mode")
    cli.add_argument("--verify", type=Path)
    cli.add_argument("--expect-seal")
    args = cli.parse_args()
    try:
        execute(args.verify, args.expect_seal, trial)
    except (ValueError, OSError, KeyError, subprocess.SubprocessError) as exc:
        cli.error(str(exc))


if __name__ == "__main__":
    main()
