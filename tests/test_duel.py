"""Test the compiled worker and the reference with independent trial histories."""
from copy import deepcopy
from pathlib import Path
import random
import runpy
import subprocess
import unittest

trial = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/duel_trial.py"))


def context(parent):
    seeds = trial["h"]["candidates"]("hybrid",parent,[[[0,0]]*6]*2,True)
    return dict(parent=parent,seeds=seeds)


class TestDuel(unittest.TestCase):
    def reject(self,req):
        out = subprocess.run([trial["worker"]],env={},input=trial["encode"](req),
                             timeout=10,capture_output=True)
        self.assertNotEqual(out.returncode,0)
        self.assertEqual(out.stdout,b"")

    def test_invalid_history(self):
        ctx = context(trial["t"]["baseline"])
        frame = dict(context=ctx,first=[[1,1]]*6,second=[[0,0]]*3+[None]*3,
                     challenge=[[0,0]]*2)
        req = dict(learn=True,gate="confirm",history=[frame],current=None)
        self.reject(dict(req,annual=[]))
        self.reject(dict(req,history=[dict(frame,annual=1)]))
        self.reject(dict(req,current=ctx))
        self.reject(dict(req,history=[frame]*4))
        self.reject(dict(req,history=[dict(frame,second=[[0,0]]*6)]))
        self.reject(dict(req,history=[dict(frame,second=[None]*3+[[0,0]]*3)]))
        bad = deepcopy(ctx)
        bad["seeds"][0] = bad["parent"]
        self.reject(dict(req,history=[],current=bad))

    def test_extreme_and_tie(self):
        ctx = context(trial["t"]["baseline"])
        big = 2**63-1
        frame = dict(context=ctx,first=[[big,big]]*6,
                     second=[[big,big]]*3+[None]*3,challenge=[[big,big]]*2)
        decision = trial["call"]("pareto",[frame],None,False)["decisions"][0]
        self.assertFalse(decision["take"])
        self.assertEqual(decision["incumbent"],0)

    def test_three_generations(self):
        rng = random.Random(1214)
        def gain():
            return [rng.randrange(-3,4) for _ in range(2)]
        for mode in trial["modes"][1:]:
            for _ in range(8):
                parent = trial["t"]["baseline"]
                history = []
                for _ in range(3):
                    ctx = context(parent)
                    before = trial["call"](mode,history,ctx,False)
                    self.assertEqual(before,trial["call"](mode,history,ctx,True))
                    first = [gain() for _ in range(6)]
                    keep = sorted(range(6),key=lambda j:first[j][::-1],reverse=True)[:3]
                    second = [gain() if i in keep else None for i in range(6)]
                    skip = mode.startswith("lazy") and any(
                        all(a+b>0 for a,b in zip(first[i],second[i],strict=True)) for i in keep)
                    history.append(dict(context=ctx,first=first,second=second,
                                        challenge=None if skip else [gain(),gain()]))
                    result = trial["call"](mode,history,None,False)
                    self.assertEqual(result,trial["call"](mode,history,None,True))
                    self.assertEqual(result["decisions"][:-1],before["decisions"])
                    parent = result["decisions"][-1]["child"]


if __name__=="__main__":
    unittest.main()
