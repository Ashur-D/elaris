"""Check live sandbox indicators for the helpers of an installed Elaris process."""

from __future__ import annotations

import argparse
import ctypes
import json
import os
import platform
import plistlib
import re
import stat
import subprocess
import sys
import tarfile
import zlib
from dataclasses import asdict, dataclass, field
from datetime import datetime, timezone
from pathlib import Path

from tools.elaris_cli.common import ROOT
from tools.elaris_cli.release_engine import HELPERS, SERVICE_BY_HELPER, _hash
from tools.elaris_cli.version import application_version
from tools.release_assets import LINUX_ARCHES

REQUIRED = {"WebContent", "RequestServer", "Compositor", "ImageDecoder"}


def children(pid: int) -> set[int]:
    # Elaris embeds Hub. It launches the helpers directly; their Linux file
    # brokers can have the same executable as the helper that forked them.
    rows = subprocess.check_output(["/bin/ps", "-ax", "-o", "pid=,ppid="], stderr=subprocess.DEVNULL)
    return {int(child) for child, parent in map(bytes.split, rows.splitlines()) if int(parent) == pid}


def executable(pid: int) -> Path:
    if sys.platform == "linux":
        return Path(os.readlink(f"/proc/{pid}/exe"))
    path = ctypes.create_string_buffer(4096)  # PROC_PIDPATHINFO_MAXSIZE
    pidpath = ctypes.CDLL("/usr/lib/libproc.dylib").proc_pidpath
    pidpath.argtypes = [ctypes.c_int, ctypes.c_void_p, ctypes.c_uint32]
    if pidpath(pid, path, len(path)) <= 0:
        raise OSError
    return Path(os.fsdecode(path.value))


def socket_inodes(pid: int) -> set[bytes]:
    sockets = set()
    with os.scandir(f"/proc/{pid}/fd") as descriptors:
        for fd in descriptors:
            if int(fd.name) <= 2:
                continue
            try:
                info = fd.stat()
            except FileNotFoundError:
                continue  # Hub may close unrelated descriptors during the scan.
            if stat.S_ISSOCK(info.st_mode):
                sockets.add(str(info.st_ino).encode())
    return sockets


def is_zygote(pid: int, parent: int) -> bool:
    # LibCore/Zygote.cpp: the launcher retains one SOCK_SEQPACKET control
    # socket. Each renderer closes it and gets SOCK_STREAM IPC instead.
    sockets = socket_inodes(pid)
    if len(sockets) != 1:
        return False
    inode = sockets.pop()
    # Query all Unix socket types so a stream is distinguishable from missing
    # diagnostics. ss can exit successfully without reporting a peer inode.
    pair = subprocess.check_output(
        ["ss", "-HnQ", "-A", "unix", "state", "established", "sport", "=", inode.decode()],
        stderr=subprocess.DEVNULL,
    ).split()
    if len(pair) != 5 or pair[2] != inode:
        raise OSError
    kind, local, _, remote, peer = pair
    if kind in (b"u_str", b"u_dgr"):
        return False
    if kind != b"u_seq" or not peer.isdigit() or peer == b"0":
        raise OSError
    return local == remote == b"*" and peer in socket_inodes(parent)


def indicators(pid: int) -> dict[str, int]:
    try:
        if sys.platform == "darwin":
            # A null operation asks only whether the process is sandboxed.
            check = ctypes.CDLL("/usr/lib/system/libsystem_sandbox.dylib").sandbox_check
            check.argtypes = [ctypes.c_int, ctypes.c_char_p, ctypes.c_int]
            result = check(pid, None, 0)
            return {"Seatbelt": result} if result in (0, 1) else {}

        status = Path(f"/proc/{pid}/status").read_bytes()
        fields = {}
        for line in status.splitlines():
            key, _, value = line.partition(b":")
            if key in (b"Threads", b"NoNewPrivs", b"Seccomp", b"Seccomp_filters") and value.strip().isdigit():
                fields[key.decode()] = int(value)
        return fields
    except (OSError, AttributeError):
        return {}


def assess(fields: dict[str, int], parent: dict[str, int]) -> str:
    if sys.platform == "darwin":
        if fields.get("Seatbelt") == 0:
            return "FAIL"
        if fields.get("Seatbelt") == 1 and parent.get("Seatbelt") == 0:
            return "OBSERVED"
    else:
        if fields.get("NoNewPrivs") == 0 or fields.get("Seccomp") in (0, 1):
            return "FAIL"
        # A container or service manager may already have filtered Elaris.
        baseline = parent.get("Seccomp_filters")
        if (
            fields.get("NoNewPrivs") == 1
            and fields.get("Seccomp") == 2
            and baseline is not None
            and fields.get("Seccomp_filters", 0) > baseline
        ):
            return "OBSERVED"
    return "UNKNOWN"


