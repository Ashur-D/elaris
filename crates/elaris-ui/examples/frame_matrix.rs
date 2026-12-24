//! The renderer's workload matrix: the frame shapes a browser window draws, each run offscreen
//! through the same steps a window takes (update, prepare, encode, submit), with no window and no
//! presentation. Every run draws the same frames, so two builds compare frame for frame. One step
//! differs: a window also rounds the colour of translucent flat fills and grey glyphs to bytes in
//! the fragment shader, which the timed frames skip and the hashed ones don't.
//!
//! For each workload it prints, per frame:
//! - `update`, `prepare`, `encode`, `submit`: thousands of instructions this thread retired in the
//!   step (macOS). They don't move with clock speed or core type, so they settle a comparison
//!   that milliseconds on a busy machine can't;
//! - `cpu_ms` and `gpu_ms`: this thread's CPU time and the GPU's render passes;
//! - `allocs`, and the Metal calls (macOS): `passes`, `draws`, `pipelines`, `buffers`, `textures`,
//!   `scissors`, `blits`;
//! - `pixels`: a hash of the frames read back, which an optimisation must leave alone.
//!
//! The steps, times and allocations are medians, with `_mean`, `_p95` and `_max` beside them. What a
//! system can't count is `n/a` (`null` with `--json`), never 0.
//!
//! ```sh
//! cargo build --release -p elaris-ui --example frame_matrix --features frame-profile
//! target/release/examples/frame_matrix [--frames 240] [--only NAME] [--json]
//! ```
//!
//! `RUNE_GPU_BACKEND=wgpu` draws with wgpu's Metal backend instead of the default one. Compare two
//! builds with `tools/benchmarks/compare_matrix.py`.

use std::hash::{DefaultHasher, Hasher};

#[path = "hud_probe/mod.rs"]
mod probe;
use elaris_ui::render::{Gpu, OFFSCREEN_FORMAT, Offscreen, Renderer};
use elaris_ui::{Color, Cx, El, Env, GrowthSpec, Pixels, Runtime, ScrollSpec, Spring, TextStyle, col, el, oklch, row, text};

#[global_allocator]
static ALLOC: procwatch::alloc::Counting = procwatch::alloc::Counting::system();

const SIZE: (f32, f32) = (1280.0, 800.0);
const SCALE: f32 = 2.0;
const WARMUP: usize = 60;
const DT: f64 = 1.0 / 120.0;
/// Frames read back for the pixel hash, evenly spaced over a second pass of the same frames.
const HASHED: usize = 8;

struct State {
    step: usize,
    icons: Vec<Pixels>,
}

type View = fn(&State, &mut Cx<State>) -> El;
type Step = fn(&mut Runtime<State>, usize);

struct Workload {
    name: &'static str,
    view: View,
    step: Step,
}

const WORKLOADS: &[Workload] = &[
    Workload { name: "hover", view: shell, step: advance },
    Workload { name: "scroll-rows", view: long_list, step: wheel },
    Workload { name: "scroll-virtual", view: virtual_list, step: wheel },
    Workload { name: "favicons", view: favicons, step: advance },
    Workload { name: "code-chips", view: chips, step: advance },
    Workload { name: "clips", view: clips, step: advance },
    Workload { name: "cards", view: cards, step: wheel },
    Workload { name: "fades", view: fades, step: advance },
    Workload { name: "cached", view: cached, step: advance },
    Workload { name: "frosted", view: frosted, step: wheel },
    Workload { name: "springs", view: springs, step: every_half_second },
];

fn advance(rt: &mut Runtime<State>, frame: usize) {
    rt.update(|s, _| s.step = frame);
}

fn every_half_second(rt: &mut Runtime<State>, frame: usize) {
    if frame.is_multiple_of(60) { advance(rt, frame / 60); }
}

/// Down for 120 frames, then back up.
fn wheel(rt: &mut Runtime<State>, frame: usize) {
    rt.wheel(640.0, 400.0, if (frame / 120).is_multiple_of(2) { -11.0 } else { 11.0 });
}

