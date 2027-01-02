"""Focused synthetic protocol checks and optional sealed hotel evidence audit."""
import argparse
from copy import deepcopy
from importlib.util import module_from_spec, spec_from_file_location
import json
from pathlib import Path
import unittest
from unittest.mock import Mock, patch

spec = spec_from_file_location("hotel_learning", Path(__file__).with_name("hotel_learning.py"))
t = module_from_spec(spec)
spec.loader.exec_module(t)
RUN = SEAL = None


def bank():
    return dict(start=[0]*6, early=[[[0, 0] for j in range(5)] for i in range(6)],
                late=[[[0, 0] for j in range(5)] for i in range(6)])


class Editors(unittest.TestCase):
    def test_rust_priority_tie_and_protection(self):
        data = bank()
        for window in ("early", "late"):
            data[window][0][1:4] = [[2, 5], [4, 2], [4, 2]]
            data[window][1][:2] = [[1, 1], [100, 100]]
        for priority, tie, want in (("hits", "low", 2), ("hits", "high", 3),
                                    ("error", "low", 1)):
            rule = dict(t.ROOT, width=4, priority=priority, tie=tie)
            result = t.revise(rule, data)
            self.assertEqual(result["offspring"], [want, 0, 0, 0, 0, 0])

    def test_extra_veto_and_immutable_late_gate(self):
        data = bank()
        data["early"][0][1] = [-1, 5]
        data["late"][0][1] = [2, 2]
        data["early"][1][1] = [9, 9]
        data["late"][1][1] = [-1, 1]
        self.assertEqual(t.revise(t.ROOT, data)["changes"], [])
        self.assertEqual(t.revise(t.FIXED, data)["changes"], [0])

    def test_strict_mutation_stall_and_widening(self):
        data = bank()
        data["early"][0][1:3] = [[4, 4], [2, 2]]
        data["late"][0][1:3] = [[0, -1], [1, 1]]
        first = t.evolve(t.ROOT, [data], False)
        self.assertEqual(first["child"], dict(t.ROOT, width=2))
        self.assertEqual((first["failed"], first["attempts"]), (4, 5))
        second = t.evolve(first["child"], [data], False)
        self.assertEqual(second["pick"], 0)
        third = t.evolve(second["child"], [data], True)
        self.assertEqual((third["attempts"], third["failed"], third["radius"]), (14, 14, 2))
        self.assertEqual(third["child"], first["child"])

    def test_protect_individual_practice_sources(self):
        # Improved totals cannot purchase a regression on the second source.
        def decide(rule, source):
            gain = [3, 3] if rule == t.ROOT else ([9, 9] if source == 1 else [2, 4])
            return dict(gain=gain)
        with patch.object(t, "revise", side_effect=decide):
            trial = t.evolve(t.ROOT, [1, 2], False)
        self.assertTrue(all(x["strict"] and not x["protected"] for x in trial["trials"][1:]))
        self.assertEqual(trial["pick"], 0)


class Accounting(unittest.TestCase):
    def test_pooled_grades_and_search_work(self):
        def grade(n, hits, error):
            return dict(n=n, slots=1, hits_micro=hits, error=error)

        grades = [{arm: [grade(n, 30, 55), grade(n, 30+delta, 55-delta)]
                   for arm, delta in zip(t.ARMS, (1, 2, 0))} for n in (11, 17)]
        receipt = dict(review=dict(raw=dict(costs=[[2, 4]], decisions=dict(
            joint=dict(take=False, incumbent=None))), veto=False), evaluation=[[4, 5]])
        data = dict(decision=dict(changes=[1]), receipt=receipt)
        case = dict(start=receipt, arms=dict.fromkeys(t.ARMS, data))
        rows = [(dict(costs=[[2, 6]]), case, None)]*2
        search = dict(history_work=15, attempts=1, failed=1, replays=2,
                      trials=[dict(decisions=[dict(changes=[])])]*2)
        r = t.summarize(search, rows, grades)
        self.assertEqual(r["start"], dict(n=28, slots=2, hits_micro=60, error=110))
        arm = r["arms"]["child"]
        self.assertEqual(arm["gain"], dict(microhits=4, error_reduction=4))
        self.assertEqual(r["paired"]["parent"]["wins"], 2)
        w = arm["work"]
        self.assertEqual((w["current_fit"], w["fit"], w["evaluation"]), (48, 63, 20))
        self.assertEqual((w["candidates"], w["rejected"], w["units"]), (153, 151, 216))
        self.assertAlmostEqual(arm["efficiency"]["units"]["hits_per_million_per_case"], 2/216)

    def test_strict_efficiency_and_per_case(self):
        def arm(hits, cost=10, cases=1):
            return dict(gain=dict(microhits=hits, error_reduction=1),
                        cases=cases, total=dict(n=10), work=dict(units=cost))
        self.assertFalse(t.improves(arm(1), arm(2, 20)))
        self.assertFalse(t.improves(arm(1), arm(2, cases=2)))
        self.assertFalse(t.improves(arm(0), arm(2)))
        self.assertTrue(t.improves(arm(1), arm(2)))

    def test_no_restart_or_splicing(self):
        searches, reports = [], []
        parent, ancestor = t.ROOT, t.digest(t.ROOT)
        for i in range(1, 4):
            child = dict(parent, width=[1, 2, 4][i-1])
            search = dict(parent=parent, child=child, ancestor=ancestor, generation=i,
                          trials=[dict(rule=child)], pick=0)
            searches.append(search)
            reports.append(dict(arms=dict.fromkeys(t.ARMS, {}), paired={}))
            parent, ancestor = child, t.digest(search)
        with patch.object(t, "improves", return_value=True):
            t.gates(reports, searches)
            self.assertTrue(all(r["hold"] for r in reports))
            searches[2]["parent"] = t.ROOT
            with self.assertRaisesRegex(ValueError, "spliced"):
                t.gates(reports, searches)


