"""Paired, reset FIXED hotel generators with a separate historical replay."""
import argparse
from fractions import Fraction
from itertools import groupby
from pathlib import Path
import runpy
import subprocess
from types import FunctionType

HERE = Path(__file__).resolve()
learning = runpy.run_path(str(HERE.with_name("hotel_learning.py")))
c, editor, require, digest, sha, FIXED, ZERO, KEYS, MONTHS = (
    learning[k] for k in ("c", "editor", "require", "digest", "sha", "FIXED", "ZERO", "KEYS", "MONTHS"))
WORKER = editor["worker"].with_name("kee-stage-contrast")
SOURCE = c["p"]["kee"] / "src/bin/kee-stage-contrast.rs"
REVIEW = c["p"]["reviewer"].with_name("stage_contrast_review.py")
ARMS = ("legacy", "contrast")
PREFIX = "hotel-contrast."
ANCHORS = dict(freeze="b4cd00d50195842500fcb004ae7f25989a496f462b04fc3aa7167f198d966a09",
               results="3a085a3144dc6793b054f63b7fe2464cbcb2366c5e49dc52e0dd42a6d58b2b43",
               seal="65b4d1dc2fded4c731ab7d36de1fc88caedcdc7926b859dea1e9675e24cee006")
POLICY = dict(protocol="hotel-contrast-1", arms=ARMS, months=MONTHS, keys=KEYS,
              editor=FIXED, start=ZERO, inheritance="reset both to zero on every case",
              practice="30 seeds twice", contests="start and offspring, 6 singles + 8 pairs twice",
              queue="top tenth per booking week with fractional cutoff ties",
              reference=ANCHORS, promotion=False)


def sources():
    inputs = learning["sources"]()
    for path in (HERE, WORKER, SOURCE, REVIEW):
        inputs["files"][str(path.relative_to(HERE.parents[2]))] = sha(path)
    return inputs


def bind(fn, **overrides):
    """run_path returns a copy. Bind the actual callers without global mutation."""
    return FunctionType(fn.__code__, dict(fn.__globals__, **overrides), fn.__name__,
                        fn.__defaults__, fn.__closure__)


def contrast_editor(generate):
    rust = bind(editor["call"], worker=WORKER)

    def checked(*, kind, rule, diagnosis):
        require(kind == "Generate", "contrast is Generate-only")
        seeds = rust(kind=kind, rule=rule, diagnosis=diagnosis)
        require(digest(seeds) == digest(generate(rule, diagnosis)), "NOX generation mismatch")
        return seeds

    private = dict(editor, call=checked, contest=bind(editor["contest"], call=checked))
    return bind(learning["measure"], editor=private), bind(learning["lock"], editor=private)


def queue(groups, scores):
    """In query order, each booking's exact share of a review slot."""
    weights = []
    for _, stream in groupby(zip(groups, scores, strict=True), key=lambda row: row[0]):
        values = [v for _, v in stream]
        slots = len(values)//10
        require(slots > 0, "empty review bin")
        cutoff = sorted(values, reverse=True)[slots-1]
        share = Fraction(slots-sum(v > cutoff for v in values), values.count(cutoff))
        weights.extend(share if v == cutoff else int(v > cutoff) for v in values)
    return weights


def executed(receipt, learner):
    review = receipt["review"]
    return learner if review["veto"] else review["raw"]["decisions"]["joint"]["child"]


def changes(groups, learner, left, right, a, b):
    wa, wb = queue(groups, a), queue(groups, b)
    mass = sum((max(0, y-x) for x, y in zip(wa, wb, strict=True)), Fraction())
    changed = sum(x != y for x, y in zip(a, b, strict=True))
    program = executed(left, learner) != executed(right, learner)
    require((program or not changed) and sum(wa) == sum(wb), "inconsistent paired fit")
    return dict(ids=left["rule"] != right["rule"], generator=left["seeds"] != right["seeds"],
                program=program, predictions=bool(changed), scores_changed=changed,
                queue=bool(mass), weights_changed=sum(x != y for x, y in zip(wa, wb, strict=True)),
                fractional_rows=[sum(0 < w < 1 for w in weights) for weights in (wa, wb)],
                slots_moved=str(mass))


