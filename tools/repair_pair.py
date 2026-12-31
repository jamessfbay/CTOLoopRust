"""Independent, development-only recheck of one frozen Go repair pair."""

from hashlib import sha256
import json
import os
from pathlib import Path
import re
import sys


TOOLS = Path(__file__).resolve().parent
if __name__ == "__main__":
    sys.path.insert(0, str(TOOLS))
    from go_regression import decode, fields, read_run
    from go_suite import verify_attempts
else:
    from .go_regression import decode, fields, read_run
    from .go_suite import verify_attempts


COMMON = {"snapshot_sha256", "scope", "model", "verifier_sha256", "budget"}
ROLES = ("baseline", "candidate")
LIMITS = {"calls": 64, "tokens": 200_000, "elapsed_ms": 3_600_000}
MAX_BYTES = 2 * 1024 * 1024


def digest(value):
    data = json.dumps(value, sort_keys=True, separators=(",", ":"), allow_nan=False)
    return sha256(data.encode("ascii")).hexdigest()


def fingerprint():
    return digest({name: sha256((TOOLS / name).read_bytes()).hexdigest()
                   for name in ("repair_pair.py", "go_regression.py", "go_suite.py")})


def check_id(value):
    if not isinstance(value, str) or not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_./:@+-]{0,127}", value):
        raise ValueError("invalid identifier")


def check_hash(value):
    if not isinstance(value, str) or not re.fullmatch("[0-9a-f]{64}", value):
        raise ValueError("invalid digest")


def bounded(values, caps):
    fields(values, caps.keys())
    for key, limit in caps.items():
        if type(values[key]) is not int or not 1 <= values[key] <= limit:
            raise ValueError("invalid or exceeded " + key)


def verify(packet):
    fields(packet, {"plan", "task", "controls", *ROLES})
    plan, task, controls = packet["plan"], packet["task"], packet["controls"]
    fields(plan, COMMON | {"baseline_policy_sha256", "candidate_policy_sha256"})
    fields(task, {"case", "package", "controls_sha256"})
    fields(controls, {"original", "regression"})
    for value in (task["case"], plan["scope"], plan["model"]):
        check_id(value)
    check_hash(plan["snapshot_sha256"])
    bounded(plan["budget"], LIMITS)
    if plan["verifier_sha256"] != fingerprint() or task["controls_sha256"] != digest(controls):
        raise ValueError("verifier or controls changed")
    if plan["baseline_policy_sha256"] == plan["candidate_policy_sha256"]:
        raise ValueError("expected different policies")

    receipts = {}
    for role in ROLES:
        arm = packet[role]
        fields(arm, COMMON | {"role", "case", "policy_sha256", "run_id",
                              "artifact_sha256", "assisted", "usage", "test"})
        check_id(arm["run_id"])
        check_hash(arm["artifact_sha256"])
        check_hash(arm["policy_sha256"])
        bounded(arm["budget"], LIMITS)
        bounded(arm["usage"], plan["budget"])
        if (arm["assisted"] is not False or arm["role"] != role
                or arm["case"] != task["case"]
                or arm["policy_sha256"] != plan[role + "_policy_sha256"]
                or any(arm[key] != plan[key] for key in COMMON)):
            raise ValueError("assisted or mismatched " + role)
        receipts[role] = {key: value for key, value in arm.items() if key != "test"}
        receipts[role]["test_sha256"] = digest(arm["test"])
    if packet["baseline"]["run_id"] == packet["candidate"]["run_id"]:
        raise ValueError("reused run")

    # Missing tests or infrastructure failures cannot count as baseline losses.
    runs = {**controls, "first": packet["baseline"]["test"], "retry": packet["candidate"]["test"]}
    required = set()

    def read(run, label):
        identity, state, tests = read_run(run, label)
        if run["exit"] not in (0, 1) or (state == "fail" and "fail" not in tests.values()):
            raise ValueError("invalid test failure")
        if label in controls:
            required.update(name for name, status in tests.items() if status != "skip")
        elif any(tests.get(name) not in ("pass", "fail") for name in required):
            raise ValueError("missing or skipped test")
        return identity, state, tests

    outcomes, failed = verify_attempts(runs, task["package"], read)
    for role, label in zip(ROLES, ("first", "retry")):
        receipts[role]["passed"] = outcomes[label]
    return {"case": task["case"], "packet_sha256": digest(packet), **receipts,
            "regression_tests": failed, "production_authorized": False,
            "release_authorized": False}


def main():
    try:
        if os.getenv("NODE_ENV", "").strip().lower() == "production" or os.getenv("NOX_DEPLOY_LEARNING") == "1":
            raise ValueError("development only")
        if sys.argv[1:] == ["--fingerprint"]:
            print(fingerprint())
            return
        raw = sys.stdin.buffer.read(MAX_BYTES + 1)
        if len(sys.argv) != 1 or len(raw) > MAX_BYTES:
            raise ValueError("invalid request size or arguments")
        print(json.dumps(verify(decode(raw.decode("utf-8"))), separators=(",", ":")))
    except (OSError, ValueError, TypeError, OverflowError, RecursionError) as exc:
        sys.exit(f"repair_pair: {exc}")


if __name__ == "__main__":
    main()
