#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Compare two builds of the frame_matrix example.

    python3 tools/benchmarks/compare_matrix.py BEFORE AFTER [--rounds 6] [--frames 120] [--only NAME]

Each round runs both binaries, and the next one runs them the other way round, so drift in the
machine falls on both. A change is the median of what each round found, and it is marked `*` when
every round agrees on its direction. Instructions and milliseconds also need six rounds (five or
fewer agree by chance once in sixteen or oftener) and a change of more than 1%. Pass the same binary
twice first: what is marked then is this machine's noise.
"""

import argparse
import json
import statistics
import subprocess
import sys

# Instructions nearly repeat from run to run, milliseconds depend on what else the machine is
# doing, and counts repeat exactly.
INSTRUCTIONS = ("update", "prepare", "encode", "submit")
MILLISECONDS = ("cpu_ms", "gpu_ms")
SPREADS = ("", "_mean", "_p95")
MEASURED = [name + spread for name in (*INSTRUCTIONS, *MILLISECONDS) for spread in SPREADS]
METRICS = (
    *MEASURED,
    # One slow frame of a busy machine makes the slowest millisecond: only a count's maximum compares.
    *(name + "_max" for name in INSTRUCTIONS),
    *("allocs" + spread for spread in (*SPREADS, "_max")),
    "instances",
    "passes",
    "draws",
    "pipelines",
    "buffers",
    "textures",
    "scissors",
    "blits",
)
MIN_ROUNDS = 6


def parse(output):
    """{workload: (pixels, metrics)} from one `frame_matrix --json` run."""
    rows = [json.loads(line) for line in output.splitlines() if line.startswith("{")]
    return {row["workload"]: (row["pixels"], row["metrics"]) for row in rows}


def order(rounds):
    """Which side runs when: 0 1, 1 0, 0 1, ..."""
    return [side for turn in range(rounds) for side in ((0, 1) if turn % 2 == 0 else (1, 0))]


def compare(before, after):
    """Rows of (workload, metric, before, change, relative change, beyond noise), pixel problems,
    and the metrics that weren't measured.

    `before` and `after` hold one `parse` result for each round.
    """
    rows, problems, missing = [], [], []
    for workload in [*before[0], *(name for name in after[0] if name not in before[0])]:
        if workload not in before[0] or workload not in after[0]:
            problems.append(f"{workload}: only in {'after' if workload in after[0] else 'before'}")
            continue
        hashes = [{run[workload][0] for run in side} for side in (before, after)]
        for name, seen in zip(("before", "after"), hashes):
            if len(seen) > 1:
                problems.append(f"{workload}: pixels differ between runs of {name}")
        if hashes[0] != hashes[1]:
            problems.append(f"{workload}: pixels differ between the builds")
        for metric in METRICS:
            sides = [[run[workload][1].get(metric) for run in side] for side in (before, after)]
            if any(value is None for side in sides for value in side):
                if metric not in missing:
                    missing.append(metric)
                continue
            changes = [new - old for old, new in zip(*sides)]
            old, change = statistics.median(sides[0]), statistics.median(changes)
            if old == change == 0:
                continue
            real = all(one > 0 for one in changes) or all(one < 0 for one in changes)
            if metric.startswith((*INSTRUCTIONS, *MILLISECONDS)):
                real = real and len(changes) >= MIN_ROUNDS and abs(change) > 0.01 * abs(old)
            rows.append((workload, metric, old, change, change / old if old else None, real))
    return rows, problems, missing


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    parser.add_argument("before")
    parser.add_argument("after")
    parser.add_argument("--rounds", type=int, default=MIN_ROUNDS)
    parser.add_argument("--frames", type=int, default=120)
    parser.add_argument("--only")
    parser.add_argument("--all", action="store_true", help="also print what did not change")
    args = parser.parse_args()
    options = ["--json", "--frames", str(args.frames)] + (["--only", args.only] if args.only else [])
    runs = ([], [])
    for side in order(args.rounds):
        binary = (args.before, args.after)[side]
        done = subprocess.run([binary, *options], check=True, stdout=subprocess.PIPE, text=True)
        runs[side].append(parse(done.stdout))
    if not runs[0][0]:
        parser.error("no workload ran")
    rows, problems, missing = compare(*runs)
    print(f"{'workload':<16}{'metric':<14}{'before':>12}{'after':>12}{'change':>9}")
    for workload, metric, old, change, relative, real in rows:
        if real or args.all:
            text = "new" if relative is None else f"{relative:+.1%}"
            print(f"{workload:<16}{metric:<14}{old:>12.2f}{old + change:>12.2f}{text:>9}{' *' if real else ''}")
    if not any(row[5] for row in rows):
        print("no change beyond noise")
    if missing:
        print("not measured: " + ", ".join(missing))
    for problem in problems:
        print(problem)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
