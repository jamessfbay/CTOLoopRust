"""Exercise the transfer checker through its stdin/stdout contract."""

import hashlib
import json
from pathlib import Path
import subprocess
import sys
import unittest


CLI = Path(__file__).resolve().parents[1] / "tools" / "transfer_accept.py"


def report():
    expected = [{"id": " z/\u03bb ", "group": "G"}, {"id": "01", "group": "G"}]
    hits = {"baseline": 0, "lexical": 1, "structure": 0, "hybrid": 1, "coverage": 1}
    return {
        "rows": [dict(case, hits=hits.copy()) for case in expected],
        "expected": expected,
        "submission": "ab" * 32,
        "receipt_submission": "ab" * 32,
        "held_out_groups": ["g"],
    }


class TransferAcceptance(unittest.TestCase):
    def check_cli(self, data, accepted=False):
        raw = data if isinstance(data, bytes) else json.dumps(data, ensure_ascii=False).encode()
        proc = subprocess.run([sys.executable, "-I", CLI], input=raw, capture_output=True, timeout=5)
        self.assertEqual(proc.returncode, 0 if accepted else 1, proc.stderr)
        result = json.loads(proc.stdout)
        self.assertIs(result["accepted"], accepted)
        if not accepted:
            self.assertNotIn("score_hash", result)
            self.assertTrue(result["error"])
        return result

    def test_hashes_only_ordered_rows_and_allows_shared_groups(self):
        data = report()
        for _ in range(2):
            canonical = json.dumps(data["rows"], sort_keys=True, separators=(",", ":"),
                                   ensure_ascii=True).encode("ascii")
            self.assertEqual(self.check_cli(data, accepted=True), {
                "accepted": True, "cases": 2, "score_hash": hashlib.sha256(canonical).hexdigest(),
            })
            data["rows"].reverse()
            data["expected"].reverse()
            data["held_out_groups"] = []

    def test_rejects_misalignment_and_invalid_envelopes(self):
        for change in [
            {"rows": [], "expected": []}, {"rows": report()["rows"][:1]},
            {"expected": report()["expected"][::-1]}, {"expected": None},
            {"held_out_groups": ["G"]}, {"held_out_groups": "G2"},
            {"held_out_groups": [None]}, {"extra": 0}, {"receipt_submission": "cd" * 32},
        ]:
            with self.subTest(change=change):
                self.check_cli(report() | change)
        for digest in ("AB" * 32, "a" * 63, "z" * 64, None):
            with self.subTest(digest=digest):
                self.check_cli(report() | {"submission": digest, "receipt_submission": digest})

    def test_rejects_invalid_or_duplicate_identities_even_when_aligned(self):
        for change in [{"id": ""}, {"group": ""}, {"id": 1}, {"group": []},
                       {"id": "01", "group": "different"}]:
            with self.subTest(change=change):
                data = report()
                for field in ("rows", "expected"):
                    data[field][0].update(change)
                self.check_cli(data)

    def test_rejects_group_mismatch_and_extra_fields(self):
        for field in ("rows", "expected"):
            for change in ({"group": "other"}, {"extra": 0}):
                with self.subTest(field=field, change=change):
                    data = report()
                    data[field][1].update(change)
                    self.check_cli(data)

    def test_requires_exact_binary_hits(self):
        for value in (True, False, 1.0, -1, 2, "1", None):
            with self.subTest(value=value):
                data = report()
                data["rows"][1]["hits"]["structure"] = value
                self.check_cli(data)
        hits = report()["rows"][0]["hits"]
        for invalid in (hits | {"extra": 0}, {"baseline": 1}, [0, 1, 0, 1, 1]):
            data = report()
            data["rows"][0]["hits"] = invalid
            self.check_cli(data)

    def test_rejects_malformed_or_ambiguous_json(self):
        valid = json.dumps(report()).encode()
        duplicate = valid.replace(b'"baseline": 0', b'"baseline": 1, "baseline": 0', 1)
        for raw in (b"", b"\xff", valid + valid, duplicate):
            self.check_cli(raw)


if __name__ == "__main__":
    unittest.main()
