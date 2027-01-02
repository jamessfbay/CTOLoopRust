"""Offline protocol tests. Optionally audit a complete sealed growth run."""
import argparse
from importlib.util import module_from_spec, spec_from_file_location
import json
from pathlib import Path
import unittest
from unittest.mock import Mock, patch

spec = spec_from_file_location("hotel_growth", Path(__file__).with_name("hotel_growth.py"))
g = module_from_spec(spec)
spec.loader.exec_module(g)
RUN = SEAL = None


class Growth(unittest.TestCase):
    def test_stale_uses_all_four_and_global_ids(self):
        parent = [6, 2, 3, 4, 7, 0]
        child = [6, 2, 3, 4, 7, 1]
        frame = dict(parent=[0]*6, early=[[[1, 1], [-1, -1]] for _ in range(6)])
        late = [[[1, 1], None] for _ in range(6)]
        frame["early"][0][0][0] = 0
        frame["early"][1][0][1] = -1
        late[2][0][0] = -1
        late[3][0][1] = 0
        late[5][0][1] = -2
        state = g.inherit(parent, child, frame, late)
        self.assertEqual(state["stale"], [True]*4 + [False, False])
        self.assertEqual(state["parent"], child)
        self.assertEqual(state["gains"][5], [[1, 1], [1, -2]])

    def test_inverse_totals_ties_and_filter(self):
        gains = [[[0, 0], [0, 0]], [[9, 0], [-10, 0]], [[2, -2], [0, 1]],
                 [[3, 0], [0, 0]], [[3, 1], [0, -1]], [[4, 1], [0, 0]]]
        self.assertEqual(g.need(gains), [[4, 1], [5, 1], [3, 5], [1, 1], [1, 1], [0, 0]])
        self.assertEqual(g.top([True]*6, list(map(sum, g.need(gains)))), [2, 1])
        self.assertEqual(g.top([True, False, False, True, True, False], [2, 9, 9, 1, 1, 7]), [0, 3])
        self.assertEqual(g.top([False]*5+[True], [0]*6), [5])

    def test_menu_keeps_grouping_and_incumbent(self):
        self.assertEqual(g.menu([0]*6, []), [list(range(5))]*6)
        self.assertEqual(g.menu([0, 4, 5, 8, 7, 2], [0, 1, 2, 3]), [
            [0, 5, 6, 7, 4], [4, 5, 6, 7, 8], [5, 6, 7, 8, 4],
            [8, 5, 6, 7, 4], [7, 0, 1, 2, 3], [0, 1, 2, 3, 4]])
        self.assertIs(g.contest.__globals__["call"], g.grow)
        self.assertIsNot(g.editor["contest"].__globals__["call"], g.grow)

    def test_rust_revision_mask_and_remap(self):
        menu = g.menu([6, 2, 0, 0, 0, 0], [0])
        early = [[[0, 0], [1, 1], [99, 99], [0, 0], [0, 0]] for _ in range(6)]
        late = [[[0, 0], None, None, None, None] for _ in range(6)]
        late[0][1] = [1, 1]
        late[1] = [None, None, [0, 0], None, None]
        plan = dict(menu=menu, frame=dict(early=early, parent=[0, 2, 0, 0, 0, 0]))
        self.assertEqual(g.revise(plan, late), [5, 2, 0, 0, 0, 0])

    def test_only_measured_growth(self):
        self.assertEqual(g.ARMS, ("frozen", "fixed_stall", "need_fixed"))
        history = dict(parent=[0]*6, gains=[[[0,0],[1,1]]]*6, stale=[True]*6)
        state = {k: dict.fromkeys(g.UPDATES, history) for k in g.KEYS}
        for plan in g.strategies(state).values():
            self.assertEqual(plan["fixed_stall"]["expand"], list(range(6)))
            self.assertEqual(plan["need_fixed"]["expand"], [0, 1])

    def test_labeled_query_stops_before_practice(self):
        lane = Mock(data={4: [(1, 2, (), 1)]})
        with patch.dict(g.compare["FACTORY"], {name: Mock(return_value=lane) for name in g.MONTHS}), \
                patch.object(g, "select") as select, self.assertRaisesRegex(ValueError, "labeled"):
            g.predict(Mock(), {})
        select.assert_not_called()

    def test_external_seal_required(self):
        with self.assertRaisesRegex(ValueError, "external seal"):
            g.execute(g.TARGET/"hotel-growth.missing")

    def test_feedback_and_grade_barriers(self):
        # Stop at entry to the grader. No grades or receipts are written.
        events = []
        book = Mock()
        book.emit.side_effect = lambda key, obj: events.append(key)
        book.checkpoint.return_value = "checkpoint"

        def factory(groups, month, h):
            gen = next(months.index(month) for months in g.MONTHS.values() if month in months)
            self.assertIn(f"r{gen+1}-strategy", events)
            self.assertIsNone(groups[month][0].label)
            return Mock(data={4: [(1, 2, ())]})

        def lock(lane, idx, offers, state):
            self.assertIn(f"r{idx//2+1}-selection", events)
            return {}, {}

        def frozen(*args):
            self.assertEqual(events[-1], "freeze")
            self.assertEqual(sum("-case-" in e for e in events), 12)

        class AtGrade(Exception):
            pass

        def grade(*args):
            frozen()
            raise AtGrade

        booking = g.hotel["booking"]
        row = booking["Booking"](1, "", 0, 0, (), 1)
        groups = {m: [row] for months in g.MONTHS.values() for m in months}
        with patch("builtins.print"), patch.object(g, "inputs", return_value={}), \
                patch.object(g, "Receipts", return_value=book), \
                patch.dict(booking, load=lambda: groups), \
                patch.dict(g.compare["FACTORY"], {name: factory for name in g.MONTHS}), \
                patch.object(g, "select"), patch.object(g, "lock", side_effect=lock), \
                patch.dict(g.compare, grade=grade), self.assertRaises(AtGrade):
            g.execute()


