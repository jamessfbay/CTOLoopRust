"""Focused offline checks. Verify the rank-sum search against the original arm A."""
import argparse
import contextlib
import io
import json
import tempfile
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import operations_ab as ab
del sys.path[0]


def result(hits, brier):
    return dict(expected_hits=hits, brier=brier)


class Rules(unittest.TestCase):
    def test_validation_only(self):
        for name in ab.FIELDS:
            data, query, labels = ab.load(name)
            if name == "shoppers":
                original = ab.shopper_data.load()
            else:
                original = ab.ops.split(name, ab.operations_data.load(name))
            self.assertEqual(data.train, original[0])
            self.assertEqual(list(zip(query, labels)), original[2])
            if name == "bank":
                self.assertEqual(data.early + data.late, original[1])
                self.assertEqual(len(data.early), len(data.late))
            else:
                self.assertCountEqual(map(ab.encode, data.early + data.late),
                                      map(ab.encode, original[1]))
                self.assertLessEqual(abs(len(data.early) - len(data.late)), 1)
                left, right = [{ab.ops.digest(x) for x, _ in part}
                               for part in (data.early, data.late)]
                self.assertFalse(left & right)
                flipped = [(x, 1-y) for x, y in reversed(original[1])]
                self.assertEqual([left, right], [{ab.ops.digest(x) for x, _ in part}
                                                 for part in ab.halves(name, flipped)])

    def test_every_three_round_branch(self):
        def walk(primary, state, remaining):
            offers = ab.menu(primary, state.parent, state.stalls, state.seen)
            self.assertEqual(list(offers), list("ABCDEF"))
            self.assertEqual(len(set(offers.values()) | {state.parent}), 7)
            if state.stalls:
                self.assertFalse(state.seen.intersection(offers.values()))
            for fields, k in offers.values():
                self.assertTrue(0 < len(fields) == len(set(fields)) and set(fields) <= set(primary))
                self.assertGreater(k, 0)
            if remaining > 1:
                seen = state.seen.union(offers.values(), [state.parent])
                walk(primary, ab.State(state.parent, state.stalls+1, seen), remaining-1)
                for child in offers.values():
                    walk(primary, ab.State(child, 0, seen), remaining-1)
        for primary in ab.FIELDS.values():
            walk(primary, ab.State((primary, 20)), 3)

    def test_tie_aware_and_no_model_for_a(self):
        early = dict(zip("ABCDEF", [result(i, j) for i, j in
                                    [(5, 2), (5, 2), (6, 4), (4, 3), (4, 5), (3, 1)]]))
        pairs = ab.ranks(early)
        self.assertEqual(pairs, [(2, 2), (2, 2), (1, 5), (4, 4), (4, 6), (6, 1)])
        self.assertEqual(ab.shortlist(pairs)["picks"], ["A", "B"])
        with self.assertRaises(TypeError):
            ab.shortlist(pairs, self.fail)

    def test_late_ties_and_priority(self):
        late = dict(F=result(3, .2), A=result(3, .2), P=result(3, .2))
        self.assertEqual(ab.winner(late), "P")
        late["P"] = result(3, .3)
        self.assertEqual(ab.winner(late), "A")
        late["F"] = result(3.1, .9)
        self.assertEqual(ab.winner(late), "F")

    def test_fractional_cutoff_and_brier(self):
        m = ab.metrics([.5]*20, [0]*15 + [1]*5)
        self.assertEqual((m["slots"], m["expected_hits"], m["precision"], m["brier"]),
                         (2, .5, .25, .25))

    def test_inherit_separate_winners(self):
        primary = ab.FIELDS["bank"]
        start = ab.State((primary, 20))
        offers = ab.menu(primary, start.parent, 0, set())
        children = []
        for picks in ("AB", "CD"):
            late = {"P": result(1, .3), picks[0]: result(2, .3), picks[1]: result(3, .3)}
            with patch.object(ab, "measure", return_value=late) as measure:
                child, decision = ab.revise(start, dict(offers=offers, picks=picks), [], [])
            self.assertEqual(set(measure.call_args.args[2]), {"P", *picks})
            self.assertEqual(child.parent, offers[picks[1]])
            self.assertEqual(decision["policy"], child.parent)
            children.append(child)
        self.assertNotEqual(children[0].parent, children[1].parent)


class MemoryBook:
    path = Path(".")
    replay = False

    def __init__(self):
        self.files = {}

    def emit(self, name, data):
        self.files[name] = ab.encode(data).decode()

    def finish(self):
        return ab.ops.digest(self.files)


