use super::*;

impl PerformanceRecorder {
    /// Set the embedding application's build revision for exported captures.
    pub fn set_build_revision(&self, revision: &'static str) {
        let mut state = self.state.lock().expect("performance recorder lock poisoned");
        if state.build_revision != Some(revision) {
            state.build_revision = Some(revision);
            state.mark_changed();
        }
    }

    /// Enable capture. Existing retained records remain available.
    pub fn enable(&self) {
        if !self.enabled.load(Ordering::Acquire) {
            self.recording_generation.fetch_add(1, Ordering::AcqRel);
            self.enabled.store(true, Ordering::Release);
            self.state.lock().expect("performance recorder lock poisoned").gpu_pending_results.clear();
        }
    }

    /// Whether capture is enabled, including while capture is paused.
    pub fn is_enabled(&self) -> bool { self.enabled.load(Ordering::Acquire) }

    /// Disable capture. Existing retained records remain available.
    pub fn disable(&self) {
        if self.enabled.load(Ordering::Acquire) {
            self.recording_generation.fetch_add(1, Ordering::AcqRel);
            self.enabled.store(false, Ordering::Release);
            self.state.lock().expect("performance recorder lock poisoned").gpu_pending_results.clear();
        }
    }

    /// Pause capture without clearing existing records.
    pub fn pause(&self) {
        if !self.paused.load(Ordering::Acquire) {
            self.recording_generation.fetch_add(1, Ordering::AcqRel);
            self.paused.store(true, Ordering::Release);
            self.state.lock().expect("performance recorder lock poisoned").gpu_pending_results.clear();
        }
    }

    /// Whether capture is paused. A paused recorder remains enabled.
    pub fn is_paused(&self) -> bool { self.paused.load(Ordering::Acquire) }

    /// Resume capture if it is enabled.
    pub fn resume(&self) {
        if self.paused.load(Ordering::Acquire) {
            self.recording_generation.fetch_add(1, Ordering::AcqRel);
            self.paused.store(false, Ordering::Release);
            self.state.lock().expect("performance recorder lock poisoned").gpu_pending_results.clear();
        }
    }

    /// Identifies a continuous recording interval for per-window diagnostic baselines.
    pub(crate) fn recording_generation(&self) -> u64 {
        self.recording_generation.load(Ordering::Acquire)
    }

    /// Whether new frames are currently recorded.
    pub fn is_recording(&self) -> bool {
        self.enabled.load(Ordering::Acquire) && !self.paused.load(Ordering::Acquire)
    }

    /// Whether GPU timestamps and shared-device resource counters are currently sampled.
    pub fn gpu_diagnostics_enabled(&self) -> bool {
        self.gpu_diagnostics_enabled.load(Ordering::Acquire)
    }

    /// Record whether the active renderer can provide GPU timestamp queries.
    pub(crate) fn record_gpu_timing_supported(
        &self,
        capabilities: elaris_ui_media::native_surface::GpuTimingCapabilities,
        backend: &'static str,
    ) {
        if !self.is_recording() || !self.gpu_diagnostics_enabled() {
            return;
        }
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        if !self.is_recording() || !self.gpu_diagnostics_enabled() {
            return;
        }
        if state.gpu_timing_supported != Some(capabilities.render_pass)
            || state.gpu_execution_timing_supported != Some(capabilities.command_buffer)
            || state.rendering_backend != Some(backend)
        {
            state.gpu_timing_supported = Some(capabilities.render_pass);
            state.gpu_execution_timing_supported = Some(capabilities.command_buffer);
            state.rendering_backend = Some(backend);
            state.mark_changed();
        }
    }

    /// Enables or disables GPU measurements independently from CPU frame recording.
    /// Changing mode starts a new correlation generation and resource baseline.
    pub fn set_gpu_diagnostics_enabled(&self, enabled: bool) {
        if self.gpu_diagnostics_enabled.swap(enabled, Ordering::AcqRel) == enabled {
            return;
        }
        self.recording_generation.fetch_add(1, Ordering::AcqRel);
        let mut state = self.state.lock().expect("performance recorder lock poisoned");
        state.gpu_pending_results.clear();
        state.gpu_resources = GpuResourceStatistics::default();
        state.gpu_resource_previous = None;
        state.gpu_resource_generation = None;
        state.gpu_timing_supported = None;
        state.gpu_execution_timing_supported = None;
        state.mark_changed();
    }

