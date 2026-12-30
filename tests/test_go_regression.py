"""Offline CLI contract and Go event integrity tests."""

import copy
import json
from pathlib import Path
import subprocess
import sys
import unittest


SCRIPT = Path(__file__).resolve().parents[1] / "tools" / "go_regression.py"


def run_log(tests, result="pass", package="example.org/project/mage"):
    events = [{"Action": "start", "Package": package}]
    for name, outcome in tests:
        events.extend([{"Action": "run", "Package": package, "Test": name},
                       {"Action": outcome, "Package": package, "Test": name}])
    events.append({"Action": result, "Package": package, "Elapsed": 0.01})
    return {"exit": int(result == "fail"), "log": "\n".join(map(json.dumps, events)) + "\n"}


def sample():
    return {"package": "./mage",
            "original": run_log([("TestOld", "pass")]),
            "regression": run_log([("TestOld", "pass"), ("TestNew", "fail")], "fail"),
            "fixed": run_log([("TestOld", "pass"), ("TestNew", "pass")])}


class RegressionTests(unittest.TestCase):
    def check(self, report, expected):
        raw = report if isinstance(report, str) else json.dumps(report)
        process = subprocess.run([sys.executable, str(SCRIPT)], input=raw,
                                 text=True, capture_output=True, timeout=5)
        self.assertEqual(process.returncode, 0, process.stderr)
        self.assertEqual(process.stderr, "")
        result = json.loads(process.stdout)
        self.assertEqual(set(result), {"verified", "reason", "failed_tests"})
        self.assertIs(result["verified"], expected, result)
        self.assertIsInstance(result["reason"], str)
        self.assertTrue(result["reason"])
        self.assertIsInstance(result["failed_tests"], list)
        return result

    def test_valid_selectors(self):
        for selector in ("./mage", ".", "./parse"):
            report = sample()
            report["package"] = selector
            if selector == "./parse":
                for phase in ("original", "regression", "fixed"):
                    report[phase]["log"] = report[phase]["log"].replace("/mage", "/parse")
            self.assertEqual(self.check(report, True)["failed_tests"], ["TestNew"])

    def test_corrections_and_preservation(self):
        for tests in ([('TestOld', 'pass')], [('TestNew', 'pass')],
                      [('TestOld', 'skip'), ('TestNew', 'pass')],
                      [('TestOld', 'pass'), ('TestNew', 'skip')],
                      [('TestOld', 'pass'), ('TestNew', 'fail')]):
            report = sample()
            report['fixed'] = run_log(tests)
            self.check(report, False)

    def test_all_failed_tests_must_be_corrected(self):
        report = sample()
        report['regression'] = run_log([('TestNew', 'fail'), ('TestOther', 'fail')], 'fail')
        self.check(report, False)

    def test_compilation_and_no_regression(self):
        for run in (run_log([], 'fail'), run_log([('TestNew', 'pass')]),
                    run_log([('TestNew', 'skip')], 'fail')):
            report = sample()
            report['regression'] = run
            self.check(report, False)

    def test_package_identity(self):
        report = sample()
        report["package"] = "./parse"
        self.check(report, False)
        report = sample()
        report["original"] = run_log([])
        self.check(report, False)
        report = sample()
        report['fixed']['log'] = report['fixed']['log'].replace('example.org/project/mage', 'other/pkg')
        self.check(report, False)
        report = sample()
        report['fixed']['log'] = report['fixed']['log'].replace('example.org/project/mage', 'other/pkg', 1)
        self.check(report, False)

    def test_exit_status_and_original_failure(self):
        for stage in ('original', 'regression', 'fixed'):
            for status in (True, -1, '0', None, 1 if stage != 'regression' else 0):
                report = sample()
                report[stage]['exit'] = status
                self.check(report, False)
        report = sample()
        report['original'] = run_log([('TestOld', 'fail')], 'fail')
        self.check(report, False)

    def test_malformed_input(self):
        for raw in ('', '{}', '[]', 'null', '{', '{} {}',
                    '{"package":".","package":"./mage"}', 'NaN'):
            self.check(raw, False)
        for log in ('', '  ', 'not json', '{}', '[]',
                    '{"Action":"start","Action":"pass","Package":"p"}'):
            report = sample()
            report['fixed']['log'] = log
            self.check(report, False)

    def test_lifecycle_fabrications(self):
        events = [json.loads(line) for line in sample()['fixed']['log'].splitlines()]
        variants = [events[1:], events[:-1], events[:1] + events[2:],
                    events + [events[-1]], events[:2] + events[1:],
                    events[:2] + events[3:]]
        for changed in variants:
            report = sample()
            report['fixed']['log'] = '\n'.join(map(json.dumps, changed))
            self.check(report, False)

    def test_parallel_subtests_and_output(self):
        report = sample()
        events = [json.loads(line) for line in report['fixed']['log'].splitlines()]
        extra = [{"Action": action, "Package": events[0]['Package'], "Test": 'TestOld'}
                 for action in ('pause', 'cont')]
        extra.append({"Action": "output", "Package": events[0]['Package'],
                      "Test": 'TestOld', "Output": 'PASS is only text\n'})
        events[2:2] = extra
        report['fixed']['log'] = '\n'.join(map(json.dumps, events))
        self.check(report, True)
        report = sample()
        for stage, outcome in (('original', 'pass'), ('regression', 'fail'), ('fixed', 'pass')):
            report[stage] = run_log([('TestParent/child', outcome), ('TestParent', outcome)], outcome)
        self.check(report, True)

    def test_exact_schema(self):
        for mutate in (lambda r: r.update(extra=True),
                       lambda r: r.update(package='./...'),
                       lambda r: r['fixed'].update(extra=True),
                       lambda r: r.update(fixed=None)):
            report = copy.deepcopy(sample())
            mutate(report)
            self.check(report, False)


if __name__ == '__main__':
    unittest.main()
