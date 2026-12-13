# SPDX-License-Identifier: GPL-3.0-only

import os
import tempfile
import time
import unittest
from pathlib import Path

from elaris_cli import clean


class StaleCacheTests(unittest.TestCase):
    def test_only_caches_older_than_the_cutoff_are_reported(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            incremental = root / "target" / "debug" / "incremental"
            old, fresh = incremental / "elaris-old", incremental / "elaris-fresh"
            old.mkdir(parents=True)
            fresh.mkdir()
            (incremental / "stray-file").write_text("")
            ten_days_ago = time.time() - 10 * 86400
            os.utime(old, (ten_days_ago, ten_days_ago))
            self.assertEqual(clean.stale_incremental_caches(7, root=root), [old])
            self.assertEqual(clean.stale_incremental_caches(30, root=root), [])

    def test_no_target_folder_means_nothing_to_remove(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            self.assertEqual(clean.stale_incremental_caches(7, root=Path(tmp)), [])


if __name__ == "__main__":
    unittest.main()
