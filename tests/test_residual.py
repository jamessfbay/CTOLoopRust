import copy
from pathlib import Path
import runpy
import tempfile
import unittest

stress = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/residual_stress.py"))
review,trial = stress["review"],stress["trial"]


class Residual(unittest.TestCase):
    def test_issuer_partitions(self):
        data = [(0,str(i)) for i in range(19)]
        for q in (1,2,3,4):
            samples = [stress["subset"](data,j,q) for j in range(4)]
            self.assertLessEqual(max(map(len,samples))-min(map(len,samples)),1)
            for row in data:
                self.assertEqual(sum(row in s for s in samples),q)
            self.assertEqual(set(stress["subset"](data[::-1],0,q)),set(samples[0]))

    def test_failure_radius(self):
        errors = [[-1,2,4,-1,0,-1],[-1,1,3,-1,0,-1]]
        p = trial["baseline"]
        result = trial["submit"](dict(kind="Expand",parent=p,failures=errors),[],[])
        self.assertEqual(result,review["expand"](p,errors))
        self.assertEqual(len({trial["digest"](x) for x in result}),6)
        for v in result:
            self.assertEqual([i for i in range(6) if v[i]!=p[i]],[1,2,4])

    def test_hold_and_no_annual_feedback(self):
        # All-zero labels make every edit a tie. Flipping every annual label
        # must leave the entire learning history and annual predictions intact.
        sample = [(0,str(i),[str(i%3)]*12,0) for i in range(10)]
        train = {t:sample for t in range(4038,4050)}
        labels = {y:sample for y in trial["years"]}
        outcomes = copy.deepcopy(labels)
        for y in outcomes:
            outcomes[y] = [(g,k,x,1) for g,k,x,_ in sample]
        first,second = [],[]
        rows = trial["campaign"](train,labels,first,[])
        self.assertEqual(rows,trial["campaign"](train,outcomes,second,[]))
        self.assertEqual(first,second)
        self.assertEqual([r["selected"] for r in rows],[0,0,0])

    def test_invalid_claim(self):
        report = dict(plan=trial["plan"](),production_authorized=True,l5_verified=True,accepted_generations=3)
        with tempfile.TemporaryDirectory(dir=trial["HERE"].parents[1]/"target") as d:
            (Path(d)/"frozen.json").write_bytes(trial["encode"](report)+b"\n")
            with self.assertRaises(ValueError):
                review["review"](Path(d))

    def test_correction(self):
        p = [[i%3,i%3,1+i%3] for i in range(6)]
        req = dict(kind="Fit",train=[([i%2]+[(i+j)%7 for j in range(11)],int(i%7==2)) for i in range(100)],
                   queries=[[0]*12,[5]*12,[100]*12],programs=[p])
        self.assertEqual(trial["submit"](req,[],[]),review["fit"](req))
        self.assertEqual(stress["sign_tail"](9,8),0.5)


if __name__=="__main__":
    unittest.main()