class Evidence(unittest.TestCase):
    def setUp(self):
        if RUN is None:
            self.skipTest("supply --verify and --expect-seal for the recorded-run audit")
        self.book = g.Receipts(RUN, SEAL)

    def read(self, stem):
        return json.loads(self.book.read(stem+".json"))

    def test_freeze_and_ancestry(self):
        with self.assertRaises(ValueError):
            g.Receipts(RUN, "0"*64)
        manifest = self.book.manifest
        self.assertEqual(self.read("freeze"), g.digest({k: v for k, v in manifest.items()
                                                       if k not in ("freeze.json", "results.json")}))
        for gen in range(3):
            strategies = self.read(f"r{gen+1}-strategy")
            selections = self.read(f"r{gen+1}-selection")
            for (name, h), strategy, offers in zip(g.KEYS, strategies, selections, strict=True):
                idx = 2*gen+h
                case = self.read(f"{name}-case-{idx}")
                self.assertEqual(g.digest(offers), case["selection"])
                for arm, plan in offers.items():
                    self.assertFalse({"frame", "block", "late", "query", "label"} & strategy[arm].keys())
                    record = case["arms"][arm]
                    self.assertEqual(record["parent_contest"]["rule"], plan["parent"])
                    if gen:
                        prev = self.read(f"{name}-case-{idx-2}")["arms"][arm]
                        self.assertEqual(plan["parent"], prev["receipt"]["rule"])
                        old = self.read(f"r{gen}-selection")[g.KEYS.index((name, h))][arm]
                        gains = [[old["frame"]["early"][i][j], prev["late"][i][j]]
                                 for i, j in enumerate(old["frame"]["parent"])]
                        self.assertEqual(plan["gains"], gains)
                        self.assertEqual(plan["stale"], [min(a+b) <= 0 and x == y for (a,b),x,y
                                         in zip(gains, old["parent"], plan["parent"])])
                    else:
                        self.assertEqual(plan["parent"], [0]*6)
                        self.assertEqual(plan["chosen"], [[1, 2, 3, 4]]*6)
                    for i, j in enumerate(plan["frame"]["parent"]):
                        self.assertEqual(plan["menu"][i][j], plan["parent"][i])
                        self.assertEqual({k for k, x in enumerate(record["late"][i]) if x is not None},
                                         {j, *plan["chosen"][i]})

if __name__ == "__main__":
    cli = argparse.ArgumentParser(add_help=False)
    cli.add_argument("--verify", type=Path)
    cli.add_argument("--expect-seal")
    args, rest = cli.parse_known_args()
    RUN, SEAL = args.verify, args.expect_seal
    if (RUN is None) != (SEAL is None):
        cli.error("provide both a run and its external seal")
    unittest.main(argv=[__file__, *rest])
