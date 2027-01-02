"""Synthetic controls and an optional audit of all sealed contrast cases."""
import argparse
from fractions import Fraction
from importlib.util import module_from_spec, spec_from_file_location
import json
from pathlib import Path
import runpy
import unittest
from unittest.mock import Mock, patch

spec = spec_from_file_location("hotel_contrast", Path(__file__).with_name("hotel_contrast.py"))
t = module_from_spec(spec)
spec.loader.exec_module(t)
RUN = SEAL = None


class Protocol(unittest.TestCase):
    def test_worker_and_private_callers(self):
        generate = runpy.run_path(str(t.REVIEW))["generate"]
        measure, lock = t.contrast_editor(generate)
        private = measure.__globals__["editor"]
        self.assertIs(private, lock.__globals__["editor"])
        self.assertIs(private["contest"].__globals__["call"], private["call"])
        self.assertIs(t.editor["contest"].__globals__["call"], t.editor["call"])
        self.assertIs(t.learning["lock"].__globals__["editor"], t.editor)
        diagnosis = [[[0, 0] for _ in range(6)] for _ in range(2)]
        diagnosis[1][1][1] = -1
        diagnosis[0][4][0] = -2
        for op in range(5):
            job = dict(kind="Generate", rule=[op]*6, diagnosis=diagnosis)
            new, old = private["call"](**job), t.editor["call"](**job)
            self.assertEqual(new == old, op in (0, 1, 4))
            if op == 2:
                self.assertEqual([new[i][i] for i in range(3)], [[1, 2, 3], [1, 2, 1], [2, 2, 3]])
            if op == 3:
                self.assertEqual([new[i][i] for i in range(3)], [[1, 0, 1], [2, 0, 3], [1, 0, 1]])
        bad, _ = t.contrast_editor(lambda *_: [])
        with self.assertRaisesRegex(ValueError, "NOX"):
            bad.__globals__["editor"]["call"](**job)

    def test_eligibility_before_cap(self):
        bank = dict(start=t.ZERO, early=[[[0, 0], [5, 5], [1, 1], [0, 0], [0, 0]] for _ in range(6)],
                    late=[[[0, 0], [1, 1], [0, -1], [0, 0], [0, 0]] for _ in range(6)])
        bank["early"][0][0] = bank["late"][0][0] = [1, 1]
        bank["late"][1][1] = [-1, 1]
        decision = t.learning["revise"](t.FIXED, bank)
        self.assertEqual(t.eligible(bank, decision), [[i, 1] for i in range(2, 6)])
        self.assertEqual(decision["changes"], [2, 3])

    def test_queue_tie_split_and_score_only_change(self):
        groups = [0]*10+[1]*20
        a = [9, 9]+[0]*8+[9, 8, 8]+[0]*17
        b = [8, 9]+[0]*8+[10, 7, 7]+[0]*17
        before, after = t.queue(groups, a), t.queue(groups, b)
        self.assertEqual(before[:2], [Fraction(1, 2)]*2)
        self.assertEqual(after[:2], [0, 1])
        self.assertEqual(before[10:], after[10:])
        self.assertEqual(sum(after), 3)
        grade = t.c["p"]["t"]["api"]["review"].grade
        for scores, weights in ((a, before), (b, after)):
            for i, weight in enumerate(weights):
                labels = [int(j == i) for j in range(len(scores))]
                self.assertEqual(grade(groups, labels, scores)["hits_micro"], int(weight*10**6))

    def test_veto_hides_generator_change(self):
        def receipt(j):
            return dict(rule=[j], seeds=[j], review=dict(veto=True, raw=dict(
                decisions=dict(joint=dict(child=[j])))))
        scores = list(range(10))
        delta = t.changes([0]*10, [0], receipt(1), receipt(2), scores, scores)
        self.assertTrue(delta["generator"])
        self.assertFalse(delta["program"] or delta["queue"])
        with self.assertRaisesRegex(ValueError, "paired fit"):
            t.changes([0]*10, [0], receipt(1), receipt(2), scores, scores[::-1])

    def test_all_targets_masked_and_freeze_before_reference_grades(self):
        booking = t.c["hotel"]["booking"]
        row = booking["Booking"](1, "", 0, 0, (), 1)
        groups = {m: [row] for months in t.MONTHS.values() for m in months}
        book = Mock()
        events = []
        book.emit.side_effect = lambda key, data: events.append(key)

        def predict(journal, masked, generate):
            self.assertEqual(len(masked), 6)
            self.assertTrue(all(data[0].label is None for data in masked.values()))
            return [], [], None

        def grading(original, *_):
            self.assertIs(original, groups)
            self.assertEqual(events, ["plan", "freeze"])
            book.checkpoint.assert_called_once()
            raise StopIteration

        with patch("builtins.print"), patch.dict(booking, load=lambda: groups), \
                patch.dict(t.c, Receipts=lambda *_: book), patch.object(t, "predict", predict), \
                patch.object(t, "check_reference", grading), self.assertRaises(StopIteration):
            t.execute()

    def test_incomplete_prediction_and_unpinned_replay_fail(self):
        with self.assertRaisesRegex(ValueError, "external seal"):
            t.execute(t.c["TARGET"]/"hotel-contrast.fake")
        with patch.dict(t.learning, predict=lambda *_: []), self.assertRaisesRegex(ValueError, "incomplete"):
            t.predict(Mock(hashes={"reference-plan.json": "plan"}), {}, Mock())


