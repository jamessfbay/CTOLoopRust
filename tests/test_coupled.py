import copy
from pathlib import Path
import runpy
import unittest
import numpy as np

a = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/coupled_trial.py"))
review = a["verify"]
balanced = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/coupled_balanced.py"))


class Coupled(unittest.TestCase):
    def test_position_bias(self):
        prompt = dict(prompt="Rank pairs: A:0 B:1 C:2 D:3 E:4 F:5. Best letter:")
        frames = balanced["expand"]([prompt])
        batch = [dict(logits=[0,0,0,0,0,60],hidden=[]) for _ in frames]
        self.assertEqual(balanced["pool"](frames,batch)[0]["logits"],[10]*6)
        for i,frame in enumerate(frames):
            batch[i]["logits"][frame["order"].index(3)] += 2
        self.assertEqual(balanced["pool"](frames,batch)[0]["logits"],[10,10,10,12,10,10])
        examples,_ = balanced["augment"](frames,batch,[(0,3)])
        self.assertEqual(sorted(x["label"] for x in examples),list(range(6)))
        with self.assertRaises(ValueError):
            balanced["pool"]([frames[0]]*6,batch)

    def test_no_future(self):
        history = {str(t):{"all":[[0,0]]+[[t+j,100-j] for j in range(66)]} for t in (1,2,3)}
        p = a["proposal"](history,3,"all",[0,1,0,0,0,0])
        del history["3"]
        self.assertEqual(a["proposal"](history,3,"all",[0,1,0,0,0,0]),p)
        p["options"][0]["action"] += 1
        with self.assertRaises(ValueError):
            review.menu(dict(rule=p["rule"],history=[v["all"] for v in history.values()]),p["options"])

    def test_skip_negative_and_correct_bad_choice(self):
        options = [dict(action=i) for i in range(6)]
        tasks = [dict(period=t,scope="all",options=options) for t in (2,3)]
        bad = [[-1,2]]*6
        good = [[1,1],[3,-2],[2,2],[1,0],[0,0],[0,-1]]
        outputs = [dict(hidden=[],logits=[2,5,1,0,0,0])]*2
        result,_,keep,edit = a["supervise"]({"2":{"all":bad},"3":{"all":good}},tasks,outputs)
        self.assertEqual(keep,[1])
        self.assertEqual(result[1]["label"],2)
        self.assertEqual(edit,2)
        with self.assertRaises(ValueError):
            a["supervise"]({"2":{"all":bad},"3":{"all":bad}},tasks,outputs)

    def test_real_fit_interface(self):
        rng=np.random.default_rng(2027)
        req = dict(kind="fit",norm=[1.0]*2048,rows=rng.normal(0,0.01,(6,2048)).tolist(),
                   traces=[dict(label=i,hidden=rng.normal(size=2048).tolist()) for i in range(6)])
        reply=a["keejob"](req)
        review.verify_fit(req,reply)
        reply["norm"][0]=4
        with self.assertRaises(ValueError):
            review.verify_fit(req,reply)

    def test_unchanged_and_misaligned_reload(self):
        meta=dict(norm=[1.]*2048,rows=[],offset=1)
        old=[dict(hidden=[1.]*2048,logits=[0.]*6)]
        new=copy.deepcopy(old)
        new[0]["logits"][0]=1
        with self.assertRaises(ValueError):
            review.check_reload(meta,meta["norm"],meta,old,new)
        next_meta=dict(meta,norm=[1.1]*2048)
        with self.assertRaises(ValueError):
            review.check_reload(meta,next_meta["norm"],next_meta,old,new)


if __name__=="__main__":
    unittest.main()
