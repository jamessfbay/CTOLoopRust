"""Synthetic Go events only; no Go checkout or model required."""

from copy import deepcopy
import json
import unittest

from tools.repair_pair import digest, fingerprint, verify


def run(**states):
    status = "fail" if "fail" in states.values() else "pass"
    events = [{"Action": "start"}]
    for name, state in states.items():
        events.extend([{"Action": "run", "Test": name}, {"Action": state, "Test": name}])
    events.append({"Action": status})
    return {"exit": int(status == "fail"), "log": "\n".join(
        json.dumps(dict(event, Package="example.org/module/parse")) for event in events)}


def fixture():
    common = dict(scope="example/module", model="local-v1", snapshot_sha256="a" * 64,
                  budget=dict(calls=2, tokens=100, elapsed_ms=500), verifier_sha256=fingerprint())
    controls = dict(original=run(Old="pass"), regression=run(Old="pass", New="fail", Added="pass"))
    packet = dict(task=dict(case="task1", package="./parse", controls_sha256=digest(controls)),
                  plan=dict(common), controls=controls)
    for role, policy, outcome in [("baseline", "b", "fail"), ("candidate", "c", "pass")]:
        packet["plan"][role + "_policy_sha256"] = policy * 64
        packet[role] = dict(deepcopy(common), case="task1", role=role, run_id="run-" + role,
                            policy_sha256=policy * 64, assisted=False, artifact_sha256="d" * 64,
                            usage=dict(calls=1, tokens=99, elapsed_ms=500),
                            test=run(Old="pass", New=outcome, Added="pass"))
    return packet


class RepairPairTests(unittest.TestCase):
    def test_independent_results(self):
        report = verify(fixture())
        self.assertFalse(report["baseline"]["passed"])
        self.assertTrue(report["candidate"]["passed"])
        self.assertEqual(report["regression_tests"], ["New"])
        self.assertIs(report["release_authorized"], False)
        self.assertIs(report["production_authorized"], False)

    def test_binding_and_limits(self):
        for role in ("baseline", "candidate"):
            for key, value in [
                ("scope", "elsewhere"), ("model", "other"), ("case", "other"),
                ("snapshot_sha256", "1" * 64), ("verifier_sha256", "2" * 64),
                ("policy_sha256", "3" * 64), ("artifact_sha256", "not-a-hash"),
                ("assisted", True), ("assisted", 0), ("passed", True), ("role", "other"),
                ("usage", dict(calls=True, tokens=1, elapsed_ms=1)),
                ("usage", dict(calls=2, tokens=101, elapsed_ms=3)),
                ("budget", dict(calls=2, tokens=100, elapsed_ms=501)),
                ("test", run(Old="pass", New="pass")),
                ("test", run(Old="skip", New="fail", Added="pass")),
                ("test", {"exit": 1, "log": "bad"}),
            ]:
                packet = fixture()
                packet[role][key] = value
                with self.subTest(role=role, key=key), self.assertRaises(ValueError):
                    verify(packet)
            for key in fixture()[role]:
                packet = fixture()
                del packet[role][key]
                with self.subTest(missing=key), self.assertRaises(ValueError):
                    verify(packet)

    def test_both_arms_cannot_override_limits_or_verifier(self):
        for key, value in [("verifier_sha256", "0" * 64), ("model", ""),
                           ("budget", dict(calls=65, tokens=100, elapsed_ms=500))]:
            packet = fixture()
            for part in ("plan", "baseline", "candidate"):
                packet[part][key] = value
            with self.assertRaises(ValueError):
                verify(packet)

    def test_controls_and_reuse(self):
        packet = fixture()
        packet["candidate"]["run_id"] = packet["baseline"]["run_id"]
        with self.assertRaises(ValueError):
            verify(packet)
        packet = fixture()
        packet["controls"]["regression"] = run(New="pass")
        with self.assertRaises(ValueError):
            verify(packet)
        packet["task"]["controls_sha256"] = digest(packet["controls"])
        with self.assertRaises(ValueError):
            verify(packet)
