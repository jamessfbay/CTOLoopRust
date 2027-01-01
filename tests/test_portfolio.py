import copy
from pathlib import Path
import runpy
import unittest
from types import SimpleNamespace

api = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/portfolio_trial.py"))
review = api["review"]


class PortfolioTests(unittest.TestCase):
    def test_inputs(self):
        inputs = api["inputs"]
        data = [([i,10-i],i%2) for i in range(8)]
        original = inputs(data,data,[[0,99]])
        altered = inputs(data,data,[[999999,123]])
        self.assertEqual(original["train"],altered["train"])
        self.assertEqual(original["tune"],altered["tune"])
        self.assertEqual(original["queries"],[[0,7]])
        with self.assertRaises(ValueError):
            inputs(data,data,[[0,1,2]])

    def test_tie_break_never_recalibrates(self):
        batch = [SimpleNamespace(day=1,label=int(i==0)) for i in range(10)]
        a = api["measure"](batch,[5000]*10)
        b = api["measure"](batch,[5000]*10,[1]+[0]*9)
        self.assertAlmostEqual(a["hits"],0.1)
        self.assertEqual(b["hits"],1)
        self.assertEqual(a["error"],b["error"])

    def test_rank_is_exchangeable(self):
        a,b = list(range(12)),list(reversed(range(12)))
        for diverse in (True,False):
            self.assertEqual(review.order([a,b],diverse),review.order([b,a],diverse))

    def test_delayed_stopping(self):
        first = dict(chosen=0,comparisons=[2,-2]+[0]*10)
        past = {i:first for i in (1,2)}
        self.assertEqual(api["racing"](past,5),([first["comparisons"]],3))
        self.assertEqual(api["racing"](past,6)[1],1)
        past[3] = dict(chosen=0,comparisons=[0]*12)
        self.assertEqual(api["racing"](past,7)[1],3)

    def test_replay_detects_unpaid_or_extra_trials(self):
        ref = review.reference([([0,1],0),([1,0],1)],[([1,1],0)],[[1,1]])
        chosen = review.FROZEN[0]
        out = dict(chosen=chosen,scores=[[] for _ in range(12)],losses=[0]*12,
                   orders=[review.FROZEN],pairs=1,feedback=None,comparisons=[0]*12)
        for key in ("scores","losses"):
            out[key][chosen] = ref[key][chosen]
        review.verify(ref,[],1,out)
        for key in ("scores","losses","feedback"):
            leaked = copy.deepcopy(out)
            leaked[key] = ref[key]
            with self.assertRaises(ValueError):
                review.verify(ref,[],1,leaked)


if __name__=="__main__":
    unittest.main()
