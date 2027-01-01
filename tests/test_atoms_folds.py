"""Check conditional replay and prevent selection from seeing omitted outcomes."""
from pathlib import Path
import runpy
import unittest

api = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/atoms_folds.py"))


def row(h, e):
    return dict(n=100, hits_micro=h*10**6, error=e*10**12)


class FoldReplay(unittest.TestCase):
    def test_omission(self):
        scores = {0: [row(5, 8)]*3, 1: [row(6, 7), row(7, 6), row(4, 9)]}
        result = api["omit_one"](0, scores)
        self.assertEqual([x["winner"] for x in result], [0, 0, 1])
        self.assertFalse(any(x["improved"] for x in result))
        self.assertEqual(result[-1]["hit_delta"], -1)
        self.assertEqual(result[-1]["brier_drop_micro"], -10000)
        scores[1][2] = row(8, 5)
        self.assertEqual(api["omit_one"](0, scores)[2]["winner"], 1)
        self.assertTrue(api["omit_one"](0, scores)[2]["improved"])

    def test_missing_fold(self):
        with self.assertRaises(ValueError):
            api["omit_one"](0, {0: [row(1, 1)]*2})

    def test_no_splicing(self):
        scores = {"0": [row(2, 9)]*3, "1": [row(3, 8)]*3,
                  "2": [row(5, 6), row(5, 6), row(1, 9)]}
        rounds = [dict(parent=0, child=1, ids=[0, 1, 2]),
                  dict(parent=1, child=1, ids=[1, 0])]
        mix = dict(scores={"0": scores["1"], "1": scores["0"],
                           "2": scores["0"], "3": scores["0"]}, winner=0)
        _, prefix = api["replay"](rounds, scores, mix)
        self.assertEqual(prefix, [1, 1, 0])


if __name__ == "__main__":
    unittest.main()
