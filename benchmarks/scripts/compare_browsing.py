# SPDX-License-Identifier: GPL-3.0-only
"""Compare completed --browsing summaries from matched Linux release builds."""

import argparse
import json
import math
from pathlib import Path
from statistics import median

METRICS = (
    "cold_ms",
    "warm_ms",
    "typing_p50_ms",
    "typing_p95_ms",
    "callbacks_per_s",
    "gap_p95_ms",
    "gap_p99_ms",
    "gaps_over_25_ms",
    *(
        f"{phase}_{key}"
        for phase in ("before", "open", "closed")
        for key in ("cpu_pct", "pss_kib", "processes")
    ),
)


def validate_display(display: dict) -> None:
    if not isinstance(display, dict):
        raise TypeError("invalid display")
    for key in ("focused", "workspace_visible"):
        if not isinstance(display.get(key), bool):
            raise TypeError(f"missing or invalid {key}")
    window = display.get("window")
    if not isinstance(window, list) or len(window) != 2:
        raise ValueError("missing or invalid window size")
    for value in (
        *window,
        display.get("scale", 0),
        display.get("hz", 0),
        display.get("unfocused_fps", 0),
    ):
        if type(value) not in (float, int) or not 0 < value < math.inf:
            raise ValueError("invalid window size, scale, refresh or frame limit")


def compare(before: list[dict], after: list[dict]) -> dict:
    config = before[0]["config"]
    if config["profile"] != "release" or config["routes"] not in (
        ["Wayland DMA-BUF"],
        ["Vulkan texture import"],
        ["CPU bitmap"],
    ):
        raise ValueError("need release builds with one observed frame route")
    for key in (
        "environment",
        "system",
        "hyprland",
        "fixture",
        "display",
        "viewport",
        "tabs",
        "idle_s",
        "settle_s",
    ):
        if not config[key]:
            raise ValueError(f"missing {key}")
    for runs in (before, after):
        for run in runs:
            validate_display(run["config"]["display"])
            if (
                run["config"] != config
                or not run["revision"]
                or run["revision"] != runs[0]["revision"]
            ):
                raise ValueError(
                    "match configurations across runs and use one revision per side"
                )
            for key in METRICS:
                value = run["metrics"][key]
                if (
                    type(value) not in (float, int)
                    or not math.isfinite(value)
                    or value < 0
                ):
                    raise ValueError(f"invalid {key}")
    display = config["display"]
    warnings = []
    if not display["focused"] or not display["workspace_visible"]:
        warnings.append(
            "Unfocused or hidden window. Do not extrapolate to foreground scrolling."
        )
    result = {}
    for key in METRICS:
        left, right = (
            [run["metrics"][key] for run in runs] for runs in (before, after)
        )
        a, b = median(left), median(right)
        result[key] = {
            "before": a,
            "after": b,
            "delta": round(b - a, 3),
            "before_range": [min(left), max(left)],
            "after_range": [min(right), max(right)],
        }
    return {
        "before": before[0]["revision"],
        "after": after[0]["revision"],
        "runs": [len(before), len(after)],
        "config": config,
        "medians": result,
        "warnings": warnings,
    }


def load(paths: list[Path]) -> list[dict]:
    return [json.loads(path.read_text())["browsing"] for path in paths]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--before", nargs="+", type=Path, required=True)
    parser.add_argument("--after", nargs="+", type=Path, required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(compare(load(args.before), load(args.after)), indent=2))
    except (KeyError, OSError, TypeError, ValueError) as error:
        parser.error(f"cannot compare browsing results: {error}")
