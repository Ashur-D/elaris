//! Bounded, opt-in runtime frame diagnostics for native windows.
//!
//! The recorder keeps value-only snapshots: 600 records per window, at most 16 windows. Each
//! history reserves `600 * size_of::<Option<FrameRecord>>()` bytes once; frame insertion does not
//! allocate. The exact reserved ring-buffer byte count is available through
//! [`frame_record_size_bytes`].

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use super::live_log::{self, Frame};
pub use super::invalidation::RedrawReason;

mod capture;
mod recorder;
mod statistics;

use capture::capture_json;
#[cfg(test)]
use recorder::frame_record;
use statistics::{invalidation_statistics_for, statistics_for};

/// Number of most recent drawn frames retained for each window.
pub const FRAME_CAPACITY: usize = 600;
/// Maximum windows whose histories are retained by one app recorder.
pub const WINDOW_CAPACITY: usize = 16;
const PERCENTILES: [f64; 2] = [0.95, 0.99];

/// Per-frame redraw requests retained as fixed-size counters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct InvalidationSummary {
    /// Number of redraw requests accumulated since the previous recorded frame.
    pub total_requests: u32,
    /// Requests made while the redraw state was already painting and deferred to its end.
    pub coalesced_requests: u32,
    /// Requests classified as layout invalidations.
    pub layout_requests: u32,
    /// Requests classified as paint invalidations.
    pub paint_requests: u32,
    /// Requests caused by external native/webview surfaces.
    pub external_surface_requests: u32,
    /// Number of requests per [`RedrawReason`], in the order returned by `RedrawReason::name`'s
    /// corresponding variants. Counts saturate at `u16::MAX` per frame.
    pub requests_by_reason: [u16; 14],
}

impl InvalidationSummary {
    pub(crate) fn record(&mut self, reason: RedrawReason, coalesced: bool) {
        self.total_requests = self.total_requests.saturating_add(1);
        let count = &mut self.requests_by_reason[reason.index()];
        *count = count.saturating_add(1);
        self.coalesced_requests = self.coalesced_requests.saturating_add(u32::from(coalesced));
        match reason {
            RedrawReason::InitialWindow | RedrawReason::WindowResize | RedrawReason::LayoutInvalidation => {
                self.layout_requests = self.layout_requests.saturating_add(1);
                self.paint_requests = self.paint_requests.saturating_add(1);
            }
            RedrawReason::PointerInput | RedrawReason::KeyboardInput | RedrawReason::ReactiveState
            | RedrawReason::Animation | RedrawReason::PaintInvalidation | RedrawReason::ThemeChange
            | RedrawReason::OverlayUpdate | RedrawReason::ExplicitRequest | RedrawReason::PlatformRequest => {
                self.paint_requests = self.paint_requests.saturating_add(1);
            }
            RedrawReason::ExternalSurfaceUpdate => self.external_surface_requests = self.external_surface_requests.saturating_add(1),
            RedrawReason::Unclassified => {}
        }
    }

    pub(crate) fn merge(&mut self, other: Self) {
        self.total_requests = self.total_requests.saturating_add(other.total_requests);
        self.coalesced_requests = self.coalesced_requests.saturating_add(other.coalesced_requests);
        self.layout_requests = self.layout_requests.saturating_add(other.layout_requests);
        self.paint_requests = self.paint_requests.saturating_add(other.paint_requests);
        self.external_surface_requests = self.external_surface_requests.saturating_add(other.external_surface_requests);
        for (left, right) in self.requests_by_reason.iter_mut().zip(other.requests_by_reason) {
            *left = left.saturating_add(right);
        }
    }

    /// Whether at least one request had this cause.
    pub fn contains(&self, reason: RedrawReason) -> bool { self.requests_by_reason[reason.index()] > 0 }

    /// Number of requests attributed to this cause in the frame.
    pub fn requests_for(&self, reason: RedrawReason) -> u16 { self.requests_by_reason[reason.index()] }

    /// Number of distinct causes represented by this frame.
    pub fn distinct_causes(&self) -> u32 { self.requests_by_reason.iter().filter(|count| **count > 0).count() as u32 }
}

/// Redraw causes moved from a window's pending requests into one frame attempt.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct InvalidationBatch {
    pub(crate) summary: InvalidationSummary,
    pub(crate) requested_at: Option<crate::time::Instant>,
}