class Isolation(unittest.TestCase):
    def test_labeled_or_immature_data_stops_before_search(self):
        factory = Mock(return_value=Mock(data={4: [(1, 2, (), 1)]}))
        with patch.dict(t.c["FACTORY"], dict.fromkeys(t.MONTHS, factory)), \
                patch.object(t, "evolve") as evolve, patch.object(t, "measure") as measure:
            with self.assertRaisesRegex(ValueError, "labeled"):
                t.predict(Mock(), {})
            factory.return_value = Mock(data={4: [(1, 2, ())]}, months=[1, 2, 3, 4, 24201])
            measure.return_value = dict(months=[1, 2])
            with self.assertRaisesRegex(ValueError, "unsettled"):
                t.predict(Mock(), {1: [Mock(settled=10**8)], 2: []})
            evolve.assert_not_called()

    def test_all_targets_masked_all_cases_before_grade(self):
        events = []
        book = Mock()
        book.emit.side_effect = lambda key, obj: events.append(key)
        booking = t.hotel["booking"]
        row = booking["Booking"](1, "", 0, 0, (), 1)
        groups = {m: [row] for months in t.MONTHS.values() for m in months}

        def predict(journal, masked):
            self.assertEqual(sum(1 for v in masked.values() if v[0].label is None), 6)
            return [({}, [(None, {}, {})]*4)]*3

        class Grading(Exception):
            pass

        def grade(original, *_):
            self.assertEqual(events[-1], "freeze")
            book.checkpoint.assert_called_once()
            self.assertIs(original, groups)
            raise Grading

        with patch("builtins.print"), patch.dict(booking, load=lambda: groups), \
                patch.dict(t.c, Receipts=Mock(return_value=book), grade=grade), \
                patch.object(t, "predict", side_effect=predict), self.assertRaises(Grading):
            t.execute()

    def test_external_seal_required(self):
        with self.assertRaisesRegex(ValueError, "external seal"):
            t.execute(t.c["TARGET"]/"hotel-learning.missing")


class Evidence(unittest.TestCase):
    def test_manifest_decisions_and_lineage(self):
        if RUN is None:
            self.skipTest("supply a sealed development run")
        with self.assertRaises(ValueError):
            t.c["Receipts"](RUN, "0"*64, t.PREFIX)
        book = t.c["Receipts"](RUN, SEAL, t.PREFIX)

        def read(stem):
            return json.loads(book.read(stem+".json"))

        self.assertEqual(read("freeze"), t.digest({k: v for k, v in book.manifest.items()
                                                  if k not in ("freeze.json", "results.json")}))
        results = read("results")
        self.assertEqual(results["freeze"], read("freeze"))
        self.assertEqual(results["accepted_generations"], 0)
        history, parent, ancestor = read("warmup"), t.ROOT, t.digest(t.ROOT)
        starts = {key: t.ZERO for key in t.KEYS}
        for gen in range(1, 4):
            s = read(f"g{gen}-editors")
            banks = read(f"g{gen}-practice")
            rows = [(b, read(f"g{gen}-{name}-{h}"), None)
                    for b, (name, h) in zip(banks, t.KEYS, strict=True)]
            t.check_links(s, history, rows, starts, parent, ancestor)
            bad = deepcopy(rows)
            bad[0][1]["start"]["rule"][0] += 1
            with self.assertRaisesRegex(ValueError, "spliced learner"):
                t.check_links(s, history, bad, starts, parent, ancestor)
            for key, (b, case, _) in zip(t.KEYS, rows, strict=True):
                self.assertEqual(b["start"], starts[key])
                for arm, item in case["arms"].items():
                    self.assertEqual(item["decision"], t.revise(item["editor"], b))
                    self.assertEqual(item["receipt"]["seeds"],
                                     [b["seeds"][5*i+j] for i, j in enumerate(item["receipt"]["rule"])])
                starts[key] = case["arms"]["child"]["receipt"]["rule"]
            history, parent, ancestor = banks, s["child"], t.digest(s)
        self.assertFalse(results["independent"] or results["production_authorized"])


if __name__ == "__main__":
    cli = argparse.ArgumentParser(add_help=False)
    cli.add_argument("--verify", type=Path)
    cli.add_argument("--expect-seal")
    args, rest = cli.parse_known_args()
    RUN, SEAL = args.verify, args.expect_seal
    if (RUN is None) != (SEAL is None):
        cli.error("provide a run and its seal")
    unittest.main(argv=[__file__, *rest])
