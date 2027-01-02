"""Check real Rust selection against hand examples and the frozen fork."""
import copy
import json
from pathlib import Path
import runpy
import subprocess
import unittest

r = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/recency_trial.py"))


def request(**changes):
    data = dict(early=[[2,7],[-2,6]],late=[[-1,2],[3,10]],incumbent=[0,0],
                eligible=[True,True],guard=True)
    return subprocess.run([r["worker"]],input=json.dumps(dict(data,**changes)).encode(),
                          env={},capture_output=True,timeout=10)


class TestRecency(unittest.TestCase):
    def test_rejects_leakage_or_unqualified_winner(self):
        for patch in (dict(annual=1),dict(eligible=[False,True]),dict(early=[]),
                      dict(incumbent=[1,1]),dict(guard=1),dict(late=[[1,1]])):
            result = request(**patch)
            self.assertNotEqual(result.returncode,0)
            self.assertEqual(result.stdout,b"")

    def test_guard_keeps_two_metric_requirement(self):
        changes = dict(early=[[4,7],[0,1]],late=[[1,2],[4,1]])
        self.assertEqual(json.loads(request(**changes).stdout),[0,0])
        self.assertEqual(json.loads(request(guard=False,**changes).stdout),[0,1])

    def test_rebuilds_winning_frame_without_mutating_parent(self):
        t = r["trial"]
        parent = [[0,1,2] for _ in range(6)]
        seeds = [copy.deepcopy(parent) for _ in range(6)]
        for j,seed in enumerate(seeds):
            seed[j][1] = 2
        contexts = [dict(parent=parent,seeds=seeds,support=s)
                    for s in ([5,4,3,2,1,0],[5,3,4,2,1,0])]
        programs = [r["u"]["control"]([],c)["proposal"]["program"] for c in contexts]
        prop = dict(contexts=contexts,programs=programs,memory=t["empty"]())
        frame = dict(first=[[-1,-1]]*6,second=[[-1,-1]]*3+[None]*3,
                     context=contexts[0],challenge=[[3,7],[-1,2]])
        reply = r["u"]["control"]([frame])
        e = dict(pick=0,early=[[3,7],[-2,6]],late=[[-1,2],[3,10]],eligible=[True,True],
                 frames=dict(joint=frame),decisions=dict(joint=reply["decisions"][0]),memory=reply["memory"])
        before = copy.deepcopy((prop,e))
        updated = r["rerank"](prop,e)
        self.assertEqual(before,(prop,e))
        self.assertEqual(updated["pick"],1)
        self.assertEqual(updated["frames"]["joint"]["challenge"],[[-2,6],[3,10]])
        self.assertEqual(r["child"](updated),programs[1])
        self.assertNotEqual(updated["memory"]["synergy"],e["memory"]["synergy"])


if __name__=="__main__":
    unittest.main()