fn body(s: impl Into<String>) -> El { text(s.into()).font(TextStyle::new(13.0, 400.0)).color(Color::WHITE) }
fn background() -> El { col().w_full().h_full().fill(oklch(0.15, 0.01, 260.0)) }
fn surface(i: usize) -> Color { oklch(0.26, 0.03, (i * 37 % 360) as f32) }
fn list(rows: El) -> El {
    background().child(col().key("scroll").w_full().h_full().scroll(ScrollSpec { stick_bottom: false }).child(rows))
}

/// A sidebar of tabs beside cards: one row's fill changes each frame.
fn shell(s: &State, _: &mut Cx<State>) -> El {
    let tabs = (0..24).map(|i| {
        row().key(format!("tab-{i}")).w_full().h(30.0).px(8.0).gap(8.0).center_y().radius(7.0)
            .fill(if i == s.step % 24 { oklch(0.4, 0.05, 250.0) } else { Color::TRANSPARENT })
            .child(el().size(16.0, 16.0).pixels(&s.icons[i]))
            .child(body(format!("A tab with an ordinary title {i}")).grow(1.0))
    });
    let cards = (0..8).map(|i| {
        col().w_full().padding(14.0).gap(6.0).radius(10.0).fill(surface(i)).border(1.0, oklch(0.4, 0.02, 260.0))
            .shadow(4.0, 14.0, Color::BLACK.alpha(0.3)).child(body(format!("Card {i}")))
            .child(body("Ordinary body copy that is long enough to be a realistic line of text."))
    });
    background().child(row().w_full().h_full()
        .child(col().w(260.0).h_full().padding(8.0).gap(2.0).children(tabs))
        .child(col().grow(1.0).h_full().padding(20.0).gap(12.0).children(cards)))
}

fn list_row(s: &State, i: usize) -> El {
    row().key(format!("row-{i}")).w_full().h(if i.is_multiple_of(5) { 64.0 } else { 40.0 }).px(12.0).gap(10.0).center_y()
        .child(el().size(16.0, 16.0).pixels(&s.icons[i % s.icons.len()]))
        .child(body(format!("Row {i}: the quick brown fox jumps over the lazy dog")).grow(1.0))
        .child(body(format!("{:02}:{:02}", i / 60 % 24, i % 60)))
}

fn long_list(s: &State, _: &mut Cx<State>) -> El {
    list(col().w_full().children((0..300).map(|i| list_row(s, i))))
}

fn virtual_list(_: &State, _: &mut Cx<State>) -> El {
    list(col().key("rows").w_full().growth(GrowthSpec::default())
        .virtual_rows(10_000, 40.0, |_: &State, i| format!("row-{i}").into(), list_row))
}

/// Icons between labels: the image and glyph textures alternate all the way down.
fn favicons(s: &State, _: &mut Cx<State>) -> El {
    background().padding(12.0).gap(4.0).children((0..24).map(|r| {
        row().w_full().gap(4.0).children((0..12).map(move |c| {
            let i = r * 12 + c;
            row().w(100.0).h(26.0).gap(4.0).center_y().radius(5.0).fill(surface(i + usize::from(i == s.step % 288)))
                .child(el().size(16.0, 16.0).pixels(&s.icons[i % s.icons.len()])).child(body(format!("Site {i}")))
        }))
    }))
}

/// A chip behind each word: instance kinds alternate within one texture.
fn chips(s: &State, _: &mut Cx<State>) -> El {
    background().padding(12.0).gap(3.0).children((0..32).map(|r| {
        row().w_full().gap(4.0).children((0..14).map(move |c| {
            let i = r * 14 + c;
            row().px(5.0).h(20.0).center_y().radius(4.0).fill(surface(i + usize::from(i == s.step % 448))).child(body(format!("token{i}")))
        }))
    }))
}

/// Rounded cards that clip their contents.
fn clips(s: &State, _: &mut Cx<State>) -> El {
    background().padding(12.0).gap(8.0).children((0..12).map(|r| {
        row().w_full().gap(8.0).children((0..10).map(move |c| {
            let i = r * 10 + c;
            el().key(format!("clip-{i}")).size(116.0, 54.0).radius(9.0).clip_rounded(9.0).fill(surface(i))
                .child(el().size(160.0, 30.0).fill(surface(i + s.step % 2 + 3)).child(body(format!("clipped card {i}"))))
        }))
    }))
}

