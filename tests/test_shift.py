"""Adversarial local checks for selection, maturity and blind predictions."""
from pathlib import Path
import random
import runpy
import subprocess
import unittest

a = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/shift_trial.py"))


def job(seed):
    rng = random.Random(seed)
    def row():
        return dict(x=[rng.randrange(8) for _ in range(5)],score=rng.randrange(10001),
                    gap=rng.randint(-10000,10000))
    def training(n):
        return [(row(),rng.randrange(2)) for _ in range(n)]
    return dict(fit=training(63),tune=training(66),queries=[row() for _ in range(7)],
                groups=[i%3 for i in range(66)],
                proposals=[[rng.randrange(10001) for _ in range(73)] for _ in range(3)])


def validate(req):
    result = a["f"]["rust"](a["worker"],req)
    a["review"].verify(req,result)
    return result


class Shift(unittest.TestCase):
    def test_differential(self):
        for seed in range(16):
            validate(job(seed))

    def test_decisions_ignore_query_values(self):
        req = job(8)
        before = validate(req)
        for r in req["queries"]:
            r["score"] = 0
            r["x"] = [7]*5
        for p in req["proposals"]:
            p[-7:] = [10000]*7
        after = validate(req)
        for method in ("previous","additive"):
            for k in ("evidence","choices"):
                self.assertEqual(before[method][k],after[method][k])

    def test_no_query_label(self):
        req = job(10)
        req["queries"][0]["label"] = 1
        out = subprocess.run([a["worker"]],input=a["encode"](req),capture_output=True,timeout=10,env={})
        self.assertNotEqual(out.returncode,0)
        self.assertIn(b"unknown field",out.stderr)

    def test_tamper(self):
        req = job(2)
        for field in ("evidence","choices","scores"):
            res = validate(req)
            res["additive"][field].pop()
            with self.assertRaises(ValueError):
                a["review"].verify(req,res)

    def test_single_lucky_correction(self):
        req = job(7)
        for i,(r,_) in enumerate(req["tune"]):
            r["score"] = 5000
            req["tune"][i] = (r,int(i==0))
        req["proposals"] = [[5000]*73 for _ in range(3)]
        req["proposals"][1][0] = 10000
        self.assertEqual(validate(req)["previous"]["choices"],[1,1,None])


if __name__=="__main__":
    unittest.main()
