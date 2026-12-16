#!/usr/bin/env python3
"""Small developer command wrapper for Elaris and upstream Ladybird."""

import argparse
from pathlib import Path
import subprocess
import sys

from elaris_cli import adopt_rune, clean, cpp, desktop, doctor, engine, linux, macos_sign, patches, pin, project, shots, ui


if sys.version_info < (3, 9):
    raise SystemExit("elaris: Python 3.9 or newer is required")

EXAMPLES = """\
examples:
  ./elaris setup --dry-run     preview full setup without changing your system
  ./elaris doctor --ui         check interface prerequisites
  ./elaris setup --ui --run    set up and open the interface without Ladybird
  ./elaris setup --run         set up, build, and launch the full browser
  ./elaris run example.com     build if needed, then open a page
  ./elaris run --verbose       stream build and application logs
  ./elaris check               format, lint, and test
  ./elaris clean               remove build and target folders

Run './elaris <command> --help' for a command's options.
Global options go before the command, for example './elaris --verbose build'. The run command
also accepts --verbose after the command.
Set NO_COLOR=1 to turn off colour. Build logs are kept in build/logs/.
"""


def run_bench(args: argparse.Namespace) -> None:
    script = Path(__file__).resolve().parent.parent / "scripts/perf/native_bench.py"
    command = [sys.executable, str(script), *args.workloads, "--count", str(args.count),
               "--runs", str(args.runs), "--idle-seconds", str(args.idle_seconds),
               "--output", str(args.output)]
    if args.refresh_hz is not None:
        command.extend(["--refresh-hz", str(args.refresh_hz)])
    raise SystemExit(subprocess.run(command).returncode)


def parser() -> argparse.ArgumentParser:
    cli = argparse.ArgumentParser(
        prog="./elaris",
        description="Developer commands for Elaris",
        epilog=EXAMPLES,
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    cli.add_argument("--no-color", action="store_true", help="Print plain text without colour")
    cli.add_argument(
        "-v",
        "--verbose",
        action="store_true",
        help="Stream build output and, with run, application logs",
    )
    commands = cli.add_subparsers(dest="command", required=True)
    bench = commands.add_parser("bench", help="run native UI integration benchmarks")
    bench.add_argument("workloads", nargs="*")
    bench.add_argument("--count", type=int, default=10)
    bench.add_argument("--runs", type=int, default=3)
    bench.add_argument("--idle-seconds", type=float, default=60)
    bench.add_argument("--output", type=Path, default=Path("target/native-bench"))
    bench.add_argument("--refresh-hz", type=float, help="display refresh rate used for captures")
    bench.set_defaults(handler=run_bench)
    project.register_commands(commands)
    cpp.register_commands(commands)
    engine.register_commands(commands)
    patches.register_commands(commands)
    linux.register_commands(commands)
    macos_sign.register_commands(commands)
    desktop.register_commands(commands)
    pin.register_commands(commands)
    adopt_rune.register_commands(commands)
    clean.register_commands(commands)
    doctor.register_commands(commands)
    shots.register_commands(commands)
    return cli


def main() -> None:
    args = parser().parse_args()
    ui.configure(no_color=args.no_color, verbose=args.verbose)
    try:
        if args.command != "check" or not (args.list or args.only):
            clean.maybe_auto_clean(args.command)
        args.handler(args)
    except KeyboardInterrupt:
        ui.muted("Interrupted", stream=sys.stderr)
        raise SystemExit(130) from None
    except SystemExit as error:
        # Command failures pass a message; print it in the same style as every other error.
        if isinstance(error.code, str):
            ui.error(error.code.removeprefix("elaris: "))
            raise SystemExit(1) from None
        raise


if __name__ == "__main__":
    main()