def eligible(bank, decision):
    """Audit the screened alternatives before the two-stage cap. Never select here."""
    edits = []
    for i, chosen in enumerate(decision["shortlist"]):
        early, late = bank["early"][i], bank["late"][i]
        old = bank["start"][i]
        require(len(set(chosen)) == len(chosen) == 2 and old not in chosen, "wrong shortlist")
        if min(early[old]+late[old]) > 0:
            continue
        for j in chosen:
            if all(late[j][k] >= late[old][k] and
                   early[j][k]+late[j][k] > early[old][k]+late[old][k] for k in (0, 1)):
                edits.append([i, j])
    require(all([i, decision["offspring"][i]] in edits for i in decision["changes"]) and
            len(decision["changes"]) == min(2, len({i for i, _ in edits})), "eligibility mismatch")
    return edits


def outputs(lane, bank):
    # Read the exact local fit batches just measured by screen_readout.measure.
    batch = [lane.parent, *bank["seeds"]]
    locks = []
    for period in (2, 3):
        stages = [s for j in range(0, len(batch), 8)
                  for s in lane.cache[period, digest(batch[j:j+8])]]
        require(len(stages) == 31, "incomplete practice outputs")
        locks.append([digest(s[-1]) for s in stages[1:]])
    pairs = list(zip(*locks, strict=True))
    return dict(locks=pairs, programs=len(set(map(digest, bank["seeds"]))),
                early=len(set(locks[0])), late=len(set(locks[1])), paired=len(set(pairs)))


def paired_case(lane, idx, original, measure, lock):
    # Legacy measurements are independent of the rule. Reset only its selection input.
    banks = dict(legacy=dict(original, start=ZERO), contrast=measure(lane, ZERO))
    records, predictions, starts = {}, {}, []
    for name, run in zip(ARMS, (learning["lock"], lock), strict=True):
        bank = banks[name]
        case, values = run(lane, idx, bank, {name: FIXED})
        starts.append(case["start"])
        record = records[name] = case["arms"][name]
        predictions[name] = values[name]
        record.update(bank=bank, outputs=outputs(lane, bank),
                      eligible=eligible(bank, record["decision"]),
                      executed=executed(record["receipt"], lane.parent),
                      work=learning["work"]([(bank, case, values)], name, {}))
    require(starts[0] == starts[1] and predictions["legacy"][0] == predictions["contrast"][0],
            "unequal starting contest")
    require(banks["legacy"]["diagnosis"] == banks["contrast"]["diagnosis"] and
            all(banks["legacy"]["seeds"][i] == banks["contrast"]["seeds"][i]
                for i in range(30) if i % 5 in (0, 1, 4)), "shared operation drift")
    groups = [row[0] for row in lane.data[4]]
    for name in ARMS:
        record = records[name]
        record["vs_start"] = changes(groups, lane.parent, starts[0], record["receipt"],
                                     *predictions[name])
    delta = changes(groups, lane.parent, *(records[k]["receipt"] for k in ARMS),
                    *(predictions[k][1] for k in ARMS))
    return dict(idx=idx, months=lane.months, query=digest(lane.data[4]), learner=lane.parent,
                start=starts[0], arms=records, paired=delta), predictions


class Reference:
    """Rebuild the original manifest under separate names, without reading prior grades."""
    def __init__(self, book):
        self.book = book
        self.files = {}

    def emit(self, stem, data):
        self.book.emit("reference-"+stem, data)
        self.files[stem+".json"] = self.book.hashes["reference-"+stem+".json"]


def predict(book, masked, generate):
    reference = Reference(book)
    reference.emit("plan", dict(policy=learning["POLICY"], inputs=learning["sources"]()))
    measure, lock = contrast_editor(generate)
    pending = []

    def capture(lane, idx, bank, rules):
        historical, values = learning["lock"](lane, idx, bank, rules)
        gen, pos = divmod(len(pending), len(KEYS))
        panel, h = KEYS[pos]
        require(idx == 2*gen+h and lane.months[4] == MONTHS[panel][gen] and lane.q == h+1,
                "case order mismatch")
        case, scores = paired_case(lane, idx, bank, measure, lock)
        require(case["query"] == historical["query"] and case["learner"] == historical["learner"],
                "reference mismatch")
        book.emit(f"g{gen+1}-{panel}-{h}", case)
        pending.append((case, scores))
        print("paired", gen+1, panel, h, flush=True)
        return historical, values

    history = bind(learning["predict"], lock=capture)(reference, masked)
    require(len(pending) == 12 and len(history) == 3 and all(len(rows) == 4 for _, rows in history),
            "incomplete freeze")
    require(digest(reference.files) == ANCHORS["freeze"], "historical prediction drift")
    reference.emit("freeze", ANCHORS["freeze"])
    return pending, history, reference


