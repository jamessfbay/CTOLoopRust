"""Synthetic, offline fixtures for the legacy Go suite verifier."""

import copy
import unittest

from tools.go_suite import verify_attempts, verify_suite


PACKAGE = "example.org/module/target"
TEST = "TestResolve"
OTHER = "ok  \texample.org/module/other\t(cached)\n"
EMPTY = "?   \texample.org/module/cmd\t[no test files]\n"
PASS = "ok  \t" + PACKAGE + "\t0.123s\n"
FAIL = (
    "--- FAIL: TestResolve (0.00s)\n"
    "    target_test.go:12: expected rejection\n"
    "FAIL\nFAIL\t" + PACKAGE + "\t0.123s\n"
)


def fixture():
    return {
        "original": {"exit": 0, "log": EMPTY + OTHER + PASS},
        "regression": {"exit": 1, "log": EMPTY + FAIL + OTHER + "FAIL\n"},
        "fixed": {"exit": 0, "log": PASS + OTHER + EMPTY},
    }


class VerifySuiteTests(unittest.TestCase):
    def test_parse_once_preserving_regression_passes(self):
        runs = dict(original=("pass", {"Old":"pass"}),
                    regression=("fail", {"New":"fail", "Added":"pass"}),
                    first=("pass", {"Old":"pass", "New":"pass"}),
                    retry=("pass", {"Old":"pass", "New":"pass", "Added":"pass"}))
        seen = []

        def read(run, key):
            seen.append(key)
            return PACKAGE, *run

        results, failed = verify_attempts(runs, ".", read)
        self.assertEqual(results, {"first":False, "retry":True})
        self.assertEqual(failed, ["New"])
        self.assertCountEqual(seen, runs)
        with self.assertRaises(ValueError):
            verify_attempts(runs, "./mage", read)

    def assert_rejected(self, runs):
        result = verify_suite(runs, PACKAGE, TEST)
        self.assertEqual(set(result), {"verified", "reason"})
        self.assertIs(result["verified"], False)
        self.assertTrue(result["reason"])

    def test_valid_and_pure(self):
        runs = fixture()
        before = copy.deepcopy(runs)
        self.assertIs(verify_suite(runs, PACKAGE, TEST)["verified"], True)
        self.assertEqual(runs, before)

    def test_crlf(self):
        runs = fixture()
        for run in runs.values():
            run["log"] = run["log"].replace("\n", "\r\n")
        self.assertTrue(verify_suite(runs, PACKAGE, TEST)["verified"])

    def test_exit_codes(self):
        for stage in fixture():
            for code in (-1, 2, True, "0", None, 0 if stage == "regression" else 1):
                with self.subTest(stage=stage, code=code):
                    runs = fixture()
                    runs[stage]["exit"] = code
                    self.assert_rejected(runs)

    def test_inventory_and_exact_identifiers(self):
        for stage in ("regression", "fixed"):
            for replacement in ("", OTHER + OTHER, OTHER.replace("/other", "/other2"),
                                OTHER.replace("(cached)", "[no test files]").replace("ok  ", "?   ")):
                with self.subTest(stage=stage, replacement=replacement):
                    runs = fixture()
                    runs[stage]["log"] = runs[stage]["log"].replace(OTHER, replacement)
                    self.assert_rejected(runs)

    def test_malformed_logs(self):
        for stage in fixture():
            for log in ("", " \n", None, "all tests passed\n", "ok " + PACKAGE,
                        "ok\t" + PACKAGE + "\tbanana\n", "PASS\n"):
                with self.subTest(stage=stage, log=log):
                    runs = fixture()
                    runs[stage]["log"] = log
                    self.assert_rejected(runs)

    def test_failure_markers(self):
        base = fixture()["regression"]["log"]
        bad_logs = [
            base.replace("TestResolve", "TestResolveExtra"),
            base.replace("--- FAIL: TestResolve (0.00s)\n", ""),
            base.replace("FAIL\t" + PACKAGE, "FAIL\texample.org/module/other"),
            base.replace(FAIL, FAIL + FAIL),
            base.replace("    target_test", "    --- FAIL: TestOther (0.00s)\n    target_test"),
            base.replace("FAIL\nFAIL\t", "FAIL\t"),
            base.removesuffix("FAIL\n"),
            base + OTHER,
            base.replace("FAIL\t", "FAIL "),
            base.replace("FAIL\t", "ok\t"),
            base.replace("FAIL\nFAIL\t", OTHER + "FAIL\nFAIL\t"),
        ]
        for log in bad_logs:
            with self.subTest(log=log):
                runs = fixture()
                runs["regression"]["log"] = log
                self.assert_rejected(runs)

    def test_success_stages_reject_failures_and_extra_text(self):
        for stage in ("original", "fixed"):
            for extra in (FAIL, "FAIL\n", PASS, "SUMMARY: passed\n", "\x1b[32mok\n"):
                with self.subTest(stage=stage, extra=extra):
                    runs = fixture()
                    runs[stage]["log"] += extra
                    self.assert_rejected(runs)

    def test_invalid_inputs(self):
        for runs in (None, [], {}, {"original": {}}, dict(fixture(), extra={})):
            self.assert_rejected(runs)
        runs = fixture()
        runs["fixed"] = {"exit": 0}
        self.assert_rejected(runs)
        for package, test in (("", TEST), (PACKAGE, ""), (None, TEST), (PACKAGE, "TestX\n")):
            self.assertFalse(verify_suite(fixture(), package, test)["verified"])


if __name__ == "__main__":
    unittest.main()
