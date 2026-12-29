# Benchmarks

For input dispatch, Metal drawable waits and the optional warmed pacing check, see the [phase three report](../docs/performance/phase-three.md).

For the automated 60 Hz pacing check and individual stall traces, see the [phase two report](../docs/performance/pacing.md).

For release wheel latency, native window captures and the compositor comparison, see the [windowed scrolling report](../docs/performance/windowed-scroll.md).

For the alpha.5 restored-tab performance change and its measured limits, see the [alpha.5 performance report](alpha5-performance.md).
For app launch time, see the [macOS startup benchmark](startup-macos.md) and its reproducible window-timing helper.
For native browser-chrome profiling, use the [Elaris UI performance-run guide](ui-performance.md).
For what each part of a frame costs, offscreen and in a window, and for comparing two builds, see the [renderer baseline](../docs/benchmarks/renderer-performance.md).
For what one tab costs to open and keep with content blocking, see the [tab cost benchmark](tab-cost.md).
For a repeatable Linux load, typing, scroll and idle comparison, see the [local browsing baseline](#local-browsing-baseline).
For memory and CPU with dozens of real sites open, see the [many-tabs benchmark](many-tabs.md).
For navigation, search and video playback in Elaris and stock Ladybird, see [site tasks](#site-tasks).

Pages for measuring how smoothly Elaris shows web content. Run one with timing on:

```sh
ELARIS_PERF=1 ./elaris run "file://$PWD/benchmarks/pages/scroll.html"
```

Every 5 seconds Elaris prints timings to the terminal, separately for the UI thread (`main`) and
the engine thread (`elaris-engine`). See `docs/performance/webview.md` for what each line means
and for past results.

| Page | What it exercises | Healthy result (60 Hz display) |
|---|---|---|
| `css-animation.html` | A CSS animation | `shown` ≈ 60/s, `skipped 0`, `Drawn` p50 ≈ 16.7 ms |
| `js-animation.html` | A `requestAnimationFrame` animation driven by script | Same as above |
| `scroll.html` | The page scrolling itself every frame | Same as above |
| [`scroll-pacing.html`](pages/scroll-pacing.html) | Timed scrolling in any browser | About 60 callbacks/s, few gaps over 25 ms |
| `idle.html` | Nothing moving | Almost no lines: both threads sleep |
| `color-scheme.html` | `prefers-color-scheme`, by CSS and by script | Both lines match the appearance picker, and change with it |
| `passkeys.html` | WebAuthn `create()` / `get()` timings and feature support | Support table all true; runs succeed. Needs `http://localhost`, not `file://` (see below) |

Passkeys need a secure context, so serve `passkeys.html` instead of opening it as a file:

```sh
python3 -m http.server 8123 --directory benchmarks
./elaris run http://localhost:8123/pages/passkeys.html
```

Real sites are worth checking too, by scrolling them with a touchpad. `https://slaterlabs.dev` (a
Next.js site) was used for the measurements in the performance notes.

### Compare scroll pacing

Open [scroll-pacing.html](pages/scroll-pacing.html) locally in optimized builds of Elaris,
standalone Ladybird and Helium, one at a time on the same monitor. Match the viewport size,
scale and zoom. In each browser, click **Run test** and keep the tab in front without scrolling
or resizing. After a 3-second warm-up the page scrolls for 12 seconds. Run three times and
compare the median callback rate, p95 and p99 gaps and number of gaps over 25 ms.

The page measures `requestAnimationFrame`, not monitor presentations. If callbacks are smooth
but motion still stutters, check the [Linux frame path](../docs/performance/webview.md#linux-untested-on-a-gpu)
and compare desktop captures at the monitor's refresh rate. Don't compare a headless run with
a foreground one.

Keep the window in front while measuring: Rune stops drawing a covered window.

## Local browsing baseline

Use a full Linux build on Hyprland with hardware Vulkan and DMA-BUF support. This
uses the [many-tabs runner](many-tabs.md#method) and a single [local page](pages/browsing.html).
Keep the runner's special workspace hidden. Run one benchmark at a time on an otherwise idle host.
The runner temporarily enables unfocused rendering at 60 fps and restores the
previous setting. Use Python 3.9+ with pidfd support and `hyprctl` with Lua and
stable window IDs.

From the repository root after [building](../SETUP.md) with `./elaris build --release`,
run the following for a Linux x86-64 source build. Set the environment description
to the actual machine, driver, display mode, compiler and build flags. Use the same
description only when those match. Use a new output directory each time.
You can substitute `python3` for `uv run --no-project python`.

```sh
results=$(mktemp -d)
libs="$PWD/build/cpp-ladybird/lib:$PWD/vendor/ladybird/Build/release/vcpkg_installed/x64-linux-dynamic/lib"
environment="host A, AMD 680M RADV, default release, $(rustc -V), engine $(git rev-parse HEAD:vendor/ladybird)"
uv run --no-project python benchmarks/scripts/many-tabs.py --browsing --binary target/release/elaris \
  --library-path "$libs" --out "$results/before-1" --build-profile release \
  --revision "$(git rev-parse HEAD)" --environment "$environment"
```

The runner creates isolated Elaris and Ladybird profiles under the output directory
and disables Memory Saver, content blocking, automatic updates and background
networking in their settings. This does not enforce network isolation. The run uses
no server or real browsing history. Keep the directory private. Share just the
`browsing` object from `summary.json` after checking the labels.

- **Load** measures document time through focusing the input in the first
  animation callback after load. It includes any synchronous focus work.
  Cold means the first navigation in a fresh profile. Warm means the first
  duplicate of that URL in a new tab after the scroll. Neither measures app launch
  or guarantees a cold OS file cache.
- **Typing** measures input event to next animation callback for 12 characters
  sent to the hidden window about 100 ms apart. The page verifies the final text.
  This excludes time before DOM delivery and display latency.
- **Scroll** follows the [scroll pacing](#compare-scroll-pacing) workload for
  3 seconds of warm-up and 12 seconds of measurement. It reports callbacks per
  second, p95 and p99 gaps and the count over 25 ms. Scripted scrolling omits
  wheel dispatch. Page callbacks cannot establish monitor presentations or GPU cost.
- **Idle** measures the original tab before duplicating it, with all copies loaded
  and after closing the copies. Each new document must return a distinct ID in
  its title. Defaults are four tabs total, 10 seconds to settle and 10 seconds
  sampled per phase (`--tabs`, `--settle`, `--idle`). CPU is the tree's interval
  tick delta as a percentage of one core. Memory sums proportional set size in KiB
  from `smaps_rollup`, which apportions shared mappings. Changed process sets at
  sample boundaries or unreadable PSS invalidate the run. Short-lived children
  between samples can be missed. PSS excludes swapped pages and separate GPU memory.

Alternate runs of two builds on the same host, using the same benchmark checkout
and at least three fresh profiles per build. Reuse `$results` and name the run directories
`before-1`, `after-1`, etc. Use the revision of each binary, which may differ from the harness.
The runner trusts the supplied revision, profile and environment. Compare medians
and signed differences (after minus before) with

```sh
uv run --no-project python benchmarks/scripts/compare_browsing.py \
  --before "$results"/before-{1,2,3}/summary.json --after "$results"/after-{1,2,3}/summary.json
```

Only matching release configurations with a single known [submission route](../docs/performance/webview.md)
can be compared. The comparison checks the fixture digest, window size, display refresh,
viewport and scale, kernel and architecture, Hyprland version, tab count and
timings as well as the supplied configuration. It warns on hidden or unfocused runs
and rejects mismatched focus, workspace visibility or unfocused frame limits.
The runner checks these after first load, after scrolling and at the end.
Check the min–max ranges alongside the medians. Repeat the same build first
to measure noise. Hyprland's unfocused setting does not guarantee the page
callback rate. Separate runs with different pacing before attributing a
difference to a build.

Run the focused tests without a desktop with
`uv run --no-project python -m unittest discover -s benchmarks/scripts -p test_browsing.py`.

### Linux example

Two fresh runs of the same debug binary at `ec4c4065d`, with a release bridge,
used `--tabs 3 --settle 2 --idle 3` on Linux x86-64, Hyprland 0.57.2, AMD 680M
and Wayland DMA-BUF. The hidden, unfocused window measured 2558 × 1408 on a
143.97 Hz output, with a 2292 × 1396 viewport at 1× and an unfocused limit of 60.
The three values in each idle sequence below represent one tab, three tabs and
one tab again. Both runs observed 6, 8 and 6 processes respectively.

| Run | Cold / warm ms | Typing p50 / p95 ms | Callbacks/s | Gap p95 / p99 ms | Over 25 ms | Idle CPU % | Tree PSS KiB |
|---|---|---|---|---|---|---|---|
| 1 | 74.8 / 79.4 | 0.9 / 1.3 | 143.887 | 7 / 7 | 0 | 0 / 0.66 / 0.33 | 363224 / 397888 / 355179 |
| 2 | 34.9 / 50.7 | 0.9 / 2.5 | 143.887 | 7 / 7.1 | 0 | 0 / 0 / 0 | 365145 / 403564 / 360580 |

An earlier pair on this build reached 143.9 and 60 callbacks/s on the same
output. These short runs verify the runner only. Zero CPU means no ticks observed
in the interval. Use longer samples and matched release builds for comparisons.

## Site tasks

Use a [full Elaris build](../SETUP.md) and a separate, clean [Ladybird build](https://github.com/LadybirdBrowser/ladybird/blob/master/Documentation/BuildInstructionsLadybird.md)
at the same engine revision. The bridge build includes Elaris patches. Set `STOCK` to the
unmodified checkout. Verify its revision and working tree **before building**; the runner
cannot establish the provenance of a binary. Record both revisions, OS and date with results.

```sh
git rev-parse HEAD HEAD:vendor/ladybird
git -C "$STOCK" rev-parse HEAD   # must match the second hash above
git -C "$STOCK" status --porcelain   # must be empty
```

Run on a desktop or under Xvfb. Pass the actual executables (inside the app bundles on
macOS). Example for a Linux x64 source build, from the Elaris root:

```sh
libs="$PWD/build/cpp-ladybird/lib:$PWD/vendor/ladybird/Build/release/vcpkg_installed/x64-linux-dynamic/lib"
LD_LIBRARY_PATH="$libs" python3 tools/site_tasks.py target/debug/elaris \
  "$STOCK/Build/release/bin/ladybird" > local.json
```

The runner launches one browser at a time with a fresh temporary profile, clears the library
path override for Ladybird and waits for the UI and Hub to exit before removing the
profile. If it cannot verify shutdown with `ps`, it stops and prints the retained
profile path.

The default run serves its fixtures on loopback. It disables content blocking, Elaris automatic update checks and
downloads, and Ladybird background networking in the temporary profiles. These settings
do not enforce network isolation. Use an external network restriction if you need that
guarantee. Live runs keep the browsers' defaults.

The local page follows a link and submits a search containing spaces and `&` into
separate frames, checks each destination's heading, and requires a muted H.264 clip to advance
and end. The fixture doesn't check keyboard input, visible pixels or audio output.
CI tests the runner and HTTP exchange with stand-in clients; running the actual comparison
requires both browsers.

For an optional interactive run, add `--live` before the redirection and save to `live.json`.
Stay signed out. Wait for each prompt; the runner discards queued input before showing it.
Follow the instructions on GitHub, Wikipedia and YouTube, then enter
`pass` for a completed task or `fail` for an observed failure.
Use `consent` for a consent wall without accepting it, and `inconclusive` for a login prompt,
challenge, outage or uncertain result. Early exits and autoplay denials are inconclusive.
Missing results after `--timeout` seconds per launch (default 60) are `timeout`.

JSON pairs the two observations per task. Exit 0 means all passed, 1 means at least one
failed, and 2 means incomplete evidence or a usage error. Repeat a difference in fresh
profiles before attributing it to Elaris. Keep live checks out of required CI.

## Memory audit

Run with an isolated data directory so restored tabs and browsing data do not affect the baseline.

```sh
audit_dir=$(mktemp -d)
ELARIS_DATA_DIR="$audit_dir/profile" ELARIS_PERF=1 \
  ./elaris run "file://$PWD/benchmarks/pages/idle.html" 2>"$audit_dir/perf.log"
```

In a second terminal, find the actual Elaris PID with `ps -ax -o pid,ppid,comm`.
Use the PID of the Elaris binary, excluding the launcher and Cargo. Set `audit_dir`
to the path created above and `elaris_pid` to that PID. Sample each phase into its own CSV.

```sh
python3 benchmarks/scripts/sample-processes.py "$elaris_pid" idle_1 \
  >"$audit_dir/idle_1.csv"
```

Keep the window size, display scale, and refresh rate fixed. Record them alongside the
Elaris commit, OS, and build profile. Allow ten seconds to settle before sampling each
steady state. Use the same address for each idle tab, open each in the foreground, and
wait for its first frame before opening the next. Repeat the sequence in a fresh profile.

| Phase | Procedure |
|---|---|
| `idle_1` | Sample one loaded idle page. |
| `idle_10`, `idle_20` | Sample at ten and twenty loaded idle pages. |
| `switch` | Start sampling, then cycle through ten loaded tabs, one per second. |
| `after_close` | Close ten loaded tabs and sample once settled. Compare with the earlier ten-tab sample. |
| `split_before`, `split_active`, `split_after` | In a fresh run, load the CSS and JS animation pages. Sample both tabs in single-pane mode, then use the tab context menu to split and select the other tab, then sample after exiting Split View. Compare `Drawn`, `Copy`, and `Set` in the timing log. |
| `peek_before`, `peek_cycles`, `peek_after` | In a fresh run, open `links.html`. Shift-click its link to open Peek and press Escape to dismiss. Sample before opening Peek, during five open/close cycles of two seconds each (use `--samples 20`), and after dismissal and settling. |

CSV rows keep Elaris separate from each descendant. Identify Ladybird helpers by the
command column. RSS includes shared resident mappings, so summing helper RSS can
double-count memory. `ps_cpu_percent` is the OS's reported CPU estimate, which may
reflect usage outside the sampling interval. The sampler observes child processes
while they remain descendants of Elaris.

On Linux, add `--linux-memory-detail` to append private resident memory
(`Private_Clean + Private_Dirty`) and proportional set size (PSS, which apportions
shared pages). An unreadable or exited process leaves these fields blank, not zero.
Use the Elaris row on its own for UI-process memory; use the sum of PSS across the
process tree for the browser workload, only when every process was readable.
On macOS, record physical footprint separately from RSS. Do not compare it
directly to Linux private resident memory or Windows private working set.

For before/after idle comparisons, use the same release build settings, OS, display,
window size and profile setup. Measure a fresh New Tab and one loaded local idle
fixture separately. Let each settle for ten seconds, then sample 60 times at one-second
intervals. Repeat at least three times. Pair the memory result with warm-launch and
tab-switch timings from the same machine, so lower idle memory does not hide a slower
first frame after idle.

The `[perf surfaces]` lines record visible and hidden engine views and the RGBA payload
of their latest Rune frames. They appear on view lifecycle and visibility commands and
when frame dimensions change. Counts cover live engine views, including Peek views,
and exclude lazy tabs that have yet to open a view. Payload bytes exclude thumbnail
cache, allocator overhead, Rune atlases, GPU textures and Ladybird-owned buffers.
`spare_rgba_bytes` separately reports the capacity of the engine's single reusable bitmap
buffer at the time of the sample, not an additional frame per view.
Compare these counters with the corresponding RSS samples to investigate which
memory changes track frame retention.

### Hidden-frame eviction

For bitmap frames and macOS GPU copies without remote layers, Elaris keeps the two most
recently hidden full-resolution frames. Older hidden views
keep a full-page fallback with a maximum side of 160 pixels, and switching back shows
the page's current frame again at once. In a development build, set
`ELARIS_EVICT_HIDDEN_FRAMES=0` for a baseline run with eviction disabled.

Run the same sequence in both modes with fresh profiles and `ELARIS_PERF=1`. Confirm the
number of live views in the log before comparing RSS. Add `fallback_rgba_bytes` to
the full-resolution payload when accounting for bitmap images. These RGBA counters do
not include IOSurfaces. For GPU copies on macOS, compare physical footprint and the
resident `IOSurface` row of `vmmap -summary <browser-pid>` at the same tab counts. With eviction
enabled, `EvictFrame` measures copying and downsampling a hidden frame and
`RestoreFrame` measures the engine's attempt to restore it on activation. Neither
timing includes UI input dispatch or presentation. Use contrasting pages during rapid
switching to check for blank frames and confirm both Split View panes and Peek still
paint and dismiss.