impl InvalidationBatch {
    pub(crate) fn merge(&mut self, other: Self) {
        self.summary.merge(other.summary);
        self.requested_at = match (self.requested_at, other.requested_at) {
            (Some(left), Some(right)) => Some(left.min(right)),
            (left, right) => left.or(right),
        };
    }
}

/// Animation work associated with one recorded frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct AnimationMeasurements {
    /// Active animation tracks after the runtime update. Tracks, not visual interactions.
    pub active_tracks: u32,
    /// New tracks started during this frame.
    pub tracks_started: u32,
    /// Existing tracks retargeted during this frame.
    pub tracks_retargeted: u32,
    /// Tracks that settled during this frame.
    pub tracks_completed: u32,
    /// Active tracks ended by a direct set or node removal during this frame.
    pub tracks_cancelled: u32,
    /// Fixed-size source counters, indexed by [`elaris_ui_motion::MotionSource::id`].
    pub sources: [AnimationSourceMeasurements; elaris_ui_motion::MotionSource::COUNT],
    /// Time spent sampling animation tracks, excluding layout and paint.
    pub update: Option<StageTiming>,
}

/// Lifecycle and visibility counts for one static animation source.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct AnimationSourceMeasurements {
    /// Tracks first scheduled during this frame.
    pub tracks_started: u16,
    /// Existing tracks retargeted during this frame.
    pub tracks_retargeted: u16,
    /// Tracks that settled during this frame.
    pub tracks_completed: u16,
    /// Tracks cancelled or removed during this frame.
    pub tracks_cancelled: u16,
    /// Active tracks after the animation update.
    pub active_tracks: u16,
    /// Active tracks whose owning node was not painted in this frame.
    pub hidden_active_tracks: u16,
}

/// How actual display feedback compares with the requested presentation target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PresentationClassification {
    /// Presented at or before the requested target.
    OnTime,
    /// Presented after the target but less than one refresh interval later.
    LateWithinRefresh,
    /// Presented at least one full refresh interval after the target.
    LateOneOrMoreRefreshes,
}

/// Stable numeric identity for a window within one recorder's lifetime.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WindowId(u64);

impl WindowId {
    /// This identifier's numeric value. It contains no window title or browser data.
    pub fn value(self) -> u64 { self.0 }
}

/// Sequence number for one drawn frame within a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FrameId(u64);

impl FrameId {
    /// This frame's sequence number within its window.
    pub fn value(self) -> u64 { self.0 }

    pub(crate) fn from_value(value: u64) -> Self { Self(value) }
}

/// Internal association key for delayed GPU results. Window IDs never repeat during a recorder's
/// lifetime, and the generation changes whenever recording is reset or restarted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct GpuFrameKey {
    window_id: WindowId,
    frame_id: FrameId,
    generation: u64,
}

/// Nanoseconds on the process's monotonic clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FrameTimestamp(u64);

impl FrameTimestamp {
    /// Nanoseconds since the monotonic clock's platform-defined origin.
    pub fn as_nanos(self) -> u64 { self.0 }

    fn from_instant(at: crate::time::Instant) -> Self {
        let now = crate::time::now();
        let wall = crate::frame::host_clock::now_ns();
        let delta = if at >= now { at.duration_since(now) } else { now.duration_since(at) };
        let delta_ns = delta.as_nanos().min(u128::from(u64::MAX)) as u64;
        Self(if at >= now { wall.saturating_add(delta_ns) } else { wall.saturating_sub(delta_ns) })
    }
}

/// Wall and UI-thread CPU time for one measured pipeline stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct StageTiming {
    /// Monotonic wall time inside the stage.
    pub wall: Duration,
    /// Time spent executing on the UI thread, when the platform CPU clock is available.
    pub cpu: Option<Duration>,
}

/// Timings for the existing Elaris UI runtime phases.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct PipelineTimings {
    /// App view function.
    pub view: Option<StageTiming>,
    /// Tree commit, including nested view and layout work.
    pub commit: Option<StageTiming>,
    /// Layout, including nested text measurement.
    pub layout: Option<StageTiming>,
    /// Text shaping.
    pub text: Option<StageTiming>,
    /// Paint and scene/instance construction.
    pub paint: Option<StageTiming>,
    /// Apply committed layout, scroll, focus and motion state.
    pub apply: Option<StageTiming>,
    /// Alias of `AnimationMeasurements::update`, excluded from other pipeline totals.
    pub animation_update: Option<StageTiming>,
}

