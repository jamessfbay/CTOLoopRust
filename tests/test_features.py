"""Small, synthetic Rust and NOX checks. No target archives required."""
from pathlib import Path
import runpy
import unittest
from unittest.mock import patch
import subprocess

api = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/feature_trial.py"))
review = api["review"]


def job():
    low = dict(x=[0,1],score=2000,gap=-10000)
    high = dict(x=[7,5],score=8000,gap=10000)
    return dict(fit=[(low,1),(high,0)],tune=[(low,1),(high,0)],
                queries=[low,high],recipes=list(range(18)))


class Features(unittest.TestCase):
    def test_reconstruct_and_detect(self):
        j = job()
        out = api["rust"](api["binary"],j)
        review.verify(j,out)
        out["trials"][0]["scores"][0] += 1
        with self.assertRaises(ValueError):
            review.verify(j,out)

    def test_same_restricted_outputs(self):
        j = job()
        full = api["rust"](api["binary"],j)
        ids = [1,4,14]
        part = api["rust"](api["binary"],dict(j,recipes=ids))
        self.assertEqual(part["trials"], [full["trials"][i] for i in ids])

    def test_no_tune_driven_features(self):
        j = job()
        a = api["rust"](api["binary"],j)
        j["tune"] = [(r,1-y) for r,y in j["tune"]]
        b = api["rust"](api["binary"],j)
        self.assertNotEqual(a["selected"],b["selected"])
        for x,y in zip(a["trials"],b["trials"],strict=True):
            self.assertEqual((x["pair"],x["scores"]),(y["pair"],y["scores"]))

    def test_revision_accounts_for_rank(self):
        scores = [[(0,100)]*19 for _ in range(7)]
        scores[0][10] = (1000,80)
        losses = [[120]*19 for _ in range(7)]
        losses[0][10],losses[0][11] = 100,90
        j = dict(parent=[0,4,8],sources=[dict(n=20,losses=losses)])
        for target in (11,10):
            out = api["rust"](api["mutator"],j)
            self.assertEqual(out,review.proposals(j))
            self.assertTrue(all(target in slate for slate in out))
            j["sources"][0]["validation"] = dict(rows=20,scores=scores)

    def test_unknown_labels_fail(self):
        j=job()
        j["queries"][0]["outcome"]=1
        result = subprocess.run([api["binary"]], input=api["encode"](j),
                                env={},capture_output=True,timeout=10)
        self.assertNotEqual(result.returncode,0)
        self.assertIn(b"unknown field",result.stderr)

    def test_disclosure_frequency_uses_first_four_semesters_only(self):
        def row(category):
            return [category,"D","2","?","0"]+["F"]*7
        history = [dict(cohort=4038+i,x=row("early" if i<4 else "late"),y=i%2)
                   for i in range(8)]
        queries = [(i,str(i),row("late"),0) for i in range(39)]
        with patch.object(api["panel"],"split",return_value=(history,queries)):
            blocks,weeks = api["disclosure"]([],2023)
            self.assertEqual(list(map(len,blocks)),[4,2,1,1,39])
            self.assertEqual(weeks,list(range(39)))
            self.assertEqual(blocks[0][0][0][0],4)
            self.assertEqual(blocks[-1][0][0][0],0)
            self.assertEqual(blocks[-1][0][0][3],-1)
            with self.assertRaises(ValueError):
                api["disclosure"]([],2018)

    def test_weekly_cutoff(self):
        rows = [api["SimpleNamespace"](day=i//10,label=int(i==10)) for i in range(20)]
        scores = list(range(20,0,-1))
        self.assertEqual(api["ed"]["measure"](rows,scores)[0],1)
        for r in rows:
            r.day = 0
        self.assertEqual(api["ed"]["measure"](rows,scores)[0],0)

    def test_no_compensation(self):
        dominates=api["dominates"]
        self.assertTrue(dominates([(0,10)],[(1,9)]))
        for new in [[(0,9),(1,10)],[(1,9),(2,11)],[(0,10),(0,10)]]:
            self.assertFalse(dominates([(0,10),(0,10)],new))


if __name__=="__main__":
    unittest.main()
