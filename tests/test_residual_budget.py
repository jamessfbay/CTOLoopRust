from pathlib import Path
import runpy
import unittest

b = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/residual_budget.py"))


class Budget(unittest.TestCase):
    def test_membership(self):
        data = {period: [(0, str(i), ["x"]*12, i%2) for i in range(43)] for period in range(3)}
        for quarters in range(1, 4):
            panels = [b["sample"](data, quarters, k) for k in range(4)]
            for period in data:
                for row in data[period]:
                    self.assertEqual(sum(row in s[period] for s in panels), quarters)
        self.assertEqual(b["sample"](data, 4, 0), data)
        with self.assertRaises(ValueError):
            b["sample"](data, 4, 1)

    def test_limited_history(self):
        rows = [(0, str(i), [str(i%3)]*12, 0) for i in range(100)]
        train = {t: rows for t in range(4038, 4050)}
        annual = {year: rows for year in b["api"]["YEARS"]}
        queries = b["mask"](annual)
        self.assertTrue(all(len(row)==3 for batch in queries.values() for row in batch))
        sample = b["sample"](train, 1, 0)
        record, pending = b["trajectory"](sample, queries, 1, 0)
        self.assertEqual(record["count"], 300)
        self.assertEqual([r["train_count"] for r in record["rounds"]], [200]*3)
        self.assertFalse(any(r["edited"] for r in b["score"](record, pending, annual)))
        pending[0]["raw"][0] += 1
        with self.assertRaises(ValueError):
            b["score"](record, pending, annual)

    def test_mixing(self):
        blend = b["blend"]
        self.assertEqual(blend([40, 0], [0, 100], 1), [30, 25])
        self.assertEqual(blend([40, 0], [0, 100], 4), [0, 100])
        with self.assertRaises(ValueError):
            blend([1], [], 3)
        with self.assertRaises(ValueError):
            blend([1], [1], 0)

    def test_guard(self):
        def result(h, e):
            return dict(hit_delta_micro=h, error_drop=e)
        self.assertTrue(b["guarded"]([result(2,1), result(-1,0)]))
        for pair in ((0,1), (1,0), (1,-1), (-1,1)):
            self.assertFalse(b["guarded"]([result(*pair), result(0,0)]))


if __name__=="__main__":
    unittest.main()
