import os
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from tools.elaris_cli import cpp


class ReleaseOptimizationTests(unittest.TestCase):
    def test_release_flags_and_platform_linker(self):
        with tempfile.NamedTemporaryFile() as profile, patch.dict(
            os.environ, ELARIS_RELEASE_PGO_PROFILE=profile.name
        ):
            with self.assertRaises(SystemExit):
                cpp.optimization_flags()
            profile.write(b"profile")
            profile.flush()
            for system in ("Darwin", "Linux"):
                with self.subTest(system=system), patch.object(cpp.platform, "system", return_value=system):
                    flags = cpp.optimization_flags()
                    self.assertIn("-DCMAKE_BUILD_TYPE=Release", flags)
                    self.assertIn("-DLADYBIRD_ENABLE_LTO=ON", flags)
                    self.assertIn("-DLADYBIRD_GENERATE_SYMBOL_FILES=ON", flags)
                    self.assertIn(f"-DLADYBIRD_PGO_PROFILE={Path(profile.name).resolve()}", flags)
                    self.assertEqual("-DLAGOM_USE_LINKER=lld" in flags, system == "Linux")

    def test_development_reconfigure_clears_release_settings(self):
        with patch.dict(os.environ, clear=True):
            flags = cpp.optimization_flags()
            self.assertIn("-DCMAKE_BUILD_TYPE=RelWithDebInfo", flags)
            self.assertIn("-ULADYBIRD_PGO_PROFILE", flags)
            self.assertIn("-ULADYBIRD_ENABLE_LTO", flags)
