"""Exercise the development probe checker via its JSON CLI."""

import hashlib
import json
from pathlib import Path
import subprocess
import sys
import unittest


CLI = Path(__file__).resolve().parents[1] / "tools" / "dev_probe_accept.py"


def report():
    scopes = ("available_total", "none", "single", "pair", "dense_context", "dense")
    active = dict.fromkeys(scopes, "adaptive")
    hits = dict(adaptive=1, keep=0, lead=0, total=1, lexical=1, adjacent=0)
    return {
        "rows": [
            {"scope": "pair", "arms": [1, 0, 1], "hits": hits.copy()},
            {"scope": "dense", "arms": [1, 1, 0], "hits": hits.copy()},
        ],
        "policies": [active, dict(active, pair="lead"), dict(active, dense="keep")],
        "expected_cases": 2,
        "indices": [27, 0],
        "submission": "ab" * 32,
        "receipt_submission": "ab" * 32,
    }


class ProbeAcceptance(unittest.TestCase):
    def check_cli(self, data, accepted=False):
        proc = subprocess.run(
            [sys.executable, "-I", CLI], input=data, capture_output=True, timeout=5,
        )
        self.assertEqual(proc.returncode, 0 if accepted else 1, proc.stderr)
        result = json.loads(proc.stdout)
        self.assertIs(result["accepted"], accepted)
        if not accepted:
            self.assertNotIn("score_hash", result)
        return result

    def test_hashes_only_canonical_rows_in_input_order(self):
        data = report()
        for _ in range(2):
            encoded = json.dumps(data["rows"], sort_keys=True, separators=(",", ":")).encode()
            result = self.check_cli(json.dumps(data, indent=2).encode(), accepted=True)
            self.assertEqual(result, {"accepted": True, "cases": 2,
                                      "score_hash": hashlib.sha256(encoded).hexdigest()})
            data["rows"].reverse()
            data["indices"].reverse()

    def test_rejects_each_flipped_arm_on_each_row(self):
        for row in range(2):
            for arm in range(3):
                with self.subTest(row=row, arm=arm):
                    data = report()
                    data["rows"][row]["arms"][arm] ^= 1
                    self.check_cli(json.dumps(data).encode())

    def test_rejects_tampered_rows_and_policies(self):
        for path, value in [
            (("arms",), [1, 1]), (("arms",), [1, 1, 0, 0]),
            (("arms", 0), True), (("arms", 2), 0.0),
            (("hits", "keep"), 1), (("hits", "total"), 2),
            (("hits", "adjacent"), False), (("hits", "extra"), 0),
            (("scope",), "unknown"), (("scope",), []), (("extra",), 0),
        ]:
            with self.subTest(path=path, value=value):
                data = report()
                row = data["rows"][-1]
                target = row if len(path) == 1 else row[path[0]]
                target[path[-1]] = value
                self.check_cli(json.dumps(data).encode())

        for field in ("hits", "policies"):
            data = report()
            if field == "hits":
                del data["rows"][1]["hits"]["total"]
            else:
                del data["policies"][2]["none"]
            self.check_cli(json.dumps(data).encode())
        for change in ({"none": "unknown"}, {"extra": "keep"}, {"single": []}):
            data = report()
            data["policies"][1].update(change)
            self.check_cli(json.dumps(data).encode())

    def test_rejects_invalid_envelopes_and_bindings(self):
        for change in [
            {"rows": report()["rows"][:1]}, {"expected_cases": 2.0},
            {"rows": [], "expected_cases": 0, "indices": []},
            {"indices": [1]}, {"indices": [0, 0]}, {"indices": [True, 2]},
            {"indices": [0, -1]}, {"policies": report()["policies"][:2]},
            {"receipt_submission": "cd" * 32}, {"extra": 1},
            {"submission": "z" * 64, "receipt_submission": "z" * 64},
            {"submission": "a" * 63, "receipt_submission": "a" * 63},
        ]:
            with self.subTest(change=change):
                self.check_cli(json.dumps(report() | change).encode())

    def test_rejects_bad_or_ambiguous_json(self):
        valid = json.dumps(report()).encode()
        for raw in (b"", b"\xff", b"{}", valid + valid, b'{"expected_cases":2,' + valid[1:]):
            self.check_cli(raw)


if __name__ == "__main__":
    unittest.main()
