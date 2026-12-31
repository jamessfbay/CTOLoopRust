import json
from pathlib import Path
import sqlite3
import unittest
from unittest.mock import patch

from tools import meta_evolution as evo
from tools import meta_optimizer as opt


def interaction():
    start = 1_600_000_000
    rows = []
    m = evo.controller()
    for i in range(616):
        a, b = i % 2, i // 2 % 2
        observed = start + i * 86400
        rows.append(dict(case=str(i), source=m._digest(str(i)), observed_at=observed,
                         settled_at=observed + 1, production_authorized=False,
                         context=dict(a=str(a), b=str(b), c="x", d="x"),
                         rewards=[int(a == b), int(a != b)]))
    return dict(records=rows, time_basis="observed", production_authorized=False,
                schema="full-feedback/v1",
                windows=[start + n * 86400 for n in (280, 392, 504, 616)])


class ProgramTest(unittest.TestCase):
    def test_no_python_fallback_when_worker_missing_or_stale(self):
        with patch.object(opt, "BINARY", Path(__file__) / "missing"):
            with self.assertRaisesRegex(RuntimeError, "cargo build"):
                opt.optimize([], opt.BASE, set())
        with patch.object(opt.subprocess, "check_output", return_value="old"):
            with self.assertRaisesRegex(RuntimeError, "Stale"):
                opt.propose([])

    def test_inherits_prior_edits_and_cannot_return_to_seen_program(self):
        parent = opt.BASE
        seen = {parent}
        for i in range(3):
            options = opt.neighbors(parent, seen)
            self.assertTrue(seen.isdisjoint(options))
            parent = next(s for s in options if s[i] == i+6)
            self.assertEqual(parent[:i+1], tuple(range(6, 7+i)))
            seen.add(parent)
        with self.assertRaises(ValueError):
            opt.neighbors((True, 2, 3, 4, 5, 6), set())

    def test_late_outcomes_are_rejected_inside_nested_folds(self):
        rows = [dict(observed_at=i*10, settled_at=i*10+1) for i in range(300)]
        rows[1]["settled_at"] = rows[-196]["observed_at"]
        with self.assertRaisesRegex(ValueError, "late settlement"):
            evo.history_slice(rows, len(rows))


@unittest.skipUnless(all((evo.ROOT / path).is_file() for path in (
    "NOX/tools/operations/meta_campaign.py",
    "LLM-CLAW/tools/outcome_receipt.py", "LLM-KG/tools/outcome_graph.py",
    "LLM-Runner/tools/decision_pool.py", "LLM-MemShare/tools/strategy_grants.py",
    "PERFITRSI/tools/meta_gate.py")), "requires sibling offline engines")
class CampaignTest(unittest.TestCase):
    def setUp(self):
        self.m = evo.controller()
        self.engines = evo.NativeEngines(self.m)
        self.panel = interaction()
        self.plan = evo.manifest(self.m, self.engines, self.m._digest(self.panel))
        self.db = sqlite3.connect(":memory:")
        self.addCleanup(self.db.close)

    def run_fixture(self):
        return evo.run(self.m, self.engines, self.panel, self.plan, self.db, self.engines.check)

    def test_does_not_load_the_legacy_learner(self):
        with patch.object(self.m, "Engines", side_effect=AssertionError), \
                patch.object(self.m, "_load", wraps=self.m._load) as loader:
            engines = evo.NativeEngines(self.m)
        self.assertIs(engines.learner, opt)
        self.assertEqual(engines.files["learner"], opt.ROOT / "src/bin/kee-search.rs")
        self.assertNotIn("search_lesson.py", [call.args[0].name for call in loader.call_args_list])
        engines.learner = object()
        with self.assertRaisesRegex(ValueError, "native KEE"):
            engines.check()

    def test_rejects_model_or_dependency_drift(self):
        for name in ("learner", "learner_manifest", "learner_lock", "transport", "bindings"):
            with self.subTest(name=name), patch.dict(self.engines.versions, {name: "old"}):
                with self.assertRaisesRegex(ValueError, "implementation changed"):
                    self.engines.check()

    def test_admission_then_hold_and_restart(self):
        report = self.run_fixture()
        first, second, third = report["rounds"]
        self.assertEqual(first["generation"], 1)
        self.assertEqual(first["incumbent"], first["proposal"]["schedule"])
        self.assertEqual(second["parent"], first["incumbent"])
        self.assertTrue(second["blockers"])
        self.assertEqual(second["streak"], 0)
        self.assertEqual(third["parent"], second["parent"])
        self.assertNotEqual(third["proposal"]["schedule"], second["proposal"]["schedule"])
        self.assertFalse(report["production_authorized"])
        self.assertFalse(report["l5_verified"])
        self.assertEqual(report, self.run_fixture())
        self.db.execute("UPDATE journal SET body='{}' WHERE phase='blind-1'")
        with self.assertRaisesRegex(ValueError, "checkpoint drift"):
            self.run_fixture()

    def test_unseen_labels_cannot_change_first_blind_submission(self):
        def before_score():
            with patch.object(evo, "review", side_effect=InterruptedError):
                with self.assertRaises(InterruptedError):
                    self.run_fixture()
            return json.loads(self.db.execute(
                "SELECT body FROM journal WHERE phase='blind-1' ORDER BY rowid DESC").fetchone()[0])
        first = before_score()
        for row in self.panel["records"][280:]:
            row["rewards"].reverse()
        with self.assertRaisesRegex(ValueError, "does not match"):
            self.run_fixture()
        self.plan = evo.manifest(self.m, self.engines, self.m._digest(self.panel))
        second = before_score()
        self.assertNotEqual(first.pop("previous"), second.pop("previous"))
        self.assertEqual(first, second)

    def test_external_panel_requires_review_grants(self):
        with self.assertRaises(ValueError):
            self.m.permission(self.engines, self.plan, None, True)()
        with self.assertRaises(PermissionError):
            self.m.permission(self.engines, self.plan, None, False)()

    def test_cached_program_scores_and_predictions_match_reference(self):
        kee = self.engines.learner
        rows = evo.examples(self.panel["records"][:300])
        train, validation = rows[:-28], rows[-28:]
        lesson = kee.propose(train)
        options = opt.neighbors(opt.BASE, set())
        programs = [opt.compile_rules(lesson, s) for s in options]
        queries = [dict(context=r["context"]) for r in validation]
        for batch in (train, [r | {"rewards": r["rewards"][::-1]} for r in train]):
            self.assertEqual(opt.batch_search(batch, queries, programs),
                             [kee.search(batch, queries, p) for p in programs])
