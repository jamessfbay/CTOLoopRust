"""Exercise the compiled Rust worker with valid and adversarial development fixtures."""
from copy import deepcopy
from pathlib import Path
import random
import runpy
import subprocess
import unittest

trial = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/rule_growth_trial.py"))


def context(parent, losses):
    return dict(parent=parent,losses=losses,
                seeds=trial["h"]["candidates"]("hybrid",parent,losses,True))


def request():
    ctx = context(trial["t"]["baseline"], [[[0,0]]*6]*2)
    frame = dict(context=ctx,first=[[-i,-i] for i in range(6)],
                 second=[[0,0],[-1,-1],[-2,-2],None,None,None])
    return dict(mode="meta",current=ctx,history=[frame])


class GrowthTest(unittest.TestCase):
    def reject(self, req):
        result = subprocess.run([trial["worker"]],input=trial["encode"](req),
                                capture_output=True,env={},timeout=10)
        self.assertNotEqual(result.returncode,0)
        self.assertFalse(result.stdout)

    def test_block_future_and_tampered_lineage(self):
        req = request()
        self.reject(dict(req,annual=[]))
        self.reject(dict(req,history=req["history"]*3))
        self.reject(dict(req,current=dict(req["current"],parent=[[1,2,2]]*6)))
        self.reject(dict(req,mode="unrestricted"))
        req["history"][0]["second"].reverse()
        self.reject(req)

    def test_reject_alias(self):
        req = request()
        ctx = req["current"]
        ctx["seeds"][0] = deepcopy(ctx["parent"])
        ctx["seeds"][0][0][0] = 1
        ctx["seeds"][1] = deepcopy(ctx["seeds"][0])
        ctx["seeds"][1][0][0] = 2
        self.reject(req)

    def test_meta_and_ablation(self):
        req = request()
        def rates(mode):
            return trial["generate"](dict(req,mode=mode),False)["policy"]["rates"]
        self.assertEqual(set(rates("learn").values()),{2})
        self.assertIn(3,rates("meta").values())
        req["history"][0]["second"][:3] = [[-3,-3],[-2,-2],[-1,-1]]
        self.assertIn(1,rates("meta").values())

    def test_replay_across_contexts(self):
        rng = random.Random(732)
        def pair():
            return [rng.randrange(-5,6) for _ in range(2)]
        for _ in range(10):
            for mode in ("static","learn","meta","recover"):
                parent = trial["t"]["baseline"]
                history = []
                for age in range(3):
                    ctx = context(parent,[[pair() for _ in range(6)] for _ in range(2)])
                    req = dict(mode=mode,current=ctx,history=history)
                    actual = trial["generate"](req,False)
                    self.assertEqual(actual,trial["generate"](req,True))
                    edits = actual["edits"]
                    self.assertEqual(edits[:4],ctx["seeds"][:4])
                    self.assertEqual(len({trial["canonical"](p) for p in [parent,*edits]}),7)
                    active = age and (mode!="recover" or parent==history[-1]["context"]["parent"])
                    if not active:
                        self.assertEqual(edits,ctx["seeds"])
                    if active:
                        for size,p in enumerate(edits[4:],1):
                            diff = [(i,j) for i in range(6) for j in range(3) if p[i][j]!=parent[i][j]]
                            self.assertEqual(len(diff),size)
                            self.assertEqual(len({i for i,j in diff}),size)
                            self.assertEqual(len({j for i,j in diff}),size)
                    first = [pair() for _ in range(6)]
                    keep = trial["prior"]["oracle"]["ranking"](first,2)[:3]
                    second = [pair() if i in keep else None for i in range(6)]
                    history.append(dict(context=ctx,first=first,second=second))
                    gains = {i:[a+b for a,b in zip(first[i],second[i],strict=True)] for i in sorted(keep)}
                    winner = max((i for i in gains if min(gains[i])>0),key=gains.get,default=None)
                    if winner is not None:
                        parent = edits[winner]


if __name__=="__main__":
    unittest.main()