/// CPU and wall intervals around the framework's frame work.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct CpuFrameTimings {
    /// Entry to completed CPU presentation path. This is wall time, not GPU execution time.
    pub total_wall: Option<Duration>,
    /// UI-thread CPU time over the same interval, when supported.
    pub total_cpu: Option<Duration>,
    /// Timer prebuild before drawable acquisition.
    pub prebuild: Option<Duration>,
    /// Drawable acquisition wall interval.
    pub acquire: Option<Duration>,
    /// Runtime update and build interval.
    pub update: Option<Duration>,
    /// Upload and rendering resource preparation.
    pub render_prepare: Option<Duration>,
    /// CPU encoding interval.
    pub encode: Option<Duration>,
    /// CPU submission interval up to the queue submission boundary; not GPU execution time.
    pub gpu_submit: Option<Duration>,
    /// CPU presentation and post-present path interval.
    pub present_path: Option<Duration>,
    /// Interval between drawn frame starts. Intentional idle time is not a missed frame.
    pub frame_interval: Option<Duration>,
    /// Time from the earliest recorded redraw request to CPU processing start.
    pub request_to_processing: Option<Duration>,
}

/// Counters the UI runtime already exposes at the end of a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct RenderingCounters {
    /// Nodes in the runtime tree.
    pub nodes: u32,
    /// Text runs shaped in the runtime.
    pub shaped: u32,
    /// Render instances in the prepared scene.
    pub instances: u32,
    /// Whether the runtime reported an active animation.
    pub animating: bool,
}

/// Frame target and presentation timestamps, where platform feedback exists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct PresentationInfo {
    /// Requested display-link target, when one paced this frame.
    pub target: Option<FrameTimestamp>,
    /// Completion of the CPU present path, not the display scanout timestamp.
    pub cpu_completed: Option<FrameTimestamp>,
    /// Actual display presentation feedback, when the platform reports it.
    pub presented: Option<FrameTimestamp>,
    /// Signed actual presentation offset from the target, in nanoseconds.
    pub offset_from_target_ns: Option<i64>,
    /// Interval from the previous available presentation on this window.
    pub observed_interval: Option<Duration>,
    /// Classification is absent when target, refresh interval, or feedback is unavailable.
    pub classification: Option<PresentationClassification>,
    /// `Some(true)` only when actual presentation feedback is at least one refresh interval late.
    pub missed_deadline: Option<bool>,
}

/// One immutable-value record for a successfully drawn frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct FrameRecord {
    /// Window this record belongs to.
    pub window_id: WindowId,
    /// Per-window frame sequence.
    pub frame_id: FrameId,
    /// Internal capture epoch used to keep rates from bridging pause and resume gaps.
    recording_generation: u64,
    /// Monotonic time at frame entry.
    pub started: FrameTimestamp,
    /// Monotonic time at the end of the CPU presentation path.
    pub completed: FrameTimestamp,
    /// CPU and wall intervals.
    pub timings: CpuFrameTimings,
    /// Asynchronous main render pass duration, unavailable when the backend cannot measure it.
    pub gpu_render_pass: Option<Duration>,
    /// Asynchronous GPU command-buffer span, unavailable when encoder timestamps are unsupported.
    pub gpu_execution: Option<Duration>,
    /// Per-window isolated layer-target pool state, captured while recording.
    pub layer_targets: Option<LayerTargetStatistics>,
    /// Existing runtime pipeline phases.
    pub stages: PipelineTimings,
    /// Available rendering counters.
    pub counters: RenderingCounters,
    /// Redraw requests associated with this frame.
    pub invalidations: InvalidationSummary,
    /// Animation activity and independent track-sampling cost.
    pub animations: AnimationMeasurements,
    /// Refresh interval for the window's display, when the platform reports its rate.
    pub refresh_interval: Option<Duration>,
    /// Requested and actual presentation data.
    pub presentation: PresentationInfo,
    /// Whether total CPU time alone exceeded one refresh interval. This does not imply a missed
    /// display deadline; only actual presentation feedback can set that field.
    pub cpu_over_budget: Option<bool>,
}

