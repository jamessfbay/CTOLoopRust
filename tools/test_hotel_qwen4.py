"""Regression checks for retired hotel inference and score injection paths."""
import contextlib
import io
from pathlib import Path
import runpy
import sys
import unittest
from unittest.mock import patch

HERE = Path(__file__).resolve().parent


class Retired(unittest.TestCase):
    def test_old_entry_points_and_arguments_fail_before_work(self):
        def guarded_open(path, *args, **kwargs):
            if path.name == "forbidden" or path.suffix in (".gguf", ".f32", ".jsonl"):
                self.fail("unexpected input access")
            return original(path, *args, **kwargs)

        original = Path.open
        for name, args in (
                ("hotel_qwen4", ["--model", "forbidden"]),
                ("hotel_qwen4", ["--controls-only"]),
                ("hotel_compare", ["--old-4b", "forbidden", "--extra-4b", "forbidden"]),
                ("hotel_growth", ["--model", "forbidden"]),
                ("hotel_radius", ["forbidden"]*5),
                ("hotel_transfer", ["forbidden"]*4),
                ("prefix_transfer", ["forbidden"]),
                ("route_panel", ["forbidden"]*2),
                ("screen_readout", ["forbidden"]*2),
                ("route_trial", ["forbidden", "old"]),
                ("screen_trial", ["forbidden"]),
                ("stage_editor", ["--model", "forbidden"]),
                ("stage_local", []),
                ("stage_local", ["forbidden", "extra"]),
                ("operations_ab", ["--model", "forbidden"])):
            with self.subTest(name=name, args=args), patch.object(sys, "argv", [name, *args]), \
                    patch.object(Path, "open", guarded_open), patch("subprocess.Popen", side_effect=AssertionError), \
                    patch("tempfile.mkdtemp", side_effect=AssertionError), contextlib.redirect_stderr(io.StringIO()):
                with self.assertRaises(SystemExit) as exc:
                    runpy.run_path(str(HERE / (name + ".py")), run_name="__main__")
                self.assertTrue(exc.exception.code)

    def test_no_live_or_cached_score_interface(self):
        c = runpy.run_path(str(HERE / "hotel_compare.py"))
        z, r = c["route"], c["screen"]
        self.assertEqual(set(r["arms"]), {"frozen", "full", "fixed1", "fixed2", "ridge1", "ridge2"})
        self.assertEqual(set(z["arms"]) - set(r["arms"]), {"expand", "local_tie", "fixed_stall"})
        for namespace in (c, z, r, c["q"], c["panel"], runpy.run_path(str(HERE / "hotel_qwen4.py")),
                          runpy.run_path(str(HERE / "hotel_growth.py"))):
            self.assertFalse({"RUNNER", "MODEL", "infer", "readout", "Readout", "logits", "prompts",
                              "pool", "parse_stream"} & namespace.keys())
        frame = dict(parent=[0]*6, early=[[[0, 0]]*5]*6)
        with patch("subprocess.Popen", side_effect=AssertionError):
            for name in ("ask_tie", "cascade", "fallback", "fallback4", "qwen1", "blend2", "replace"):
                with self.assertRaises(ValueError):
                    z["choose"](name, frame, [])
                with self.assertRaises(ValueError):
                    r["screen"](name, frame, [])
                with self.assertRaises(ValueError):
                    z["route"](policy=name, **frame)
            with self.assertRaises(TypeError):
                z["route"](policy="expand", readouts=[[0]*5], **frame)
            with self.assertRaises(TypeError):
                r["screen"]("fixed1", frame, [], [[0]*5]*6)
            with self.assertRaises(TypeError):
                z["choose"]("expand", frame, [], [[0]*5]*6)

    def test_unexpected_demand_is_fatal(self):
        route = runpy.run_path(str(HERE / "route_trial.py"))
        with patch("subprocess.check_output", return_value=b'{"demand":[1]}') as worker:
            with self.assertRaises(ValueError):
                route["route"](policy="expand", parent=[0]*6, early=[[[0, 0]]*5]*6)
            worker.assert_called_once()


if __name__ == "__main__":
    unittest.main()
