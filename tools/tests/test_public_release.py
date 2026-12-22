import json
from pathlib import Path
import subprocess
import sys
import unittest


class PublicReleaseTests(unittest.TestCase):
    def verify(self, version, **changes):
        release = {
            "tag_name": f"v{version}",
            "draft": False,
            "published_at": "2026-12-22T13:19:42Z",
            "immutable": True,
            "prerelease": False,
            "body": "Elaris v0.1.0 Beta is here!\r\n",
            **changes,
        }
        script = Path(__file__).parents[1] / "elaris_cli" / "release_channel.py"
        return subprocess.run(
            [sys.executable, script, "--verify-release", version],
            input=json.dumps(release), capture_output=True, text=True,
        )

    def test_latest_can_publish_to_beta_only(self):
        self.assertEqual(self.verify("0.1.0").stdout.strip(), "beta")
        self.assertEqual(self.verify("0.1.0", body="", name="Public Beta").stdout.strip(), "beta")
        self.assertEqual(self.verify("0.1.0", body="", prerelease=True).stdout.strip(), "beta")
        self.assertEqual(self.verify("1.0.0", body="").stdout.strip(), "stable")

    def test_reject_ineligible_publications(self):
        for version, changes in [
            ("0.1.0", {"body": "Notes\nBeta"}),
            ("0.1.0", {"draft": True}),
            ("0.1.0", {"immutable": False}),
            ("0.1.0", {"published_at": None}),
            ("0.1.0", {"tag_name": "v0.2.0"}),
            ("0.1.0-alpha.1", {"prerelease": True}),
            ("0.1.0-beta.1", {}),
            ("1.0.0", {"prerelease": True}),
        ]:
            with self.subTest(version=version, changes=changes):
                self.assertNotEqual(self.verify(version, **changes).returncode, 0)
