"""Black-box tests for the isolated, JSON-only source audit CLI."""

import hashlib
import json
from pathlib import Path
import subprocess
import sys
import unittest


CLI = Path(__file__).resolve().parents[1] / "tools" / "source_audit.py"
ARMS = ("lexical", "hybrid", "anchor", "semantic", "graph", "routed")


def bind(data):
    raw = json.dumps(data["predictions"], sort_keys=True, separators=(",", ":"),
                     ensure_ascii=True)
    data["grade"]["submission"] = hashlib.sha256(raw.encode("ascii")).hexdigest()
    return data


def fixture():
    data = {"predictions": [], "grade": {"rows": [], "ranks": []},
            "routes": [], "indexed": ["case-λ-0", "case-λ-1"],
            "gate": {"decision": "hold", "production_authorized": False,
                     "full": {"fixed": 1, "lost": 1, "net": 0}}}
    for i in range(136):
        case_id = f"case-λ-{i}"
        selected = "semantic" if i == 0 else "graph" if i == 1 else "hybrid"
        paths = {arm: [f"pkg/{arm}.go"] for arm in ARMS}
        paths["routed"] = paths[selected][:]
        hits = dict.fromkeys(ARMS, 0)
        if i == 0:
            hits.update(semantic=1, routed=1)
        elif i == 1:
            hits["hybrid"] = 1
        data["predictions"].append({"id": case_id, "paths": paths})
        data["grade"]["rows"].append({"id": case_id, "group": "org/repo",
                                      "scorable": i < 100, "hits": hits})
        data["grade"]["ranks"].append(hits.copy())
        data["routes"].append({"id": case_id, "arm": selected, "reason": "offline rule"})
    return bind(data)


class SourceAuditTest(unittest.TestCase):
    def check(self, data, valid=False):
        raw = data if isinstance(data, bytes) else json.dumps(data).encode()
        proc = subprocess.run([sys.executable, "-I", "-B", str(CLI)], input=raw,
                              capture_output=True, timeout=5)
        self.assertEqual(proc.returncode, 0 if valid else 1, (proc.stdout, proc.stderr))
        result = json.loads(proc.stdout)
        self.assertIs(result["verified"], valid)
        self.assertIs(result["production_authorized"], False)
        self.assertEqual(proc.stderr, b"")
        if valid:
            self.assertEqual(result, {"verified": True, "cases": 136,
                                      "production_authorized": False})

    def test_valid_and_binding(self):
        data = fixture()
        self.check(data, True)
        data["predictions"][0]["paths"]["anchor"] = ["src/λ.go"]
        self.check(data)
        self.check(bind(data), True)

    def test_alignment_and_count(self):
        for collection in ("predictions", "routes", "rows", "ranks"):
            for operation in ("pop", "reverse"):
                data = fixture()
                items = data.get(collection, data["grade"].get(collection))
                getattr(items, operation)()
                self.check(bind(data))
        data = fixture()
        for items in (data["predictions"], data["routes"], data["grade"]["rows"]):
            items[1]["id"] = items[0]["id"]
        self.check(bind(data))

    def test_paths(self):
        for paths in (["/a.go"], ["../a.go"], ["x/../a.go"], ["./a.go"],
                      ["a//b.go"], ["C:/a.go"], ["a\\b.go"], ["a\x00.go"],
                      ["a.py"], [".go"], ["a.go", "a.go"], [None], "a.go",
                      [f"{i}.go" for i in range(6)]):
            with self.subTest(paths=paths):
                data = fixture()
                data["predictions"][0]["paths"]["anchor"] = paths
                self.check(bind(data))

    def test_ranks_hits_and_unscorable(self):
        for value in (True, 1.0, -1, 6, "1", None):
            data = fixture()
            data["grade"]["ranks"][0]["semantic"] = value
            self.check(data)
        for value in (True, 1.0, -1, 2, "0", None):
            data = fixture()
            data["grade"]["rows"][0]["hits"]["anchor"] = value
            self.check(data)
        data = fixture()
        data["grade"]["rows"][0]["scorable"] = False
        self.check(data)
        data = fixture()
        data["grade"]["ranks"][0]["semantic"] = 0
        self.check(data)
        data = fixture()
        data["predictions"][0]["paths"]["anchor"] = ["pkg/semantic.go"]
        self.check(bind(data))

    def test_first_hit_rank_and_empty_predictions(self):
        data = fixture()
        paths = data["predictions"][0]["paths"]
        paths["semantic"] = paths["routed"] = ["miss.go", "pkg/semantic.go"]
        data["grade"]["ranks"][0].update(semantic=2, routed=2)
        paths["anchor"] = []
        self.check(bind(data), True)
        paths["anchor"] = ["miss.go"]
        data["grade"]["ranks"][0]["anchor"] = 1
        data["grade"]["rows"][0]["hits"]["anchor"] = 1
        self.check(bind(data))

    def test_routing_and_index(self):
        for change in ({"arm": "anchor"}, {"arm": []}, {"reason": ""},
                       {"arm": "graph"}):
            data = fixture()
            data["routes"][0].update(change)
            self.check(data)
        for indexed in ([], ["unknown"], ["case-λ-0", "case-λ-0"], [None], {}):
            data = fixture()
            data["indexed"] = indexed
            self.check(data)
        data = fixture()
        data["predictions"][0]["paths"]["routed"] = ["different.go"]
        self.check(bind(data))

    def test_gate(self):
        for key in ("fixed", "lost", "net"):
            for value in (True, 1.0, -3, None):
                data = fixture()
                data["gate"]["full"][key] = value
                self.check(data)
        for change in ({"decision": "eligible_for_review"}, {"decision": "promote"},
                       {"production_authorized": True}, {"production_authorized": 0},
                       {"full": None}, {"cases": 135}):
            data = fixture()
            data["gate"].update(change)
            self.check(data)

    def test_schema_and_bad_json(self):
        for raw in (b"", b"null", b"[]", b"{}", b"\xff", b"{} {}",
                    b'{"x":0,"x":1}', b'{"x":NaN}'):
            self.check(raw)
        for key, value in (("group", ""), ("scorable", 1), ("extra", 0), ("id", [])):
            data = fixture()
            data["grade"]["rows"][0][key] = value
            self.check(data)
        for mapping in ("paths", "hits", "ranks"):
            data = fixture()
            target = (data["predictions"][0]["paths"] if mapping == "paths" else
                      data["grade"]["rows"][0]["hits"] if mapping == "hits" else
                      data["grade"]["ranks"][0])
            del target["anchor"]
            self.check(bind(data))


if __name__ == "__main__":
    unittest.main()
