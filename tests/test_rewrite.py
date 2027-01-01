from pathlib import Path
import runpy
import unittest

h = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/halve_trial.py"))
m = h["m"]
base = m["t"]["baseline"]


class Rewrite(unittest.TestCase):
    def test_resampling_without_labels(self):
        name = Path(__file__).resolve().parents[1]/"tools/rewrite_resample.py"
        draw = runpy.run_path(str(name))["resample"]
        a = [(0,str(i),[str(i%3)]*12,0) for i in range(50)]
        b = [(0,key,x,1) for _,key,x,_ in a]
        for q in (1,2,3):
            batches = [draw({1:a},q,k)[1] for k in range(4)]
            for k,rows in enumerate(batches):
                self.assertEqual([r[1] for r in rows],[r[1] for r in draw({1:b},q,k)[1]])
            self.assertTrue(all(sum(r in g for g in batches)==q for r in a))

    def test_exposure(self):
        # With no feedback the three editors must agree.
        losses = [[[1,1]]+[[0,0]]*5]*2
        options = [m["propose"](mode,base,losses,[]) for mode in m["modes"][1:]]
        self.assertEqual(options[0],options[1])
        self.assertEqual(options[0],options[2])
        self.assertEqual(len({m["oracle"]["canonical"](p) for p in [base]+options[0]}),7)
        for p in options[0]:
            self.assertEqual(sum(a!=b for a,b in zip(base,p,strict=True)),1)

    def test_credit_and_cross(self):
        losses = [[[0,0]]*6]*2
        edits = m["propose"]("spread",base,losses,[])
        history = [dict(parent=base,edits=edits,gains=[[3,-1],[0,0],[-1,3],[0,0],[0,0],[1,1]])]
        credit = m["propose"]("credit",base,losses,history)
        cross = m["propose"]("cross",base,losses,history)
        self.assertNotEqual(credit,edits)
        self.assertNotEqual(credit,cross)
        self.assertEqual(sum(a!=b for a,b in zip(base,cross[0],strict=True)),2)

    def test_limits_and_ties(self):
        self.assertEqual(h["shortlist"]("halve", [[0,0]]*6),[0,1,2])
        first = [[3,5],[2,3],[1,2],[1,-10],[-10,1],[-2,0]]
        self.assertEqual(h["shortlist"]("adaptive",first),[0,1,2,3,4])
        self.assertEqual(len(h["shortlist"]("raw",first)),6)

    def test_retention(self):
        sample = [(0,str(i),[str(i%3)]*12,0) for i in range(40)]
        data = {i:sample for i in range(4038,4050)}
        test = {i:sample for i in h["api"]["YEARS"]}
        masked = h["b"]["mask"](test)
        fit, replay = m["Fits"](data), h["Replay"](data)
        for mode in h["modes"]:
            primary = h["run"](fit,masked,mode,False)
            self.assertEqual(primary,h["run"](replay,masked,mode,True))
            self.assertEqual([r["child"] for r in primary[0]],[base]*3)
            if mode=="halve":
                self.assertEqual([r["costs"][-2][2] for r in primary[0]],[4]*3)


if __name__=="__main__":
    unittest.main()