    /// Clear all retained window histories.
    pub fn clear(&self) {
        self.recording_generation.fetch_add(1, Ordering::AcqRel);
        let mut state = self.state.lock().expect("performance recorder lock poisoned");
        state.active_windows.clear();
        state.histories.clear();
        state.gpu_pending_results.clear();
        state.gpu_resources = GpuResourceStatistics::default();
        state.gpu_resource_previous = None;
        state.gpu_resource_generation = None;
        state.gpu_timing_supported = None;
        state.gpu_execution_timing_supported = None;
        state.mark_changed();
    }

    /// Copy a consistent snapshot of every window and calculate statistics on the caller's thread.
    pub fn snapshot(&self) -> PerformanceSnapshot {
        self.snapshot_at_revision(None)
            .expect("an unconditional performance snapshot is always available")
    }

    /// Copy a snapshot only when a frame, delayed result, or capture control has changed it.
    pub fn snapshot_if_changed(&self, known_revision: u64) -> Option<PerformanceSnapshot> {
        self.snapshot_at_revision(Some(known_revision))
    }

    fn snapshot_at_revision(&self, known_revision: Option<u64>) -> Option<PerformanceSnapshot> {
        let (snapshot_revision, build_revision, rendering_backend, gpu_timing_supported, gpu_execution_timing_supported, mut windows, gpu_resources) = {
            let state = self.state.lock().expect("performance recorder lock poisoned");
            if known_revision == Some(state.snapshot_revision) {
                return None;
            }
            (
                state.snapshot_revision,
                state.build_revision,
                state.rendering_backend,
                state.gpu_timing_supported,
                state.gpu_execution_timing_supported,
                state.histories.iter().map(|(&window_id, history)| (window_id, history.frames())).collect::<Vec<_>>(),
                state.gpu_resources,
            )
        };
        windows.sort_by_key(|(window_id, _)| *window_id);
        let windows: Vec<_> = windows.into_iter().map(|(window_id, frames)| {
            let statistics: Vec<_> = [
                Metric::TotalWall, Metric::TotalCpu, Metric::FrameInterval, Metric::RequestToProcessing,
                Metric::PresentationInterval, Metric::AnimationUpdate, Metric::AnimationUpdateCpu,
                Metric::TotalCpuAnimating, Metric::TotalCpuIdle, Metric::FrameIntervalAnimating,
                Metric::FrameIntervalIdle, Metric::Update,
                Metric::Acquire, Metric::View, Metric::ViewCpu, Metric::Commit, Metric::CommitCpu,
                Metric::Layout, Metric::LayoutCpu, Metric::Text, Metric::TextCpu,
                Metric::Paint, Metric::PaintCpu, Metric::Apply, Metric::ApplyCpu, Metric::RenderPrepare,
                Metric::Encode, Metric::GpuSubmit, Metric::PresentPath, Metric::GpuRenderPass, Metric::GpuExecution,
            ].into_iter().map(|metric| statistics_for(metric, &frames)).collect();
            WindowSnapshot {
                window_id,
                invalidation_statistics: invalidation_statistics_for(&frames),
                retained_frame_bytes: std::mem::size_of::<Option<FrameRecord>>() * FRAME_CAPACITY,
                frames,
                statistics,
            }
        }).collect();
        let retained_frame_bytes = windows.iter().map(|window| window.retained_frame_bytes).sum();
        Some(PerformanceSnapshot {
            snapshot_revision,
            build_revision,
            rendering_backend,
            gpu_timing_supported,
            gpu_execution_timing_supported,
            windows,
            retained_frame_bytes,
            gpu_resources,
            gpu_diagnostics_enabled: self.gpu_diagnostics_enabled(),
        })
    }

