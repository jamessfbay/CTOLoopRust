import copy
import importlib.util
import json
from pathlib import Path
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("study", ROOT / "tools/venture_study.py")
v = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(v)


@unittest.skipUnless(all((v.ROOT / path).is_file() for path in v.SCRIPTS.values()),
                     "requires the local research workspace")
class VentureTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.modules = {name: v.load(name) for name in ("source", "review", "graph", "data")}
        cls.report = json.loads((ROOT / "tests/fixtures/venture-rust.json").read_bytes())

    def test_splits_do_not_accept_reused_or_future_entities(self):
        check = self.modules["graph"].validate
        first = (1, "a", ["x", "y"], 0)
        last = (2, "b", ["x", "y"], None)
        check([first], [last], 2)
        for left, right in [([first], [first]), ([last], [last]), ([first], [(2, *first[1:])]),
                            ([first, first], [last]), ([first], [])]:
            with self.assertRaises(ValueError):
                check(left, right, 2)

    def test_query_labels_and_ids_do_not_reach_worker(self):
        train = [(1, "private", ["aa", "bb"], 1)]
        result = dict(candidate=2, budget=0, production_authorized=False,
                      **{arm: [0.5] for arm in v.ARMS})
        with patch.object(v.subprocess, "run") as worker:
            worker.return_value.stdout = v.encode(result)
            for y in (1, 0, None):
                v.predict(train, [(2, "sensitive", ["cc", "dd"], y)], 0, {0})
                req = json.loads(worker.call_args.kwargs["input"])
                self.assertEqual(req["queries"], [["cc", "dd"]])
                self.assertEqual(req["train"], [dict(cohort=1, x=["aa", "bb"], y=1)])

    def test_gate_stays_offline_and_requires_every_comparison(self):
        review = self.modules["review"].review
        gates = {k: dict(decision="replicate", blockers=[], production_authorized=False)
                 for k in v.ARMS[:-1]}
        scores = {k: {m: dict(value=0.5, status="measured")
                      for m in ("pr_auc", "brier", "precision_at_k")} for k in v.ARMS}
        scores["proposed"]["brier"]["value"] = 0.4
        result = review(scores, gates, 0.01, 21, 20)
        self.assertEqual(result["offline_decision"], "replicate")
        self.assertFalse(result["l5_verified"] or result["production_authorized"])
        for gain, budget in [(0, 20), (float("nan"), 20), (0.01, 21)]:
            self.assertEqual(review(scores, gates, gain, 21, budget)["offline_decision"], "hold")
        for bad in (None, True, float("nan"), 0.51, 0.5):
            with patch.dict(scores["proposed"]["brier"], value=bad):
                self.assertIn("matched_brier", review(scores, gates, 0.01, 21, 20)["blockers"])
        del gates["matched"]
        self.assertIn("matched_paired_hold", review(scores, gates, 0.01, 21, 20)["blockers"])

    def test_receipt_and_report_bindings(self):
        v.verify(self.report, self.report, self.modules)
        for key in ("blind", "predictions", "scored", "production_authorized"):
            body = copy.deepcopy(self.report)
            body["studies"][0]["rounds"][0][key] = True
            with self.assertRaises(ValueError):
                v.verify(body, self.report, self.modules)
        for key in ("production_authorized", "share_authorized", "l5_verified"):
            self.assertFalse(self.report[key])
            with self.assertRaises(ValueError):
                v.verify(dict(self.report, **{key: True}), self.report, self.modules)

    def test_all_sources_three_windows_no_retry_or_unearned_promotion(self):
        for study in self.report["studies"]:
            self.assertEqual(len(study["rounds"]), 3)
            tried = set()
            parent = 0
            for row in study["rounds"]:
                self.assertNotIn(row["candidate"], tried)
                tried.add(row["candidate"])
                self.assertEqual(row["parent"], parent)
                if row["decision"]["offline_decision"] == "replicate":
                    parent = row["candidate"]
                self.assertEqual(row["budget"], row["train"] * 20 // 21)
                self.assertLessEqual(row["scored"], row["test"])
