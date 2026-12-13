# SPDX-License-Identifier: GPL-3.0-only

"""Check the workspace's architectural boundaries (see "Boundaries" in docs/architecture.md).

Three rules, all driven by the tables below so a new crate only needs one line:

1. Domain crates (settings, session, commands, ...) never depend on Elaris UI or on a windowing or graphics crate.
2. Elaris UI crates never depend on a browser crate. The framework knows nothing about tabs or history.
3. Platform conditionals (`cfg(target_os)`) in shared code only shrink. `tools/architecture_baseline.json` holds the
   count per scope; move code under `src/platform/` rather than raising it. Lower it with `--update`.

Dependencies come from `cargo metadata --no-deps`, so this needs no network and runs in a second.
"""

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BASELINE = Path(__file__).resolve().parent / "architecture_baseline.json"

# Crates that hold browser behaviour without a UI. They build and test on any host.
DOMAIN_CRATES = (
    "elaris-core",
    "elaris-session",
    "elaris-commands",
    "elaris-bookmark-import",
    "elaris-memory-saver",
    "elaris-migrator",
    "elaris-updater",
)
FRAMEWORK_PREFIX = "elaris-ui"
# Browser crates the framework must not reach, including the application itself.
BROWSER_CRATES = (*DOMAIN_CRATES, "elaris")
# Third-party crates that mean "this crate draws or talks to a window".
PRESENTATION_EXTERNALS = re.compile(r"^(winit|wgpu(-.*)?|naga|accesskit(_.*)?|objc2(-.*)?|windows(-.*)?|raw-window-.*)$")
# Where platform conditionals are counted. `src/platform/` is where they belong, so it is not counted.
PLATFORM_CFG = re.compile(r"cfg!?\(.*target_os")
PLATFORM_SCOPES = {
    "src": ("src", ("src/platform",)),
    **{name: (f"crates/{name}/src", ()) for name in DOMAIN_CRATES},
}


def workspace_packages() -> dict:
    output = subprocess.run(
        ("cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"),
        cwd=ROOT, capture_output=True, text=True, check=True,
    ).stdout
    return {package["name"]: package for package in json.loads(output)["packages"]}


def workspace_closure(packages: dict, name: str) -> set:
    """Every workspace crate `name` depends on, directly or not, counting dev and build dependencies."""
    seen, pending = set(), [name]
    while pending:
        for dependency in packages[pending.pop()]["dependencies"]:
            if dependency["name"] in packages and dependency["name"] not in seen:
                seen.add(dependency["name"])
                pending.append(dependency["name"])
    return seen


def dependency_violations(packages: dict) -> list:
    problems = []
    for name in DOMAIN_CRATES:
        if name not in packages:
            problems.append(f"{name} is listed as a domain crate but is not in the workspace")
            continue
        reached = sorted(c for c in workspace_closure(packages, name) if c.startswith(FRAMEWORK_PREFIX))
        if reached:
            problems.append(f"{name} must not depend on the UI framework, but reaches {', '.join(reached)}")
        direct = sorted(d["name"] for d in packages[name]["dependencies"] if PRESENTATION_EXTERNALS.match(d["name"]))
        if direct:
            problems.append(f"{name} must not depend on windowing or graphics crates: {', '.join(direct)}")
    for name in sorted(n for n in packages if n.startswith(FRAMEWORK_PREFIX)):
        reached = sorted(set(workspace_closure(packages, name)) & set(BROWSER_CRATES))
        if reached:
            problems.append(f"{name} is framework code and must not depend on browser crates: {', '.join(reached)}")
    return problems


def platform_counts(root: Path = ROOT) -> dict:
    """Platform conditionals per scope, ignoring the directories a scope exempts."""
    counts = {}
    for scope, (directory, exempt) in PLATFORM_SCOPES.items():
        total = 0
        for path in sorted((root / directory).rglob("*.rs")):
            relative = path.relative_to(root).as_posix()
            if any(relative.startswith(prefix + "/") for prefix in exempt):
                continue
            total += sum(1 for line in path.read_text(encoding="utf-8", errors="replace").splitlines() if PLATFORM_CFG.search(line))
        counts[scope] = total
    return counts


def ratchet_violations(counts: dict, baseline: dict) -> list:
    return [
        f"{scope} has {count} platform conditionals, up from {baseline.get(scope, 0)}; "
        "put platform code under src/platform/ or raise the baseline on purpose with --update"
        for scope, count in counts.items()
        if count > baseline.get(scope, 0)
    ]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--update", action="store_true", help="write the current platform counts as the new baseline")
    args = parser.parse_args()
    counts = platform_counts()
    if args.update:
        BASELINE.write_text(json.dumps(counts, indent=2) + "\n")
        print(f"Wrote {BASELINE.name}")
        return 0
    try:
        baseline = json.loads(BASELINE.read_text())
        problems = dependency_violations(workspace_packages()) + ratchet_violations(counts, baseline)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        print(f"architecture check could not run: {error}", file=sys.stderr)
        return 1
    if problems:
        print("Architecture boundaries broken:", file=sys.stderr)
        print("\n".join(f"  {problem}" for problem in problems), file=sys.stderr)
        return 1
    lowered = [scope for scope, count in counts.items() if count < baseline.get(scope, 0)]
    if lowered:
        print(f"Platform conditionals dropped in {', '.join(lowered)}; run with --update to lock that in.")
    print("Architecture boundaries hold.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
