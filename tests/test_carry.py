from pathlib import Path
import runpy
import unittest

c = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/residual_carry.py"))
ref = c["ref"]


class Carry(unittest.TestCase):
    def test_order_and_rounding(self):
        def stages(score):
            return [[50000]] + [[score] for _ in range(6)]
        for q in range(1,5):
            items = [stages(k) for k in (100000,0,50001)]
            result = c["controller"]("Combine",quarters=q,members=items,edits=[stages(0)])
            last = 100000
            for value in (0,50001,0):
                last = ((4-q)*last+q*value+2)//4
            self.assertEqual(result["children"][0][-1],[last])
        with self.assertRaises(ValueError):
            ref["combine"](3,items,[[[49999]]*7])

    def test_split_and_deduplicate(self):
        variants = [[[i,0,1]]*6 for i in range(9)]
        chunks = c["groups"](variants+[variants[1]])
        self.assertEqual([len(part) for part in chunks],[8,1])
        self.assertEqual(chunks[0][-6:],variants[-6:])
        self.assertEqual(c["work"](1,variants[:1]*2),66)

    def test_retained_parent_and_cache(self):
        batch = [(0,str(i),[str(i%4)]*12,0) for i in range(30)]
        train = {period:batch for period in range(4038,4050)}
        annual = {year:batch for year in c["api"]["YEARS"]}
        rows, pending, _ = c["experiment"](train,c["b"]["mask"](annual),2)
        self.assertEqual([r["selected"] for r in rows],[0,0,0])
        self.assertEqual([len(r["costs"]) for r in rows],[5,3,3])
        self.assertTrue(all(r["parent"]==r["child"] for r in rows))
        self.assertTrue(all(not r["contrast"]["both"] for r in c["score"](rows,pending,annual)))
        pending[0][0][0]+=1
        with self.assertRaises(ValueError):
            c["score"](rows,pending,annual)

    def test_no_partial_gain(self):
        base = c["t"]["baseline"]
        edits = c["b"]["review"]["expand"](base,[[0]*6]*2)
        decision = c["controller"]("Advance",quarters=1,parent=[base],edits=edits,
                                   gains=[[0,0],[10,-1],[0,1],[-1,2],[0,0],[2,0],[-1,-1]])
        self.assertEqual(decision,dict(selected=0,lineage=[base]))


if __name__=="__main__":
    unittest.main()
