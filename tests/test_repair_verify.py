"""Offline CLI tests; never import or execute the runner or benchmark scripts."""

from hashlib import sha256
import json
import os
from pathlib import Path
import shutil
import subprocess
from tempfile import TemporaryDirectory
import unittest


ROOT = Path(__file__).resolve().parents[1]
CLI = ROOT / "tools/repair_verify.mjs"
DATA = ROOT.parent / "PERFIT-Bench/data"
SOURCE = (DATA / "validate-even-dimensions-with-codec.ts").read_bytes().decode()
BLOCK = """{
    if (actualWidth > 1 && actualWidth % 2 === 1) actualWidth -= 1;
    if (actualHeight > 1 && actualHeight % 2 === 1) actualHeight -= 1;
  }
  """


def packet(strategy="unchanged"):
    candidate = SOURCE
    if strategy != "unchanged":
        marker = "const displayName ="
        guard = "if (scale !== 1) " if strategy == "scaled_even" else ""
        candidate = SOURCE.replace(marker, guard + BLOCK + marker, 1)
    return {"strategy": strategy, "candidate": candidate,
            "candidate_sha256": sha256(candidate.encode()).hexdigest()}


class RepairVerifier(unittest.TestCase):
    def invoke(self, data, *, ok=False, cli=CLI, **env):
        result = subprocess.run(
            ["node", cli], input=data if isinstance(data, str) else json.dumps(data),
            text=True, capture_output=True, timeout=10,
            env={"PATH": os.environ["PATH"], "NODE_ENV": "development", **env},
        )
        self.assertEqual(result.returncode, 0 if ok else 1, result.stderr or result.stdout)
        response = json.loads(result.stdout)
        if not ok:
            self.assertEqual(set(response), {"error"})
        return response

    def test_exact_outcomes(self):
        for strategy, upstream, invariants in [
            ("unchanged", "0000001111110", "110011"),
            ("scaled_even", "1000001111111", "111011"),
            ("always_even", "1111111111111", "111111"),
        ]:
            with self.subTest(strategy=strategy):
                request = packet(strategy)
                report = self.invoke(request, ok=True)
                self.assertEqual(report, {
                    "strategy": strategy,
                    "candidate_sha256": request["candidate_sha256"],
                    "upstream": [bit == "1" for bit in upstream],
                    "invariants": [bit == "1" for bit in invariants],
                    "checks_sha256": sha256((DATA / "repair-checks.json").read_bytes()).hexdigest(),
                })
                self.assertTrue(all(type(v) is bool for v in report["upstream"] + report["invariants"]))

    def test_pins_bind_source_and_strategy(self):
        original = packet()
        changed = SOURCE + "\n"
        for request in [
            dict(original, strategy="scaled_even"),
            dict(original, strategy="__proto__"),
            dict(original, candidate_sha256="0" * 64),
            dict(original, candidate=changed),
            dict(original, candidate=changed, candidate_sha256=sha256(changed.encode()).hexdigest()),
        ]:
            with self.subTest(strategy=request["strategy"]):
                self.assertIn("pinned", self.invoke(request)["error"])

    def test_invalid_packets(self):
        raw = json.dumps(packet())
        for data in ["{", raw + raw, '{"strategy":"other",' + raw[1:],
                     dict(packet(), extra=True), {}, " " * 65537]:
            self.invoke(data)

    def test_development_only(self):
        for env in [{"NODE_ENV": "Production"}, {"NOX_DEPLOY_LEARNING": "1"}]:
            self.assertEqual(self.invoke(packet(), **env)["error"], "development only")

    def test_checks_verified_before_parsing(self):
        with TemporaryDirectory(dir=ROOT) as tmp:
            cli = Path(tmp) / "local/tools/repair_verify.mjs"
            cli.parent.mkdir(parents=True)
            shutil.copyfile(CLI, cli)
            checks = Path(tmp) / "PERFIT-Bench/data/repair-checks.json"
            checks.parent.mkdir(parents=True)
            checks.write_bytes(b"not JSON")
            self.assertEqual(self.invoke(packet(), cli=cli)["error"], "checks digest mismatch")


if __name__ == "__main__":
    unittest.main()
