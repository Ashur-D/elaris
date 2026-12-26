from __future__ import annotations

import hashlib
import io
import json
import plistlib
import shutil
import tarfile
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest.mock import patch

from tools import check_sandbox as sandbox

HELPERS = {2: "ladybird-render", 3: "ladybird-net", 4: "ladybird-gpu", 5: "ladybird-image"}
BASELINE = b"NoNewPrivs:\t1\nSeccomp:\t2\nSeccomp_filters:\t1\n"
FILTERED = b"Name:\tprivate page\nNoNewPrivs:\t1\nSeccomp:\t2\nSeccomp_filters:\t2\n"
UNFILTERED = b"Threads:\t1\nNoNewPrivs:\t0\nSeccomp:\t0\nSeccomp_filters:\t0\n"


class SandboxReport(unittest.TestCase):
    def snapshot(self, platform: str, paths: dict[int, Path], expected: int, ss: bytes = b"") -> str:
        # Another browser, its helper and a forked broker must not be sampled.
        rows = b"1 0\n90 0\n91 90\n92 2\n" + b"".join(f"{pid} 1\n".encode() for pid in paths if pid != 1)
        output = io.StringIO()
        with (
            patch.object(sandbox.sys, "platform", platform),
            patch.object(sandbox.subprocess, "check_output", side_effect=[rows, ss]),
            patch.object(sandbox, "executable", side_effect=paths.__getitem__),
            redirect_stdout(output),
        ):
            result = sandbox.report(1)
        text = output.getvalue()
        self.assertEqual(result, expected, text)
        self.assertNotIn("private", text)
        return text

    def linux(self, statuses: dict[int, bytes], expected: int, extra: str | None = None, *, ss: bytes = b"") -> str:
        directory = Path("/private/libexec")
        paths = {pid: directory / name for pid, name in HELPERS.items()}
        paths[1] = Path("/private/bin/elaris")
        if extra:
            paths[6] = directory / extra

        def read(path: Path) -> bytes:
            pid = int(path.parent.name)
            return statuses.get(pid, BASELINE if pid == 1 else FILTERED)

        with patch.object(Path, "read_bytes", read):
            return self.snapshot("linux", paths, expected, ss)

    def test_linux_requires_additional_filter(self) -> None:
        text = self.linux({}, 0)
        self.assertIn("OBSERVED WebContent: NoNewPrivs=1 Seccomp=2 Seccomp_filters=2", text)
        self.assertIn("NOT SEEN AudioServer", text)
        for status in (BASELINE, b"NoNewPrivs: 1\nSeccomp: 2\n", b"Seccomp: private\n"):
            self.assertIn("UNKNOWN WebContent", self.linux({2: status}, 2))

    def test_one_failed_instance_overrides_observed_and_unknown(self) -> None:
        for status in (b"NoNewPrivs: 0\n", b"Seccomp: 0\n"):
            text = self.linux({3: b"", 6: status}, 1, "ladybird-render")
            self.assertIn("OBSERVED WebContent", text)
            self.assertIn("FAIL WebContent", text)

    def test_zygote_requires_a_dedicated_seqpacket_pair_with_hub(self) -> None:
        with (
            patch.object(sandbox, "socket_inodes", side_effect=[{b"21"}, {b"22"}]),
            patch.object(sandbox.subprocess, "check_output", return_value=b"u_seq * 21 * 22\n") as ss,
        ):
            self.assertTrue(sandbox.is_zygote(2, 1))
            self.assertIn("unix", ss.call_args.args[0])
        with (
            patch.object(sandbox, "socket_inodes", side_effect=[{b"21"}, {b"23"}]),
            patch.object(sandbox.subprocess, "check_output", return_value=b"u_seq * 21 * 22\n"),
        ):
            self.assertFalse(sandbox.is_zygote(2, 1))
        with patch.object(sandbox, "socket_inodes", return_value={b"21", b"22"}):
            self.assertFalse(sandbox.is_zygote(2, 1))

    def test_missing_launcher_peer_is_inconclusive_but_stream_renderer_fails(self) -> None:
        with patch.object(sandbox, "socket_inodes", side_effect=lambda pid: {b"21"} if pid == 2 else {b"22"}):
            for row in (b"", b"u_seq * 21 * 0", b"u_seq * 21 *", b"u_seq * 21 * private"):
                with self.subTest(row=row):
                    text = self.linux({2: UNFILTERED}, 2, ss=row)
                    self.assertIn("UNKNOWN WebContent", text)
                    self.assertIn("NOT SEEN WebContent (required)", text)
            for row in (b"u_str * 21 * 22", b"u_seq * 21 * 23"):
                self.assertIn("FAIL WebContent", self.linux({2: UNFILTERED}, 1, ss=row))

    def test_launcher_never_counts_as_a_renderer_or_excuses_another_process(self) -> None:
        with patch.object(sandbox, "is_zygote", side_effect=lambda pid, parent: pid == 2):
            text = self.linux({2: UNFILTERED}, 0, "ladybird-render")
            self.assertIn("EXCEPTION Zygote", text)
            self.assertIn("OBSERVED WebContent", text)
            self.assertIn("NOT SEEN WebContent (required)", self.linux({2: UNFILTERED}, 2))
            text = self.linux({2: UNFILTERED, 6: UNFILTERED}, 1, "ladybird-render")
            self.assertIn("FAIL WebContent", text)
        with patch.object(sandbox, "is_zygote", side_effect=PermissionError("private path")):
            self.assertIn("PARTIAL", self.linux({2: UNFILTERED}, 2, "ladybird-render"))
        with patch.object(sandbox, "is_zygote", return_value=True):
            text = self.linux({2: UNFILTERED, 6: UNFILTERED}, 2, "ladybird-render")
            self.assertIn("UNKNOWN: multiple renderer launchers", text)

    def test_exceptions_are_platform_specific(self) -> None:
        self.assertIn("FAIL CameraServer", self.linux({6: b"Seccomp: 0"}, 1, "ladybird-camera"))
        self.assertNotIn("ProcessReaper", self.linux({}, 0))
        text = self.linux({6: UNFILTERED}, 2, "ladybird-reaper")
        self.assertIn("UNKNOWN ProcessReaper", text)
        self.assertNotIn("EXCEPTION ProcessReaper", text)
        directory = Path("/private/Elaris.app/Contents/MacOS")
        paths = {1: directory / "elaris", **{pid: directory / name for pid, name in HELPERS.items()}}
        paths.update({6: directory / "ladybird-camera", 7: directory / "ladybird-reaper"})
        with patch.object(sandbox.ctypes, "CDLL") as lib:
            check = lib.return_value.sandbox_check
            for parent, result, code in ((0, 1, 0), (0, 0, 1), (0, -1, 2), (1, 1, 2)):
                check.side_effect = [parent, result, 1, 1, 1, 0, 0]
                text = self.snapshot("darwin", paths, code)
                self.assertIn("EXCEPTION CameraServer: Seatbelt=0", text)
                self.assertIn("EXCEPTION ProcessReaper: Seatbelt=0", text)
                check.assert_any_call(2, None, 0)
            check.side_effect = OSError("private path")
            self.assertIn("UNKNOWN WebContent: unavailable", self.snapshot("darwin", paths, 2))

    def test_incomplete_and_mismatched_installations(self) -> None:
        app = Path("/private/bin/elaris")
        paths = {1: app, 2: Path("/private/libexec/ladybird-render"), 3: Path("/other/libexec/ladybird-net")}
        with patch.object(Path, "read_bytes", side_effect=[BASELINE, FILTERED]):
            text = self.snapshot("linux", paths, 2)
            self.assertIn("PARTIAL", text)
            self.assertIn("NOT SEEN RequestServer (required)", text)
        with patch.object(Path, "read_bytes", side_effect=PermissionError("private path")):
            self.assertIn("UNKNOWN WebContent: unavailable", self.snapshot("linux", paths, 2))
        self.assertIn("UNKNOWN", self.snapshot("linux", {1: Path("/private/another-app")}, 2))


