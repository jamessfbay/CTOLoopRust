"""Synthetic, hand-calculated checks for the independent ranking verifier."""

import copy
import itertools
import unittest

from tools.route_audit import verify


def fixture():
    return ([0.9, 0.7, 0.7, 0.7, 0.2, 0.1], [1, 1, 0, 0, 1, 0], 3,
            {"n": 6, "positives": 3, "slots": 2, "hits": 4 / 3,
             "precision": 2 / 3, "recall": 4 / 9,
             "ap": 1 / 3 + 1 / 6 + 1 / 5, "brier": 1.73 / 6})


class RouteAuditTest(unittest.TestCase):
    def test_cutoff_tie_and_grouped_ap(self):
        self.assertIs(verify(*fixture()), True)

    def test_tie_order_is_irrelevant(self):
        scores, labels, divisor, report = fixture()
        for tied in set(itertools.permutations(labels[1:4])):
            ordered = labels[:1] + list(tied) + labels[4:]
            self.assertIs(verify(scores, ordered, divisor, report), True)
        self.assertIs(verify(scores[::-1], labels[::-1], divisor, report), True)

    def test_all_scores_tied(self):
        self.assertIs(verify([0.5] * 4, [1, 0, 1, 0], 2,
                            dict(n=4, positives=2, slots=2, hits=1,
                                 precision=0.5, recall=0.5, ap=0.5, brier=0.25)), True)

    def test_perfect_and_reversed_rankings(self):
        report = dict(n=4, positives=2, slots=2, hits=2,
                      precision=1, recall=1, ap=1, brier=0)
        self.assertIs(verify([1, 1, 0, 0], [1, 1, 0, 0], 2, report), True)
        report.update(hits=0, precision=0, recall=0, ap=0.5, brier=1)
        self.assertIs(verify([0, 0, 1, 1], [1, 1, 0, 0], 2, report), True)

    def test_distinct_thresholds(self):
        self.assertIs(verify([1, 0.75, 0.5, 0], [1, 0, 1, 0], 2,
                            dict(n=4, positives=2, slots=2, hits=1,
                                 precision=0.5, recall=0.5, ap=5 / 6,
                                 brier=0.8125 / 4)), True)

    def test_floor_and_zero_slots(self):
        scores, labels, _, report = fixture()
        for divisor, slots in ((4, 1), (7, 0), (10**1000, 0)):
            changed = dict(report, slots=slots, hits=slots,
                           precision=slots, recall=slots / 3)
            self.assertIs(verify(scores, labels, divisor, changed), True)

    def test_every_reported_metric_is_checked(self):
        for key in fixture()[3]:
            with self.subTest(key=key):
                scores, labels, divisor, report = fixture()
                report[key] += 0.01
                with self.assertRaises(ValueError):
                    verify(scores, labels, divisor, report)

    def test_absolute_tolerance(self):
        for key in fixture()[3]:
            for delta, valid in ((5e-11, True), (-5e-11, True), (2e-10, False)):
                with self.subTest(key=key, delta=delta):
                    scores, labels, divisor, report = fixture()
                    report[key] += delta
                    if valid:
                        self.assertIs(verify(scores, labels, divisor, report), True)
                    else:
                        with self.assertRaises(ValueError):
                            verify(scores, labels, divisor, report)

    def test_no_input_mutation(self):
        args = fixture()
        before = copy.deepcopy(args)
        verify(*args)
        self.assertEqual(args, before)
        args[3]["ap"] = 0
        before = copy.deepcopy(args)
        with self.assertRaises(ValueError):
            verify(*args)
        self.assertEqual(args, before)

    def test_invalid_containers_and_alignment(self):
        for scores, labels in ((None, [0, 1]), ((0, 1), [0, 1]),
                               ([0, 1], (0, 1)), ([0, 1], None),
                               ([], []), ([0], [0, 1])):
            with self.subTest(scores=scores, labels=labels):
                with self.assertRaises(ValueError):
                    verify(scores, labels, 2, fixture()[3])

    def test_invalid_scores_labels_and_divisors(self):
        cases = ((0, [True, False, float("nan"), float("inf"), -float("inf"),
                      -0.01, 1.01, "0.5", None, complex(0.5), 10**1000]),
                 (1, [True, False, 1.0, 2, -1, "1", None, float("nan")]),
                 (2, [True, False, 2.0, 1, 0, -2, "2", None, float("inf")]))
        for index, values in cases:
            for value in values:
                with self.subTest(index=index, value=value):
                    args = list(fixture())
                    if index == 2:
                        args[index] = value
                    else:
                        args[index][0] = value
                    with self.assertRaises(ValueError):
                        verify(*args)
        for labels in ([0] * 6, [1] * 6):
            with self.assertRaises(ValueError):
                verify(fixture()[0], labels, 3, fixture()[3])

    def test_invalid_report(self):
        for report in (None, [], list(fixture()[3]), {},
                       dict(fixture()[3], extra=0)):
            with self.assertRaises(ValueError):
                verify(*fixture()[:3], report)
        for key in fixture()[3]:
            report = fixture()[3]
            del report[key]
            with self.assertRaises(ValueError):
                verify(*fixture()[:3], report)
            for value in (True, False, float("nan"), float("inf"),
                          -float("inf"), "0", None, [], complex(1), 10**1000):
                with self.subTest(key=key, value=value):
                    report = dict(fixture()[3], **{key: value})
                    with self.assertRaises(ValueError):
                        verify(*fixture()[:3], report)


if __name__ == "__main__":
    unittest.main()
