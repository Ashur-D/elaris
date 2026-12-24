use super::*;

pub(super) fn capture_json(snapshot: &PerformanceSnapshot) -> serde_json::Value {
    let resource_counts_json = |counts: Option<GpuResourceCounts>| {
        counts.map(|counts| serde_json::json!({
            "textures": counts.textures,
            "buffers": counts.buffers,
            "render_pipelines": counts.render_pipelines,
            "compute_pipelines": counts.compute_pipelines,
            "memory_allocations": snapshot.gpu_resources.memory_allocation_count_supported
                .filter(|supported| *supported).map(|_| counts.memory_allocations),
            "estimated_tracked_bytes": snapshot.gpu_resources.estimated_bytes_supported
                .filter(|supported| *supported).map(|_| counts.estimated_tracked_bytes),
        }))
    };
    let resource_deltas_available = snapshot.gpu_resources.supported == Some(true);
    let sampled_allocations = resource_deltas_available
        .then(|| resource_counts_json(Some(snapshot.gpu_resources.sampled_allocations)));
    let sampled_releases = resource_deltas_available
        .then(|| resource_counts_json(Some(snapshot.gpu_resources.sampled_releases)));
    let mut frames: Vec<_> = snapshot.windows.iter().flat_map(|window| window.frames.iter().map(|frame| {
        let ns = |duration: Option<Duration>| duration.map(|duration| duration.as_nanos().min(u128::from(u64::MAX)) as u64);
        let mut row = serde_json::json!({
            "window_id": frame.window_id.value(), "frame_id": frame.frame_id.value(),
            "t": frame.started.as_nanos(), "total": ns(frame.timings.total_wall), "cpu": ns(frame.timings.total_cpu),
            "prebuild": ns(frame.timings.prebuild), "acquire": ns(frame.timings.acquire), "build": ns(frame.timings.update),
            "view": ns(frame.stages.view.map(|stage| stage.wall)), "commit": ns(frame.stages.commit.map(|stage| stage.wall)),
            "layout": ns(frame.stages.layout.map(|stage| stage.wall)), "text": ns(frame.stages.text.map(|stage| stage.wall)),
            "paint": ns(frame.stages.paint.map(|stage| stage.wall)), "apply": ns(frame.stages.apply.map(|stage| stage.wall)),
            "view_cpu": ns(frame.stages.view.and_then(|stage| stage.cpu)),
            "commit_cpu": ns(frame.stages.commit.and_then(|stage| stage.cpu)),
            "layout_cpu": ns(frame.stages.layout.and_then(|stage| stage.cpu)),
            "text_cpu": ns(frame.stages.text.and_then(|stage| stage.cpu)),
            "paint_cpu": ns(frame.stages.paint.and_then(|stage| stage.cpu)),
            "apply_cpu": ns(frame.stages.apply.and_then(|stage| stage.cpu)),
            "render_prepare": ns(frame.timings.render_prepare), "encode": ns(frame.timings.encode),
            "submit": ns(frame.timings.gpu_submit), "present": ns(frame.timings.present_path),
            "gpu_render_pass": ns(frame.gpu_render_pass),
            "gpu_execution": ns(frame.gpu_execution),
            "layer_targets": frame.layer_targets.map(|stats| serde_json::json!({
                "live_targets": stats.live_targets,
                "estimated_tracked_bytes": stats.estimated_tracked_bytes,
                "peak_live_targets": stats.peak_live_targets,
                "peak_estimated_tracked_bytes": stats.peak_estimated_tracked_bytes,
                "allocations": stats.allocations,
                "releases": stats.releases,
                "reuses": stats.reuses,
                "allocations_since_previous_frame": stats.allocations_since_previous_frame,
                "releases_since_previous_frame": stats.releases_since_previous_frame,
                "reuses_since_previous_frame": stats.reuses_since_previous_frame,
            })),
            "frame_interval": ns(frame.timings.frame_interval),
            "refresh_interval": ns(frame.refresh_interval),
            "target": frame.presentation.target.map(FrameTimestamp::as_nanos),
            "cpu_present_completed": frame.presentation.cpu_completed.map(FrameTimestamp::as_nanos),
            "presented": frame.presentation.presented.map(FrameTimestamp::as_nanos),
            "cpu_over_budget": frame.cpu_over_budget, "missed_deadline": frame.presentation.missed_deadline,
            "nodes": frame.counters.nodes, "shaped": frame.counters.shaped,
            "instances": frame.counters.instances, "animating": frame.counters.animating,
        });
            row["request_to_processing"] = serde_json::json!(ns(frame.timings.request_to_processing));
            row["presentation_offset_ns"] = serde_json::json!(frame.presentation.offset_from_target_ns);
            row["observed_present_interval"] = serde_json::json!(ns(frame.presentation.observed_interval));
            row["presentation_classification"] = serde_json::json!(frame.presentation.classification.map(|classification| match classification {
                PresentationClassification::OnTime => "on_time",
                PresentationClassification::LateWithinRefresh => "late_within_refresh",
                PresentationClassification::LateOneOrMoreRefreshes => "late_by_refresh",
            }));
            row["invalidation_requests"] = serde_json::json!(frame.invalidations.total_requests);
            row["coalesced_requests"] = serde_json::json!(frame.invalidations.coalesced_requests);
            row["invalidation_distinct_causes"] = serde_json::json!(frame.invalidations.distinct_causes());
            row["layout_requests"] = serde_json::json!(frame.invalidations.layout_requests);
            row["paint_requests"] = serde_json::json!(frame.invalidations.paint_requests);
            row["external_surface_requests"] = serde_json::json!(frame.invalidations.external_surface_requests);
            row["invalidation_causes"] = serde_json::json!(RedrawReason::ALL.into_iter().filter_map(|reason| {
                let count = frame.invalidations.requests_for(reason);
                (count > 0).then(|| serde_json::json!({"reason": reason.name(), "requests": count}))
            }).collect::<Vec<_>>());
            row["active_animation_tracks"] = serde_json::json!(frame.animations.active_tracks);
            row["animation_tracks_started"] = serde_json::json!(frame.animations.tracks_started);
            row["animation_tracks_retargeted"] = serde_json::json!(frame.animations.tracks_retargeted);
            row["animation_tracks_completed"] = serde_json::json!(frame.animations.tracks_completed);
            row["animation_tracks_cancelled"] = serde_json::json!(frame.animations.tracks_cancelled);
            let active_sources: Vec<_> = elaris_ui_motion::MotionSource::ALL.into_iter().enumerate()
                .filter(|(index, _)| {
                    let source = frame.animations.sources[*index];
                    source.active_tracks > 0 || source.tracks_started > 0 || source.tracks_retargeted > 0
                        || source.tracks_completed > 0 || source.tracks_cancelled > 0 || source.hidden_active_tracks > 0
                }).collect();
            let animation_requests = frame.invalidations.requests_for(RedrawReason::Animation);
            let unique_source = if active_sources.len() == 1 { active_sources.first().map(|(index, _)| *index) } else { None };
            row["animation_source_association"] = serde_json::json!(match active_sources.len() {
                0 => "no_active_source",
                1 => "single_active_source",
                _ => "multiple_active_sources",
            });
            row["animation_sources"] = serde_json::json!(active_sources.into_iter().map(|(index, source)| {
                let measured = frame.animations.sources[index];
                serde_json::json!({
                    "id": source.id(),
                    "name": source.name(),
                    "tracks_started": measured.tracks_started,
                    "tracks_retargeted": measured.tracks_retargeted,
                    "tracks_completed": measured.tracks_completed,
                    "tracks_cancelled": measured.tracks_cancelled,
                    "active_tracks": measured.active_tracks,
                    "hidden_active_tracks": measured.hidden_active_tracks,
                    "animation_redraw_requests_associated": if unique_source == Some(index) { animation_requests } else { 0 },
                })
            }).collect::<Vec<_>>());
            row["animation_update"] = serde_json::json!(ns(frame.animations.update.map(|stage| stage.wall)));
            row["animation_update_cpu"] = serde_json::json!(ns(frame.animations.update.and_then(|stage| stage.cpu)));
            row
    })).collect();
    frames.sort_by_key(|frame| (frame["window_id"].as_u64().unwrap_or_default(), frame["frame_id"].as_u64().unwrap_or_default()));
    let metrics = [
        Metric::TotalWall, Metric::TotalCpu, Metric::FrameInterval, Metric::RequestToProcessing,
        Metric::PresentationInterval, Metric::AnimationUpdate, Metric::AnimationUpdateCpu,
        Metric::TotalCpuAnimating, Metric::TotalCpuIdle, Metric::FrameIntervalAnimating,
        Metric::FrameIntervalIdle, Metric::Update, Metric::Acquire,
        Metric::View, Metric::ViewCpu, Metric::Commit, Metric::CommitCpu,
        Metric::Layout, Metric::LayoutCpu, Metric::Text, Metric::TextCpu,
        Metric::Paint, Metric::PaintCpu, Metric::Apply, Metric::ApplyCpu,
        Metric::RenderPrepare, Metric::Encode, Metric::GpuSubmit, Metric::PresentPath, Metric::GpuRenderPass, Metric::GpuExecution,
    ];
    let all_frames: Vec<_> = snapshot.windows.iter().flat_map(|window| window.frames.iter().copied()).collect();
    let aggregates: serde_json::Map<String, serde_json::Value> = metrics.into_iter()
        .map(|metric| (metric.name().to_owned(), statistics_json(statistics_for(metric, &all_frames))))
        .collect();
    let window_aggregates: serde_json::Map<String, serde_json::Value> = snapshot.windows.iter().map(|window| {
        let stats: serde_json::Map<String, serde_json::Value> = window.statistics.iter()
            .map(|stat| (stat.metric.name().to_owned(), statistics_json(*stat))).collect();
        (window.window_id.value().to_string(), serde_json::Value::Object(stats))
    }).collect();
    let window_invalidation_statistics: serde_json::Map<String, serde_json::Value> = snapshot.windows.iter().map(|window| {
        let stats = &window.invalidation_statistics;
        let causes: Vec<_> = stats.causes.iter().map(|cause| serde_json::json!({
            "reason": cause.reason.name(), "requests": cause.requests, "frames": cause.frames,
            "requests_per_second": cause.requests_per_second,
        })).collect();
        (window.window_id.value().to_string(), serde_json::json!({
            "total_requests": stats.total_requests, "coalesced_requests": stats.coalesced_requests,
            "layout_requests": stats.layout_requests, "paint_requests": stats.paint_requests,
            "external_surface_requests": stats.external_surface_requests,
            "redraw_requests_per_second": stats.redraw_requests_per_second,
            "frames_with_active_tracks": stats.frames_with_active_tracks,
            "frames_without_active_tracks": stats.frames_without_active_tracks,
            "requests_on_frames_with_active_tracks": stats.requests_on_frames_with_active_tracks,
            "requests_on_frames_without_active_tracks": stats.requests_on_frames_without_active_tracks,
            "rendered_frames_per_second_during_animation": stats.rendered_frames_per_second_during_animation,
            "causes": causes,
        }))
    }).collect();
    serde_json::json!({
        "schema_version": 4,
        "metadata": {
            "captured_at": capture_time(),
            "build_revision": snapshot.build_revision,
            "os": std::env::consts::OS,
            "rendering_backend": snapshot.rendering_backend,
            "retained_frame_bytes": snapshot.retained_frame_bytes,
            "frame_record_slot_bytes": std::mem::size_of::<Option<FrameRecord>>(),
        },
        "frames": frames,
        "aggregates": aggregates,
        "window_aggregates": window_aggregates,
        "window_invalidation_statistics": window_invalidation_statistics,
        "gpu_resources": {
            "scope": "shared_wgpu_device",
            "gpu_timing_supported": snapshot.gpu_timing_supported,
            "gpu_execution_timing_supported": snapshot.gpu_execution_timing_supported,
            "supported": snapshot.gpu_resources.supported,
            "estimated_bytes_supported": snapshot.gpu_resources.estimated_bytes_supported,
            "memory_allocation_count_supported": snapshot.gpu_resources.memory_allocation_count_supported,
            "gpu_diagnostics_enabled": snapshot.gpu_diagnostics_enabled,
            "current": resource_counts_json(snapshot.gpu_resources.current),
            "peak": resource_counts_json(snapshot.gpu_resources.peak),
            "sampled_allocations": sampled_allocations.flatten(),
            "sampled_releases": sampled_releases.flatten(),
            "sample_count": snapshot.gpu_resources.sample_count,
        },
        "limitations": [
            "GPU command-buffer timing is available only when encoder timestamp writes are supported and a bounded slot completes; it spans the Elaris frame command buffer, not queue work submitted separately. GPU render-pass timing includes Elaris passes and imported surfaces drawn through them, and cannot separate those workloads.",
            "GPU resource counts and estimated bytes are shared-device backend counters. Sampled allocation/release totals are net changes between frame samples and can miss churn within a sample interval.",
            "Backend tracked bytes are not physical GPU memory residency and exclude externally owned Ladybird surface allocations.",
            "Actual display presentation timestamps are unavailable unless a platform feedback source is active.",
            "CPU budget overruns compare CPU frame time with the display refresh interval and are not missed presentation deadlines.",
            "A presentation target is a requested display time; late feedback does not prove a visibly dropped frame.",
            "Animation update time measures animation track sampling and excludes subsequent layout and paint work.",
            "Animation redraw requests are associated with a source only when that frame has exactly one active or changing source; this association is temporal, not proof of causation.",
            "Redraw request causes are classified at host request boundaries; unclassified internal callers remain explicit as unclassified.",
        ],
    })
}

fn capture_time() -> String {
    let now = crate::time::system_now().duration_since(crate::time::UNIX_EPOCH).unwrap_or_default();
    let unix_seconds = now.as_secs() as i64;
    let days = unix_seconds.div_euclid(86_400);
    let day_seconds = unix_seconds.rem_euclid(86_400);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 }.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era = (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    year += i64::from(month <= 2);
    let hour = day_seconds / 3_600;
    let minute = day_seconds % 3_600 / 60;
    let second = day_seconds % 60;
    let millis = now.subsec_millis();
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z")
}

fn statistics_json(stat: MetricStatistics) -> serde_json::Value {
    serde_json::json!({
        "sample_count": stat.sample_count, "mean": stat.mean_ms, "median": stat.median_ms,
        "min": stat.minimum_ms, "max": stat.maximum_ms, "p95": stat.p95_ms, "p99": stat.p99_ms,
    })
}
