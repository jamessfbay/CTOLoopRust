"""Adversarial local examples for the adaptive candidate selector and its audit."""
from pathlib import Path
import runpy
import unittest

trial = runpy.run_path(str(Path(__file__).resolve().parents[1]/"tools/forked_trial.py"))
select, vote = trial["select"], trial["vote"]


class Selector(unittest.TestCase):
    def test_budget_and_eligibility(self):
        gains = [[1,4],[3,2],[5,8],[2,1]]*2+[[100,100]]
        eligible = [True,True,False,True]*2+[True]
        self.assertEqual(select(gains,eligible,False),1)
        self.assertEqual(select(gains,eligible,True),0)
        self.assertIsNone(select(gains,[False]*9,True))
        self.assertIsNone(select(gains,[False]*9,False))

    def test_strict_replacement_and_ties(self):
        gains = [[3,4],[3,5],[4,5],[4,5]]
        self.assertEqual(select(gains[:2],[True]*2,True),0)
        self.assertEqual(select(gains,[True]*4,True),2)
        self.assertEqual(select(gains,[True]*4,False),2)

    def test_temporal_vote(self):
        early = [[2,5],[4,1]]
        self.assertEqual(vote(early,[[1,2],[0,1]]),2)
        self.assertEqual(vote(early,[[0,1],[1,2]]),-2)
        self.assertEqual(vote(early,[[0,1],[1,0]]),0)
        self.assertEqual(vote([[4,5],[2,1]],[[0,1],[1,2]]),0)

    def test_branch_memory_does_not_alias(self):
        memory = trial["empty"]()
        update = trial["empty"]()
        update["votes"][0] = -1
        update["synergy"][2][3] = 2
        child = trial["add_memory"](memory,update)
        grandchild = trial["add_memory"](child,update)
        self.assertEqual(grandchild["votes"][0],-2)
        self.assertEqual(grandchild["synergy"][2][3],4)
        self.assertEqual(child,update)
        self.assertEqual(memory,trial["empty"]())


if __name__=="__main__":
    unittest.main()