class Isolation(unittest.TestCase):
    def simulate(self, flip):
        book = MemoryBook()
        trains = []
        calls = []

        def fixture(name):
            rows = [({f: i for f in ab.FIELDS[name]}, int(i % 3 == 0)) for i in range(100)]
            data = ab.Practice(rows[:40], rows[40:60], rows[60:80])
            trains.append(data.train)
            return data, [x for x, _ in rows[80:]], [y ^ flip for _, y in rows[80:]]

        def fit(train, features, **kwargs):
            self.assertTrue(any(train is t for t in trains))
            self.assertTrue(all(isinstance(x, dict) for x in features))
            phase = next(iter(features[0].values()))
            calls.append(phase)
            if phase == 60:
                r = 1 + sum(k.endswith("-late") for k in book.files)
                plans = json.loads(book.files[f"r{r}-plans"])
                self.assertEqual(set(plans), set(ab.FIELDS))
                self.assertTrue(all(len(p["picks"]) == 2 for p in plans.values()))
            if phase == 80:
                self.assertIn("trajectories", book.files)
            return [.25]*len(features)

        metrics = ab.metrics

        def check_metrics(scores, labels):
            if calls[-1] == 80:
                self.assertEqual(calls.count(80), 3)
                self.assertIn("freeze", book.files)
                self.assertIn("predictions", book.files)
            return metrics(scores, labels)

        with (patch.object(ab, "Receipts", return_value=book),
              patch.object(ab, "inputs", return_value={}), patch.object(ab, "load", fixture),
              patch.object(ab.operations_rank, "fit_predict", fit),
              patch.object(ab, "metrics", check_metrics), contextlib.redirect_stdout(io.StringIO())):
            ab.execute()
        self.assertEqual(calls, ([40]*18 + [60]*9)*3 + [80]*3)
        return book.files

    def test_flipped_targets_only_change_grades(self):
        original, flipped = self.simulate(0), self.simulate(1)
        self.assertNotEqual(original.pop("results"), flipped.pop("results"))
        original.pop("timing")
        flipped.pop("timing")
        self.assertEqual(original, flipped)

    def test_no_external_process_or_model_and_fail_closed_replay(self):
        self.assertFalse({"MODEL", "RUNNER", "qwen", "subprocess"} & vars(ab).keys())
        metadata = ab.encode([ab.inputs(), ab.PROTOCOL]).lower()
        for token in (b"runner", b"model", b"logits", b"gguf", b"qwen"):
            self.assertNotIn(token, metadata)
        ab.TARGET.mkdir(exist_ok=True)
        with tempfile.TemporaryDirectory(dir=ab.TARGET) as folder, patch.object(
                ab, "TARGET", Path(folder)), patch("subprocess.Popen", side_effect=AssertionError):
            book = ab.Receipts(None, None)
            book.emit("results", {"hits": 2})
            seal = book.finish()
            with self.assertRaisesRegex(ValueError, "unexpected seal"):
                ab.Receipts(book.path, "0"*64)
            (book.path / "results.json").write_bytes(b"{}")
            with self.assertRaisesRegex(ValueError, "results.json"):
                ab.Receipts(book.path, seal).emit("results", {"hits": 2})


class Recorded(unittest.TestCase):
    # Canonical projection of arm A from operations-ab.z2imypuy, authenticated
    # with the published seal in docs/OPERATIONS_AB.md. No old files needed.
    expected = {
        "bank": "16ae79c332db9511c51f1aacd138c287b47e0b90627658dc70f530ac169d7c66",
        "churn": "fd0dcb3ab45ae6357151c304b0f0bc7c24f8e00255ceec13f6083474639a5e34",
        "shoppers": "57f19b903efb1ea2486c45d7927023d0637659632d0c7483aabc691f6bb36279",
    }
    run_path = seal = None

    @classmethod
    def setUpClass(cls):
        ab.TARGET.mkdir(exist_ok=True)
        with patch("subprocess.Popen", side_effect=AssertionError):
            if cls.run_path is None:
                folder = tempfile.TemporaryDirectory(dir=ab.TARGET)
                cls.addClassCleanup(folder.cleanup)
                cls.enterClassContext(patch.object(ab, "TARGET", Path(folder.name)))
                cls.run_path, cls.seal = ab.execute()
            ab.execute(cls.run_path, cls.seal)

    def read(self, stem):
        return json.loads((self.run_path / (stem + ".json")).read_bytes())

    def test_original_arm_a(self):
        trajectories = self.read("trajectories")
        for name, expected in self.expected.items():
            plans = [self.read(f"r{i}-plans")[name] for i in (1, 2, 3)]
            late = [self.read(f"r{i}-late")[name] for i in (1, 2, 3)]
            self.assertEqual(trajectories["history"][name], late)
            projection = [self.read("splits")[name], plans, late, trajectories["final"][name],
                          self.read("predictions")[name], self.read("results")["domains"][name]]
            self.assertEqual(ab.ops.digest(projection), expected, name)

    def test_recorded_grades(self):
        results = self.read("results")["domains"]
        for name, values in self.read("predictions").items():
            _, _, labels = ab.load(name)
            slots = len(labels)//10
            grade = results[name]
            cutoff = sorted(values, reverse=True)[slots-1]
            above = [y for p, y in zip(values, labels, strict=True) if p > cutoff]
            tied = [y for p, y in zip(values, labels) if p == cutoff]
            hits = sum(above) + (slots-len(above))*sum(tied)/len(tied)
            self.assertEqual(grade["slots"], slots)
            self.assertAlmostEqual(grade["expected_hits"], hits)
            self.assertAlmostEqual(grade["precision"], hits/slots)
            self.assertAlmostEqual(grade["brier"], sum((x-y)**2 for x, y in
                                   zip(values, labels))/len(labels), places=12)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(add_help=False, allow_abbrev=False)
    cli.add_argument("--verify", type=Path)
    cli.add_argument("--expect-seal")
    args, rest = cli.parse_known_args()
    if bool(args.verify) != bool(args.expect_seal):
        cli.error("provide both a run and an external seal")
    Recorded.run_path, Recorded.seal = args.verify, args.expect_seal
    unittest.main(argv=[sys.argv[0], *rest])
