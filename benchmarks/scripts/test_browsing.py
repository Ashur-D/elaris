# SPDX-License-Identifier: GPL-3.0-only

import json
import runpy
import tempfile
import unittest
from argparse import Namespace
from pathlib import Path
from unittest.mock import Mock, patch

from compare_browsing import METRICS, compare


def result(revision: str, value: int, **changes: object) -> dict:
    return {
        "revision": revision,
        "config": {
            "profile": "release",
            "routes": ["Wayland DMA-BUF"],
            "environment": "host A",
            "fixture": "v1",
            "display": {
                "window": [1280, 800],
                "hz": 60,
                "scale": 1,
                "focused": False,
                "workspace_visible": False,
                "unfocused_fps": 60,
            },
            "viewport": [1024, 768, 1],
            "tabs": 3,
            "system": ["Linux"],
            "hyprland": "0.57",
            "idle_s": 10,
            "settle_s": 10,
            **changes,
        },
        "metrics": dict.fromkeys(METRICS, value),
    }


class ComparisonTests(unittest.TestCase):
    def test_medians_and_zero_baseline(self) -> None:
        report = compare([result("a", n) for n in (0, 200, 0)], [result("b", 3)])
        self.assertIn("Unfocused", report["warnings"][0])
        self.assertEqual(
            report["medians"]["closed_pss_kib"],
            {
                "before": 0,
                "after": 3,
                "delta": 3,
                "before_range": [0, 200],
                "after_range": [3, 3],
            },
        )

    def test_matching_incomplete_displays_do_not_compare(self) -> None:
        for key in result("a", 1)["config"]["display"]:
            bad = result("a", 1)
            del bad["config"]["display"][key]
            with self.subTest(missing=key), self.assertRaises((TypeError, ValueError)):
                compare([bad], [bad])
        for key, value in (
            ("focused", "false"),
            ("workspace_visible", None),
            ("window", [800]),
        ):
            bad = result("a", 1)
            bad["config"]["display"][key] = value
            with self.subTest(invalid=key), self.assertRaises((TypeError, ValueError)):
                compare([bad], [bad])

    def test_refuse_unmatched_or_incomplete_runs(self) -> None:
        good = result("a", 1)
        for bad in (
            result("b", 1, profile="debug"),
            result("b", 1, routes=[]),
            result("b", 1, routes=["CPU bitmap", "Wayland DMA-BUF"]),
        ):
            with self.assertRaises(ValueError):
                compare([bad], [bad])
        for key, value in (
            ("routes", ["CPU bitmap"]),
            ("tabs", 2),
            ("display", {**good["config"]["display"], "hz": 144}),
            ("display", {**good["config"]["display"], "focused": True}),
            ("display", {**good["config"]["display"], "unfocused_fps": 15}),
            ("idle_s", 4),
            ("environment", "other"),
            ("viewport", [900, 600, 1]),
        ):
            with self.assertRaises(ValueError):
                compare([good], [result("b", 3, **{key: value})])
        with self.assertRaises(ValueError):
            compare([good, result("b", 2)], [good])
        good["metrics"]["closed_pss_kib"] = None
        with self.assertRaises(ValueError):
            compare([good], [good])


class RunTests(unittest.TestCase):
    def setUp(self) -> None:
        harness = runpy.run_path(str(Path(__file__).with_name("many-tabs.py")))
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.run_browser = harness["Run"](
            Namespace(out=directory.name, memory_saver="off", idle=10, settle=10)
        )
        self.run_browser.write_profile([harness["BROWSING"].as_uri()])
        self.run_browser.wait = Mock()

    def test_duplicate_identity_and_incomplete_scroll_time_out(self) -> None:
        run = self.run_browser
        path = run.out / "data/session.json"
        session = json.loads(path.read_text())
        session["windows"][0]["tabs"][0]["title"] = (
            '{"id":"old","viewport":[1000,600,1]}'
        )
        path.write_text(json.dumps(session))
        self.assertEqual(run.browsing_tabs([], loading=True)["id"], "old")
        with (
            patch("time.monotonic", side_effect=[0, 1, 60]),
            self.assertRaisesRegex(RuntimeError, "Timed out"),
        ):
            run.browsing_tabs(["old"], scrolled=True)
        window = session["windows"][0]
        window["tabs"].append(window["tabs"][0])
        window["active_tab"] = 1
        path.write_text(json.dumps(session))
        with (
            patch("time.monotonic", side_effect=[0, 1, 60]),
            self.assertRaisesRegex(RuntimeError, "Timed out"),
        ):
            run.browsing_tabs(["old"], loading=True)

    def test_tree_includes_children_and_rejects_pid_reuse_or_partial_pss(self) -> None:
        run = self.run_browser
        run.browsing_tabs = Mock()
        start = {(1, 10): 20, (2, 20): 50}
        end = {(1, 10): 25, (2, 20): 60}
        run.tree_ticks = Mock(side_effect=[start, end, end])
        with (
            patch("time.monotonic", side_effect=[0, 10]),
            patch("gpu_retention.memory_kib", side_effect=[{"Pss": 789}, {"Pss": 500}]),
            patch.dict(run.browsing_idle.__globals__, TICKS=100),
        ):
            row = run.browsing_idle(["id"], "open")
        self.assertEqual(
            row, {"open_cpu_pct": 1.5, "open_pss_kib": 1289, "open_processes": 2}
        )
        for final, memory in (({(1, 10): 25, (2, 21): 60}, {"Pss": 1}), (end, {})):
            run.tree_ticks = Mock(side_effect=[start, end, final])
            with (
                patch("gpu_retention.memory_kib", return_value=memory),
                self.assertRaises(RuntimeError),
            ):
                run.browsing_idle(["id"], "open")
