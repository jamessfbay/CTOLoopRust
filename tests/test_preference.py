import json
from pathlib import Path
import runpy
import subprocess
import unittest

t = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/preference_trial.py"))
review = t["review"]


class Preference(unittest.TestCase):
    def test_deduplication_and_ties(self):
        task = dict(scope="all", options=[dict(action=k,rank=[0]*6) for k in (2,1,1,2,2,2)])
        prompts = t["unique"](task)
        self.assertEqual(list(prompts), [1,2])
        logits = {p:[1,1] for p in prompts.values()}
        self.assertEqual(t["choice"](task,logits),1)
        logits[prompts[2]] = [5,0]
        task["options"].reverse()
        self.assertEqual(review.permutation(task,t["scores"](task,logits)),2)
        task["options"][0]["rank"][1] = 1
        with self.assertRaises(ValueError):
            t["unique"](task)

    def test_cutoff(self):
        hist = {str(i):{s:[[0,0]]+[[k+i,70-k] for k in range(66)] for s in t["routes"]}
                for i in range(4)}
        args = ((2,3), [0,1,0,0,0,0])
        expected = t["prepare"](hist,*args)
        del hist["3"]
        self.assertEqual(t["prepare"](hist,*args),expected)
        practice = expected[0]
        negative = [dict(actions=list(t["unique"](x)), reward=[[-1,1]]*len(t["unique"](x)))
                    for x in practice]
        self.assertEqual(t["edit"](practice,negative,{p:[0,1] for p in expected[2]}),0)

    def test_dominance(self):
        row = dict(actions=[0,1,2,3], reward=[[0,0],[1,2],[2,1],[0,3]])
        self.assertEqual(review.pairs(row),[[1,0],[2,0]])
        row["actions"][2] = 1
        with self.assertRaises(ValueError):
            review.pairs(row)

    def test_rust_endpoints(self):
        zero = [0.]*2048
        one = [1.]+zero[1:]
        task = dict(hidden=[zero,one], actions=[0,1], reward=[[0,0],[1,1]])
        request = dict(norm=[1.]*2048, rows=[one,zero], tasks=[task])
        reply = json.loads(subprocess.check_output([t["worker"]],input=t["encode"](request),env={}))
        review.review(request,reply)
        reply["losses"][-1] *= 0.8
        with self.assertRaises(ValueError):
            review.review(request,reply)


if __name__=="__main__":
    unittest.main()