/// Metrics for which the recorder can calculate rolling statistics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Metric {
    TotalWall,
    TotalCpu,
    FrameInterval,
    RequestToProcessing,
    PresentationInterval,
    AnimationUpdate,
    AnimationUpdateCpu,
    TotalCpuAnimating,
    TotalCpuIdle,
    FrameIntervalAnimating,
    FrameIntervalIdle,
    Update,
    Acquire,
    View,
    ViewCpu,
    Commit,
    CommitCpu,
    Layout,
    LayoutCpu,
    Text,
    TextCpu,
    Paint,
    PaintCpu,
    Apply,
    ApplyCpu,
    RenderPrepare,
    Encode,
    GpuSubmit,
    PresentPath,
    GpuRenderPass,
    GpuExecution,
}

impl Metric {
    fn name(self) -> &'static str {
        match self {
            Self::TotalWall => "total_ms",
            Self::TotalCpu => "cpu_ms",
            Self::FrameInterval => "frame_interval_ms",
            Self::RequestToProcessing => "request_to_processing_ms",
            Self::PresentationInterval => "presentation_interval_ms",
            Self::AnimationUpdate => "animation_update_ms",
            Self::AnimationUpdateCpu => "animation_update_cpu_ms",
            Self::TotalCpuAnimating => "cpu_animating_ms",
            Self::TotalCpuIdle => "cpu_idle_ms",
            Self::FrameIntervalAnimating => "frame_interval_animating_ms",
            Self::FrameIntervalIdle => "frame_interval_idle_ms",
            Self::Update => "update_ms",
            Self::Acquire => "acquire_ms",
            Self::View => "view_ms",
            Self::ViewCpu => "view_cpu_ms",
            Self::Commit => "commit_ms",
            Self::CommitCpu => "commit_cpu_ms",
            Self::Layout => "layout_ms",
            Self::LayoutCpu => "layout_cpu_ms",
            Self::Text => "text_ms",
            Self::TextCpu => "text_cpu_ms",
            Self::Paint => "paint_ms",
            Self::PaintCpu => "paint_cpu_ms",
            Self::Apply => "apply_ms",
            Self::ApplyCpu => "apply_cpu_ms",
            Self::RenderPrepare => "render_prepare_ms",
            Self::Encode => "encode_ms",
            Self::GpuSubmit => "submit_ms",
            Self::PresentPath => "present_ms",
            Self::GpuRenderPass => "gpu_render_pass_ms",
            Self::GpuExecution => "gpu_execution_ms",
        }
    }

    fn value(self, frame: &FrameRecord) -> Option<f64> {
        let duration = match self {
            Self::TotalWall => frame.timings.total_wall,
            Self::TotalCpu => frame.timings.total_cpu,
            Self::FrameInterval => frame.timings.frame_interval,
            Self::RequestToProcessing => frame.timings.request_to_processing,
            Self::PresentationInterval => frame.presentation.observed_interval,
            Self::AnimationUpdate => frame.animations.update.map(|stage| stage.wall),
            Self::AnimationUpdateCpu => frame.animations.update.and_then(|stage| stage.cpu),
            Self::TotalCpuAnimating => if frame.animations.active_tracks > 0 { frame.timings.total_cpu } else { None },
            Self::TotalCpuIdle => if frame.animations.active_tracks == 0 { frame.timings.total_cpu } else { None },
            Self::FrameIntervalAnimating => if frame.animations.active_tracks > 0 { frame.timings.frame_interval } else { None },
            Self::FrameIntervalIdle => if frame.animations.active_tracks == 0 { frame.timings.frame_interval } else { None },
            Self::Update => frame.timings.update,
            Self::Acquire => frame.timings.acquire,
            Self::View => frame.stages.view.map(|stage| stage.wall),
            Self::ViewCpu => frame.stages.view.and_then(|stage| stage.cpu),
            Self::Commit => frame.stages.commit.map(|stage| stage.wall),
            Self::CommitCpu => frame.stages.commit.and_then(|stage| stage.cpu),
            Self::Layout => frame.stages.layout.map(|stage| stage.wall),
            Self::LayoutCpu => frame.stages.layout.and_then(|stage| stage.cpu),
            Self::Text => frame.stages.text.map(|stage| stage.wall),
            Self::TextCpu => frame.stages.text.and_then(|stage| stage.cpu),
            Self::Paint => frame.stages.paint.map(|stage| stage.wall),
            Self::PaintCpu => frame.stages.paint.and_then(|stage| stage.cpu),
            Self::Apply => frame.stages.apply.map(|stage| stage.wall),
            Self::ApplyCpu => frame.stages.apply.and_then(|stage| stage.cpu),
            Self::RenderPrepare => frame.timings.render_prepare,
            Self::Encode => frame.timings.encode,
            Self::GpuSubmit => frame.timings.gpu_submit,
            Self::PresentPath => frame.timings.present_path,
            Self::GpuRenderPass => frame.gpu_render_pass,
            Self::GpuExecution => frame.gpu_execution,
        }?;
        Some(duration.as_secs_f64() * 1000.0)
    }
}

