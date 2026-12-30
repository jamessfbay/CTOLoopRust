"""Offline validation of supplied Go 1.23 test evidence; no promotion authority."""

import json
import math
import sys


def unique_object(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError("duplicate JSON key: " + key)
        result[key] = value
    return result


def reject_constant(value):
    raise ValueError("invalid JSON constant: " + value)


def decode(text):
    return json.loads(text, object_pairs_hook=unique_object,
                      parse_constant=reject_constant)


def fields(value, expected):
    if not isinstance(value, dict) or set(value) != expected:
        raise ValueError("invalid input fields")


def read_run(run, label):
    fields(run, {"exit", "log"})
    if type(run["exit"]) is not int or run["exit"] < 0:
        raise ValueError(label + ": invalid exit status")
    if not isinstance(run["log"], str) or not run["log"].strip():
        raise ValueError(label + ": empty log")
    package = None
    started = False
    terminal = None
    states = {}
    for line in run["log"].splitlines():
        event = decode(line)
        if not isinstance(event, dict):
            raise ValueError(label + ": event must be an object")
        if set(event) - {"Time", "Action", "Package", "Test", "Elapsed", "Output"}:
            raise ValueError(label + ": unknown event fields")
        identity = event.get("Package")
        if not isinstance(identity, str) or not identity or any(c.isspace() for c in identity):
            raise ValueError(label + ": invalid package identity")
        if package is None:
            package = identity
        if identity != package:
            raise ValueError(label + ": multiple package identities")
        for key in ("Time", "Output"):
            if key in event and not isinstance(event[key], str):
                raise ValueError(label + ": invalid " + key)
        if "Elapsed" in event:
            elapsed = event["Elapsed"]
            if type(elapsed) not in (int, float) or elapsed < 0 or not math.isfinite(elapsed):
                raise ValueError(label + ": invalid elapsed time")
        action = event.get("Action")
        if not isinstance(action, str):
            raise ValueError(label + ": invalid action")
        test = event.get("Test")
        if "Test" in event and (not isinstance(test, str) or not test):
            raise ValueError(label + ": invalid test name")
        if terminal is not None:
            raise ValueError(label + ": event after package result")
        if action == "start" and test is None and not started:
            started = True
            continue
        if not started:
            raise ValueError(label + ": missing package start")
        if action == "output":
            if "Output" not in event or (test is not None and test not in states):
                raise ValueError(label + ": invalid output event")
            continue
        if test is None:
            if action not in ("pass", "fail", "skip"):
                raise ValueError(label + ": invalid package action")
            terminal = action
            continue
        previous = states.get(test)
        if action == "run" and previous is None:
            states[test] = "running"
        elif action == "pause" and previous == "running":
            states[test] = "paused"
        elif action == "cont" and previous == "paused":
            states[test] = "running"
        elif action in ("pass", "fail", "skip") and previous == "running":
            states[test] = action
        else:
            raise ValueError(label + ": invalid test lifecycle for " + test)
    if terminal not in ("pass", "fail"):
        raise ValueError(label + ": missing passing/failing package result")
    if any(state in ("running", "paused") for state in states.values()):
        raise ValueError(label + ": unfinished test")
    if (run["exit"] == 0) != (terminal == "pass"):
        raise ValueError(label + ": exit status contradicts package result")
    if terminal == "pass" and "fail" in states.values():
        raise ValueError(label + ": test failure contradicts package pass")
    return package, terminal, states


def verify(report):
    failed = []
    try:
        fields(report, {"package", "original", "regression", "fixed"})
        if report["package"] not in ("./mage", ".", "./parse"):
            raise ValueError("unsupported package selector")
        original = read_run(report["original"], "original")
        regression = read_run(report["regression"], "regression")
        fixed = read_run(report["fixed"], "fixed")
        failed = sorted(name for name, state in regression[2].items() if state == "fail")
        if len({original[0], regression[0], fixed[0]}) != 1:
            raise ValueError("package identity changed across runs")
        if report["package"] != "." and not original[0].endswith(report["package"][1:]):
            raise ValueError("package selector mismatch")
        if original[1] != "pass" or fixed[1] != "pass":
            raise ValueError("original and fixed must pass without failures")
        if regression[1] != "fail" or not failed:
            raise ValueError("regression must contain a failed test")
        required = {name for name, state in original[2].items() if state == "pass"}
        if not required:
            raise ValueError("no passing baseline tests")
        required.update(failed)
        if any(fixed[2].get(name) != "pass" for name in required):
            raise ValueError("fixed skipped, lost, or failed a required test")
        return {"verified": True, "reason": "regression tests corrected and original passes preserved",
                "failed_tests": failed}
    except (ValueError, TypeError, OverflowError, RecursionError) as exc:
        return {"verified": False, "reason": str(exc), "failed_tests": failed}


def main():
    try:
        result = verify(decode(sys.stdin.buffer.read()))
    except (ValueError, TypeError, OverflowError, RecursionError, OSError) as exc:
        result = {"verified": False, "reason": str(exc), "failed_tests": []}
    print(json.dumps(result, separators=(",", ":")))
    return 0


if __name__ == "__main__":
    sys.exit(main())