class CandidateGate(unittest.TestCase):
    def setUp(self) -> None:
        temp = tempfile.TemporaryDirectory(prefix="private-")
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.version = sandbox.application_version()
        self.commit, self.pin = "1" * 40, "2" * 40

    def package(self, mac: bool = False) -> None:
        self.platform = "darwin" if mac else "linux"
        self.arch = "arm64" if mac else "x86_64"
        target = "macos-arm64" if mac else "linux-x86_64"
        stem = f"Elaris-{self.version}-{target}"
        self.candidate = self.root / (stem + (".dmg" if mac else ".tar.gz"))
        self.build = self.root / (stem + ".BUILD-INFO.txt")
        self.build.write_text(
            f"Elaris {self.version} ({'macOS' if mac else 'Linux'} {self.arch})\n"
            f"Elaris commit: {self.commit}\nLadybird commit: {self.pin}\nBuild host: private\n"
        )
        prefix = self.root / ("Applications/Elaris.app" if mac else "Elaris")
        self.app = prefix / ("Contents/MacOS/elaris" if mac else "bin/elaris")
        self.helpers = self.app.parent if mac else prefix / "libexec"
        self.app.parent.mkdir(parents=True)
        self.helpers.mkdir(exist_ok=True)
        self.app.write_bytes(b"private app")
        for name in sandbox.SERVICE_BY_HELPER if mac else sandbox.HELPERS:
            (self.helpers / name).write_bytes(name.encode())
        self.commands: list[str | bytes] = [f"{self.commit}\n{self.pin}\n"]
        if mac:
            self.candidate.write_bytes(b"test dmg")
            mount = self.root / "mounted"
            shutil.copytree(prefix, mount / "Elaris.app")
            self.commands.append(plistlib.dumps({"images": [{
                "image-path": str(self.candidate.resolve()), "system-entities": [{"mount-point": str(mount)}],
            }]}))
        else:
            with tarfile.open(self.candidate, "w:gz") as archive:
                archive.add(prefix, "Elaris")
        self.digest = hashlib.sha256(self.candidate.read_bytes()).hexdigest()
        self.checksum = self.root / (self.candidate.name + ".sha256")
        self.checksum.write_text(f"{self.digest}  {self.candidate.name}\n")

    def check(self, code: int, *, missing: bool = False, failed: bool = False) -> dict:
        paths = {1: self.app, **{pid: self.helpers / name for pid, name in HELPERS.items()}}
        if missing:
            del paths[5]

        def fields(pid: int) -> dict[str, int]:
            if self.platform == "darwin":
                return {"Seatbelt": int(pid != 1)}
            return {"NoNewPrivs": int(not failed or pid != 2), "Seccomp": 2, "Seccomp_filters": 1 if pid == 1 else 2}

        output = io.StringIO()
        with (
            patch.object(sandbox.sys, "platform", self.platform),
            patch.object(sandbox.platform, "machine", return_value=self.arch),
            patch.object(sandbox.platform, "release", return_value="6.8.0-private"),
            patch.object(sandbox.platform, "mac_ver", return_value=("15.2", (), "")),
            patch.object(sandbox, "children", return_value=paths.keys() - {1}),
            patch.object(sandbox, "executable", side_effect=paths.__getitem__),
            patch.object(sandbox, "indicators", side_effect=fields),
            patch.object(sandbox.subprocess, "check_output", side_effect=self.commands),
            redirect_stdout(output),
        ):
            result = sandbox.report(1, self.candidate, "image-media")
        text = output.getvalue()
        self.assertEqual(result, code, text)
        self.assertNotIn("private", text)
        record = json.loads(text)
        self.assertEqual(record["gate"], "BLOCK" if code else "PASS")
        return record

    def test_ambiguous_pid_returns_json_without_the_process_list(self) -> None:
        output = io.StringIO()
        argv = ["check", "1234567890\n1234567891", "--candidate", "private"]
        with patch.object(sandbox.sys, "argv", argv), redirect_stdout(output):
            self.assertEqual(sandbox.main(), 2)
        record = json.loads(output.getvalue())
        self.assertEqual((record["gate"], record["status"]), ("BLOCK", "UNKNOWN"))
        self.assertNotIn("1234567890", output.getvalue())
        self.assertNotIn("private", output.getvalue())

    def test_records_candidate_and_blocks_partial_or_failed_samples(self) -> None:
        self.package()
        record = self.check(0)
        self.assertEqual(record["status"], "OBSERVED")
        self.assertEqual(record["scenario"], "image-media")
        self.assertEqual(record["target"], "linux-x86_64")
        self.assertEqual(record["os_version"], "6.8.0")
        self.assertEqual(record["sha256"], self.digest)
        self.assertEqual(record["elaris_commit"], self.commit)
        self.assertEqual(record["ladybird_commit"], self.pin)
        self.assertEqual(record["observations"][1]["indicators"]["Seccomp_filters"], 2)
        self.assertEqual(self.check(2, missing=True)["status"], "PARTIAL")
        self.assertEqual(self.check(1, missing=True, failed=True)["status"], "FAIL")

    def test_observed_indicators_cannot_pass_for_a_different_candidate(self) -> None:
        self.package()
        (self.helpers / "ladybird-net").write_bytes(b"another build")
        self.assertIn("installed executables", self.check(2)["error"])
        self.build.write_text(self.build.read_text().replace(self.pin, "3" * 40))
        self.assertIn("build information", self.check(2)["error"])
        self.checksum.write_text(f"{self.digest}  private.tar.gz\n")
        self.assertIn("checksum", self.check(2)["error"])
        self.checksum.unlink()
        self.assertIn("error", self.check(2))
        self.assertEqual(self.check(1, failed=True)["status"], "FAIL")
        self.arch = "aarch64"
        self.assertIn("native target", self.check(2)["error"])

    def test_macos_compares_the_installed_app_with_the_mounted_candidate(self) -> None:
        self.package(mac=True)
        self.assertEqual(self.check(0)["target"], "macos-arm64")
        self.app.write_bytes(b"another build")
        self.assertIn("installed executables", self.check(2)["error"])
        self.commands[-1] = plistlib.dumps({"images": []})
        self.assertIn("installed executables", self.check(2)["error"])

    def test_macos_rejects_running_the_mounted_candidate_directly_or_by_alias(self) -> None:
        self.package(mac=True)
        mounted = self.root / "mounted/Elaris.app"
        alias = self.root / "Applications/Shortcut.app"
        alias.symlink_to(mounted, target_is_directory=True)
        for bundle in (mounted, alias):
            with self.subTest(bundle=bundle.name):
                self.helpers = bundle / "Contents/MacOS"
                self.app = self.helpers / "elaris"
                record = self.check(2)
                self.assertEqual(record["status"], "OBSERVED")
                self.assertIn("installed executables", record["error"])