/// Distribution over recent available samples. Values are milliseconds; p95/p99 use nearest rank.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct MetricStatistics {
    pub metric: Metric,
    pub sample_count: usize,
    pub mean_ms: Option<f64>,
    pub median_ms: Option<f64>,
    pub minimum_ms: Option<f64>,
    pub maximum_ms: Option<f64>,
    /// Nearest-rank percentile: sorted sample at `ceil(q * n) - 1`.
    pub p95_ms: Option<f64>,
    /// Nearest-rank percentile: sorted sample at `ceil(q * n) - 1`.
    pub p99_ms: Option<f64>,
}

/// Recent frames and statistics for one window.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct WindowSnapshot {
    pub window_id: WindowId,
    pub frames: Vec<FrameRecord>,
    pub statistics: Vec<MetricStatistics>,
    /// Bounded aggregates over the retained invalidation and animation frames.
    pub invalidation_statistics: InvalidationStatistics,
    /// Reserved bytes for this window's fixed-capacity frame slots.
    pub retained_frame_bytes: usize,
}

/// Current resources tracked by the shared wgpu device. Byte totals are backend allocation
/// counters and do not describe physical GPU residency or externally owned Ladybird surfaces.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct GpuResourceCounts {
    pub textures: u64,
    pub buffers: u64,
    pub render_pipelines: u64,
    pub compute_pipelines: u64,
    pub memory_allocations: u64,
    pub estimated_tracked_bytes: u64,
}

/// Shared-device resource observations for the current capture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct GpuResourceStatistics {
    /// `None` before a sample, `Some(false)` when the backend counters are unavailable.
    pub supported: Option<bool>,
    /// Whether the backend reports tracked texture and buffer allocation bytes.
    pub estimated_bytes_supported: Option<bool>,
    /// Whether the backend reports the number of underlying GPU memory allocations.
    pub memory_allocation_count_supported: Option<bool>,
    pub current: Option<GpuResourceCounts>,
    pub peak: Option<GpuResourceCounts>,
    /// Net increases observed between captured frame samples; short-lived churn between samples
    /// is not included because wgpu exposes live counts rather than cumulative event counters.
    pub sampled_allocations: GpuResourceCounts,
    pub sampled_releases: GpuResourceCounts,
    pub sample_count: u64,
}

/// One shared-device resource sample and the backend's per-counter capabilities.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct GpuResourceSample {
    pub(crate) counts: GpuResourceCounts,
    pub(crate) estimated_bytes_supported: bool,
    pub(crate) memory_allocation_count_supported: bool,
}

/// Per-window renderer layer-target pool metrics. These targets are owned by the Elaris renderer;
/// this excludes shared atlases and externally owned Ladybird surfaces.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct LayerTargetStatistics {
    /// Live targets in active, retained, and spare reuse pools.
    pub live_targets: u64,
    /// Estimated bytes in those targets, including their blur and shader scratch textures.
    pub estimated_tracked_bytes: u64,
    /// Highest live-target count observed in this recording generation for this window.
    pub peak_live_targets: u64,
    /// Highest estimated live-target bytes observed in this recording generation for this window.
    pub peak_estimated_tracked_bytes: u64,
    /// Cumulative target allocations over the renderer's lifetime.
    pub allocations: u64,
    /// Cumulative targets released over the renderer's lifetime.
    pub releases: u64,
    /// Cumulative targets reused from the retained and spare pools.
    pub reuses: u64,
    /// Target allocations since the previous captured frame; unavailable for the baseline frame.
    pub allocations_since_previous_frame: Option<u64>,
    /// Target releases since the previous captured frame; unavailable for the baseline frame.
    pub releases_since_previous_frame: Option<u64>,
    /// Target reuses since the previous captured frame; unavailable for the baseline frame.
    pub reuses_since_previous_frame: Option<u64>,
}

