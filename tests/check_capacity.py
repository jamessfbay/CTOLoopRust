from collections import Counter
from itertools import product
import json
from pathlib import Path
import runpy
import sys
import unittest

ctx = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/contrast_preflight.py"))
review, index = ctx["review"],ctx["index"]
gate, capacity = ctx["trial"].gate,ctx["capacity"]


class Tests(unittest.TestCase):
    def test_scalar_equivalence(self):
        xs = list(product(range(8),repeat=3))
        policies = [set(),{(4,0)},{(4,0)},{(2,0),(4,0)},{(0,1),(2,1)}]
        for mask in [1,3,5,7]:
            expected = Counter()
            for keys in policies:
                signature = []
                for i,options in enumerate(xs):
                    base = review.parent(options)
                    delta = review.changes([x & mask for x in options])
                    prediction = review.choose(delta,base,keys)
                    if prediction!=base:
                        signature.append((i,prediction))
                expected[tuple(signature)]+=1
            self.assertEqual(index.signatures(xs,mask,policies),expected)

    def test_ambiguity(self):
        self.assertEqual(index.signatures([[0,4,4]],7,[{(4,0)}]),{():1})
        for mask,keys in [(6,[{(4,0)}]),(7,[{(0,0)}])]:
            with self.assertRaises(ValueError):
                index.signatures([[0,4]],mask,keys)

    def test_group_limit(self):
        for groups,blocked in [(6,True),(7,False)]:
            windows = {k:{i+100*k:str(i%groups) for i in range(100)} for k in range(6)}
            first = tuple((k*100+i,1) for k in range(6) for i in range(5))
            second = tuple((i+5,j) for i,j in first)
            result = capacity.inspect(gate,windows,[first,second])
            self.assertTrue(result["individual_count_insufficient"])
            self.assertEqual(result["union_impossible"],blocked)
            self.assertFalse(result["scored"] or result["production_authorized"] or result["l5_verified"])

    def test_malformed(self):
        windows = {k:{k:str(k)} for k in range(6)}
        for sig in [((6,0),),((0,1),(0,2)),((False,0),),((1,-1),)]:
            with self.assertRaises(ValueError):
                capacity.inspect(gate,windows,[sig])
        windows[1]={0:"same"}
        with self.assertRaises(ValueError):
            capacity.inspect(gate,windows,[()])

    def test_real_inputs(self):
        self.assertEqual([(s["distinct"],s["unchanged"]) for s in result["per_seed"]],
                         [(13,55),(13,52),(14,54)])
        rows = [x for _,x in sorted(result["windows"].items())]
        self.assertEqual([x["max_changes"] for x in rows],[5,3,6,5,2,4])
        self.assertEqual([x["union_cases"] for x in rows],[10,5,12,8,5,6])
        self.assertEqual([x["union_groups"] for x in rows],[6,5,8,5,5,5])
        self.assertEqual(sum(x["union_impossible"] for x in rows),5)
        self.assertTrue(result["union_impossible"])
        self.assertFalse(result["scored"])


if __name__=="__main__":
    result = json.loads(Path(sys.argv.pop(1)).read_bytes())
    unittest.main()
