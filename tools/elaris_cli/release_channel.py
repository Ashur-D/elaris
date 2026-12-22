# SPDX-License-Identifier: GPL-3.0-only
"""Classify the Elaris version used by packaging and publication."""

import argparse
import json
import re
import sys

_NUMBER = r"(0|[1-9][0-9]*)"
_VERSION = re.compile(rf"{_NUMBER}\.{_NUMBER}\.{_NUMBER}(?:-(alpha|beta)\.([1-9][0-9]*))?")


def release_channel(version: str) -> str:
    match = _VERSION.fullmatch(version)
    if not match:
        raise ValueError(f"Unsupported Elaris release version: {version}")
    major, _, _, prerelease, _ = match.groups()
    return prerelease or ("beta" if major == "0" else "stable")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("version", help="Release version without its leading v")
    parser.add_argument("--public", action="store_true", help="Reject private alpha versions")
    parser.add_argument("--verify-release", action="store_true", help="Validate GitHub release JSON from stdin")
    args = parser.parse_args()
    try:
        channel = release_channel(args.version)
    except ValueError as error:
        parser.error(str(error))
    if (args.public or args.verify_release) and channel == "alpha":
        parser.error("Alpha releases cannot use a public feed")
    if args.verify_release:
        release = json.load(sys.stdin)
        if (
            release.get("tag_name") != f"v{args.version}"
            or release.get("draft") is not False
            or not release.get("published_at")
            or release.get("immutable") is not True
        ):
            parser.error("Expected a published immutable release matching the tag")
        prerelease = release.get("prerelease")
        title = release.get("name") or ""
        first_line = (release.get("body") or "").partition("\n")[0]
        public_beta = (
            args.version.startswith("0.") and "-" not in args.version
            and prerelease is False and re.search(r"\bbeta\b", f"{title} {first_line}", re.I)
        )
        if prerelease is not (channel == "beta") and not public_beta:
            parser.error("GitHub prerelease status does not match the version")
    print(channel)


if __name__ == "__main__":
    main()