/// Measurements collected alongside a completed UI frame before it enters the bounded history.
#[derive(Clone, Copy, Default)]
pub(crate) struct FrameCaptureMetadata {
    pub(crate) present_returned: Option<live_log::Stamp>,
    pub(crate) target: Option<crate::time::Instant>,
    pub(crate) refresh_hz: Option<f64>,
    pub(crate) layer_targets: Option<LayerTargetStatistics>,
}

/// Count and frequency summaries over the retained window history.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct InvalidationStatistics {
    pub total_requests: u64,
    pub coalesced_requests: u64,
    pub layout_requests: u64,
    pub paint_requests: u64,
    pub external_surface_requests: u64,
    pub redraw_requests_per_second: Option<f64>,
    pub frames_with_active_tracks: u64,
    pub frames_without_active_tracks: u64,
    pub requests_on_frames_with_active_tracks: u64,
    pub requests_on_frames_without_active_tracks: u64,
    /// Drawn frames per second across samples marked as actively animating.
    pub rendered_frames_per_second_during_animation: Option<f64>,
    pub causes: Vec<RedrawCauseStatistics>,
}

/// Request frequency for one bounded redraw cause.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct RedrawCauseStatistics {
    pub reason: RedrawReason,
    pub requests: u64,
    pub frames: u64,
    pub requests_per_second: Option<f64>,
}

/// Consistent snapshot of every tracked window.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct PerformanceSnapshot {
    /// Monotonic revision used by low-frequency readers to skip unchanged history copies.
    pub snapshot_revision: u64,
    /// Application build revision supplied by the embedding application when available.
    pub build_revision: Option<&'static str>,
    /// Backend name reported by the active wgpu device when GPU diagnostics are enabled.
    pub rendering_backend: Option<&'static str>,
    /// Whether this renderer's wgpu device advertises asynchronous timestamp queries.
    pub gpu_timing_supported: Option<bool>,
    /// Whether this renderer's wgpu device supports timestamps around command-buffer work.
    pub gpu_execution_timing_supported: Option<bool>,
    pub windows: Vec<WindowSnapshot>,
    /// Reserved bytes occupied by the frame slots across all tracked windows.
    pub retained_frame_bytes: usize,
    /// Aggregate counters for the app's shared wgpu device.
    pub gpu_resources: GpuResourceStatistics,
    /// Whether GPU timing and resource sampling were enabled in this capture.
    pub gpu_diagnostics_enabled: bool,
}

#[derive(Default)]
struct WindowHistory {
    slots: Vec<Option<FrameRecord>>,
    next_slot: usize,
    len: usize,
    last_started: Option<FrameTimestamp>,
    last_recording_generation: Option<u64>,
    last_layer_targets: Option<LayerTargetStatistics>,
    layer_target_peak: Option<(u64, u64)>,
    last_used: u64,
}

impl WindowHistory {
    fn new() -> Self {
        Self { slots: (0..FRAME_CAPACITY).map(|_| None).collect(), ..Self::default() }
    }

    fn push(&mut self, mut frame: FrameRecord) {
        let same_generation = self.last_recording_generation == Some(frame.recording_generation);
        if !same_generation {
            self.layer_target_peak = None;
        }
        frame.timings.frame_interval = if same_generation {
            self.last_started.map(|previous| Duration::from_nanos(frame.started.0.saturating_sub(previous.0)))
        } else {
            None
        };
        if let Some(sample) = frame.layer_targets.as_mut() {
            let previous = same_generation.then_some(self.last_layer_targets).flatten();
            let (peak_targets, peak_bytes) = self.layer_target_peak.unwrap_or_default();
            sample.peak_live_targets = peak_targets.max(sample.live_targets);
            sample.peak_estimated_tracked_bytes = peak_bytes.max(sample.estimated_tracked_bytes);
            self.layer_target_peak = Some((sample.peak_live_targets, sample.peak_estimated_tracked_bytes));
            sample.allocations_since_previous_frame = previous.map(|old| sample.allocations.saturating_sub(old.allocations));
            sample.releases_since_previous_frame = previous.map(|old| sample.releases.saturating_sub(old.releases));
            sample.reuses_since_previous_frame = previous.map(|old| sample.reuses.saturating_sub(old.reuses));
            self.last_layer_targets = Some(*sample);
        } else {
            self.last_layer_targets = None;
        }
        self.last_started = Some(frame.started);
        self.last_recording_generation = Some(frame.recording_generation);
        self.slots[self.next_slot] = Some(frame);
        self.next_slot = (self.next_slot + 1) % FRAME_CAPACITY;
        self.len = (self.len + 1).min(FRAME_CAPACITY);
    }

