"""Read the application version from the workspace package metadata."""

from __future__ import annotations

import re
import subprocess
from pathlib import Path
from typing import Optional

from .common import ROOT


def application_version(manifest_path: Optional[Path] = None) -> str:
    """Return the version declared in `[workspace.package]`."""
    manifest = (manifest_path or ROOT / "Cargo.toml").read_text(encoding="utf-8")
    workspace = re.search(r"(?ms)^\[workspace\.package\]\s*$(.*?)(?=^\[|\Z)", manifest)
    if workspace is None:
        raise RuntimeError("Cargo.toml is missing [workspace.package]")
    version = re.search(r'^version\s*=\s*"([^\"]+)"\s*$', workspace.group(1), re.MULTILINE)
    if version is None:
        raise RuntimeError("[workspace.package] is missing version")
    return version.group(1)


def sync_workspace_lockfile() -> None:
    """Refresh Cargo's workspace package entries when the application version changes."""
    lockfile = (ROOT / "Cargo.lock").read_text(encoding="utf-8")
    package = re.search(
        r'(?ms)^\[\[package\]\]\s*name\s*=\s*"elaris"\s*version\s*=\s*"([^\"]+)"',
        lockfile,
    )
    if package is None:
        raise RuntimeError("Cargo.lock is missing the elaris package")
    if package.group(1) != application_version():
        subprocess.run(["cargo", "update", "--workspace"], cwd=ROOT, check=True)