@dataclass
class Observation:
    status: str
    role: str
    indicators: dict[str, int] = field(default_factory=dict)
    reason: str = ""

    def __str__(self) -> str:
        if self.status == "NOT SEEN":
            return f"{self.status} {self.role} ({self.reason})"
        if self.reason and self.role in ("Elaris", "Zygote"):
            return f"{self.status}: {self.reason}"
        values = " ".join(f"{key}={value}" for key, value in self.indicators.items())
        return f"{self.status} {self.role}: {self.reason or values or 'unavailable'}"


def sample(pid: int) -> tuple[Path | None, list[Observation]]:
    if sys.platform not in ("linux", "darwin") or not 0 < pid < 2**31:
        return None, [Observation("UNKNOWN", "Elaris", reason="expected a running Elaris PID on Linux or macOS")]
    try:
        app = executable(pid)
        mac = sys.platform == "darwin"
        if not app.match("Contents/MacOS/elaris" if mac else "bin/elaris"):
            return None, [Observation("UNKNOWN", "Elaris", reason="PID does not match the packaged Elaris layout")]
        directory = app.parent if mac else app.parent.parent / "libexec"
        helpers = children(pid)
    except (OSError, AttributeError, subprocess.CalledProcessError, ValueError):
        return None, [Observation("UNKNOWN", "Elaris", reason="cannot identify Elaris and its children")]

    packaged = SERVICE_BY_HELPER.keys() if mac else HELPERS
    exceptions = {"Hub", "SystemProbe"}
    if mac:
        # The pinned CameraServer/SandboxMacOS.cpp has no policy for that backend.
        exceptions.update({"CameraServer", "ProcessReaper"})
    parent = indicators(pid)
    observations = [Observation("EXCEPTION", "Elaris (UI/Hub) baseline", parent)]
    seen = set()
    for child in sorted(helpers):
        role = None
        try:
            path = executable(child)
            role = SERVICE_BY_HELPER.get(path.name)
            if path.parent != directory or role is None or path.name not in packaged:
                observations.append(Observation("UNKNOWN", role or "child", reason="unexpected package executable"))
                continue
            if role in exceptions:
                observations.append(Observation("EXCEPTION", role, indicators(child)))
                continue
            fields = indicators(child)
            launcher = role == "WebContent" and fields.get("Threads") == 1 and is_zygote(child, pid)
            if executable(child) != path:
                raise OSError
            if launcher:
                if "Zygote" in seen:
                    observations.append(Observation("UNKNOWN", "Zygote", reason="multiple renderer launchers"))
                else:
                    observations.append(Observation("EXCEPTION", "Zygote", fields))
                    seen.add("Zygote")
                continue
            seen.add(role)
            observations.append(Observation(assess(fields, parent), role, fields))
        except (OSError, AttributeError, subprocess.CalledProcessError):
            observations.append(Observation("UNKNOWN", role or "child", reason="exited or identity unavailable"))

    for role in sorted({SERVICE_BY_HELPER[name] for name in packaged} - exceptions - seen):
        observations.append(Observation("NOT SEEN", role, reason="required" if role in REQUIRED else "on demand"))
    return app, observations


def matches_installation(candidate: Path, app: Path) -> bool:
    if sys.platform == "darwin":
        # Use the operator's mounted DMG. Never print the disk inventory or mount paths.
        info = subprocess.check_output(["/usr/bin/hdiutil", "info", "-plist"], stderr=subprocess.DEVNULL)
        image_path = str(candidate.resolve())
        mounts = [
            Path(entity["mount-point"]) / "Elaris.app/Contents/MacOS"
            for image in plistlib.loads(info)["images"]
            if image.get("image-path") == image_path
            for entity in image["system-entities"] if "mount-point" in entity
        ]
        if len(mounts) != 1 or app.parent.samefile(mounts[0]):
            return False
        return all(
            _hash(app.parent / name) == _hash(mounts[0] / name) for name in ("elaris", *SERVICE_BY_HELPER)
        )

    # Read only regular members; never extract archive paths to disk.
    paths = {"Elaris/bin/elaris": app}
    paths.update({f"Elaris/libexec/{name}": app.parent.parent / "libexec" / name for name in HELPERS})
    checked = set()
    with tarfile.open(candidate, "r|gz") as archive:
        for member in archive:
            if member.name not in paths:
                continue
            if member.name in checked or not member.isfile():
                return False
            packaged = archive.extractfile(member)
            if packaged is None:
                return False
            with paths[member.name].open("rb") as installed, packaged:
                for block in iter(lambda: packaged.read(1024 * 1024), b""):
                    if installed.read(len(block)) != block:
                        return False
                if installed.read(1):
                    return False
            checked.add(member.name)
    return checked == paths.keys()


