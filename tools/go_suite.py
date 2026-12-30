"""Conservative verification of non-verbose, legacy ``go test ./...`` logs.

This checks plaintext consistency, not provenance: a fully forged valid log is
indistinguishable from a real one. Unsupported output fails closed.
"""

import re


def verify_attempts(logs, package, read_run):
    """Parse each frozen Go NDJSON stream once with the receipt's pinned parser.

    Invalid controls are not failed attempts. They invalidate both comparisons.
    A later repair must also preserve passes introduced by the test patch.
    """
    if set(logs) != {"original", "regression", "first", "retry"}:
        raise ValueError("incomplete run")
    if package not in (".", "./parse", "./mage"):
        raise ValueError("unsupported selector")
    parsed = {key: read_run(log, key) for key, log in logs.items()}
    identity, state, original = parsed["original"]
    if any(run[0] != identity for run in parsed.values()):
        raise ValueError("package identity changed")
    if package != "." and not identity.endswith(package[1:]):
        raise ValueError("package selector mismatch")
    _, status, regression = parsed["regression"]
    failed = sorted(name for name, value in regression.items() if value == "fail")
    if state != "pass" or "pass" not in original.values() or status != "fail" or not failed:
        raise ValueError("invalid regression control")
    required = {name for name, value in original.items() if value == "pass"}
    required.update(name for name, value in regression.items() if value in {"pass", "fail"})
    outcomes = {}
    for attempt in ("first", "retry"):
        _, status, tests = parsed[attempt]
        outcomes[attempt] = status == "pass" and all(tests.get(name) == "pass" for name in required)
    return outcomes, failed


_PACKAGE = r"[A-Za-z0-9_.~-]+(?:/[A-Za-z0-9_.~-]+)*"
_SECONDS = r"[0-9]+\.[0-9]+s"
_OK = re.compile(rf"ok[ ]*\t({_PACKAGE})\t({_SECONDS}|\(cached\))")
_EMPTY = re.compile(rf"\?[ ]*\t({_PACKAGE})\t\[no test files\]")
_FAILED = re.compile(rf"FAIL\t({_PACKAGE})\t({_SECONDS})")
_TEST = re.compile(rf"--- FAIL: (Test[A-Za-z0-9_]+) \({_SECONDS}\)")


def _parse(log, package, test, regression):
    if not isinstance(log, str) or not log.strip():
        raise ValueError("empty or invalid log")
    if any(ord(c) < 32 and c not in "\n\r\t" for c in log):
        raise ValueError("control characters in log")
    if "\r" in log.replace("\r\n", ""):
        raise ValueError("malformed line endings")
    statuses = {}
    pending = False
    package_fail = False
    seen_test = False
    terminal = False
    for line in log.replace("\r\n", "\n").split("\n"):
        if not line.strip():
            continue
        if terminal:
            raise ValueError("output after final FAIL")
        match = _TEST.fullmatch(line)
        if match:
            if not regression or seen_test or match[1] != test:
                raise ValueError("unexpected failed test")
            seen_test = pending = True
            continue
        if line == "FAIL":
            if pending and not package_fail:
                package_fail = True
            elif regression and not pending and statuses.get(package) == "FAIL":
                terminal = True
            else:
                raise ValueError("unexpected FAIL")
            continue
        match = _OK.fullmatch(line) or _EMPTY.fullmatch(line) or _FAILED.fullmatch(line)
        if match:
            name = match[1]
            status = "ok" if line.startswith("ok") else "?" if line.startswith("?") else "FAIL"
            if name in statuses:
                raise ValueError("duplicate package summary")
            if status == "FAIL":
                if not regression or name != package or not pending or not package_fail:
                    raise ValueError("unexpected failed package")
                pending = False
            elif pending:
                raise ValueError("failed test is not attached to target package")
            statuses[name] = status
            continue
        # Test diagnostics are indented and only allowed inside its failure block.
        if pending and not package_fail and line.startswith(("    ", "\t")):
            if line.lstrip().startswith(("---", "FAIL", "ok", "?", "===")):
                raise ValueError("unexpected nested test or summary")
            continue
        raise ValueError("malformed or unsupported log line")
    if pending or not statuses:
        raise ValueError("incomplete log")
    if regression and (not seen_test or not terminal):
        raise ValueError("missing regression failure markers")
    if statuses.get(package) != ("FAIL" if regression else "ok"):
        raise ValueError("missing target package result")
    return statuses


def verify_suite(runs, package, test):
    """Return ``{verified: bool, reason: str}`` for three named stage records.

    ``runs`` maps original/regression/fixed to ``{exit: int, log: str}``.
    Package inventories (including packages without tests) must match exactly.
    Only the named target test and package may fail in regression. No I/O occurs.
    """
    def reject(reason):
        return {"verified": False, "reason": reason}

    if not isinstance(package, str) or not re.fullmatch(_PACKAGE, package):
        return reject("invalid package")
    if not isinstance(test, str) or not re.fullmatch(r"Test[A-Za-z0-9_]+", test):
        return reject("invalid test")
    if not isinstance(runs, dict) or set(runs) != {"original", "regression", "fixed"}:
        return reject("expected original, regression, and fixed runs")
    parsed = {}
    for stage in ("original", "regression", "fixed"):
        run = runs[stage]
        if not isinstance(run, dict) or set(run) != {"exit", "log"}:
            return reject(stage + ": invalid run record")
        expected_exit = 1 if stage == "regression" else 0
        if type(run["exit"]) is not int or run["exit"] != expected_exit:
            return reject(stage + ": unexpected exit code")
        try:
            parsed[stage] = _parse(run["log"], package, test, stage == "regression")
        except ValueError as error:
            return reject(stage + ": " + str(error))
    expected = dict(parsed["original"])
    if parsed["fixed"] != expected:
        return reject("fixed: package results differ from original")
    expected[package] = "FAIL"
    if parsed["regression"] != expected:
        return reject("regression: package results differ from original")
    return {"verified": True, "reason": "suite verified"}