    fn frames(&self) -> Vec<FrameRecord> {
        let start = (self.next_slot + FRAME_CAPACITY - self.len) % FRAME_CAPACITY;
        (0..self.len)
            .filter_map(|offset| self.slots[(start + offset) % FRAME_CAPACITY])
            .collect()
    }

    fn latest_frame_id(&self) -> Option<FrameId> {
        if self.len == 0 { return None; }
        let last = (self.next_slot + FRAME_CAPACITY - 1) % FRAME_CAPACITY;
        self.slots[last].map(|frame| frame.frame_id)
    }

    fn update_presentation(&mut self, id: FrameId, presented: Option<FrameTimestamp>) -> bool {
        let previous = presented.and_then(|presented| self.slots.iter().flatten()
            .filter(|frame| frame.frame_id != id)
            .filter_map(|frame| frame.presentation.presented)
            .filter(|at| *at < presented)
            .max());
        if let Some(frame) = self.slots.iter_mut().flatten().find(|frame| frame.frame_id == id) {
            frame.presentation.presented = presented;
            frame.presentation.observed_interval = presented.zip(previous).map(|(at, before)| {
                Duration::from_nanos(at.0.saturating_sub(before.0))
            });
            let offset = presented.zip(frame.presentation.target).map(|(at, target)| signed_offset_ns(at, target));
            frame.presentation.offset_from_target_ns = offset;
            frame.presentation.classification = match (offset, frame.refresh_interval) {
                (Some(offset), Some(_interval)) if offset <= 0 => Some(PresentationClassification::OnTime),
                (Some(offset), Some(interval)) if (offset as u64) < interval.as_nanos().min(u128::from(u64::MAX)) as u64 => {
                    Some(PresentationClassification::LateWithinRefresh)
                }
                (Some(_), Some(_)) => Some(PresentationClassification::LateOneOrMoreRefreshes),
                _ => None,
            };
            frame.presentation.missed_deadline = frame.presentation.classification.map(|classification| {
                classification == PresentationClassification::LateOneOrMoreRefreshes
            });
            true
        } else {
            false
        }
    }

    fn update_gpu_timing(&mut self, id: FrameId, timing: elaris_ui_media::native_surface::GpuTimingResult) -> bool {
        if let Some(frame) = self.slots.iter_mut().flatten().find(|frame| frame.frame_id == id) {
            frame.gpu_render_pass = timing.render_pass.or(frame.gpu_render_pass);
            frame.gpu_execution = timing.command_buffer.or(frame.gpu_execution);
            true
        } else {
            false
        }
    }
}

fn positive_delta(current: GpuResourceCounts, previous: GpuResourceCounts) -> GpuResourceCounts {
    GpuResourceCounts {
        textures: current.textures.saturating_sub(previous.textures),
        buffers: current.buffers.saturating_sub(previous.buffers),
        render_pipelines: current.render_pipelines.saturating_sub(previous.render_pipelines),
        compute_pipelines: current.compute_pipelines.saturating_sub(previous.compute_pipelines),
        memory_allocations: current.memory_allocations.saturating_sub(previous.memory_allocations),
        estimated_tracked_bytes: current.estimated_tracked_bytes.saturating_sub(previous.estimated_tracked_bytes),
    }
}

fn add_counts(total: &mut GpuResourceCounts, delta: GpuResourceCounts) {
    total.textures = total.textures.saturating_add(delta.textures);
    total.buffers = total.buffers.saturating_add(delta.buffers);
    total.render_pipelines = total.render_pipelines.saturating_add(delta.render_pipelines);
    total.compute_pipelines = total.compute_pipelines.saturating_add(delta.compute_pipelines);
    total.memory_allocations = total.memory_allocations.saturating_add(delta.memory_allocations);
    total.estimated_tracked_bytes = total.estimated_tracked_bytes.saturating_add(delta.estimated_tracked_bytes);
}

