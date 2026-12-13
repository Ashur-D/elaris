# SPDX-License-Identifier: GPL-3.0-only

import tempfile
import unittest
from pathlib import Path

from check_architecture import PLATFORM_SCOPES, dependency_violations, platform_counts, ratchet_violations, workspace_closure


def package(*dependencies):
    return {"dependencies": [{"name": name} for name in dependencies]}


class DependencyTests(unittest.TestCase):
    def test_closure_follows_indirect_dependencies(self):
        packages = {"a": package("b", "serde"), "b": package("c"), "c": package()}
        self.assertEqual(workspace_closure(packages, "a"), {"b", "c"})

    def test_clean_graph_passes(self):
        packages = {
            "elaris-core": package("serde"),
            "elaris-session": package(),
            "elaris-ui": package("elaris-ui-core"),
            "elaris-ui-core": package(),
            "elaris": package("elaris-core", "elaris-ui"),
        }
        self.assertEqual([p for p in dependency_violations(packages) if "not in the workspace" not in p], [])

    def test_domain_crate_reaching_the_framework_is_reported(self):
        packages = {"elaris-core": package("helper"), "helper": package("elaris-ui"), "elaris-ui": package()}
        problems = dependency_violations(packages)
        self.assertTrue(any("elaris-core must not depend on the UI framework" in p for p in problems))

    def test_domain_crate_using_a_window_crate_is_reported(self):
        packages = {"elaris-session": package("winit")}
        self.assertTrue(any("windowing or graphics" in p for p in dependency_violations(packages)))

    def test_framework_reaching_a_browser_crate_is_reported(self):
        packages = {"elaris-ui-kit": package("elaris-core"), "elaris-core": package()}
        self.assertTrue(any("elaris-ui-kit is framework code" in p for p in dependency_violations(packages)))


class RatchetTests(unittest.TestCase):
    def test_counts_skip_the_platform_directory(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "src" / "platform").mkdir(parents=True)
            (root / "src" / "platform" / "mac.rs").write_text('#[cfg(target_os = "macos")]\n')
            (root / "src" / "tab.rs").write_text('#[cfg(target_os = "linux")]\nfn a() { if cfg!(target_os = "macos") {} }\n')
            for directory, _ in PLATFORM_SCOPES.values():
                (root / directory).mkdir(parents=True, exist_ok=True)
            self.assertEqual(platform_counts(root)["src"], 2)

    def test_growth_is_reported_and_shrinking_is_not(self):
        self.assertEqual(ratchet_violations({"src": 3}, {"src": 3}), [])
        self.assertEqual(ratchet_violations({"src": 2}, {"src": 3}), [])
        self.assertEqual(len(ratchet_violations({"src": 4}, {"src": 3})), 1)


if __name__ == "__main__":
    unittest.main()
