"""Synthetic invariants for the sparse-profile learner."""
from pathlib import Path
import runpy
import unittest
import numpy as np

api = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/atoms_trial.py"))


pair = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/atoms_pair.py"))
robust = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/atoms_robust.py"))


class Atoms(unittest.TestCase):
    def test_scan_cap(self):
        schedule = robust["schedule"]
        costs = {0: 4, 1: 3, 2: 3, 3: 10}
        self.assertEqual(schedule(0, costs, 9), [0, 1])
        self.assertEqual(schedule(0, costs, 10), [0, 1, 2])
        with self.assertRaises(ValueError):
            schedule(0, costs, 3)

    def test_weakest_fold(self):
        def score(h, e):
            return dict(n=100, hits_micro=h, error=e)
        base = score(4, 12)
        good = score(5, 10)
        trial = {0: [base]*3, 1: [good, good, score(4, 9)]}
        self.assertEqual(robust["choose"](0, trial), 0)
        trial[2] = [good]*3
        self.assertEqual(robust["choose"](0, trial), 2)

    def test_mix(self):
        blend = robust["blend"]
        self.assertEqual(blend(1000000, 0, 3), 250000)
        self.assertEqual(blend(0, 1, 2), 1)
        with self.assertRaises(ValueError):
            blend(0, 1, 4)

    def test_paired_deletion(self):
        rng = np.random.default_rng(9)
        scores = rng.integers(0,8,1000)*100000
        y = rng.integers(0,2,1000,dtype=np.uint8)
        g = rng.integers(0,10,1000)
        result = pair["delete_groups"](scores,y,g,10)
        for i in range(10):
            row = api["grade"](scores[g!=i],y[g!=i])
            self.assertAlmostEqual(row["hits_micro"]/1e6*1000/row["n"],result[i,0],delta=2e-6)
            self.assertAlmostEqual(row["error"]/1e12/row["n"],result[i,1],places=12)

    def test_joint_veto(self):
        def pair_scores(h,e):
            return dict(hits_micro=h,error=e)
        base = {k:pair_scores(20,300) for k in pair["labels"]}
        child = dict(conversion=pair_scores(21,290),visit=pair_scores(21,300))
        t = {"0":base,"1":child}
        self.assertEqual(pair["choose"](0,t),0)
        child["visit"]["error"] -= 1
        self.assertEqual(pair["choose"](0,t),1)

    def test_dominant_value(self):
        x = np.array([0]*100+list(range(1,15)))
        raw,split = api["project"](x,api["learn_field"](x))
        self.assertEqual(len(set(raw)),2)
        self.assertEqual(len(set(split)),8)
        self.assertTrue(np.all(split[:100]==7) and np.all(split[100:]!=7))

    def test_constant_and_new_values(self):
        rule = api["learn_field"](np.ones(100))
        a,b = api["project"](np.array([0,1,2]),rule)
        np.testing.assert_array_equal(a,b)

    def test_fit_and_detect_tampering(self):
        rng = np.random.default_rng(72)
        fields = [rng.integers(0,8,201,dtype=np.uint8) for _ in range(12)]
        block = dict(fields=[(v,v) for v in fields],conversion=fields[0]%2)
        m = api["train"](block,"conversion",0,lambda *_:None,[])
        x = api["pack"](block,0)
        self.assertEqual(int(x[0]),sum(int(v[0]) << (3*i) for i,v in enumerate(fields)))
        raw = api["compress"](x,block["conversion"])
        s = api["predict"](block,0,m)
        self.assertGreater(s[block["conversion"]==1].mean(),s[block["conversion"]==0].mean())
        m["steps"][0][2][0] += 1
        with self.assertRaises(ValueError):
            api["audit"]["verify"](raw,m)

    def test_large_cells(self):
        x = np.zeros(500000,dtype=np.uint64)
        y = np.ones(len(x),dtype=np.uint8)
        x[:400000] = 31
        y[:399999] = 0
        raw = api["compress"](x,y)
        model = api["json"].loads(api["subprocess"].check_output([api["worker"]],input=raw,env={}))
        api["audit"]["verify"](raw,model)
        self.assertEqual(model["profiles"],2)
        self.assertEqual(model["mean"],200002)

    def test_ties(self):
        s = np.array([800000]+[300000]*4+[0]*15,dtype=np.int64)
        y = np.array([1,1]+[0]*18,dtype=np.uint8)
        self.assertEqual(api["grade"](s,y)["hits_micro"],1250000)

    def test_rejection(self):
        def record(h,e):
            return dict(n=100,hits_micro=h,error=e)
        rows = {0:record(10,10),1:record(11,11),2:record(10,7)}
        self.assertEqual(api["select"](0,rows),0)
        rows[3] = record(11,9)
        self.assertEqual(api["select"](0,rows),3)


if __name__=="__main__":
    unittest.main()