    /// Copy up to `limit` most recent records for a window, oldest first.
    pub fn recent_frames(&self, window_id: WindowId, limit: usize) -> Vec<FrameRecord> {
        let state = self.state.lock().expect("performance recorder lock poisoned");
        state.histories.get(&window_id).map_or_else(Vec::new, |history| {
            let mut frames = history.frames();
            if frames.len() > limit { frames.drain(..frames.len() - limit); }
            frames
        })
    }

    /// Write one privacy-filtered schema version 4 capture to disk.
    pub fn write_capture(&self, path: impl AsRef<Path>) -> std::io::Result<()> {
        let capture = capture_json(&self.snapshot());
        let mut bytes = serde_json::to_vec_pretty(&capture).map_err(std::io::Error::other)?;
        bytes.push(b'\n');
        std::fs::write(path, bytes)
    }

    /// Export an environment-configured capture at orderly shutdown, before the host's fast exit.
    pub(crate) fn write_configured_capture(&self) -> std::io::Result<()> {
        let Some(path) = self.capture_path.as_ref() else { return Ok(()) };
        if self.capture_written.swap(true, Ordering::AcqRel) { return Ok(()) }
        if let Err(error) = self.write_capture(path) {
            self.capture_written.store(false, Ordering::Release);
            return Err(error);
        }
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn record_frame(
        &self,
        window_key: &str,
        frame_id: FrameId,
        frame: &Frame,
        present_returned: Option<live_log::Stamp>,
        target: Option<crate::time::Instant>,
        refresh_hz: Option<f64>,
    ) {
        let _ = self.record_frame_with_reserved_key(
            window_key,
            frame_id,
            frame,
            FrameCaptureMetadata { present_returned, target, refresh_hz, layer_targets: None },
            None,
        );
    }

    /// Reserves the stable window and capture identity before submission so asynchronous GPU
    /// callbacks can refer to the frame being encoded. The record is inserted after CPU phases
    /// are complete; an early callback is held in the bounded pending-result map until then.
    pub(crate) fn reserve_gpu_frame_key(&self, window_key: &str, frame_id: FrameId) -> Option<GpuFrameKey> {
        if !self.is_recording() || !self.gpu_diagnostics_enabled() { return None; }
        let generation = self.recording_generation();
        let mut state = self.state.lock().expect("performance recorder lock poisoned");
        if !self.is_recording()
            || !self.gpu_diagnostics_enabled()
            || self.recording_generation() != generation
        {
            return None;
        }
        let window_id = state.window_id(window_key)?;
        state.tick = state.tick.saturating_add(1);
        let tick = state.tick;
        if let Some(history) = state.histories.get_mut(&window_id) { history.last_used = tick; }
        Some(GpuFrameKey { window_id, frame_id, generation })
    }

    pub(crate) fn record_frame_with_reserved_key(
        &self,
        window_key: &str,
        frame_id: FrameId,
        frame: &Frame,
        metadata: FrameCaptureMetadata,
        reserved_key: Option<GpuFrameKey>,
    ) -> Option<GpuFrameKey> {
        if !self.is_recording() { return None; }
        let mut record = frame_record(frame_id, frame, metadata.present_returned, metadata.target, metadata.refresh_hz);
        record.layer_targets = metadata.layer_targets;
        let mut state = self.state.lock().expect("performance recorder lock poisoned");
        if !self.is_recording() { return None; }
        record.recording_generation = self.recording_generation();
        let generation = record.recording_generation;
        let window_id = if let Some(key) = reserved_key {
            if key.generation != generation || state.active_windows.get(window_key) != Some(&key.window_id) {
                return None;
            }
            key.window_id
        } else {
            state.window_id(window_key)?
        };
        let key = GpuFrameKey { window_id, frame_id, generation };
        let pending_timing = state.gpu_pending_results.remove(&key);
        state.tick = state.tick.saturating_add(1);
        let tick = state.tick;
        if let Some(history) = state.histories.get_mut(&window_id) {
            history.last_used = tick;
            history.push(FrameRecord { window_id, ..record });
            if let Some(timing) = pending_timing {
                history.update_gpu_timing(frame_id, timing);
            }
        }
        state.gpu_pending_results.retain(|pending, _| pending.window_id != window_id || pending.frame_id >= frame_id);
        state.mark_changed();
        Some(key)
    }

    #[cfg(test)]
    pub(crate) fn record_frame_with_key(
        &self,
        window_key: &str,
        frame_id: FrameId,
        frame: &Frame,
        metadata: FrameCaptureMetadata,
    ) -> Option<GpuFrameKey> {
        self.record_frame_with_reserved_key(window_key, frame_id, frame, metadata, None)
    }

    /// Attach an asynchronous GPU result only to its original retained frame and capture epoch.
    pub(crate) fn record_gpu_timing(&self, key: GpuFrameKey, timing: elaris_ui_media::native_surface::GpuTimingResult) {
        if timing.command_buffer.is_none() && timing.render_pass.is_none() {
            return;
        }
        if !self.is_recording()
            || !self.gpu_diagnostics_enabled()
            || self.recording_generation() != key.generation
        {
            return;
        }
        let Ok(mut state) = self.state.lock() else { return };
        if !self.is_recording()
            || !self.gpu_diagnostics_enabled()
            || self.recording_generation() != key.generation
            || !state.active_windows.values().any(|id| *id == key.window_id)
        {
            return;
        }
        let (updated, future_frame) = state.histories.get_mut(&key.window_id).map_or((false, false), |history| {
            let updated = history.update_gpu_timing(key.frame_id, timing);
            let future_frame = !updated && history.latest_frame_id().is_none_or(|latest| key.frame_id > latest);
            (updated, future_frame)
        });
        let updated = if future_frame && state.gpu_pending_results.len() < MAX_PENDING_GPU_RESULTS {
            state.gpu_pending_results.insert(key, timing);
            true
        } else {
            updated
        };
        if updated {
            state.mark_changed();
        }
    }

    /// Record shared-device counters once per captured frame. The first sample in a recording
    /// generation establishes a live baseline so resources created before recording starts do
    /// not become fictitious capture allocations.
    pub(crate) fn record_gpu_resources(&self, sample: Option<GpuResourceSample>) {
        if !self.is_recording() || !self.gpu_diagnostics_enabled() { return; }
        let generation = self.recording_generation();
        let Ok(mut state) = self.state.lock() else { return };
        if !self.is_recording()
            || !self.gpu_diagnostics_enabled()
            || self.recording_generation() != generation
        {
            return;
        }

        let current = sample.map(|sample| sample.counts);
        if state.gpu_resource_generation != Some(generation) {
            state.gpu_resource_generation = Some(generation);
            state.gpu_resource_previous = current;
        } else if let (Some(previous), Some(current)) = (state.gpu_resource_previous, current) {
            let stats = &mut state.gpu_resources;
            add_counts(&mut stats.sampled_allocations, positive_delta(current, previous));
            add_counts(&mut stats.sampled_releases, positive_delta(previous, current));
            state.gpu_resource_previous = Some(current);
        } else {
            state.gpu_resource_previous = current;
        }

        let stats = &mut state.gpu_resources;
        stats.supported = Some(current.is_some());
        stats.estimated_bytes_supported = sample.map(|sample| sample.estimated_bytes_supported);
        stats.memory_allocation_count_supported =
            sample.map(|sample| sample.memory_allocation_count_supported);
        stats.current = current;
        if let Some(current) = current {
            stats.sample_count = stats.sample_count.saturating_add(1);
            stats.peak = Some(stats.peak.map_or(current, |peak| max_counts(peak, current)));
        }
        state.mark_changed();
    }

    pub(crate) fn record_presentation(&self, window_key: &str, frame_id: u64, presented: Option<crate::time::Instant>) {
        let presented = presented.map(FrameTimestamp::from_instant);
        let mut state = self.state.lock().expect("performance recorder lock poisoned");
        let Some(&window_id) = state.active_windows.get(window_key) else { return };
        // Presentation feedback is asynchronous. Mutate under the same lock used by snapshots so
        // readers observe either the old record or the complete updated presentation fields.
        let updated = state
            .histories
            .get_mut(&window_id)
            .is_some_and(|history| history.update_presentation(FrameId(frame_id), presented));
        if updated {
            state.mark_changed();
        }
    }

    pub(crate) fn close_window(&self, window_key: &str) {
        let mut state = self.state.lock().expect("performance recorder lock poisoned");
        if let Some(window_id) = state.active_windows.remove(window_key) {
            state.gpu_pending_results.retain(|key, _| key.window_id != window_id);
        }
    }
}

impl Drop for PerformanceRecorder {
    fn drop(&mut self) {
        if let Err(error) = self.write_configured_capture() {
            let Some(path) = self.capture_path.as_ref() else { return };
            eprintln!("rune: RUNE_PERF_CAPTURE {}: {error}", path.display());
        }
    }
}

pub(super) fn frame_record(
    frame_id: FrameId,
    frame: &Frame,
    present_returned: Option<live_log::Stamp>,
    target: Option<crate::time::Instant>,
    refresh_hz: Option<f64>,
) -> FrameRecord {
    let ms = |value: f64| Duration::from_nanos((value.max(0.0) * 1_000_000.0).round() as u64);
    let delta = |a: live_log::Stamp, b: live_log::Stamp| Duration::from_nanos(b.wall.saturating_sub(a.wall));
    let cpu = |a: live_log::Stamp, b: live_log::Stamp| a.cpu.zip(b.cpu).and_then(|(a, b)| a.delta_ns(b)).map(|ns| Duration::from_nanos(ns.max(0.0).round() as u64));
    let total_cpu = cpu(frame.entry, frame.presented);
    let phase = |index: usize| StageTiming {
        wall: ms(frame.phases[index]),
        cpu: total_cpu.map(|_| ms(frame.phases[crate::frame::profile::PHASES + index])),
    };
    let refresh_interval = refresh_hz
        .filter(|hz| hz.is_finite() && *hz > 0.0)
        .and_then(|hz| Duration::try_from_secs_f64(1.0 / hz).ok());
    let started = FrameTimestamp(frame.entry.wall);
    let completed = FrameTimestamp(frame.presented.wall);
    let cpu_over_budget = total_cpu.zip(refresh_interval).map(|(cpu, interval)| cpu > interval);
    FrameRecord {
        window_id: WindowId(0),
        frame_id,
        recording_generation: 0,
        started,
        completed,
        timings: CpuFrameTimings {
            total_wall: Some(delta(frame.entry, frame.presented)),
            total_cpu,
            prebuild: Some(delta(frame.entry, frame.start)),
            acquire: Some(delta(frame.start, frame.acquired)),
            update: Some(delta(frame.acquired, frame.built)),
            render_prepare: Some(delta(frame.built, frame.uploaded)),
            encode: Some(delta(frame.uploaded, frame.encoded)),
            gpu_submit: Some(delta(frame.encoded, frame.submitted)),
            present_path: present_returned.map(|returned| delta(frame.submitted, returned)),
            frame_interval: None,
            request_to_processing: frame.request_to_processing,
        },
        gpu_render_pass: None,
        gpu_execution: None,
        layer_targets: None,
        stages: PipelineTimings {
            view: Some(phase(0)), commit: Some(phase(1)), layout: Some(phase(2)), text: Some(phase(3)),
            paint: Some(phase(4)), apply: Some(phase(5)), animation_update: frame.animations.update,
        },
        counters: RenderingCounters {
            nodes: u32::try_from(frame.nodes).unwrap_or(u32::MAX),
            shaped: frame.shaped,
            instances: u32::try_from(frame.instances).unwrap_or(u32::MAX),
            animating: frame.animating,
        },
        invalidations: frame.invalidations,
        animations: frame.animations,
        refresh_interval,
        presentation: PresentationInfo {
            target: target.map(FrameTimestamp::from_instant),
            cpu_completed: present_returned.map(|returned| FrameTimestamp(returned.wall)),
            presented: None,
            offset_from_target_ns: None,
            observed_interval: None,
            classification: None,
            missed_deadline: None,
        },
        cpu_over_budget,
    }
}