/// A settings page: rounded cards scrolling in a rounded viewport.
fn cards(_: &State, _: &mut Cx<State>) -> El {
    background().padding(8.0).child(el().w_full().h_full().radius(14.0).continuous_corners().clip_rounded(14.0).fill(surface(1)).child(
        el().w_full().h_full().scroll(ScrollSpec { stick_bottom: false }).child(col().w_full().padding(48.0).gap(16.0).children((0..60).map(|i| {
            col().key(format!("card-{i}")).w_full().radius(10.0).clip_rounded(10.0).fill(surface(i + 2))
                .children((0..2).map(move |r| row().w_full().h(44.0).padding(12.0).child(body(format!("Setting {i}.{r}")))))
        }))),
    ))
}

/// Translucent groups, each composited from its own target.
fn fades(s: &State, _: &mut Cx<State>) -> El {
    background().padding(12.0).gap(8.0).children((0..6).map(|r| {
        row().w_full().gap(8.0).children((0..6).map(move |c| {
            let i = r * 6 + c;
            col().key(format!("fade-{i}")).size(196.0, 116.0).radius(9.0).fill(surface(i))
                .opacity(0.4 + ((s.step + i * 7) % 60) as f32 / 120.0)
                .child(body(format!("group {i}"))).child(el().size(80.0, 40.0).fill(surface(i + 4)))
        }))
    }))
}

/// Panels kept as textures while something beside them changes.
fn cached(s: &State, _: &mut Cx<State>) -> El {
    background().padding(12.0).gap(8.0)
        .child(el().size(200.0, 20.0).fill(surface(s.step)))
        .children((0..4).map(|r| row().w_full().gap(8.0).children((0..4).map(move |c| {
            col().key(format!("panel-{r}-{c}")).size(300.0, 170.0).radius(9.0).fill(surface(r * 4 + c)).cache()
                .children((0..8).map(|l| body(format!("cached line {l} of panel {r}.{c}"))))
        }))))
}

fn frosted(s: &State, cx: &mut Cx<State>) -> El {
    el().w_full().h_full().child(long_list(s, cx)).child(
        el().pin(Some(0.0), None, Some(0.0), Some(0.0)).h(60.0).fill(oklch(0.2, 0.02, 260.0).alpha(0.6)).backdrop_blur(20.0),
    )
}

fn springs(s: &State, _: &mut Cx<State>) -> El {
    let side = if s.step.is_multiple_of(2) { 0.0 } else { 40.0 };
    background().padding(20.0).gap(12.0).children((0..6).map(|r| {
        row().w_full().gap(12.0).children((0..8).map(move |c| {
            let i = r * 8 + c;
            col().key(format!("tile-{i}")).size(130.0, 100.0).padding(8.0).radius(10.0).fill(surface(i))
                .offset(side, 0.0).motion(Spring::new(0.45, 0.15)).child(body(format!("Tile {i}")))
        }))
    }))
}

/// Times a frame's render passes. The timestamps are resolved in a submission of their own once
/// the frame is done: Metal samples them when a pass ends, so a resolve encoded with the frame can
/// read them before they are written.
struct GpuClock { queries: wgpu::QuerySet, resolved: wgpu::Buffer, read: wgpu::Buffer, period: f64 }

