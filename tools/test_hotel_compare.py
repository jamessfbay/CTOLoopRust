"""Check measured hotel policies and optionally audit a sealed controls run."""
import argparse
import json
from pathlib import Path
import random
import runpy
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import Mock, patch

import numpy as np

here = Path(__file__).resolve()
c = runpy.run_path(str(here.with_name("hotel_compare.py")))
route, screen = c["route"], c["screen"]
choose = route["choose"]


def frame(stalls=()):
    tied = [[0, 0], [2, 0], [0, 2], [-1, -1], [0, 0]]
    gain = [[0, 0], [2, 0], [0, 2], [-1, -1], [1, 1]]
    return dict(parent=[0]*6, early=[tied if i in stalls else gain for i in range(6)])


class Screening(unittest.TestCase):
    def test_strict_stall_and_inheritance(self):
        f = frame([0, 2, 5])
        offer = choose("fixed_stall", f, [frame()])
        self.assertEqual(offer["stalls"], [0, 2, 5])
        self.assertEqual(offer["chosen"], [[1, 2], [4], [1, 2], [4], [4], [1, 2]])
        f["parent"][1] = 4
        self.assertEqual(choose("fixed_stall", f, [frame()])["stalls"], [0, 1, 2, 5])

    def test_cold_start_includes_every_challenger_without_workers(self):
        f = frame()
        f["parent"] = [1, 4, 3, 0, 2, 1]
        expected = [[j for j in range(5) if j != old] for old in f["parent"]]
        with patch("subprocess.Popen", side_effect=AssertionError):
            for arm in route["arms"][1:]:
                self.assertEqual(choose(arm, f, []), dict(chosen=expected, demand=[]))

    def test_worker_requests_and_reference_rankings(self):
        # Compare with the independent NumPy Ridge fit on sparse practice history.
        audit = runpy.run_path(str(here.parents[1] / "tests/check_screen.py"))
        rng = random.Random(103)
        def sample():
            return dict(parent=[rng.randrange(5) for _ in range(6)],
                        early=[[[rng.randrange(-2, 4), rng.randrange(-2, 4)]
                                for _ in range(5)] for _ in range(6)])

        def past():
            f = sample()
            return dict(frame=f, late=[[g if j == old or rng.random() < .5 else None
                                        for j, g in enumerate(row)]
                                       for old, row in zip(f["parent"], sample()["early"])])

        actual = subprocess.check_output
        def checked(cmd, **kwargs):
            req = json.loads(kwargs["input"])
            if cmd == [screen["worker"]]:
                self.assertIn(req["mode"], ("fixed", "ridge"))
                self.assertEqual(set(req), {"mode", "k", "current", "history"})
            else:
                self.assertEqual(cmd, [route["worker"]])
                self.assertIn(req["policy"], ("local_tie", "expand"))
                self.assertEqual(req["readouts"], [])
            return actual(cmd, **kwargs)

        with patch.object(subprocess, "check_output", checked):
            for size in (2, 4)*3:
                f, history = sample(), [past() for _ in range(size)]
                weights, count = audit["fit"](history)
                fixed, ridge, expand, local, stalls = [], [], [], [], []
                for i, (row, old) in enumerate(zip(f["early"], f["parent"])):
                    ids = [j for j in range(5) if j != old]
                    ranks = {j: sum(z[k] < row[j][k] for z in row for k in (0, 1)) for j in ids}
                    scores = {j: round(audit["features"](row, i, old, j) @ weights, 9) for j in ids}
                    fixed.append(sorted(ids, key=ranks.get, reverse=True))
                    ridge.append(sorted(ids, key=scores.get, reverse=True))
                    leaders = [j for j in ids if ranks[j] == max(ranks.values())]
                    expand.append(leaders[:2])
                    local.append([ridge[i][0]] if ridge[i][0] in leaders else leaders[:1])
                    if not any(a > row[old][0] and b > row[old][1] for a, b in row):
                        stalls.append(i)
                widened = [row[:2 if i in stalls else 1] for i, row in enumerate(fixed)]
                self.assertEqual(choose("fixed_stall", f, history),
                                 dict(chosen=widened, stalls=stalls, demand=[]))
                for k in (1, 2):
                    for name, ordered in (("ridge", ridge), ("fixed", fixed)):
                        arm = name + str(k)
                        reply = screen["screen"](arm, f, history)
                        self.assertEqual(reply["observed"], count if name == "ridge" else 0)
                        np.testing.assert_allclose(reply["weights"], weights if name == "ridge" else np.zeros(12),
                                                   atol=1e-10, rtol=0)
                        self.assertEqual(reply["chosen"], [row[:k] for row in ordered])
                        self.assertEqual(choose(arm, f, history), dict(chosen=reply["chosen"], demand=[]))
                for policy, expected in (("expand", expand), ("local_tie", local)):
                    self.assertEqual(choose(policy, f, history), dict(chosen=expected, demand=[]))

    def test_workers_reject_extra_inputs_on_valid_requests(self):
        f = frame()
        for worker, valid, invalid in (
                (route["worker"], dict(policy="expand", **f, readouts=[]),
                 [dict(target=1), dict(late=[]), dict(policy="ask_tie"), dict(readouts=[[0]*5])]),
                (screen["worker"], dict(mode="fixed", k=1, history=[], current=f),
                 [dict(current=dict(f, target=1)), dict(current=dict(f, late=[])),
                  dict(mode="blend"), dict(k=0), dict(qwen=None)])):
            def send(request):
                return subprocess.run([worker], input=c["encode"](request), env={},
                                      capture_output=True, timeout=10)
            ok = send(valid)
            self.assertEqual(ok.returncode, 0, ok.stderr)
            self.assertEqual(json.loads(ok.stdout)["chosen"], [[4]]*6)
            for extra in invalid:
                with self.subTest(worker=worker.name, extra=extra):
                    result = send(dict(valid, **extra))
                    self.assertNotEqual(result.returncode, 0)
                    self.assertEqual(result.stdout, b"")

    def test_unobserved_edits_are_ineligible(self):
        f = frame()
        self.assertEqual(screen["revise"](f, [[[0, 0], None, None, None, None]]*6), f["parent"])

    def test_both_plans_precede_feedback(self):
        events = []
        book = Mock()
        book.emit.side_effect = lambda key, data: events.append(key)

        def lock(lane, idx, block, plan, rules, history):
            self.assertIn(f"old-r{idx//2+1}-selection", events)
            h = idx % 2
            for j, arm in enumerate(c["CONTROLS"][1:]):
                expected = [idx//2, h, j, 0, 0, 0] if idx >= 2 else [0]*6
                self.assertEqual(plan[arm]["frame"]["parent"], expected)
                rules[arm][h] = [1+idx//2, h, j, 0, 0, 0]
                history[arm].append(frame())
            self.assertEqual(rules["frozen"], [[0]*6, [0]*6])
            return {}, {}

        lane = Mock(data={4: [(1, 2, ())]})
        with patch.dict(c["FACTORY"], old=Mock(return_value=lane)), \
                patch.dict(c["q"], early=lambda lane: frame()), \
                patch.dict(c["predict"].__globals__, lock_case=lock):
            self.assertEqual(len(c["predict"](book, "old", {}, c["CONTROLS"])), 6)

    def test_replay_rejects_tampering_and_wrong_seal(self):
        c["TARGET"].mkdir(exist_ok=True)
        with tempfile.TemporaryDirectory(dir=c["TARGET"]) as folder, \
                patch.dict(c["Receipts"].__init__.__globals__, TARGET=Path(folder)):
            book = c["Receipts"]()
            book.emit("results", {"hits": 1})
            seal = book.seal()
            with self.assertRaisesRegex(ValueError, "unexpected seal"):
                c["Receipts"](book.path, "0"*64)
            (book.path / "results.json").write_text("{}")
            with self.assertRaisesRegex(ValueError, "tampered"):
                c["Receipts"](book.path, seal).emit("results", {"hits": 1})


class Crossover(unittest.TestCase):
    def test_fixed_pairs_and_fallback_in_original_stage_order(self):
        editor = c["editor"]
        parent = c["p"]["t"]["baseline"]
        lane = Mock()
        lane.parent = parent
        lane.fetch.return_value = [[[0]]]
        diagnosis = [[[0, 0]]*6]*2

        def fit(lane, period, programs):
            # Tie singles 2 and 4. Either a specific crossover wins or 2 survives.
            gains = ([0, 0, 0, 1, 0, 1, 0] if len(programs) == 7 else
                     [2 if i == winner else 0 for i in range(8)])
            return [dict(hits_micro=x, error=10-x) for x in gains]

        def diagnose(lane):
            lane.costs = []
            return diagnosis

        with patch.dict(editor["contest"].__globals__, diagnosis=diagnose), \
                patch.dict(editor["m"], fit=fit):
            for winner in [None, *range(8)]:
                with self.subTest(winner=winner):
                    receipt, _ = editor["contest"](lane, [0]*6)
                    raw = receipt["review"]["raw"]
                    self.assertEqual(raw["pick"], winner)
                    self.assertEqual(raw["decisions"]["joint"]["incumbent"], 2)
                    self.assertEqual(raw["decisions"]["joint"]["take"], winner is not None)
                    self.assertFalse(receipt["review"]["veto"])
                    child = lane.fetch.call_args.args[1][0]
                    changed = [i for i in range(6) if child[i] != parent[i]]
                    self.assertEqual(changed, [2] if winner is None else raw["decisions"]["joint"]["pair"])


class Controls(unittest.TestCase):
    # Per-case feedback, prediction locks and grades from the control-only
    # run hotel-qwen4.u88egb4u, verified against the published external seal.
    reference = {"old": "2ff189560b9c6aa53014a389142745957a688bf5eb2d356a6341030a63860cd8",
                 "extra": "d1084b16841e8fe04e09f5174fb40007b168c42fc54cb639df7c9b290cd5d273"}
    run_path = seal = None

    def test_original_controls(self):
        if self.run_path is None:
            self.skipTest("supply --verify and --expect-seal for a controls run")
        book = c["Receipts"](self.run_path, self.seal, "hotel-hl-controls.")
        def read(name):
            return json.loads(book.read(name + ".json"))
        results = read("results")
        self.assertEqual(results["arms"], list(c["CONTROLS"]))
        self.assertEqual(results["freeze"], read("freeze"))
        for panel, expected in self.reference.items():
            rows = [read(f"{panel}-case-{i}")["arms"] for i in range(6)]
            self.assertEqual(c["digest"]([rows, results["grades"][panel]]), expected)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(add_help=False, allow_abbrev=False)
    cli.add_argument("--verify", type=Path)
    cli.add_argument("--expect-seal")
    args, rest = cli.parse_known_args()
    if bool(args.verify) != bool(args.expect_seal):
        cli.error("provide both a run and an external seal")
    Controls.run_path, Controls.seal = args.verify, args.expect_seal
    unittest.main(argv=[sys.argv[0], *rest])
