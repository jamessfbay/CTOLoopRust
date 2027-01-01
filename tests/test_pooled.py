"""Numerical, coverage and leakage tests for the offline training worker."""
from copy import deepcopy
import json
from pathlib import Path
import runpy
import subprocess
import unittest
import numpy as np

p = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/pooled_trial.py"))
review = p["review"]


def sample():
    rng = np.random.default_rng(8761)
    def matrix():
        return rng.normal(0,0.02,(6,2048)).tolist()
    task = dict(first=[[0,0]]*6, second=[[3,2],[2,3],[1,1],None,None,None],
                challenge=[[1,1],[1,1]],pair=[1,3],hidden=matrix(),
                logits=rng.normal(size=(6,6)).tolist())
    return dict(tasks=[task],norm=[1.]*2048,rows=matrix())


def run(req):
    return subprocess.run([p["trainer"]],input=p["encode"](req),capture_output=True,timeout=10)


class TestPooled(unittest.TestCase):
    def test_rotation_mapping(self):
        task = sample()["tasks"][0]
        z = np.asarray(task["logits"])
        scores = [sum(z[s,(k-s)%6] for s in range(6))/6 for k in range(6)]
        scores.append((scores[1]+scores[3])/2)
        edges = [[0,2],[1,2],[6,2]]
        self.assertEqual(review["edges"](task),edges)
        expected = np.mean([np.logaddexp(0.,scores[b]-scores[a]) for a,b in edges])
        self.assertAlmostEqual(review["loss"]([z],[task]),expected)
        self.assertAlmostEqual(review["loss"]([z+np.arange(6)],[task]),expected)

    def test_integrity(self):
        req = sample()
        reply = json.loads(run(req).stdout)
        review["review"](req,reply)
        for key,value in (("edges",[[[0,4]]]),("losses",[1,.5]),("norm",[1.13]*2048)):
            with self.assertRaises(ValueError):
                review["review"](req,dict(reply,**{key:value}))

    def test_no_invented_feedback(self):
        for key,value in (("pair",[1,1]),("second",[[0,0]]*6),("annual",1),
                          ("second",[[0,0]]*3+[None]*3)):
            req = deepcopy(sample())
            req["tasks"][0][key] = value
            if key=="second":
                req["tasks"][0]["challenge"] = [[0,0]]*2
            result = run(req)
            self.assertNotEqual(result.returncode,0)
            self.assertEqual(result.stdout,b"")


if __name__=="__main__":
    unittest.main()
