"""Regression tests for delayed transfer. All data here are synthetic."""
from pathlib import Path
import runpy
import unittest

study = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/update_trial.py"))
review = study["review"]


def block(x):
    return dict(count=2, cross=x, spread=100)


class Updates(unittest.TestCase):
    def test_guard_uses_only_mature_feedback(self):
        args = dict(now=7, program=[2], pairs=[[0,10000]])
        positive = review.replay(history=[[2,block(25)], [3,block(95)]], **args)
        self.assertEqual(positive["guarded"], positive["scores"])
        negative = review.replay(history=[[2,block(25)], [3,block(0)]], **args)
        self.assertEqual(negative["guarded"], [1250])
        for dates in ([4], [3,3], [2,1]):
            with self.assertRaises(ValueError):
                review.replay(history=[[m,block(1)] for m in dates], **args)

    def test_failed_proposal_and_parent_forgery(self):
        src = [[block(25),block(80)], [block(75),block(0)]]
        request = dict(task="Search", sources=src, parent=[2])
        out = review.reconstruct(src)[-1:]
        review.verify(request,out)
        with self.assertRaises(ValueError):
            review.verify(dict(request,parent=[]),out)
        out[0]["trials"].pop()
        with self.assertRaises(ValueError):
            review.verify(request,out)

    def test_prediction_changes(self):
        args = dict(now=10,history=[(6,block(25))],program=[],pairs=[[1,0]])
        result = review.replay(**args)
        self.assertEqual(result["scores"], [0])
        result["scores"] = [False]
        with self.assertRaises(ValueError):
            review.verify(dict(task="Apply", **args),result)

    def test_moments_alignment(self):
        self.assertEqual(study["moment"]([(12,14),(6,3)], [0,0]), dict(count=2,cross=-6,spread=13))
        with self.assertRaises(ValueError):
            study["moment"]([(1,2)], [])
        with self.assertRaises(ValueError):
            review.validate(dict(count=1,spread=0,cross=1))

    def test_prefix_cache_binds_all_observations(self):
        stats = {"a":[block(25),block(80)],"b":[block(40),block(10)]}
        events, cache = [], {}
        def run(order):
            return study["programs"](order,stats,lambda kind, data:events.append(kind),cache)
        _, trace = run("ab")
        self.assertEqual(trace, review.reconstruct(list(stats.values())))
        run("a")
        self.assertEqual(events.count("reuse"),1)
        stats["a"][0] = block(85)
        run("ab")
        self.assertEqual(len(cache),4)

    def test_no_gain_for_equal_or_tradeoff(self):
        ref = dict(hits=3,brier=0.2)
        for other in (ref,dict(hits=4,brier=0.201),dict(hits=2,brier=0.1)):
            self.assertFalse(study["strictly_better"](ref,other))


if __name__ == "__main__":
    unittest.main()
