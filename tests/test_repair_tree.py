from datetime import date
from pathlib import Path
import runpy
import unittest

tools = Path(__file__).resolve().parents[1]/"tools"
tree = runpy.run_path(str(tools/"repair_tree_trial.py"))
route = runpy.run_path(str(tools/"mature_transfer.py"))
Example = tree["source"].Example


def row(year):
    return Example("i","c",date(year,1,1),("a","b","d"),(0,1,3),
                   "d" if year<=2015 else None)


class Tree(unittest.TestCase):
    def test_geometry(self):
        early = date(2013,1,1)
        r = row(2014)
        info = dict.fromkeys(r.choices,(early,False))
        info["c"] = (r.day,False)
        xs = tree["features"](r,info)
        self.assertEqual(len(xs),2)
        self.assertEqual(xs[0]&(1<<57),1<<57)
        self.assertEqual(xs[1]&2,2)
        self.assertEqual(tree["labels"](r,xs,True),[(xs[1],1,1024)])
        info["a"] = (r.day,False)
        with self.assertRaises(ValueError):
            tree["features"](r,info)

    def test_no_leak(self):
        with self.assertRaises(ValueError):
            tree["labels"](row(2016),[1,2],True)
        with self.assertRaises(ValueError):
            tree["objective"]([row(2015)],[0])
        self.assertEqual(tree["choose"]([row(2016)],[555555,555555],500000),[1])
        self.assertEqual(tree["choose"]([row(2016)],[600000,500000],500000),[0])

    def test_veto(self):
        def selected(tune,incumbent):
            return tree["witnessed"]({"split":None},{"c":[0,1]},3,tune,[2]*len(tune),
                                      [row(2016)],[2],[incumbent])
        self.assertEqual(selected([],1),[1])
        self.assertEqual(selected([row(2014)],1),[2])
        self.assertEqual(selected([row(2014)],0),[0])
        self.assertEqual(selected([row(2014),row(2014)._replace(target="b")],1),[1])
        with self.assertRaises(ValueError):
            selected([row(2015)],1)

    def test_verification(self):
        request = dict(train=[(0,0,1024),(1<<63,1,1024)]*8,queries=[0,1<<63])
        reference = tree["review"].reference(request)
        self.assertEqual(reference["tree"]["split"][0],63)
        reference["predictions"][1][0] += 1
        with self.assertRaises(ValueError):
            tree["review"].verify(request,reference)

    def test_local_is_a_control(self):
        select = route["select"]
        self.assertEqual(select(None),"cold")
        base = dict(hits=10,brier=.2,feature_checks=100)
        history = dict(cold=base,local=dict(base,hits=11),filing_7=dict(base,hits=11))
        self.assertEqual(select(history),"cold")
        history["filing_7"]["hits"] = 12
        self.assertEqual(select(history),"filing_7")
        history["filing_7"]["feature_checks"] += 1
        self.assertEqual(select(history),"cold")


if __name__=="__main__":
    unittest.main()
