from copy import deepcopy
from pathlib import Path
import unittest
from tools.review_ledger import check, check_events, factor, FACTOR_PIN, ROOT


class LedgerTests(unittest.TestCase):
    def setUp(self):
        self.report = factor.receipt.verify((ROOT/"tests/fixtures/factor-dev-v1.json").read_bytes(), FACTOR_PIN)
        rows = self.report["results"]
        lookup = {(r["key"]["year"],r["key"]["seed"],r["key"]["arm"]):r for r in rows}
        self.events, self.report["results"] = [], []
        for i, (year, seed) in enumerate((y,s) for y in factor.branch.years for s in factor.runner.SEEDS):
            for arm in factor.order(i, False):
                row = lookup[year,seed,arm]
                row["timing"] = dict(worker=3,reviewer=1,wall=5)
                self.report["results"].append(row)
                self.events.extend([dict(key=row["key"],status="started"),
                                    dict(**row,status="ok",cumulative=4*(i+1))])

    def test_journal(self):
        check_events(deepcopy(self.report), self.events, "forward")
        for mutation in [self.events[:2]*54, self.events[:-2], self.events[::-1]]:
            with self.assertRaises(ValueError):
                check_events(deepcopy(self.report),mutation,"forward")
        for patch in [dict(cumulative=5),dict(status="failed"),dict(outcome={}),dict(timing={})]:
            events = deepcopy(self.events)
            events[1].update(patch)
            with self.assertRaises(ValueError):
                check_events(deepcopy(self.report),events,"forward")

    def test_no_coercion(self):
        for raw in [b'{"x":true,"x":false}',b'{"x":1e999}',b'{"x":NaN}']:
            with self.assertRaises(ValueError):
                factor.parse(raw)
        self.report["production_authorized"] = 0
        with self.assertRaises(ValueError):
            check(self.report,self.events,"forward")

    def test_measurement_types(self):
        for x in [-1,True,0.5]:
            self.report["results"][0]["timing"]["worker"] = x
            with self.assertRaisesRegex(ValueError,"measurement"):
                check_events(deepcopy(self.report),self.events,"forward")

    def test_splits(self):
        rows = [[False,4040,"2020-03-24","2020-12-31","f",[],0],
                [False,4041,"2020-09-22","2020-12-21","e",[],0]]
        with self.assertRaisesRegex(ValueError,"unsettled"):
            factor.check_folds(rows)
        rows[0][4]="0"
        with self.assertRaisesRegex(ValueError,"partition"):
            factor.check_folds(rows)
