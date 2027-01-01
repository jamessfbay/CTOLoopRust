"""Local checks for fixed-budget policy search and cached evaluation."""
from pathlib import Path
import random
import runpy
import unittest

p = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/policy_trial.py"))


def experiment(seed):
    rng = random.Random(seed)
    def vector():
        return [rng.randrange(8) for _ in range(5)]
    def row():
        return dict(x=vector(),score=rng.randrange(10001),gap=0)
    job = dict(fit=[(row(),rng.randrange(2)) for _ in range(90)],
               tune=[(row(),rng.randrange(2)) for _ in range(50)],queries=[row() for _ in range(45)])
    fit = [(vector(),rng.randrange(2)) for _ in range(100)]
    query = [r["x"] for r,y in job["tune"]]+[r["x"] for r in job["queries"]]
    return fit,query,job


frontier = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/policy_frontier.py"))


class Search(unittest.TestCase):
    def test_budget_and_stopping(self):
        from itertools import product
        table = {s:(1,10) for s in product(range(27),repeat=3)}
        for d in (1,2,3):
            table[(d,0,0)] = (d+1,10-d)
        stats = {"x":dict(scans=13,n=100)}
        result = frontier["search"](("x",)*3,{"x":table},stats)
        self.assertEqual(result["rounds"][1]["parents"],3)
        for i,r in enumerate(result["rounds"],1):
            self.assertEqual(r["parents"]+r["children"],79)
            self.assertEqual(r["scans"],i*13*79)
        table[p["base"]] = (10,1)
        stopped = frontier["search"](("x",)*3,{"x":table},stats)
        self.assertEqual(stopped["path"],(p["base"],))
        self.assertEqual(len(stopped["rounds"]),1)

    def test_crosscheck_all_programs(self):
        fit,xs,job = experiment(4)
        def train(slate):
            model = p["run_model"](fit,xs,slate,lambda *_:None)
            pool = [r["scores"] for r in model["candidates"]]
            selected = p["select"](job,pool,[0]*50)
            return dict(evidence=[selected["evidence"]],scores=[s[50:] for s in pool],
                        expected=selected["scores"][1])
        cached = [train((i,i,i)) for i in range(27)]
        row = dict(original=[[r["score"] for r in job["queries"]]],records=cached)
        for i in range(27):
            slate = (i,(i+5)%27,(i+13)%27)
            self.assertEqual(p["choose"](row,slate),[train(slate)["expected"]])

    def test_query_order_does_not_change_training(self):
        fit,xs,_ = experiment(7)
        def run(rows):
            return p["run_model"](fit,rows,(3,16,26),lambda *_:None)["candidates"]
        for a,b in zip(run(xs),run(xs[::-1]),strict=True):
            self.assertEqual(a["order"],b["order"])
            self.assertEqual(a["scores"],b["scores"][::-1])

    def test_no_compensation(self):
        better = p["better"]
        before = [(10,20),(1,5)]
        self.assertTrue(better(before,[(11,19),(1,5)]))
        self.assertFalse(better(before,[(11,19),(0,4)]))
        self.assertFalse(better(before,[(11,20),(1,4)]))
        self.assertFalse(better(before,before))

    def test_neighborhood(self):
        for s in ((0,0,0),(8,19,3)):
            choices = set(p["neighbors"](s))
            self.assertEqual(len(choices),78)
            self.assertTrue(all(sum(i!=j for i,j in zip(s,c))==1 for c in choices))

    def test_failed_step_ends_streak(self):
        tables = {"a":{s:(1,1) for s in [p["base"],*p["neighbors"](p["base"])]}}
        self.assertEqual(p["capacity"](("a","a","a"),tables),[0,0,0])


if __name__=="__main__":
    unittest.main()
