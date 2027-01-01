"""Behavioral checks for the paired local editor and the independent scorer."""
import json
from pathlib import Path
import random
import runpy
import subprocess
import unittest

api = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/recursive_trial.py"))
review = api["review"]


def call(request):
    return api["invoke"](request, lambda *_: None, [])


class Recursive(unittest.TestCase):
    def test_scoring_and_quota(self):
        scores = [99]*3+[22]*17
        row = review.grade([0]*20, [1,0,0]+[0]*17, scores)
        self.assertEqual((row["slots"], row["hits_micro"]), (2,666666))
        self.assertFalse(review.contrast(row, row)["both"])
        self.assertEqual(api["route"]([True,False],[1,2],[3,4]),[1,4])
        with self.assertRaises(ValueError):
            api["route"]([True], [0,1], [0])

    def test_no_labels_or_new_category_leak(self):
        fit = [(1,"a",["x"]*12,1),(1,"b",["z"]*12,0)]
        def task(label):
            return api["inputs"](fit,[(2,"c",["new"]*12,label)],list(range(67)))
        req = task(0)
        self.assertEqual(req, task(1))
        self.assertEqual(req["queries"], [[0]*12])
        response = call(req)
        self.assertEqual(response["scores"], [[50000]]*67)
        response["scores"][66][0] += 1
        with self.assertRaises(ValueError):
            review.verify_predictions(req, response)

    def test_late_or_duplicate(self):
        row = (False,4038,"2019-01-07","2019-04-07","a",["x"]*12,0)
        # Use the real full-panel checks separately. Here verify early rejection.
        with self.assertRaises(ValueError):
            api["collect"]([row,row])
        with self.assertRaises(ValueError):
            api["collect"]([(False,4038,row[2],"2019-04-08",*row[4:])])

    def test_invalid_future_data(self):
        req = dict(kind="revise", program=api["SEEDS"][0], outer=api["SEEDS"][0],
                   history=[[[0,0]]*67]*6, paired=True, future=[0])
        out = subprocess.run([api["WORKER"]], input=json.dumps(req).encode(),
                             capture_output=True, env={}, timeout=10)
        self.assertNotEqual(out.returncode,0)
        self.assertEqual(out.stdout,b"")

    def test_veto_and_replay(self):
        rng = random.Random(77)
        decisions = set()
        for i in range(16):
            history = [[[0,0]]+[[rng.randrange(-90,90) for _ in range(2)]
                                for _ in range(66)] for _ in range(6)]
            req = dict(kind="revise", history=history, program=api["SEEDS"][i%6],
                       outer=api["SEEDS"][(i+1)%6], paired=i%2==0)
            out = call(req)
            chosen = out["chosen"]
            decisions.add(bool(chosen))
            if chosen:
                for k in (0,1):
                    self.assertGreater(out["outcomes"][chosen][k],out["outcomes"][0][k])
            out["paths"][0][0] += 1
            with self.assertRaises(ValueError):
                review.verify_revision(req,out)
        self.assertEqual(decisions,{False,True})

    def test_outer_can_change_the_action_without_changing_proposals(self):
        # A synthetic witness for the comparison that the filing study lacked.
        rng = random.Random(5)
        for _ in range(6):
            history = [[[0,0]]+[[rng.randrange(-20,21),rng.randrange(-20,21)]
                                for _ in range(66)] for _ in range(6)]
        rule = [1,2,0,0,0,0]
        req = dict(kind="revise", history=history, program=rule, paired=False)
        evolving = call(dict(req, outer=rule))
        fixed = call(dict(req, outer=api["SEEDS"][0]))
        for k in ("variants", "paths", "outcomes", "parent_action"):
            self.assertEqual(evolving[k], fixed[k])
        self.assertEqual((evolving["action"], fixed["action"]), (43,35))


if __name__ == "__main__":
    unittest.main()
