import unittest

from tools.search_audit import verify


class RecheckTest(unittest.TestCase):
    def test_recomputes_scores_winner_and_actions(self):
        history = [dict(context=dict(k=str(i % 2)), rewards=[1-i % 2, i % 2]) for i in range(180)]
        rules = [(fields, horizon, 0) for fields in ((), ("k",)) for horizon in (0, 28, 84)]
        query = [dict(k="1"), dict(k="0")]
        result = dict(rule=rules[3], scores=[14]*3 + [28]*3, choices=[1, 0])
        self.assertTrue(verify(history, query, rules, result))
        for change in (dict(rule=rules[0]), dict(choices=[True, 0]),
                       dict(choices=[0, 1]), dict(scores=[28]*6)):
            self.assertFalse(verify(history, query, rules, result | change))
        self.assertFalse(verify(history, query, rules[:-1] + [rules[0]], result))
