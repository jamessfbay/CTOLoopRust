"""Deterministic checks for the selector boundary."""
from pathlib import Path
import random
import runpy
import unittest

trial = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/heuristic_trial.py"))
select = trial["select"]


class SelectorTest(unittest.TestCase):
    def test_reference_and_ties(self):
        rng = random.Random(234)
        def sample():
            return [[rng.randint(-2,2) for _ in range(2)] for _ in range(6)]
        for _ in range(24):
            first = sample()
            history = []
            for n in (6,3,6,3,6):
                observed = sample()
                for idx in rng.sample(range(6),6-n):
                    observed[idx] = None
                history.append(dict(input=sample(), observed=observed))
                if n==6:
                    request = dict(first=first,history=history)
                    self.assertEqual(select(request,False),select(request,True))
            neutral = dict(first=first,history=[dict(input=first,observed=[[0,0]]*6)])
            fixed = trial["h"]["shortlist"]("halve", first, True)
            self.assertEqual(select(neutral,False)["keep"],fixed)

    def test_temporal_split(self):
        rows = [(i//10, str(i), [], int(i%10==0)) for i in range(120)]
        predictions = {j:[[0]*120] for j in range(-1,6)}
        predictions[1][0][60::10] = [100000]*6
        feedback = trial["split_feedback"](rows,predictions)
        self.assertEqual(feedback["input"],[[0,0]]*6)
        self.assertEqual(feedback["observed"][1],[5400000,60000000000])


if __name__=="__main__":
    unittest.main()
