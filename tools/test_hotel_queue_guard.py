"""Focused local checks, including the complete exposed replay."""
from fractions import Fraction
from importlib.util import module_from_spec, spec_from_file_location
from pathlib import Path
import runpy
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

spec = spec_from_file_location("hotel_queue_guard", Path(__file__).with_name("hotel_queue_guard.py"))
q = module_from_spec(spec)
spec.loader.exec_module(q)
inspect_pair = runpy.run_path(str(q.REVIEW))["inspect_pair"]


class Protocol(unittest.TestCase):
    def test_weekly_ties_boundaries_and_unchanged_classes(self):
        groups = [0]*20 + [7]*20 + [2**32-1]*10
        parent = [0]*20 + [100000]*20 + [9, 9]+[0]*8
        child = ([8, 7, 7]+[1]*17)*2 + [4, 4]+[2]*8
        expected = [2, 1, 1]+[0]*17 + [100000, 99999, 99999]+[99998]*17 + parent[-10:]
        inspect = Mock(wraps=inspect_pair)
        scores = q.project(parent, child, groups, inspect)
        self.assertEqual(scores, expected)
        self.assertEqual(q.contrast["queue"](groups, scores)[:3], [1, Fraction(1, 2), Fraction(1, 2)])
        inspect.assert_called_once_with(child, expected, list(map(str, groups)))
        with patch.object(q.subprocess, "check_output", return_value=b"[true]"), \
                self.assertRaisesRegex(ValueError, "Rust projection"):
            q.project(parent, child, groups, inspect)

    def test_invalid_groups(self):
        for groups in ([0]*9, [1]*10+[0]*10, [2**32]*10, [True]*10):
            with self.subTest(groups=groups), self.assertRaises(ValueError):
                q.reference([0]*len(groups), [0]*len(groups), groups)

    def test_rule_order_protection_and_late_regression(self):
        bank = {w: [[[0, 0] for _ in range(5)] for _ in range(6)] for w in ("early", "late")}
        bank["start"] = [0]*6
        for i in range(4):
            bank["early"][i][1] = [5, 5]
        bank["early"][0][0] = bank["late"][0][0] = [1, 1]
        bank["late"][0][1] = [2, 2]
        bank["late"][1][1] = [1, -1]
        bank["early"][2][2] = [5, 5]
        self.assertEqual(q.rules(bank, [0, 0, 2, 0, 0, 0]), [
            (0, 0, 2, 0, 0, 0), (0, 0, 0, 0, 0, 0),
            (0, 0, 1, 1, 0, 0), (0, 0, 2, 1, 0, 0),
            (0, 0, 1, 0, 0, 0), (0, 0, 0, 1, 0, 0)])

    def test_strict_fallback_and_stable_choice(self):
        trials = {0: dict(delta=[[-2, 1], [1, 1]]),
                  1: dict(delta=[[-1, 3], [1, 1]]),   # zero absolute hit gain
                  2: dict(delta=[[4, 4], [0, 2]]),    # worse late hits
                  3: dict(delta=[[4, 1], [1, 1]])}    # equal total error gain
        self.assertEqual(q.choose(trials, 0), 0)
        trials[4] = trials[5] = dict(delta=[[1, 2], [1, 1]])
        self.assertEqual(q.choose(trials, 0), 4)
        self.assertFalse(q.passes([[5, 5], [1, -1]]))
        self.assertFalse(q.passes([[-1, 2], [1, 2]]))
        self.assertTrue(q.passes([[1, 1], [0, 0]]))

    def test_seal_bank_and_source_tamper(self):
        with patch.dict(q.ANCHORS, seal="0"*64), self.assertRaisesRegex(ValueError, "unexpected seal"):
            q.history()
        read = Path.read_bytes

        def tamper(path):
            return read(path) + (b" " if path.name == "g2-practice.json" else b"")

        with patch.object(Path, "read_bytes", tamper), self.assertRaisesRegex(ValueError, "tampered"):
            q.history()
        with patch.dict(q.x, sources=lambda: {}), self.assertRaisesRegex(ValueError, "source drift"):
            q.history()

    def test_packing_and_refit_budget(self):
        _, data = q.history()
        bank = data["g1-practice.json"][1]
        case = data["g1-old-1.json"]
        parent = case["arms"]["parent"]["receipt"]["rule"]
        lane = SimpleNamespace(parent=case["learner"], train={2: [0], 3: [0]})
        rules, crosses, count = q.pack(lane, bank, parent, 10**8)
        self.assertEqual((count, len(rules), len(crosses)), (19, 6, 22))
        self.assertEqual(list(rules)[:2], [tuple(parent), tuple(bank["start"])])
        with self.assertRaisesRegex(ValueError, "anchor"):
            q.pack(lane, bank, parent, 0)
        batch = [[2, 1, 1, 10]]
        receipt = dict(review=dict(raw=dict(costs=batch)), evaluation=batch)
        bill = q.ledger(dict(costs=batch), [receipt]*2, batch*2, batch, batch, batch)
        self.assertTrue(bill["breach"])
        self.assertEqual((bill["fit"], bill["projection_fits"], bill["fixed_control"]), (50, 1, 10))

    def test_masked_prediction_failure_precedes_grading(self):
        months = set().union(*q.x["MONTHS"].values())
        booking = q.c["hotel"]["booking"]
        row = booking["Booking"](1, "", 0, 0, (), 1)
        groups = {m: [row] for m in months}

        def incomplete(masked, data, inspect):
            self.assertEqual(len(masked), 6)
            self.assertTrue(all(rows[0].label is None for rows in masked.values()))
            self.assertNotIn("results.json", data)
            return []

        with patch.dict(booking, load=lambda: groups), patch.object(q, "predict", incomplete), \
                patch.object(q, "grade") as grade, self.assertRaisesRegex(ValueError, "incomplete"):
            q.execute()
        grade.assert_not_called()


class Replay(unittest.TestCase):
    def test_twelve_cases_and_deterministic_pregrade(self):
        result = q.execute()
        self.assertEqual(result["pregrade"], "1675ffefc9c44489a4b61545d69be2ce8b2cab6d39373bceabf478c5ac561e2a")
        self.assertEqual(result["pregrade"], q.execute()["pregrade"])
        self.assertEqual(len(result["cases"]), 12)
        failed = [r for r in result["cases"] if not r["passed"]]
        self.assertEqual([r["case"] for r in failed], [[2, "old", 1], [2, "extra", 1]])
        for row in failed:
            self.assertNotEqual(row["proposed"], row["parent"])
            self.assertEqual(row["selected"], row["parent"])
            self.assertEqual(row["queue"]["score_changes"], 0)
            self.assertEqual(row["work"]["projection_fits"], 4)
        self.assertEqual(result["cases"][-1]["queue"]["moved_slots"], [8, 1])
        self.assertEqual(result["work"]["projection_fits"], 12)
        self.assertEqual(result["work"]["breach"], 0)
        self.assertTrue(result["hold"])
        totals = result["totals"]
        self.assertEqual([totals[k]["hits"] for k in ("parent", "projected", "fixed")],
                         [553.916666, 554.916666, 559.416666])
        self.assertLess(totals["projected"]["brier"], totals["parent"]["brier"])
        self.assertGreater(totals["projected"]["queue_brier"], totals["parent"]["queue_brier"])


if __name__ == "__main__":
    unittest.main()