def check_reference(groups, history, reference):
    reports, grades = [], []
    for search, rows in history:
        grades.append([c["grade"](groups, case, scores) for _, case, scores in rows])
        reports.append(learning["summarize"](search, rows, grades[-1]))
    learning["gates"](reports, [search for search, _ in history])
    reference.emit("results", dict(freeze=ANCHORS["freeze"], rounds=reports, grades=grades,
                                   independent=False, production_authorized=False,
                                   actual_compute_microdollars=None, accepted_generations=0))
    require(reference.files["results.json"] == ANCHORS["results"] and
            digest(reference.files) == ANCHORS["seal"], "historical grade drift")


def pool(rows):
    total = {key: sum(row[key] for row in rows) for key in ("n", "slots", "hits_micro", "error")}
    return dict(**total, hits=total["hits_micro"]/1e6, brier=total["error"]/(total["n"]*10**10))


def summarize(cases, grades):
    require(len(cases) == len(grades) > 0 and all(g["legacy"][0] == g["contrast"][0]
                                                for g in grades), "unmatched grades")
    totals = dict(start=pool([g["legacy"][0] for g in grades]))
    for name in ARMS:
        records = [case["arms"][name] for case in cases]
        work = {k: sum(row["work"][k] for row in records) for k in records[0]["work"]}
        totals[name] = dict(pool([g[name][1] for g in grades]), work=work,
                            unique_outputs=sum(r["outputs"]["paired"] for r in records),
                            eligible=sum(len(r["eligible"]) for r in records),
                            selected=sum(len(r["decision"]["changes"]) for r in records))
    deltas = [learning["difference"](g["legacy"][1], g["contrast"][1]) for g in grades]
    counts = {k: sum(case["paired"][k] for case in cases) for k in
              ("ids", "generator", "program", "predictions", "scores_changed", "queue", "weights_changed")}
    moved = sum(Fraction(case["paired"]["slots_moved"]) for case in cases)
    totals["paired"] = dict(**counts, slots_moved=str(moved), cases=deltas,
                            wins=sum(min(d.values()) > 0 for d in deltas),
                            regressions=sum(min(d.values()) < 0 for d in deltas),
                            hit_losses=sum(d["microhits"] < 0 for d in deltas),
                            brier_losses=sum(d["error_reduction"] < 0 for d in deltas))
    return totals


def execute(verify=None, expected=None):
    require((verify is None) == (expected is None), "replay requires an external seal")
    inputs = sources()
    generate = runpy.run_path(str(REVIEW))["generate"]
    book = c["Receipts"](verify, expected, PREFIX)
    print(book.path, flush=True)
    book.emit("plan", dict(policy=POLICY, inputs=inputs))
    groups = c["hotel"]["booking"]["load"]()
    pending, history, reference = predict(book, c["masked"](groups), generate)
    require(sources() == inputs, "source drift before grading")
    freeze = book.checkpoint()
    book.emit("freeze", freeze)
    print("prediction freeze", freeze, flush=True)
    check_reference(groups, history, reference)
    grades = [c["grade"](groups, case, scores) for case, scores in pending]
    cases = [case for case, _ in pending]
    rounds = [summarize(cases[i:i+4], grades[i:i+4]) for i in (0, 4, 8)]
    total = summarize(cases, grades)
    require(all((total[k]["n"], total[k]["slots"]) == (14102, 1391) for k in ("start", *ARMS)),
            "wrong population")
    book.emit("results", dict(freeze=freeze, reference=ANCHORS, grades=grades, rounds=rounds,
                              total=total, independent=False, accepted_generations=0,
                              production_authorized=False))
    require(sources() == inputs, "source drift during grading")
    seal = book.seal()
    print("verified" if verify else "sealed", seal, flush=True)
    print(total)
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
