"""Regression checks for isolation, stable tie handling, costs and paired comparisons."""
import json
from pathlib import Path
import runpy
import subprocess
import unittest

tools = Path(__file__).resolve().parents[1]/"tools"
rct,stock,sec = [runpy.run_path(str(tools/f"{name}_budget.py")) for name in ("rct","stock","challenge")]


class RCT(unittest.TestCase):
    def test_rank_is_feature_only(self):
        f = dict(recency=2,history_cents=40000,mens=1,womens=0,newbie=1)
        self.assertEqual(rct["features"]("email",[(0,(f,"none",0,0)),(1,(f,"women",10,1))]),[95,95])
        req = dict(kind="rank",bits=[0]*18+[95,95],weights=[0,21,0,63,2,0,18],divisor=10)
        self.assertEqual(rct["job"](**req),[18,19])
        out = subprocess.run([rct["worker"]],input=json.dumps(dict(req,outcomes=[0])).encode(),capture_output=True)
        self.assertNotEqual(out.returncode,0)
        self.assertEqual(out.stdout,b"")

    def test_email_direction(self):
        rows = [(i,({},arm,2.5,1)) for i,arm in enumerate(["men","women","none"])]
        self.assertEqual(rct["targets"]("email",rows),[750,0,-750])

    def test_call_direction(self):
        rows = [((),t,y) for t,y in [(0,1),(1,1),(1,0),(0,0)]]
        self.assertEqual(rct["targets"]("retention",rows),[2000000,-2000000,0,0])
        self.assertEqual(rct["paired"]("retention",rows,[0],[0])["estimate"],0.)

    def test_order(self):
        for seed in rct["seeds"]:
            masks = rct["order"](seed)
            self.assertEqual((masks[0],len(set(masks))),(127,64))


class Stock(unittest.TestCase):
    def test_no_contemporaneous_demand(self):
        r = stock["simulate"]([[0]*4+[100,0]],4,6,[4,4,0],4)
        self.assertEqual((r["missed"],r["holding"],r["cost"]),(100,25,425))

    def test_inventory_carries(self):
        r = stock["simulate"]([[10,10,0,0,10]],2,5,[2,4,0],4)
        self.assertEqual((r["holding"],r["missed"]),(20,0))


class Challenge(unittest.TestCase):
    def test_prefix(self):
        decisions = [dict(take=x) for x in (False,True,True,True)]
        gains = [[99,99],[5,2],[5,2],[5,3]]
        self.assertEqual([sec["select"](decisions,gains,k) for k in range(5)],[None,None,1,1,3])

    def test_batches(self):
        batches = sec["batches"](list(range(18)))
        self.assertEqual(list(map(len,batches)),[7,7,4])
        self.assertEqual(sum(batches,[]),list(range(18)))


if __name__=="__main__":
    unittest.main()