fn max_counts(left: GpuResourceCounts, right: GpuResourceCounts) -> GpuResourceCounts {
    GpuResourceCounts {
        textures: left.textures.max(right.textures),
        buffers: left.buffers.max(right.buffers),
        render_pipelines: left.render_pipelines.max(right.render_pipelines),
        compute_pipelines: left.compute_pipelines.max(right.compute_pipelines),
        memory_allocations: left.memory_allocations.max(right.memory_allocations),
        estimated_tracked_bytes: left.estimated_tracked_bytes.max(right.estimated_tracked_bytes),
    }
}

fn signed_offset_ns(actual: FrameTimestamp, target: FrameTimestamp) -> i64 {
    if actual.0 >= target.0 {
        actual.0.saturating_sub(target.0).min(i64::MAX as u64) as i64
    } else {
        -(target.0.saturating_sub(actual.0).min(i64::MAX as u64) as i64)
    }
}

#[derive(Default)]
struct RecorderState {
    active_windows: HashMap<String, WindowId>,
    histories: HashMap<WindowId, WindowHistory>,
    next_window_id: u64,
    tick: u64,
    build_revision: Option<&'static str>,
    rendering_backend: Option<&'static str>,
    gpu_resources: GpuResourceStatistics,
    gpu_resource_previous: Option<GpuResourceCounts>,
    gpu_resource_generation: Option<u64>,
    gpu_pending_results: HashMap<GpuFrameKey, elaris_ui_media::native_surface::GpuTimingResult>,
    gpu_timing_supported: Option<bool>,
    gpu_execution_timing_supported: Option<bool>,
    snapshot_revision: u64,
}

/// GPU completion callbacks can beat CPU frame-record insertion, but the query pool itself is
/// bounded to eight pending measurements. Keep the small race buffer within the same bound.
const MAX_PENDING_GPU_RESULTS: usize = 8;

impl RecorderState {
    fn mark_changed(&mut self) {
        self.snapshot_revision = self.snapshot_revision.wrapping_add(1);
    }

    fn window_id(&mut self, window_key: &str) -> Option<WindowId> {
        if let Some(id) = self.active_windows.get(window_key) {
            return Some(*id);
        }
        if self.histories.len() == WINDOW_CAPACITY
            && let Some(oldest) = self.histories.iter().min_by_key(|(_, history)| history.last_used).map(|(&id, _)| id)
        {
            self.histories.remove(&oldest);
            self.active_windows.retain(|_, id| *id != oldest);
            self.gpu_pending_results.retain(|key, _| key.window_id != oldest);
        }
        self.next_window_id = self.next_window_id.checked_add(1)?;
        let id = WindowId(self.next_window_id);
        self.active_windows.insert(window_key.to_owned(), id);
        self.histories.insert(id, WindowHistory::new());
        Some(id)
    }
}

/// Runtime controls and read-only snapshots for an app's bounded frame recorder.
///
/// Recording starts disabled unless `RUNE_PERF_CAPTURE` is set. It stores no UI elements, GPU
/// handles, browser state, or textual window names in exported records.
pub struct PerformanceRecorder {
    enabled: AtomicBool,
    paused: AtomicBool,
    gpu_diagnostics_enabled: AtomicBool,
    recording_generation: AtomicU64,
    capture_written: AtomicBool,
    state: Mutex<RecorderState>,
    capture_path: Option<PathBuf>,
}

impl Default for PerformanceRecorder {
    fn default() -> Self {
        let capture_path = std::env::var_os("RUNE_PERF_CAPTURE").map(PathBuf::from);
        Self {
            enabled: AtomicBool::new(capture_path.is_some()),
            paused: AtomicBool::new(false),
            gpu_diagnostics_enabled: AtomicBool::new(true),
            recording_generation: AtomicU64::new(0),
            capture_written: AtomicBool::new(false),
            state: Mutex::default(),
            capture_path,
        }
    }
}

/// Exact bytes reserved for one window's ring-buffer slots (excluding map metadata).
pub const fn frame_record_size_bytes() -> usize { std::mem::size_of::<Option<FrameRecord>>() * FRAME_CAPACITY }

#[cfg(test)]
#[path = "diagnostics_tests.rs"]
mod tests;
