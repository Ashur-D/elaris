use super::*;

pub(super) fn statistics_for(metric: Metric, frames: &[FrameRecord]) -> MetricStatistics {
    let mut values: Vec<f64> = frames.iter().filter_map(|frame| metric.value(frame)).collect();
    if values.is_empty() {
        return MetricStatistics {
            metric,
            sample_count: 0,
            mean_ms: None,
            median_ms: None,
            minimum_ms: None,
            maximum_ms: None,
            p95_ms: None,
            p99_ms: None,
        };
    }
    values.sort_by(f64::total_cmp);
    let n = values.len();
    let percentile = |q: f64| values[((q * n as f64).ceil() as usize).saturating_sub(1).min(n - 1)];
    let median = if n.is_multiple_of(2) { (values[n / 2 - 1] + values[n / 2]) / 2.0 } else { values[n / 2] };
    MetricStatistics {
        metric,
        sample_count: n,
        mean_ms: Some(values.iter().sum::<f64>() / n as f64),
        median_ms: Some(median),
        minimum_ms: Some(values[0]),
        maximum_ms: Some(values[n - 1]),
        p95_ms: Some(percentile(PERCENTILES[0])),
        p99_ms: Some(percentile(PERCENTILES[1])),
    }
}

pub(super) fn invalidation_statistics_for(frames: &[FrameRecord]) -> InvalidationStatistics {
    let mut total_requests = 0_u64;
    let mut coalesced_requests = 0_u64;
    let mut layout_requests = 0_u64;
    let mut paint_requests = 0_u64;
    let mut external_surface_requests = 0_u64;
    let mut frames_with_active_tracks = 0_u64;
    let mut frames_without_active_tracks = 0_u64;
    let mut requests_on_frames_with_active_tracks = 0_u64;
    let mut requests_on_frames_without_active_tracks = 0_u64;
    let mut cause_frames = [0_u64; 14];
    for frame in frames {
        let invalidations = frame.invalidations;
        total_requests = total_requests.saturating_add(u64::from(invalidations.total_requests));
        coalesced_requests = coalesced_requests.saturating_add(u64::from(invalidations.coalesced_requests));
        layout_requests = layout_requests.saturating_add(u64::from(invalidations.layout_requests));
        paint_requests = paint_requests.saturating_add(u64::from(invalidations.paint_requests));
        external_surface_requests = external_surface_requests.saturating_add(u64::from(invalidations.external_surface_requests));
        if frame.animations.active_tracks > 0 {
            frames_with_active_tracks = frames_with_active_tracks.saturating_add(1);
            requests_on_frames_with_active_tracks = requests_on_frames_with_active_tracks
                .saturating_add(u64::from(invalidations.total_requests));
        } else {
            frames_without_active_tracks = frames_without_active_tracks.saturating_add(1);
            requests_on_frames_without_active_tracks = requests_on_frames_without_active_tracks
                .saturating_add(u64::from(invalidations.total_requests));
        }
        for (index, count) in frame.invalidations.requests_by_reason.iter().enumerate() {
            if *count > 0 { cause_frames[index] = cause_frames[index].saturating_add(1); }
        }
    }
    let recorded_elapsed_ns = frames.windows(2).fold(0_u64, |elapsed, pair| {
        if pair[0].recording_generation == pair[1].recording_generation {
            elapsed.saturating_add(pair[1].started.0.saturating_sub(pair[0].started.0))
        } else {
            elapsed
        }
    });
    let elapsed_seconds = (recorded_elapsed_ns > 0).then(|| recorded_elapsed_ns as f64 / 1_000_000_000.0);
    let (active_intervals, active_ns) = frames.windows(2).fold((0_u64, 0_u64), |(count, elapsed), pair| {
        if pair[0].recording_generation == pair[1].recording_generation
            && pair[0].animations.active_tracks > 0
            && pair[1].animations.active_tracks > 0
        {
            (
                count.saturating_add(1),
                elapsed.saturating_add(pair[1].started.0.saturating_sub(pair[0].started.0)),
            )
        } else {
            (count, elapsed)
        }
    });
    let rendered_frames_per_second_during_animation = if active_intervals > 0 && active_ns > 0 {
        Some(active_intervals as f64 / (active_ns as f64 / 1_000_000_000.0))
    } else {
        None
    };
    let causes = RedrawReason::ALL.into_iter().enumerate().map(|(index, reason)| {
        let requests = frames.iter().fold(0_u64, |total, frame| {
            total.saturating_add(u64::from(frame.invalidations.requests_by_reason[index]))
        });
        RedrawCauseStatistics {
            reason,
            requests,
            frames: cause_frames[index],
            requests_per_second: elapsed_seconds.map(|seconds| requests as f64 / seconds),
        }
    }).collect();
    InvalidationStatistics {
        total_requests,
        coalesced_requests,
        layout_requests,
        paint_requests,
        external_surface_requests,
        redraw_requests_per_second: elapsed_seconds.map(|seconds| total_requests as f64 / seconds),
        frames_with_active_tracks,
        frames_without_active_tracks,
        requests_on_frames_with_active_tracks,
        requests_on_frames_without_active_tracks,
        rendered_frames_per_second_during_animation,
        causes,
    }
}
