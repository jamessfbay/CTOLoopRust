import unittest

from tools.search_replay import DAY, choose, replay


def day(n, rewards, kind="1", delay=0):
    return dict(observed_at=n * DAY, settled_at=(n + 1) * DAY - 1 + delay,
                context={"workingday": kind}, rewards=rewards)


class SearchReplayTest(unittest.TestCase):
    def test_requires_matching_settled_days_in_calendar_window(self):
        cutoff = 30 * DAY
        history = [day(n, [0, 1]) for n in range(3, 7)]
        for ineligible in (day(1, [0, 1]), day(7, [0, 1], kind="0"),
                           day(29, [0, 1], delay=1), day(31, [0, 1])):
            self.assertEqual(choose(history + [ineligible], cutoff, "1", 0, 1), 0)
        self.assertEqual(choose([day(2, [0, 1])] + history, cutoff, "1", 0, 1), 1)

    def test_only_later_rolling_decisions_can_use_new_feedback(self):
        history = [day(n, [1, 1]) for n in range(5)]
        days = [day(5, [0, 1]), day(6, [1, 0]), day(7, [0, 1])]
        result = replay(history, days, [0]*3, [1]*3)
        self.assertEqual(result["fixed"], [0, 0, 0])
        self.assertEqual(result["rolling"], [0, 1, 0])
        days[-1]["rewards"] = [1, 0]
        self.assertEqual(replay(history, days, [0]*3, [1]*3), result)
        days[0]["settled_at"] = 6 * DAY
        self.assertEqual(replay(history, days, [0]*3, [1]*3)["rolling"], [0, 0, 0])

    def test_refuses_misaligned_choices_and_repeated_days(self):
        history = [day(1, [0, 0])]
        query = day(2, [1, 0])
        with self.assertRaises(ValueError):
            replay(history, [query], [0], [])
        with self.assertRaises(ValueError):
            replay(history, [query, query], [0, 0], [1, 1])