impl GpuClock {
    fn new(gpu: &Gpu) -> Option<Self> {
        if !gpu.device.features().contains(wgpu::Features::TIMESTAMP_QUERY) { return None; }
        let buffer = |usage| gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("frame matrix clock"), size: 16, usage, mapped_at_creation: false });
        Some(Self {
            queries: gpu.device.create_query_set(&wgpu::QuerySetDescriptor { label: None, ty: wgpu::QueryType::Timestamp, count: 2 }),
            resolved: buffer(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC),
            read: buffer(wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST),
            period: f64::from(gpu.queue.get_timestamp_period()),
        })
    }

    fn writes(&self) -> wgpu::RenderPassTimestampWrites<'_> {
        wgpu::RenderPassTimestampWrites { query_set: &self.queries, beginning_of_pass_write_index: Some(0), end_of_pass_write_index: Some(1) }
    }

    fn ms(&self, gpu: &Gpu) -> f64 {
        wait(gpu);
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        encoder.resolve_query_set(&self.queries, 0..2, &self.resolved, 0);
        encoder.copy_buffer_to_buffer(&self.resolved, 0, &self.read, 0, 16);
        gpu.queue.submit([encoder.finish()]);
        self.read.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        wait(gpu);
        let ticks: [u64; 2] = bytemuck::pod_read_unaligned(&self.read.slice(..).get_mapped_range().expect("mapped above"));
        self.read.unmap();
        ticks[1].saturating_sub(ticks[0]) as f64 * self.period / 1e6
    }
}

fn wait(gpu: &Gpu) { gpu.device.poll(wgpu::PollType::wait_indefinitely()).expect("the GPU finishes the frame"); }

/// Whether `probe` counts instructions and Metal calls here.
const COUNTED: bool = cfg!(target_os = "macos");

/// One workload's metrics in the order printed, None where there is nothing to measure with.
type Metrics = Vec<(String, Option<f64>)>;

/// Adds the median of `values` as `name`, and their mean, 95th percentile and maximum beside it.
fn spread(out: &mut Metrics, name: &str, mut values: Vec<f64>) {
    values.sort_by(f64::total_cmp);
    let at = |q: f64| values.get(((values.len().max(1) - 1) as f64 * q).round() as usize).copied();
    let mean = (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64);
    for (suffix, value) in [("", at(0.5)), ("_mean", mean), ("_p95", at(0.95)), ("_max", at(1.0))] {
        out.push((format!("{name}{suffix}"), value));
    }
}

const STEPS: [&str; 4] = ["update", "prepare", "encode", "submit"];
const COUNTS: [&str; 7] = ["passes", "draws", "pipelines", "buffers", "textures", "scissors", "blits"];

fn calls() -> [u64; 7] {
    let ([_, passes, blits, ..], [draws, pipelines, buffers, textures, scissors]) = (probe::metal_counts(), probe::encoder_counts());
    [passes, draws, pipelines, buffers, textures, scissors, blits]
}

fn runtime(w: &Workload) -> Runtime<State> {
    // More icons than the frame has at once, in sizes that differ, as sites' own do.
    let icons = (0..32u32).map(|i| {
        let side = [16, 32, 48][i as usize % 3];
        Pixels::from_rgba(side, side, (0..side * side).flat_map(|p| [(p * 7 + i * 40) as u8, (i * 23) as u8, (p / side * 5) as u8, 255]).collect::<Vec<_>>())
    }).collect();
    let mut rt = Runtime::new(State { step: 0, icons }, w.view, SIZE, Env::new(true, SCALE));
    rt.set_srgb_blend(true);
    rt
}

