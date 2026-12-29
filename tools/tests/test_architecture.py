# SPDX-License-Identifier: GPL-3.0-only

import tempfile
import unittest
from pathlib import Path

from check_architecture import (
    SCANNED_ROOTS,
    allowance_violations,
    dependency_violations,
    hidden_lints,
    lint_allowances,
    lowered_baseline,
    os_framework_users,
    os_framework_violations,
    workspace_closure,
)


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


class OsFrameworkTests(unittest.TestCase):
    def test_users_are_found_by_use_of_the_crates(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for directory in SCANNED_ROOTS:
                (root / directory).mkdir(parents=True, exist_ok=True)
            (root / "src" / "a.rs").write_text("fn f() { objc2_foundation_02::NSPoint::ZERO; }")
            (root / "src" / "b.rs").write_text("// objc2 is mentioned only in prose\nfn g() {}")
            (root / "src" / "c.rs").write_text("use wayland_client::Connection;")
            self.assertEqual(os_framework_users(root), ["src/a.rs", "src/c.rs"])

    def test_platform_layer_and_engine_graphics_may_use_them(self):
        users = ["src/platform/macos/menu.rs", "src/engine/gpu.rs", "src/engine/wayland/device.rs"]
        self.assertEqual(os_framework_violations(users), [])

    def test_a_new_user_elsewhere_fails_and_names_the_fix(self):
        problems = os_framework_violations(["src/app/tabs.rs"])
        self.assertEqual(len(problems), 1)
        self.assertIn("src/platform/", problems[0])

    def test_desktop_drag_and_detach_have_no_platform_exemptions(self):
        for user in ("src/app/detach.rs", "src/app/cross_window_drag.rs"):
            with self.subTest(user=user):
                self.assertEqual(len(os_framework_violations([user])), 1)


class LintAllowanceTests(unittest.TestCase):
    def test_every_way_to_hide_the_lints_is_counted(self):
        for source, lint in (
            ("#[allow(dead_code)]\nfn f() {}", "dead_code"),
            ("#![allow(dead_code)]", "dead_code"),
            ("struct Held(#[allow(dead_code)] Guard);", "dead_code"),
            ("#[allow(\n    unused_variables,\n    dead_code\n)]\nfn f() {}", "dead_code"),
            ('#[allow(dead_code, reason = "kept [for] (now)")]\nfn f() {}', "dead_code"),
            ("#[expect(deprecated)]\nfn f() {}", "deprecated"),
            ("#[cfg_attr(unix, allow(deprecated))]\nfn f() {}", "deprecated"),
            ("#[allow(unused)]\nfn f() {}", "unused"),
            ("#[cfg_attr(not(test), allow(dead_code))]\nfn f() {}", "dead_code"),
            ("#[cfg_attr(all(), allow(dead_code))]\nfn f() {}", "dead_code"),
            ('let s = cr#"a " b"#;\n#[allow(dead_code)]\nfn f() {}', "dead_code"),
        ):
            with self.subTest(source=source):
                self.assertEqual(hidden_lints(source), {lint: 1})

    def test_conditions_comments_and_strings_are_not_counted(self):
        for source in (
            '#[cfg_attr(not(target_os = "linux"), allow(dead_code))]\nfn f() {}',
            '#[cfg_attr(not(any(test, feature = "svg")), allow(dead_code))]\nfn f() {}',
            "// #[allow(dead_code)]\n/* #[allow(deprecated)] */",
            'let s = "#[allow(dead_code)]";',
            'let s = r#"say "hi" #[allow(dead_code)]"#;',
            "#[deny(dead_code)]\n#[allow(unused_variables, clippy::deprecated)]\nfn f() {}",
        ):
            with self.subTest(source=source):
                self.assertEqual(hidden_lints(source), {})

    def test_quotes_in_character_literals_do_not_hide_what_follows(self):
        source = "fn f<'a>(c: &'a char) { c == '\"' || c == '\\'' }\n#[allow(dead_code)]\nfn g() {}"
        self.assertEqual(hidden_lints(source), {"dead_code": 1})

    def test_files_are_scanned_without_build_output(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for name in ("src/a.rs", "tools/guard/target/b.rs", "vendor/c.rs"):
                (root / name).parent.mkdir(parents=True, exist_ok=True)
                (root / name).write_text("#[allow(dead_code)]\nfn f() {}")
            self.assertEqual(lint_allowances(root), {"src/a.rs": {"dead_code": 1}})

    def test_only_a_rise_fails(self):
        baseline = {"src/a.rs": {"dead_code": 2}}
        self.assertEqual(allowance_violations(baseline, {"src/a.rs": {"dead_code": 2}}), [])
        self.assertEqual(allowance_violations(baseline, {}), [])
        self.assertEqual(len(allowance_violations(baseline, {"src/a.rs": {"dead_code": 3}})), 1)
        self.assertEqual(len(allowance_violations(baseline, {"src/b.rs": {"deprecated": 1}})), 1)

    def test_updating_lowers_the_baseline_and_never_raises_it(self):
        baseline = {"src/a.rs": {"dead_code": 2}, "src/gone.rs": {"deprecated": 1}}
        current = {"src/a.rs": {"dead_code": 1, "deprecated": 1}, "src/new.rs": {"dead_code": 1}}
        self.assertEqual(lowered_baseline(baseline, current), {"src/a.rs": {"dead_code": 1}})


if __name__ == "__main__":
    unittest.main()
