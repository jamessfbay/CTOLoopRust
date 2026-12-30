"""Hand-calculated allocations and violations of individual audit rules."""

import unittest

from tools.allocation_audit import verify


class AllocationAuditTest(unittest.TestCase):
    def test_global_cutoff_tie_and_local_candidate_tie(self):
        # Baseline group totals are 4/3, 1/3, 1/3. B splits the remainder.
        baseline = [0.9, 0.7, 0.7, 0.7, 0.1]
        candidate = [0.1, 0.2, 0.9, 0.3, 0.9]
        groups = ["A", "A", "B", "C", "B"]
        weights = [0, 2/3, 7/12, 1/6, 7/12]
        for step in (1, -1):
            self.assertIs(verify(baseline[::step], candidate[::step],
                                 groups[::step], 2, 0.5, weights[::step]), True)
        with self.assertRaisesRegex(ValueError, "quota"):
            verify(baseline, candidate, groups, 2, 0.5, [0, 2/3, 2/3, 0, 2/3])

    def test_quota_blocks_only_cross_group_exchanges(self):
        args = ([1, 0, 0], [0.1, 0.2, 1], ["A", "A", "B"], 1, 0.5)
        self.assertIs(verify(*args, [0, 0.5, 0.5]), True)
        with self.assertRaisesRegex(ValueError, "exchange"):
            verify(*args, [0.5, 0, 0.5])  # A can improve internally.
        with self.assertRaisesRegex(ValueError, "exchange"):
            verify(*args, [0, 0.6, 0.4])  # A can give more to B.

    def test_candidate_ties_are_group_local(self):
        args = ([1, 0, 0], [0.5] * 3, ["A", "A", "B"], 1, 0)
        self.assertIs(verify(*args, [0.2, 0.2, 0.6]), True)
        with self.assertRaisesRegex(ValueError, "tied"):
            verify(*args, [0.1, 0.3, 0.6])

    def test_slot_and_floor_boundaries(self):
        args = ([1, 0], [0, 1], ["A", "B"])
        self.assertIs(verify(*args, 0, 1, [0, 0]), True)
        self.assertIs(verify(*args, 2, 1, [1, 1]), True)
        self.assertIs(verify(*args, 1, 1, [1, 0]), True)
        self.assertIs(verify(*args, 1, 0, [0, 1]), True)

    def test_weight_bounds_and_absolute_tolerance(self):
        args = ([1, 0], [1, 1], ["A", "B"], 1, 0)
        self.assertIs(verify(*args, [1, 5e-9]), True)
        for weights in ([1, 2e-8], [0.4, 0.4], [-0.1, 1.1]):
            with self.subTest(weights=weights), self.assertRaises(ValueError):
                verify(*args, weights)

    def test_invalid_inputs(self):
        with self.assertRaises(ValueError):
            verify([], [], [], 0, 0, [])
        valid = [[1], [1], ["A"], 1, 1, [1]]
        bad_numbers = (True, "1", None, -1, 2, float("nan"), float("inf"))
        for index, value in enumerate(valid):
            if index in (0, 1, 5):
                invalid = [[x] for x in bad_numbers] + [[], tuple(value)]
            elif index == 2:
                invalid = [[], ("A",), [""], [1], [None]]
            elif index == 3:
                invalid = [True, 1.0, -1, 2, None]
            else:
                invalid = bad_numbers
            for bad in invalid:
                with self.subTest(index=index, bad=bad), self.assertRaises(ValueError):
                    args = valid.copy()
                    args[index] = bad
                    verify(*args)


if __name__ == "__main__":
    unittest.main()
