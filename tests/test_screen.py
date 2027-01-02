"""Model parity, isolation and mandatory incumbent coverage."""
from pathlib import Path
import json
import random
import runpy
import subprocess
import unittest
import numpy as np

audit = runpy.run_path(str(Path(__file__).with_name("check_screen.py")))
r = audit["r"]


class Screening(unittest.TestCase):
    def test_sparse_history_matches_numpy(self):
        rng = random.Random(103)
        def frame():
            return dict(parent=[rng.randrange(5) for _ in range(6)],early=[
                [[rng.randrange(-4,5),rng.randrange(-30,31)] for _ in range(5)] for _ in range(6)])
        def past():
            f = frame()
            late = [[[rng.randrange(-3,4),rng.randrange(-15,16)] if j==old or rng.random()<0.55 else None
                     for j in range(5)] for old in f["parent"]]
            return dict(frame=f,late=late)
        for _ in range(6):
            f = frame()
            logits = [[rng.randrange(5) for _ in range(5)] for _ in range(6)]
            history = [past() for _ in range(4)]
            for a in r["arms"][2:]:
                sel = r["screen"](a,f,history,logits)
                keep,w,n = audit["select"](a,f,history,logits)
                self.assertEqual(sel["chosen"],keep)
                self.assertEqual(sel["observed"],n)
                np.testing.assert_allclose(sel["weights"],w,atol=1e-10,rtol=0)

    def test_late_scores_not_allowed_in_current_frame(self):
        f = dict(parent=[0]*6,early=[[[0,0]]*5]*6)
        req = dict(mode="fixed",k=1,history=[],current=f)
        for patch in (dict(current=dict(f,late=[])),dict(current=dict(f,target=0)),
                      dict(mode="blend"),dict(k=0),dict(qwen=[[0]*5]*6)):
            result = subprocess.run([r["worker"]],input=json.dumps(dict(req,**patch)).encode(),
                                    capture_output=True,env={},timeout=10)
            self.assertNotEqual(result.returncode,0)
            self.assertEqual(result.stdout,b"")

    def test_unobserved_candidates_cannot_be_promoted(self):
        f = dict(parent=[0]*6,early=[[[0,0],[200,200],[4,4],[2,2],[0,0]]]*6)
        self.assertEqual(r["revise"](f,[[[0,0],None,None,None,None]]*6),f["parent"])


if __name__=="__main__":
    unittest.main()
