"""Verify all residual updates and the absence of evaluation feedback."""
from pathlib import Path
import random
import runpy
import unittest

a = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/boost_trial.py"))


def make(seed):
    rng = random.Random(seed)
    width = 2+seed%9
    def row():
        return [rng.randrange(8) for _ in range(width)]
    return dict(fit=[(row(),rng.randrange(2)) for _ in range(203)],queries=[row() for _ in range(55)])


def run(job):
    out = a["f"]["rust"](a["worker"],job)
    a["review"].verify(job,out)
    return out


class Boost(unittest.TestCase):
    def test_reference(self):
        for i in range(9):
            run(make(i))

    def test_conflicting_duplicates(self):
        job = make(1)
        job["fit"] = [([1,2,3],v) for v in [0,1,1]*70]+[([3,2,0],0)]
        result = run(job)
        self.assertEqual(result["scans"],2*3*72)
        self.assertEqual(result["unfolded"],211*3*72)

    def test_query_independence(self):
        job = make(7)
        before = run(job)
        job["queries"].reverse()
        after = run(job)
        for x,y in zip(before["candidates"],after["candidates"],strict=True):
            self.assertEqual(x["order"],y["order"])
            self.assertEqual(x["scores"],y["scores"][::-1])

    def test_tampered_search(self):
        job = make(4)
        out = run(job)
        out["candidates"][0]["order"][0] += 1
        with self.assertRaises(ValueError):
            a["review"].verify(job,out)

    def test_window_boundary(self):
        blocks = [[({0:i,1:j},j%2) for j in range(12)] for i in range(5)]
        project = a["f"]["p"]["inputs"]
        x = [[(list(r.values()),v) for r,v in block] for block in blocks]
        p = project(x[0],x[1],[r for block in x[2:] for r,v in block])
        rows = [dict(x=v) for v in p["queries"]]
        job = dict(fit=list(zip(rows[:12],range(12))),tune=list(zip(rows[12:24],range(12))),
                   queries=rows[24:])
        before = a["histories"](blocks,[job])
        for idx in (3,4):
            blocks[idx] = [(x,1-y) for x,y in blocks[idx]]
        self.assertEqual(before,a["histories"](blocks,[job]))
        self.assertEqual(len(before[0]["long"]),36)
        self.assertEqual(len(before[0]["short"]),12)


if __name__=="__main__":
    unittest.main()
