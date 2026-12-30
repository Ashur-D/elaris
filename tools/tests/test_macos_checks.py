"""Pull requests start no Mac job, and a release cannot sign without the checks they skip."""

import os
import re
import shutil
import subprocess
import textwrap
import unittest
from pathlib import Path

from ci import wait_for_checks as checks

WORKFLOWS = Path(__file__).resolve().parents[2] / ".github" / "workflows"
MAC_CHECKS = ("macos-check", "ladybird-bridge-macos", "swiftui-release-link")


def job(workflow, name):
    source = (WORKFLOWS / f"{workflow}.yml").read_text()
    return re.split(r"\n  (?=\S)", source.split(f"\n  {name}:\n", 1)[1], maxsplit=1)[0]


class MacCheckTests(unittest.TestCase):
    def test_pull_requests_start_no_mac_job(self):
        for path in WORKFLOWS.glob("*.yml"):
            source = path.read_text()
            if checks.parse_workflow(source).triggered_by_pull_request:
                self.assertNotRegex(source, r"(?m)^\s*(runs-on|os|runner):.*macos", path.name)
                for call in re.findall(r"uses: \./\.github/workflows/(\S+)\.yml", source):
                    self.assertEqual((path.name, call), ("ci.yml", "macos-check"))
        self.assertIn("if: github.event_name != 'pull_request' &&", job("ci", "check-macos"))

    def test_ui_uploads_only_for_linux_prs_and_direct_mac_dispatches(self):
        callers = [path.name for path in WORKFLOWS.glob("*.yml")
                   if checks.parse_workflow(path.read_text()).name.casefold() == "macos check"]
        self.assertEqual(callers, ["macos-check.yml"])
        for workflow, name in (("ci", "browser-tests"), ("macos-check", "check")):
            self.assertIn("uses: ./.github/actions/ui-package", job(workflow, name))
        action = (WORKFLOWS.parent / "actions/ui-package/action.yml").read_text()
        guard = action.split("uses: actions/upload-artifact@", 1)[0].rsplit("if: >-", 1)[-1]
        self.assertEqual(" ".join(guard.split()), (
            "(runner.os == 'Linux' && github.event_name == 'pull_request') || "
            "(github.workflow == 'macOS check' && github.event_name == 'workflow_dispatch')"
        ))

    def test_signing_needs_every_mac_check(self):
        needs = re.search(r"needs: \[(.*)\]", job("release", "macos-sign"))[1].split(", ")
        called = {re.search(r"workflows/(\S+)\.yml", job("release", name))[1]
                  for name in needs if "uses: ./.github/workflows/" in job("release", name)}
        self.assertEqual(called, set(MAC_CHECKS))
        for name in needs:
            self.assertNotIn("\n    continue-on-error:", job("release", name))
        for publish in ("publish", "publish-canary"):
            self.assertIn("macos-sign", re.search(r"needs: \[(.*)\]", job("release", publish))[1])
        for name in ("macos-sign", "publish", "publish-canary"):
            self.assertNotRegex(job("release", name), r"\n    if:.*(always|failure|cancelled)\(")
        for workflow in MAC_CHECKS:
            source = (WORKFLOWS / f"{workflow}.yml").read_text()
            self.assertIn("\n  workflow_dispatch:\n", source)
            self.assertIn("\n  workflow_call:\n", source)

    @unittest.skipUnless(shutil.which("bash"), "requires bash")
    def test_gate_allows_only_the_skips_it_expects(self):
        script = textwrap.dedent(job("ci", "gate").split("run: |\n", 1)[1])
        passing = dict(GITHUB_EVENT_NAME="pull_request", CHANGES="success", SOURCE="success", PLATFORMS="success",
                       MACOS="skipped", TESTS="success", UPDATER="success", SKIP_BROWSER="", SKIP_UPDATER="")

        def passes(**changed):
            env = {"PATH": os.environ["PATH"], **passing, **changed}
            return subprocess.run(["bash", "-e", "-c", script], env=env, capture_output=True).returncode == 0

        self.assertTrue(passes())
        self.assertTrue(passes(SKIP_BROWSER="true", PLATFORMS="skipped", TESTS="skipped"))
        self.assertTrue(passes(SKIP_UPDATER="true", UPDATER="skipped"))
        for name in ("CHANGES", "SOURCE", "PLATFORMS", "TESTS", "UPDATER"):
            for result in ("failure", "cancelled", "skipped"):
                self.assertFalse(passes(**{name: result}), (name, result))
        for event in ("pull_request", "push"):
            for result in ("failure", "cancelled"):
                self.assertFalse(passes(GITHUB_EVENT_NAME=event, MACOS=result), (event, result))
        self.assertTrue(passes(GITHUB_EVENT_NAME="push", MACOS="success"))
        self.assertFalse(passes(GITHUB_EVENT_NAME="push"))
        self.assertTrue(passes(GITHUB_EVENT_NAME="push", SKIP_BROWSER="true", PLATFORMS="skipped", TESTS="skipped"))


if __name__ == "__main__":
    unittest.main()
