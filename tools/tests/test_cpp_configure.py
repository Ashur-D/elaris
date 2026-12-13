# SPDX-License-Identifier: GPL-3.0-only

import tempfile
import unittest
from pathlib import Path
from unittest import mock

from elaris_cli import cpp


class ConfigureStampTests(unittest.TestCase):
    def setUp(self) -> None:
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.build = Path(directory.name)
        for patch in (
            mock.patch.object(cpp, "CPP_BUILD_DIR", self.build),
            mock.patch.object(cpp, "CONFIGURE_STAMP", self.build / "stamp"),
            mock.patch.object(cpp, "configure_fingerprint", side_effect=lambda command: "|".join(command)),
        ):
            patch.start()
            self.addCleanup(patch.stop)

    def test_matching_stamp_with_a_generated_build_is_current(self) -> None:
        (self.build / "build.ninja").write_text("")
        (self.build / "stamp").write_text("cmake|-DX=1")
        self.assertTrue(cpp.configure_is_current(["cmake", "-DX=1"]))

    def test_changed_arguments_reconfigure(self) -> None:
        (self.build / "build.ninja").write_text("")
        (self.build / "stamp").write_text("cmake|-DX=1")
        self.assertFalse(cpp.configure_is_current(["cmake", "-DX=2"]))

    def test_missing_build_files_reconfigure(self) -> None:
        (self.build / "stamp").write_text("cmake")
        self.assertFalse(cpp.configure_is_current(["cmake"]))


if __name__ == "__main__":
    unittest.main()
