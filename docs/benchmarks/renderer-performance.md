# Renderer performance baseline

What each part of a frame costs in Elaris's own interface: updating and painting it on the CPU,
drawing it on the GPU and showing it on the screen. Every number is from a UI-only release build, so
none includes a page's content. Each table names its commit and machine. To judge a change, measure
both builds again on one machine, as [comparing two builds](#comparing-two-builds) says.

## What it shows

The numbers here are from the [Linux tables](#browser-screens), before → after the changes that came
with this page.

**CPU: the list of tabs.** Any change of the browser's state builds the window's view again.

- *Such a rebuild costs the most with a long list that is still built whole.* It takes 2.2 → 1.2 ms
  with 60 tabs. From 96 tabs on, a list builds only the rows in view: 1.8 → 1.2 ms with 1,000. A tab's
  row that looks as it did is no longer built again.
- *Switching, opening and closing a tab begin with one.* That frame takes 2.7 → 1.8 ms for a switch
  among 60 tabs and 2.5 → 1.9 ms for a new tab.
- *A part of the window that looks as it did is copied from the last frame.* One with a picture in it
  was not, and a tab holds its site's icon, so every tab in view was painted in every frame. A frame in
  which nothing in the list changes takes 0.47 → 0.24 ms with 60 tabs, and one that scrolls it
  0.70 → 0.52 ms.
- *What is slowest now:* opening Settings over a page, 9.6 ms before and 9.9 ms after, a difference
  within the noise of these machines. Then a letter typed in the search of the bookmarks page, 3.2 ms,
  and one in the address bar, 3.9 → 2.9 ms.

**GPU: layers.** Most of the interface is drawn in one pass. A part that is faded, blurred or cut to
a rounded shape as a whole goes into a layer first, which takes a pass and a texture of its own.

- Settings took 17 as it scrolled, one for each rounded card inside its rounded page. It takes 2.
- The progress bar of a loading page took 13 small ones for as long as it shows, and takes none.
- Each sleeping tab on screen took one, 15 to 19 in a full sidebar. They take none at rest and up to
  3 while the pointer moves over them.
- Switching tabs still fades the page in through one of 27 MB.

**Presentation: a queue, not drawing.** In a [real window](#presentation-in-a-window) 35% of the
frames reached the screen one refresh after their target, though a frame took about 1 ms of CPU and
1 ms of GPU time and a refresh lasts 10 ms. A window that misses one refresh stays one frame behind.
[Why frames arrive a refresh late](../performance/ui-pipeline.md#why-frames-arrive-a-refresh-late)
has the evidence.

## Frame path

Input and host wakes go through the window's event loop and a scheduler paced by the display. A frame
acquires a drawable and advances motion, then commits queued events and state through view
reconciliation, layout, text and paint. The host prepares resources, encodes and submits the scene,
composites imported surfaces and presents. [UI pipeline diagnostics](../performance/ui-pipeline.md)
describes the stages and how they overlap.

The `frame-profile` capture times those stages separately, with the GPU's own timestamps, the reasons
for each redraw and, where the system reports it, when the frame reached the screen. Read them
separately too: submitting is not GPU time, a CPU budget overrun is not a missed refresh, and Metal
doesn't report the size of resources as some other backends do.

## Offscreen workloads

Two tools draw offscreen, so they need no window and draw the same frames in every run.

- `screen_costs` draws real Elaris screens while something happens on them, and actions that happen
  once and then settle.
- `frame_matrix` draws eleven small scenes, each stressing one part of the renderer, and reports each
  step of a frame, the GPU's time and the Metal calls made.

```sh
cargo test --locked --release screen_costs -- --ignored --nocapture
cargo build --release --locked -p elaris-ui --example frame_matrix --features frame-profile
target/release/examples/frame_matrix
```

`ELARIS_SCREEN_COSTS=tabs-scroll` draws one screen only; the test's comment lists the other settings.

### Comparing two builds

`compare_matrix.py` runs two builds of `frame_matrix` in turn, round by round, and marks a change only
when every round agrees on its direction. Give it the same binary twice first: that is the machine's
noise.

```sh
python3 tools/benchmarks/compare_matrix.py BEFORE AFTER
```

For `screen_costs`, build both sides with `cargo test --locked --release --no-run` and run the two
binaries in turn, three times or more.

Call counts, allocations, passes and pixels are exact. Instructions, which only macOS reports, repeat
to within about 0.5% even on a busy machine, so they decide a comparison there. Milliseconds move by
20% or more between runs on a busy machine, and by up to 7% on the quiet one below. Each frame waits
for the GPU before the next one starts, so GPU times suit comparing two builds on one workload, not
one workload with another. The pixel hash covers eight frames of a scene and six of a screen, spread
over the run: a change that should only save work must leave it alone.

### Browser screens

Linux: `main` at `563e6858`, before → after the changes that came with this page. One number means
no difference. Measured on GitHub-hosted runners, 4 CPUs of an AMD EPYC 7763 or, for the screens of
tabs without the rebuilds, of an EPYC 9V74 (Ubuntu 24.04, Rust 1.98.0), with Mesa's llvmpipe drawing
in software. 1280 × 860 at 2x, 120 frames after 90 to warm up; every value is the median of six
runs, in turn with the other side's. A number in a name is how many tabs, bookmarks or files there
are. Without one there are 60 tabs, or one tab and 5,000 bookmarks or files; the address bar
(`omnibox`) has 60 tabs and 5,000 bookmarks. A frame is the input, view, layout and paint, without
the renderer. Passes and memory are the most any frame had.

| Screen | Frame ms | p95 | View rebuilds | Layer passes | Layer MB |
| --- | ---: | ---: | ---: | ---: | ---: |
| tabs-idle | 0.47 → 0.24 | 0.50 → 0.26 | 0.00 | – | – |
| tabs-hover | 0.61 → 0.40 | 2.22 → 0.46 | 0.35 → 0.00 | – | 0.1 → – |
| tabs-hover-300 | 0.49 → 0.36 | 1.72 → 0.41 | 0.35 → 0.00 | – | 0.1 → – |
| tabs-scroll | 0.70 → 0.52 | 0.74 → 0.55 | 0.00 | – | – |
| tabs-scroll-300 | 0.54 → 0.42 | 0.63 → 0.47 | 0.01 | – | – |
| tabs-scroll-1000 | 0.54 → 0.42 | 0.64 → 0.47 | 0.01 | – | – |
| tabs-loading | 0.49 → 0.26 | 0.52 → 0.28 | 0.00 | 13 → – | 2.0 → – |
| tabs-loading-1 | 0.18 → 0.17 | 0.20 → 0.19 | 0.00 | 13 → – | 2.0 → – |
| tabs-loading-300 | 0.39 → 0.23 | 0.42 → 0.25 | 0.00 | 13 → – | 2.0 → – |
| tabs-loading-1000 | 0.39 → 0.23 | 0.42 → 0.25 | 0.00 | 13 → – | 2.0 → – |
| tabs-rebuild-10 | 0.98 → 0.80 | 1.06 → 0.87 | 1.00 | – | – |
| tabs-rebuild-60 | 2.18 → 1.22 | 2.32 → 1.32 | 1.00 | – | – |
| tabs-rebuild-300 | 1.71 → 1.11 | 1.82 → 1.18 | 1.00 | – | – |
| tabs-rebuild-1000 | 1.79 → 1.17 | 1.89 → 1.24 | 1.00 | – | – |
| tabs-bounce | 0.52 → 0.28 | 0.55 → 0.31 | 0.00 | – | 0.1 → – |
| asleep-idle | 0.47 → 0.24 | 0.50 → 0.26 | 0.00 | 15 → – | 7.2 → – |
| asleep-hover | 0.61 → 0.41 | 2.15 → 0.47 | 0.35 → 0.00 | 15 → 3 | 7.5 → 1.5 |
| asleep-scroll | 0.76 → 0.53 | 0.79 → 0.56 | 0.00 | 19 → – | 9.5 → – |
| omnibox-typing | 0.59 → 0.32 | 3.88 → 2.90 | 0.17 | 2 → – | 8.2 → – |
| settings-scroll | 1.70 → 0.92 | 1.76 → 1.09 | 0.00 | 17 → 2 | 28.7 → 22.3 |
| settings-hover | 0.69 → 0.64 | 0.74 → 0.68 | 0.00 | 16 → 1 | 22.3 → 0.2 |
| settings-bounce | 0.47 | 0.71 → 0.66 | 0.00 | 16 → 1 | 22.3 → 0.2 |
| bookmarks-scroll | 0.47 → 0.49 | 0.83 → 0.77 | 0.00 | – | – |
| bookmarks-hover | 0.44 | 0.49 → 0.50 | 0.00 | – | – |
| bookmarks-fling | 0.35 → 0.36 | 2.36 → 2.31 | 0.07 | – | – |
| bookmarks-bounce | 0.31 → 0.32 | 0.36 | 0.00 | – | – |
| bookmarks-typing | 0.29 | 3.22 → 3.25 | 0.17 | – | – |
| bookmarks-rebuild | 2.23 → 2.18 | 2.34 → 2.29 | 1.00 | – | – |
| bookmarks-rebuild-200 | 2.20 → 2.17 | 2.30 → 2.27 | 1.00 | – | – |
| downloads-scroll | 0.68 → 0.50 | 0.90 → 0.75 | 0.00 | 2 → 1 | 17.0 → 16.5 |
| downloads-rebuild | 2.04 → 1.99 | 2.13 → 2.08 | 1.00 | 2 → – | 16.3 → – |
| downloads-rebuild-200 | 2.04 → 1.99 | 2.16 → 2.11 | 1.00 | 2 → – | 16.3 → – |

Actions, each done and taken back (`-back`) nine times:

| Action | First frame ms | Slowest of 9 | Frames until it settles | Layer passes | Layer MB |
| --- | ---: | ---: | ---: | ---: | ---: |
| tabs-switch | 2.74 → 1.76 | 2.92 → 1.88 | 44 | 1 | 27.0 |
| tabs-switch-back | 2.76 → 1.78 | 2.99 → 1.93 | 44 | 1 | 27.0 |
| tabs-switch-300 | 2.12 → 1.48 | 2.29 → 1.68 | 44 | 1 | 27.0 |
| tabs-switch-300-back | 2.10 → 1.48 | 2.20 → 1.57 | 44 | 1 | 27.0 |
| tabs-switch-1000 | 2.20 → 1.56 | 2.36 → 1.70 | 44 | 1 | 27.0 |
| tabs-switch-1000-back | 2.21 → 1.54 | 2.30 → 1.66 | 44 | 1 | 27.0 |
| tabs-open | 2.52 → 1.90 | 2.74 → 2.01 | 25 | – | – |
| tabs-open-back | 2.67 → 1.98 | 3.07 → 2.06 | 25 | – | – |
| tabs-open-300 | 1.93 → 1.54 | 2.13 → 1.74 | 25 | – | – |
| tabs-open-300-back | 1.94 → 1.60 | 2.13 → 1.83 | 25 | – | – |
| tabs-open-1000 | 2.11 → 1.77 | 2.26 → 1.93 | 25 | – | – |
| tabs-open-1000-back | 2.17 → 1.76 | 2.30 → 1.89 | 25 | – | – |
| tabs-folder | 2.74 → 2.30 | 3.01 → 2.44 | 31 | – | – |
| tabs-folder-back | 2.94 → 2.49 | 3.17 → 2.57 | 31 | – | – |
| omnibox-open | 2.54 → 1.85 | 2.74 → 1.95 | 44 | 2 → 1 | 3.3 → 1.3 |
| omnibox-open-back | 2.55 → 1.86 | 2.73 → 1.95 | 1 | – | 3.3 → 1.3 |
| pages-switch | 9.57 → 9.89 | 10.0 → 10.1 | 44 | 16 → 2 | 35.7 → 27.2 |
| pages-switch-back | 2.94 → 3.00 | 3.11 → 3.16 | 44 | 1 | 35.7 → 27.2 |

macOS, before those changes: `main` at `ad0fe74b` on a Mac mini (Mac16,10; Apple M4, 16 GB, macOS
27.2, Rust 1.98.0, AC power), in thousands of instructions. `frame` is the same part as above, and
`render` the renderer, with a copy for reading pixels back that a window doesn't make.

| Screen | `frame` | `frame` p95 | `render` | View rebuilds | Layer passes | Layer kB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| tabs-idle | 559 | 559 | 134 | 0.00 | 0 | 0 |
| tabs-hover | 1,038 | 8,193 | 144 | 0.35 | 0 | 96 |
| tabs-scroll | 2,141 | 2,164 | 160 | 0.00 | 0 | 0 |
| tabs-loading | 606 | 607 | 876 | 0.00 | 13 | 2,080 |
| omnibox-typing | 679 | 23,833 | 1,000 | 0.17 | 2 | 8,384 |
| settings-scroll | 4,919 | 4,991 | 1,226 | 0.00 | 17 | 30,848 |
| settings-hover | 1,298 | 1,306 | 1,260 | 0.00 | 16 | 22,848 |
| bookmarks-scroll | 1,888 | 4,128 | 200 | 0.00 | 0 | 0 |
| bookmarks-hover | 1,338 | 1,428 | 200 | 0.00 | 0 | 0 |

### Renderer scenes

macOS, before those changes: the same Mac mini and commit, 1280 × 800 at 2x, 240 frames after 60 to
warm up. `update` is the view, layout and paint; `prepare`, `encode` and `submit` are the renderer.
All four are median thousands of instructions per frame.

| Scene | `update` | `prepare` | `encode` | `submit` | GPU ms | Allocations | Passes | Draws | Buffers bound | Textures bound |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| hover | 1,758 | 90 | 62 | 21 | 1.7 | 197 | 1 | 1 | 5 | 2 |
| scroll-rows | 4,046 | 82 | 62 | 21 | 0.6 | 6 | 1 | 1 | 5 | 2 |
| scroll-virtual | 1,359 | 82 | 62 | 21 | 0.6 | 6 | 1 | 1 | 5 | 2 |
| favicons | 12,228 | 83 | 62 | 21 | 1.2 | 1,186 | 1 | 1 | 5 | 2 |
| code-chips | 13,248 | 123 | 62 | 21 | 1.1 | 1,386 | 1 | 1 | 5 | 2 |
| clips | 7,153 | 185 | 62 | 21 | 1.4 | 742 | 1 | 1 | 5 | 2 |
| cards | 232 | 32 | 564 | 21 | 1.8 | 13 | 9 | 17 | 85 | 34 |
| fades | 1,873 | 118 | 2,342 | 22 | 3.0 | 196 | 37 | 73 | 365 | 146 |
| cached | 3,671 | 58 | 155 | 22 | 1.6 | 303 | 1 | 17 | 85 | 34 |
| frosted | 4,060 | 84 | 775 | 21 | 0.9 | 18 | 13 | 15 | 26 | 29 |
| springs | 1,416 | 25 | 62 | 21 | 0.9 | 5 | 1 | 1 | 5 | 2 |

- Seven of the eleven scenes reach the GPU as one draw call. Encoding such a frame costs 62 thousand
  instructions, against 1.4 to 13 million to update it.
- Each layer that needs its own texture adds about as much encoding again, a texture and a GPU pass.
  `cards` holds rounded cards inside a rounded viewport, as Settings does, which took nine passes then.

Linux, before those changes: `main` at `8e48a867` on a runner with 4 CPUs of an Intel Xeon Platinum
8573C (Ubuntu 26.04, Mesa 26.2.4), 120 frames. The GPU time is llvmpipe's, so it only suits
comparing two builds. Vulkan's calls aren't counted.

| Scene | CPU ms | CPU ms p95 | GPU ms | Allocations |
| --- | ---: | ---: | ---: | ---: |
| hover | 0.73 | 0.92 | 54 | 254 |
| scroll-rows | 1.02 | 1.09 | 18 | 66 |
| scroll-virtual | 0.52 | 0.57 | 18 | 66 |
| favicons | 3.11 | 3.20 | 43 | 1,246 |
| code-chips | 3.30 | 3.40 | 37 | 1,446 |
| clips | 1.94 | 2.13 | 42 | 802 |
| cards | 0.39 | 0.41 | 61 | 186 |
| fades | 1.24 | 1.32 | 55 | 701 |
| cached | 1.25 | 2.01 | 33 | 373 |
| frosted | 1.21 | 1.28 | 33 | 269 |
| springs | 0.43 | 0.50 | 23 | 65 |

## Presentation in a window

A script opened Elaris with a new profile, replayed the same scrolling or hovering inside its window for
seven seconds and worked the last five out of the app's own capture. To take such a capture by hand,
follow [capture browser chrome](../../benchmarks/ui-performance.md).

`main` at `c1e8209e` on the Mac mini above, with a 1920 × 1080 display at 1x and 100 Hz and a
960 × 1050 window. Tab scenes have 60 tabs and the bookmark scene 5,000 bookmarks. Each value is the
median of three runs, with their range.

| Scene | CPU ms p50 | CPU ms p95 | GPU ms p95 | To screen ms p50 | Late frames | Longest late | Long intervals |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| settings-scroll | 1.02 (0.70–1.09) | 1.33 (0.98–1.55) | 1.46 (1.43–1.52) | 23.9 (14.0–24.0) | 58% (0–84%) | 2.7 s (0.0–4.2) | 1 (0–1) |
| tabs-scroll | 0.61 (0.48–1.31) | 1.54 (1.11–3.15) | – | 14.0 (13.9–14.0) | 6% (0–19%) | 0.3 s (0.0–0.9) | 1 (0–13) |
| tabs-hover | 0.41 (0.22–0.93) | 1.12 (0.95–3.07) | – | 14.0 (13.9–14.0) | 0% (0–23%) | 0.0 s (0.0–1.1) | 1 (0–3) |
| bookmarks-scroll | 1.31 (0.61–2.02) | 2.25 (0.86–2.90) | – | 24.0 (14.6–24.0) | 100% (44–100%) | 5.0 s (2.0–5.0) | 0 (0–10) |

- *To screen* runs from the start of a frame to when it is shown. *Late frames* are shown more than
  half a refresh after their target, which was always a whole one, and *longest late* is the longest
  stretch of them. A *long interval* is more than one and a half refreshes between two frames on
  screen; a run has about 500 intervals.
- In every run 95% of the frames took 3.2 ms of CPU time or less, a third of a refresh.
- Which run falls behind, and when, is chance, so the share of late frames doesn't compare two builds.
- Other apps were running, with a load average between 4 and 11, so CPU times vary by up to four times
  between runs.
- Only settings-scroll has GPU times: a frame that redraws just a part of the window records none.

## Not covered

- A page's own content, and input that reaches a page. A capture links each frame to the revision of
  the page's surface it shows, but doesn't time importing that surface apart from the rest of the GPU
  pass. The stutter once seen with pages composited into the window needs that measured before any
  change to compositing.
- Native controls and glass over the interface. `benchmarks/scripts/native_bench.py` captures those.
- A real Linux desktop: no window, compositor or hardware GPU was measured there.
- Intel Macs and discrete GPUs.
- Windows at rest, and how much of the window an ordinary frame draws again.
