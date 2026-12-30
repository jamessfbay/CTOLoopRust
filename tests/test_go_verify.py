"""Exercise the offline Go audit through its JSON stdin/stdout interface."""

import hashlib
import json
from pathlib import Path
import subprocess
import sys
import unittest


CLI = Path(__file__).resolve().parents[1] / "tools" / "go_verify.py"
ARMS = ("lexical", "hybrid", "structure", "rrf", "anchor")


def bind(data):
    canonical = json.dumps(data["predictions"], sort_keys=True, separators=(",", ":"))
    data["grade"]["submission"] = hashlib.sha256(canonical.encode("ascii")).hexdigest()
    return data


def report(scorable=100):
    tasks, predictions, rows = [], [], []
    for i in range(136):
        case_id, repo = f"case-\u03bb-{i}", f"org/repo-{i % 3}"
        tasks.append({"id": case_id, "repo": repo})
        paths = {arm: [f"pkg/{arm}.go"] for arm in ARMS}
        paths["structure"] = []
        paths["anchor"] = [f"src/{n}.go" for n in range(5)]
        predictions.append({"paths": paths, "id": case_id})
        hits = dict.fromkeys(ARMS, 0)
        if i < 3:
            hits["anchor"] = 1
            hits["hybrid" if i == 0 else "lexical"] = 1
        rows.append({"id": case_id, "group": repo, "scorable": i < scorable, "hits": hits})
    return bind({
        "tasks": tasks, "predictions": predictions, "grade": {"rows": rows},
        "candidate": "anchor",
        "gate": {
            "comparisons": {
                "lexical": {"fixed": 1, "lost": 0, "net": 1, "ties": 135},
                "hybrid": {"fixed": 2, "lost": 0, "net": 2},
            },
            "decision": "eligible_for_review", "production_authorized": False,
            "scorable": scorable,
        },
    })


class GoVerify(unittest.TestCase):
    def check_cli(self, data, valid=False):
        raw = data if isinstance(data, bytes) else json.dumps(data, ensure_ascii=False).encode()
        proc = subprocess.run([sys.executable, "-I", "-B", CLI], input=raw,
                              capture_output=True, timeout=5)
        self.assertEqual(proc.returncode, 0 if valid else 1, (proc.stdout, proc.stderr))
        result = json.loads(proc.stdout)
        self.assertIs(result["production_authorized"], False)
        self.assertIs(result["verified"], valid)
        if valid:
            self.assertEqual(result, {"verified": True, "production_authorized": False,
                                      "cases": 136})

    def test_canonical_submission_and_conservative_hold(self):
        data = report()
        self.check_cli(data, valid=True)
        data["gate"]["decision"] = "hold"
        self.check_cli(data, valid=True)
        data["predictions"][0]["paths"]["anchor"].reverse()
        self.check_cli(data)
        self.check_cli(bind(data), valid=True)

    def test_exact_count_order_and_unique_identity(self):
        for key in ("tasks", "predictions", "rows"):
            data = report()
            items = data["grade"]["rows"] if key == "rows" else data[key]
            items.reverse()
            self.check_cli(bind(data))
        data = report()
        for items in (data["tasks"], data["predictions"], data["grade"]["rows"]):
            items.pop()
        self.check_cli(bind(data))
        data = report()
        data["grade"]["rows"][0]["group"] = "other"
        self.check_cli(data)
        for value in ("", 0, "case-\u03bb-1"):
            data = report()
            for items in (data["tasks"], data["predictions"], data["grade"]["rows"]):
                items[0]["id"] = value
            self.check_cli(bind(data))

    def test_relative_distinct_go_paths(self):
        for paths in (["/a.go"], ["a/../b.go"], ["./a.go"], ["a//b.go"], ["C:/a.go"],
                      ["a\\b.go"], ["a\x00.go"], ["a.py"], ["a.go", "a.go"],
                      [f"{i}.go" for i in range(6)], [None], "a.go"):
            with self.subTest(paths=paths):
                data = report()
                data["predictions"][0]["paths"]["rrf"] = paths
                self.check_cli(bind(data))

    def test_impossible_hits(self):
        data = report()
        data["grade"]["rows"][0]["hits"]["structure"] = 1
        self.check_cli(data)
        data = report()
        data["grade"]["rows"][100]["hits"]["rrf"] = 1
        self.check_cli(data)
        data = report()
        paths = data["predictions"][0]["paths"]
        paths["rrf"] = paths["anchor"][::-1]
        self.check_cli(bind(data))
        data["grade"]["rows"][0]["hits"]["rrf"] = 1
        self.check_cli(data, valid=True)

    def test_strict_flags_hits_and_arms(self):
        for value in (True, 1.0, 2, -1, "0", None):
            data = report()
            data["grade"]["rows"][0]["hits"]["rrf"] = value
            self.check_cli(data)
        data = report()
        data["grade"]["rows"][0]["scorable"] = 1
        self.check_cli(data)
        data = report()
        del data["predictions"][0]["paths"]["rrf"]
        self.check_cli(bind(data))
        data = report()
        data["grade"]["rows"][0]["hits"]["other"] = 0
        self.check_cli(data)

    def test_gate_must_match_candidate_even_on_hold(self):
        for key, value in (("fixed", True), ("net", 1.0), ("lost", False),
                           ("fixed", 2), ("lost", 1), ("net", 0)):
            data = report()
            data["gate"]["decision"] = "hold"
            data["gate"]["comparisons"]["lexical"][key] = value
            self.check_cli(data)
        for candidate in ("unknown", "rrf", None):
            self.check_cli(report() | {"candidate": candidate})
        for change in ({"production_authorized": True}, {"production_authorized": 0},
                       {"decision": "promote"}, {"scorable": 101}, {"comparisons": {}}):
            data = report()
            data["gate"].update(change)
            self.check_cli(data)

    def test_false_promotions_require_hold(self):
        loss = report()
        loss["grade"]["rows"][3]["hits"]["hybrid"] = 1
        loss["gate"]["comparisons"]["hybrid"].update(lost=1, net=1)
        tie = report()
        tie["grade"]["rows"][0]["hits"]["lexical"] = 1
        tie["gate"]["comparisons"]["lexical"].update(fixed=0, net=0, ties=136)
        for data in (loss, tie, report(99)):
            self.check_cli(data)
            data["gate"]["decision"] = "hold"
            self.check_cli(data, valid=True)

    def test_malformed_or_ambiguous_input(self):
        raw = json.dumps(report()).encode()
        for invalid in (b"", b"\xff", b"null", raw + raw,
                        raw.replace(b'"net": 1', b'"net": 0, "net": 1', 1),
                        raw.replace(b'"ties": 135', b'"ties": NaN', 1)):
            self.check_cli(invalid)


if __name__ == "__main__":
    unittest.main()
