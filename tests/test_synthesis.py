import copy
from pathlib import Path
import runpy
import unittest

api = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/synthesis_trial.py"))
review = api["review"]


class Synthesis(unittest.TestCase):
    def test_trajectory(self):
        # Contradictory tuning labels exhaust the edit frontier without promotion.
        x = [(j%4,j%2) for j in range(128)]
        req = dict(train=x,tune=[(m,1-y) for m,y in x],queries=[1,2],credit=[0]*12)
        result = review.reference(req)
        self.assertEqual(result["selected"],0)
        self.assertEqual(result["scores"],[500,500])
        for change in (lambda r:r["trials"][0]["table"]["bits"].reverse(),
                       lambda r:r["credit"].__setitem__(0,1),
                       lambda r:r["trials"][2].update(work=0),
                       lambda r:r["scores"].reverse() or r["scores"].pop(),
                       lambda r:r.update(selected=1)):
            bad = copy.deepcopy(result)
            change(bad)
            with self.assertRaises(ValueError):
                review.verify(req,bad)

    def test_holdout(self):
        from datetime import date
        row = api["trial"].source.Example("i","c",date(2016,1,4),("a","b","c"),(0,1,1),None)
        self.assertEqual(api["choose"]([row],[800,800]),[1])
        self.assertEqual(api["choose"]([row],[499,500]),[1])
        self.assertEqual(api["choose"]([row],[501,777]),[2])
        with self.assertRaises(ValueError):
            list(api["labelled"]([row]))
        with self.assertRaises(ValueError):
            api["filing_report"]([row._replace(target="a")],[1],[1])

    def test_transfer(self):
        base = dict(hits=10,brier=.15,feature_checks=100)
        def choice(**changes):
            return api["screen"](dict(cold=base,filing_7={**base,**changes}))
        self.assertEqual(choice(hits=11),"filing_7")
        self.assertEqual(choice(hits=11,brier=.16),"cold")
        self.assertEqual(choice(hits=11,feature_checks=101),"cold")
        self.assertEqual(choice(brier=.14),"cold")


if __name__=="__main__":
    unittest.main()