def verify_candidate(candidate: Path, app: Path | None, record: dict[str, object]) -> str | None:
    mac = sys.platform == "darwin"
    arch = platform.machine()
    if not ((mac and arch == "arm64") or (sys.platform == "linux" and arch in LINUX_ARCHES)):
        return "unsupported native target"
    target = f"macos-{arch}" if mac else f"linux-{arch}"
    record["target"] = target
    # A local kernel suffix can contain identifying data.
    os_version = re.match(r"[0-9]+(?:\.[0-9]+)*", platform.mac_ver()[0] if mac else platform.release())
    if not os_version:
        return "OS version unavailable"
    record["os_version"] = os_version.group()
    release = application_version()
    stem = f"Elaris-{release}-{target}"
    if candidate.name != stem + (".dmg" if mac else ".tar.gz"):
        return "expected the release artifact for this checkout and native target"
    digest = _hash(candidate)
    record["sha256"] = digest
    if candidate.with_name(candidate.name + ".sha256").read_bytes() != f"{digest}  {candidate.name}\n".encode():
        return "candidate checksum mismatch"
    commit, pin = subprocess.check_output(
        ["git", "rev-parse", "HEAD", "HEAD:vendor/ladybird"], cwd=ROOT, text=True, stderr=subprocess.DEVNULL,
    ).splitlines()
    build = candidate.with_name(stem + ".BUILD-INFO.txt").read_text(encoding="utf-8").splitlines()
    system = "macOS" if mac else "Linux"
    if build[:3] != [f"Elaris {release} ({system} {arch})", f"Elaris commit: {commit}", f"Ladybird commit: {pin}"]:
        return "build information does not match this checkout and target"
    record.update(version=release, elaris_commit=commit, ladybird_commit=pin)
    if app is None or not matches_installation(candidate, app):
        return "cannot match installed executables to the candidate"
    return None


def report(pid: int, candidate: Path | None = None, scenario: str = "image") -> int:
    # Sample first: the idle image decoder can exit while the archive is being checked.
    app, observations = sample(pid)
    results = {item.status for item in observations}
    observed = {item.role for item in observations if item.status == "OBSERVED"}
    if "FAIL" in results:
        status, code = "FAIL", 1
    elif "UNKNOWN" in results or REQUIRED - observed:
        status, code = "PARTIAL" if observed else "UNKNOWN", 2
    else:
        status, code = "OBSERVED", 0
    unverified = "Seatbelt profile rules" if sys.platform == "darwin" else "seccomp rules and Landlock/file broker"
    if candidate is None:
        for item in observations:
            print(item)
        if app is not None:
            print("Unverified:", unverified)
            print({
                "OBSERVED": "OBSERVED: required sandbox indicators present",
                "FAIL": "FAIL: expected sandbox indicator absent",
            }.get(status, status))
        return code

    record: dict[str, object] = {
        "sampled_at": datetime.now(timezone.utc).isoformat(),
        "scenario": scenario, "status": status, "unverified": unverified,
        "observations": [asdict(item) for item in observations],
    }
    try:
        error = verify_candidate(candidate, app, record)
    except (
        OSError, ValueError, RuntimeError, KeyError, subprocess.CalledProcessError,
        tarfile.TarError, EOFError, zlib.error,
    ):
        error = "cannot verify artifact, sidecars, checkout or installed executables"
    if error:
        record["error"] = error
        code = code or 2
    record["gate"] = "PASS" if code == 0 else "BLOCK"
    print(json.dumps(record, sort_keys=True))
    return code


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pid", help="installed Elaris UI process ID")
    parser.add_argument("--candidate", type=Path, help="verify the release DMG or tar.gz and emit JSON")
    parser.add_argument("--scenario", choices=("image", "image-media"), default="image")
    args = parser.parse_args()
    # An empty or ambiguous pgrep result must not echo a process list in an argparse error.
    pid = int(args.pid) if re.fullmatch(r"[0-9]{1,10}", args.pid) else 0
    return report(pid, args.candidate, args.scenario)


if __name__ == "__main__":
    sys.exit(main())
