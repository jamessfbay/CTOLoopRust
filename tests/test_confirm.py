"""Boundary tests for the Rust confirmation worker and group filtering."""
import json
from pathlib import Path
import runpy
import subprocess
import unittest

audit = runpy.run_path(str(Path(__file__).with_name("check_confirm.py")))
r, ref = audit["r"], audit["ref"]


def request(**changes):
    data = dict(first=[[4,6],[2,5],[0,4],[0,3],[0,2],[0,1]],
                second=[[-1,1],[-1,-1],[-1,-1],None,None,None],
                challenge=[[0,0],[0,0]],incumbent=0,take=False)
    return subprocess.run([r["worker"]],input=json.dumps(dict(data,**changes)).encode(),
                          env={},capture_output=True,timeout=10)


class TestConfirm(unittest.TestCase):
    def test_worker_agrees_at_boundaries(self):
        for hits in (-1,0,1):
            for error in (-1,0,1):
                second = [[hits,error],[-1,-1],[-1,-1],None,None,None]
                expected = ref["rejected"](dict(take=False,incumbent=0),second)
                self.assertIs(json.loads(request(second=second).stdout),expected)
                self.assertIs(expected,hits<=0 or error<=0)

    def test_no_winner_and_strict_crossover(self):
        self.assertIs(json.loads(request(first=[[0,0]]*6,incumbent=None).stdout),False)
        self.assertIs(json.loads(request(challenge=[[4,7],[0,1]],take=True).stdout),False)
        self.assertIs(json.loads(request(challenge=[[3,8],[0,0]]).stdout),True)

    def test_forged_decisions_and_extra_labels(self):
        for patch in (dict(take=True),dict(incumbent=2),dict(annual=True),dict(second=[None]*6),
                      dict(challenge=[[0,0]]),dict(incumbent=-1)):
            bad = request(**patch)
            self.assertNotEqual(bad.returncode,0)
            self.assertEqual(bad.stdout,b"")

    def test_filter_only_current_complete_groups(self):
        batch = [dict(variants=dict(previous=dict(veto=not v),current=dict(veto=v)))
                 for v in (True,False,True,False)]
        indices = r["supervision"](batch)
        self.assertEqual(indices,[1,3])
        self.assertEqual(r["subset"](range(24),indices),[*range(6,12),*range(18,24)])
        self.assertEqual(r["supervision"](batch[::2]),[])

    def test_guard_prefix(self):
        self.assertEqual(ref["guard"]([[2,4],[3,2],[4,5],[4,3]],[True]*4),2)
        self.assertEqual(ref["guard"]([[2,4],[3,2]],[True]*2),0)
        self.assertIsNone(ref["guard"]([[2,4]],[False]))


if __name__=="__main__":
    unittest.main()
