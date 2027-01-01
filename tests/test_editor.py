"""Check the Rust boundary and mutation audit on small hand-built examples."""
import copy
from fractions import Fraction
from pathlib import Path
import runpy
import subprocess
import unittest

a = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/editor_trial.py"))
review = a["review"]


def source(x,y):
    def m(v):
        return dict(count=10, cross=v, spread=100)
    return [m(x),m(y)]


class TestEditor(unittest.TestCase):
    def setUp(self):
        self.args = dict(sources=[source(33,61)],parent=[],editor=a["DUAL"],evolve=True)

    def run_rust(self, request):
        return subprocess.run([a["worker"]], input=a["encode"](request), env={},
                              capture_output=True, timeout=10, check=False)

    def test_precommit(self):
        events = []
        row = a["edit"]([source(33,61)],[],a["DUAL"],True,lambda k,v:events.append((k,v)))
        self.assertEqual([k for k,_ in events],["registered","evaluated"])
        self.assertEqual(events[0][1][1],row["trials"])
        self.assertEqual(row["source_evaluations"],4)
        self.assertEqual(len(set(map(tuple,row["trials"]))),3)

    def test_ledger_forgery(self):
        row = a["edit"]([source(33,61)],[],a["DUAL"],True,lambda *_:None)
        request = dict(self.args,registered=row["trials"])
        for key in ("deltas","editor","trials","program","prior"):
            bad = copy.deepcopy(row)
            bad[key].append(0)
            with self.assertRaises(ValueError):
                review.verify(request,bad)
        self.assertNotEqual(self.run_rust(dict(request,registered=a["APPEND"])).returncode,0)

    def test_prevent_answers(self):
        for fields in [dict(labels=[0]),dict(sources=[]),dict(parent=[16]*4),dict(editor=[[2]]*3)]:
            self.assertNotEqual(self.run_rust(dict(self.args,**fields)).returncode,0)

    def test_time_boundary(self):
        memory = {m:m for m in range(100)}
        self.assertEqual(a["challenge"](memory,95),[[90,91]])
        del memory[91]
        with self.assertRaises(KeyError):
            a["challenge"](memory,95)

    def test_adaptive_replays(self):
        sources = [source(0,80),source(75,0),source(35,40)]
        for target in a["STARTS"]+[[4,-4],[-4,16,16]]:
            parent = target
            editor = a["DUAL"]
            for i in range(1,4):
                row = a["edit"](sources[:i],parent,editor,True,lambda *_:None)
                self.assertTrue(all(0<review.distance(parent,r)<=2 for r in row["trials"]))
                fixed = a["edit"](sources[:i],parent,editor,False,lambda *_:None)
                self.assertEqual(row["program"],fixed["program"])
                self.assertEqual(editor,fixed["editor"])
                self.assertEqual(row["deltas"],fixed["deltas"])
                parent,editor = row["program"],row["editor"]

    def test_inherited_gain_cannot_offset_harm(self):
        def block(h,e):
            return dict(n=20,starts=[[dict(hits=100,error=100),dict(hits=h,error=e)]]*7)
        for data,expected in [([block(101,99)],True),([block(101,99),block(99,99)],False),
                              ([block(101,100)],False),([block(101,99),block(100,100)],True)]:
            review.check_inheritance(data,expected)
            with self.assertRaises(ValueError):
                review.check_inheritance(data, not expected)

    def test_capacity_distinguishes_paths(self):
        cap = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/editor_capacity.py"))
        # Equal first-round outcomes can have different later-domain scores.
        states = {((1,1),(4,4)),((1,1),(0,0)),((1,1),(2,2))}
        self.assertEqual(cap["reachable"](["a","b"],states),[3,2])
        self.assertFalse(cap["better"]([(0,0),(0,0)],[(1,1),(2,-1)]))

    def test_exact_gains(self):
        val = Fraction(2,3)
        rows = [[(val,100)],[(val,99)],[(val+Fraction(1,10**25),98)],[(val+1,98)]]
        self.assertEqual(a["chain"](rows,1)["strict"],[False,True,False])


if __name__=="__main__":
    unittest.main()