class Evidence(unittest.TestCase):
    def test_matched_receipts(self):
        if RUN is None:
            self.skipTest("supply a sealed run")
        with self.assertRaises(ValueError):
            t.c["Receipts"](RUN, "0"*64, t.PREFIX)
        book = t.c["Receipts"](RUN, SEAL, t.PREFIX)
        files = {name: json.loads(book.read(name)) for name in book.manifest}
        reference = {k.removeprefix("reference-"): v for k, v in book.manifest.items()
                     if k.startswith("reference-")}
        self.assertEqual(t.digest(reference), t.ANCHORS["seal"])
        self.assertEqual(reference["results.json"], t.ANCHORS["results"])
        self.assertEqual(files["reference-freeze.json"], t.ANCHORS["freeze"])
        self.assertEqual(files["plan.json"]["inputs"], t.sources())
        results = files["results.json"]
        freeze = t.digest({k: v for k, v in book.manifest.items()
                           if k not in ("freeze.json", "results.json", "reference-results.json")})
        self.assertEqual(results["freeze"], files["freeze.json"])
        self.assertEqual(results["freeze"], freeze)
        self.assertFalse(results["accepted_generations"] or results["production_authorized"])
        cases = []
        for gen in (1, 2, 3):
            for panel, h in t.KEYS:
                name = f"g{gen}-{panel}-{h}.json"
                case = files[name]
                cases.append(case)
                self.assertEqual(case["start"]["rule"], t.ZERO)
                self.assertEqual(case["query"], files["reference-"+name]["query"])
                for field in ("acquisition", "review", "evaluation", "matched_units"):
                    self.assertEqual(case["arms"]["legacy"]["work"][field],
                                     case["arms"]["contrast"]["work"][field])
                for arm in t.ARMS:
                    item = case["arms"][arm]
                    bank = item["bank"]
                    self.assertEqual(bank["start"], t.ZERO)
                    self.assertEqual(item["prior"], case["start"]["lock"])
                    self.assertEqual(item["editor"], t.FIXED)
                    self.assertEqual(item["decision"], t.learning["revise"](t.FIXED, bank))
                    self.assertEqual(item["eligible"], t.eligible(bank, item["decision"]))
                    self.assertEqual([x[2] for x in bank["costs"]], [1, 1]+[8, 8, 8, 7]*2)
                    self.assertEqual(len(item["outputs"]["locks"]), 30)
                    self.assertEqual(item["outputs"]["paired"],
                                     len(set(map(tuple, item["outputs"]["locks"]))))
                    self.assertEqual(item["work"]["candidates"], 52)
                    for receipt in (case["start"], item["receipt"]):
                        self.assertEqual(receipt["seeds"],
                                         [bank["seeds"][5*i+j] for i, j in enumerate(receipt["rule"])])
                        self.assertEqual([x[2] for x in receipt["review"]["raw"]["costs"]],
                                         [1, 1, 7, 8, 7, 8])
        self.assertEqual(t.summarize(cases, results["grades"]), results["total"])
        # Query, full frozen contest and grade from hotel-hl-controls.znhtb7d5,
        # checked against both pinned panel digests in test_hotel_compare.py.
        frozen = [[case["query"], case["start"], grade["legacy"][0]]
                  for case, grade in zip(cases, results["grades"], strict=True)]
        self.assertEqual(t.digest(frozen),
                         "289173f423314c1e39e64ac56c66544dd5fbf912698b8584a6990ba02888d155")

    def test_new_operations_through_execution(self):
        if RUN is None:
            self.skipTest("supply a sealed run")
        book = t.c["Receipts"](RUN, SEAL, t.PREFIX)
        new_outputs = screened = eligible = selected = executed = 0
        for gen in (1, 2, 3):
            for panel, h in t.KEYS:
                case = json.loads(book.read(f"g{gen}-{panel}-{h}.json"))
                old, new = (case["arms"][name] for name in t.ARMS)
                new_outputs += len(set(map(tuple, new["outputs"]["locks"])) -
                                   set(map(tuple, old["outputs"]["locks"])))
                decision = new["decision"]
                screened += sum(j in (2, 3) for row in decision["shortlist"] for j in row)
                eligible += sum(j in (2, 3) for _, j in new["eligible"])
                for i, j in enumerate(decision["offspring"]):
                    if j in (2, 3):
                        selected += 1
                        executed += new["executed"][i] == new["receipt"]["seeds"][i][i]
        self.assertEqual((new_outputs, screened, eligible, selected, executed),
                         (144, 71, 2, 2, 0))


if __name__ == "__main__":
    cli = argparse.ArgumentParser(add_help=False)
    cli.add_argument("--verify", type=Path)
    cli.add_argument("--expect-seal")
    args, rest = cli.parse_known_args()
    RUN, SEAL = args.verify, args.expect_seal
    if (RUN is None) != (SEAL is None):
        cli.error("provide a run and its seal")
    unittest.main(argv=[__file__, *rest])