fn run(gpu: &Gpu, w: &Workload, frames: usize) -> (Metrics, u64) {
    let size = ((SIZE.0 * SCALE) as u32, (SIZE.1 * SCALE) as u32);
    let target = Offscreen::new(&gpu.device, size.0, size.1);
    let clock = GpuClock::new(gpu);
    let (mut rt, mut renderer) = (runtime(w), Renderer::new(&gpu.device, OFFSCREEN_FORMAT));
    let mut steps: [Vec<f64>; 4] = Default::default();
    let (mut cpu, mut gpu_ms, mut allocs) = (Vec::new(), Vec::new(), Vec::new());
    let mut counted = [0; 7];
    for frame in 0..WARMUP + frames {
        let (alloc0, cpu0, calls0) = (procwatch::alloc::thread_allocations(), elaris_ui::thread_cpu_ms(), calls());
        let mut marks = [0; 5];
        marks[0] = probe::thread_counts()[0];
        (w.step)(&mut rt, frame);
        rt.frame(DT);
        marks[1] = probe::thread_counts()[0];
        renderer.upload_images(&gpu.device, &gpu.queue, &mut rt.images);
        renderer.set_fade_stops(rt.fade_stops());
        renderer.prepare(&gpu.device, &gpu.queue, &mut rt.text.atlas, &rt.instances, size);
        marks[2] = probe::thread_counts()[0];
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        renderer.draw_timed(&mut encoder, &target.view, rt.clear_color(), clock.as_ref().map(GpuClock::writes));
        marks[3] = probe::thread_counts()[0];
        renderer.submit(&gpu.queue, encoder);
        marks[4] = probe::thread_counts()[0];
        let spent = elaris_ui::thread_cpu_ms() - cpu0;
        let (made, after) = (procwatch::alloc::thread_allocations() - alloc0, calls());
        let gpu_frame = clock.as_ref().map(|c| c.ms(gpu));
        if clock.is_none() { wait(gpu); }
        if frame < WARMUP { continue; }
        for (step, pair) in steps.iter_mut().zip(marks.windows(2)).filter(|_| COUNTED) { step.push((pair[1] - pair[0]) as f64 / 1e3); }
        cpu.push(spent);
        gpu_ms.extend(gpu_frame);
        allocs.push(made as f64);
        for (total, (a, b)) in counted.iter_mut().zip(after.iter().zip(calls0)) { *total += a - b; }
    }
    let mut out = Vec::new();
    for (name, values) in STEPS.into_iter().zip(steps).chain([("cpu_ms", cpu), ("gpu_ms", gpu_ms), ("allocs", allocs)]) {
        spread(&mut out, name, values);
    }
    out.push(("instances".into(), Some(rt.instances.len() as f64)));
    out.extend(COUNTS.into_iter().zip(counted).map(|(name, n)| (name.into(), COUNTED.then_some(n as f64 / frames as f64))));
    (out, pixels(gpu, w, &target, WARMUP + frames))
}

/// Draws the workload again from the start and hashes frames of it.
fn pixels(gpu: &Gpu, w: &Workload, target: &Offscreen, frames: usize) -> u64 {
    let (mut rt, mut renderer) = (runtime(w), Renderer::new(&gpu.device, OFFSCREEN_FORMAT));
    let mut hash = DefaultHasher::new();
    let every = (frames / HASHED).max(1);
    for frame in 0..frames {
        (w.step)(&mut rt, frame);
        rt.frame(DT);
        renderer.render_runtime_to_offscreen(&gpu.device, &gpu.queue, target, &mut rt);
        if (frame + 1).is_multiple_of(every) { hash.write(&target.read(&gpu.device)); } else { wait(gpu); }
    }
    hash.finish()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let value = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let frames = value("--frames").map_or(240, |n| n.parse().expect("--frames N"));
    assert!(frames > 0, "--frames must be at least 1");
    let only = value("--only");
    let json = args.iter().any(|a| a == "--json");
    if cfg!(debug_assertions) { eprintln!("frame_matrix: debug build; measure a --release build"); }
    probe::count_metal();
    let gpu = Gpu::headless();
    let info = gpu.adapter.get_info();
    if !json { println!("{} · {:?} · {}x{} at {SCALE}x · {frames} frames", info.name, info.backend, SIZE.0, SIZE.1); }
    for w in WORKLOADS.iter().filter(|w| only.as_ref().is_none_or(|o| o == w.name)) {
        let (metrics, pixels) = run(&gpu, w, frames);
        if json {
            let metrics: serde_json::Map<String, serde_json::Value> = metrics.into_iter().map(|(k, v)| (k, v.into())).collect();
            println!("{}", serde_json::json!({ "workload": w.name, "pixels": format!("{pixels:016x}"), "metrics": metrics }));
        } else {
            let line: Vec<String> = metrics.iter().map(|(k, v)| {
                v.map_or(format!("{k}=n/a"), |v| format!("{k}={}", (v * 1000.0).round() / 1000.0))
            }).collect();
            println!("{:<14} {} pixels={pixels:016x}", w.name, line.join(" "));
        }
    }
}
