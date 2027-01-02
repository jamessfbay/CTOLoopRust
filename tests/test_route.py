"""Check routing without model or booking access."""
from pathlib import Path
import json
import random
import runpy
import subprocess
import unittest

audit = runpy.run_path(str(Path(__file__).with_name("check_route.py")))
z = audit["z"]


class Routes(unittest.TestCase):
    def test_budget_and_order(self):
        rng = random.Random(1009)
        def frame():
            return dict(parent=[rng.randrange(5) for _ in range(6)],
                        early=[[[rng.randrange(-2,4),rng.randrange(-2,4)] for _ in range(5)] for _ in range(6)])
        for _ in range(6):
            current = frame()
            history = []
            for _ in range(2):
                old = frame()
                history.append(dict(frame=old,late=frame()["early"]))
            rows = [[rng.randint(-4,4) for _ in range(5)] for _ in range(6)]
            for policy in z["arms"][-5:]:
                expected = audit["oracle"](policy,current,history,rows)
                actual = z["choose"](policy,current,history,rows)
                self.assertEqual(actual,expected)
                # Mutating a withheld model response must leave the route unchanged.
                sparse = [v if j in actual["demand"] else None for j,v in enumerate(rows)]
                self.assertEqual(z["choose"](policy,current,history,sparse),expected)

    def test_cold_start_no_language_model(self):
        frame = dict(parent=[1]*6,early=[[[0,0]]*5]*6)
        for a in z["arms"][1:]:
            self.assertEqual(z["choose"](a,frame,[],[]),dict(chosen=[[0,2,3,4]]*6,demand=[]))

    def test_rejects_label_and_missing_or_extra_answers(self):
        request = dict(policy="ask_tie",early=[[[0,0]]*5]*6,parent=[0]*6)
        for patch in (dict(target=1),dict(late=[]),dict(readouts=[]),dict(readouts=[[0]*5]*7)):
            res = subprocess.run([z["worker"]],input=json.dumps(dict(request,**patch)).encode(),
                                 env={},capture_output=True,timeout=10)
            self.assertNotEqual(res.returncode,0)
            self.assertEqual(res.stdout,b"")


if __name__=="__main__":
    unittest.main()
