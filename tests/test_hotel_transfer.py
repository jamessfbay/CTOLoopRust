"""Chronology, feature masking, frozen evidence and packing invariants."""
from datetime import date
from itertools import combinations
from pathlib import Path
import runpy
import unittest

m = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/prefix_transfer.py"))
t, audit = m["t"],m["audit"]
months = t["targets"]


class Transfer(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.groups = t["booking"]["load"]()

    def test_targets_invisible_to_learning(self):
        for target in months:
            other = {k:[x._replace(label=1-x.label) for x in v] if k in months else v
                     for k,v in self.groups.items()}
            original = t["Hotel"](self.groups,target,0)
            swapped = t["Hotel"](other,target,0)
            self.assertEqual(original.train,swapped.train)
            self.assertEqual(original.data,swapped.data)
            self.assertFalse(set(original.months[:-1]) & set(months))
            self.assertTrue(all(len(row)==3 for row in original.data[4]))

    def test_late_outcome_rejected(self):
        groups = self.groups.copy()
        first = min(groups)
        groups[first] = [groups[first][0]._replace(settled=date(2018,1,1).toordinal())]
        with self.assertRaises(ValueError):
            t["Hotel"](groups,months[0],0)

    def test_missing_or_immature_windows(self):
        with self.assertRaises(ValueError):
            t["schedule"]({months[0]-i:[] for i in range(1,7)},months[0])

    def test_tampered_prediction(self):
        row = dict(lock=t["digest"]([1,2,3]))
        with self.assertRaises(ValueError):
            t["grade"]({},[(months[0],0,row,[1,2,4])])

    def test_optimal_two_batches(self):
        def work(ids):
            return len({tuple(v[:j]) for i,v in enumerate(programs) if i in ids for j in range(1,7)})
        for n in range(8,13):
            programs = [[(i//4,1,2)]*3+[(i%4,0,1)]*3 for i in range(n)]
            groups = m["split"](programs)
            self.assertEqual(sorted(k for block in groups for k in block),list(range(n)))
            self.assertTrue(all(1<=len(block)<=8 for block in groups))
            all_ids = set(range(n))
            optimum = min(work(a)+work(all_ids-set(a)) for size in range(n-8,9)
                          for a in combinations(range(n),size))
            self.assertEqual(sum(work(block) for block in groups),optimum)

    def test_packing_bound(self):
        for n in (0,13):
            with self.assertRaises(ValueError):
                m["split"]([[(0,1,2)]*6]*n)

    def test_expansion_preserves_parent_and_all_pair_choices(self):
        z = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/hotel_radius.py"))
        parent = [[0,1,2] for _ in range(6)]
        seeds = z["spread"](parent,[[[0,1]]*6,[[1,-1]]+[[1,0]]*5])
        self.assertEqual(parent,[[0,1,2]]*6)
        self.assertEqual([seed[i][2] for i,seed in enumerate(seeds)],[1,3,3,3,3,3])
        children = set()
        for a,b in combinations(range(6),2):
            order = [a,b]+[k for k in range(6) if k not in (a,b)]
            ctx = dict(parent=parent,seeds=seeds,support=[5-order.index(k) for k in range(6)])
            result = t["ref"]["duel"]["propose"](ctx,t["ref"]["empty"](),True)
            self.assertEqual(result["pair"],[a,b])
            children.add(t["digest"](result["program"]))
        self.assertEqual(len(children),15)


if __name__=="__main__":
    unittest.main()
