"""Worker parity and rejection tests with no hotel labels."""
from pathlib import Path
import json
import random
import runpy
import subprocess
import unittest

review = runpy.run_path(str(Path(__file__).with_name("check_stage_editor.py")))
e = review["e"]


class StageEditor(unittest.TestCase):
    def test_signed_gains_and_ties(self):
        rng = random.Random(797)
        for _ in range(30):
            old = [rng.randrange(5) for _ in range(6)]
            d = [[[rng.randrange(-2,3) for _ in range(2)] for _ in range(6)] for _ in range(2)]
            scores = [[[[rng.randrange(-3,4) for _ in range(2)] for _ in range(2)]
                       for _ in range(5)] for _ in range(6)]
            seeds = e["call"](kind="Generate",rule=old,diagnosis=d)
            self.assertEqual(seeds,review["generate"](old,d))
            updated = e["call"](kind="Revise",rule=old,scores=scores)
            self.assertEqual(updated,review["revise"](old,scores))
            self.assertLessEqual(sum(i!=j for i,j in zip(updated,old)),2)

    def test_bad_frames(self):
        base = dict(kind="Generate",rule=[0]*6,diagnosis=[[[0,0]]*6]*2)
        for patch in (dict(outcome=1),dict(rule=[5]*6),dict(diagnosis=[]),dict(rule=[0]*7),
                      dict(kind="Revise"),dict(kind="Deploy")):
            reply = subprocess.run([e["worker"]],input=json.dumps(dict(base,**patch)).encode(),
                                   capture_output=True,env={},timeout=10)
            self.assertNotEqual(reply.returncode,0)
            self.assertEqual(reply.stdout,b"")


if __name__=="__main__":
    unittest.main()
