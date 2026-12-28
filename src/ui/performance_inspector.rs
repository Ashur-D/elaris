// SPDX-License-Identifier: GPL-3.0-only

//! Native presentation for the bounded runtime performance recorder.

mod model;
mod view;

use std::time::Duration;

use elaris_ui::performance::{FrameId, PerformanceSnapshot};
use elaris_ui::{Tx, file_dialog::FileDialogResult};

use crate::app::{self, PerformanceSource};

const REFRESH_INTERVAL: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Section {
    #[default]
    Overview,
    Frames,
    Invalidation,
    Animations,
    Resources,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum GraphMetric {
    Cpu,
    #[default]
    Wall,
    GpuExecution,
    GpuRenderPass,
}

#[derive(Clone, Debug, PartialEq)]
struct BrowserSnapshot {
    id: u64,
    label: String,
    enabled: bool,
    paused: bool,
    recording: bool,
    snapshot: PerformanceSnapshot,
}

impl From<(String, PerformanceSource)> for BrowserSnapshot {
    fn from((label, source): (String, PerformanceSource)) -> Self {
        Self {
            id: source.browser_window_id,
            label,
            enabled: source.enabled,
            paused: source.paused,
            recording: source.recording,
            snapshot: source.snapshot.unwrap_or_default(),
        }
    }
}

pub(crate) struct State {
    browsers: Vec<BrowserSnapshot>,
    selected_browser_window_id: Option<u64>,
    selected_frame: Option<FrameId>,
    section: Section,
    graph_metric: GraphMetric,
    visible: bool,
    window_selector_open: bool,
    display_updates_paused: bool,
    next_refresh_at: f64,
    status: Option<String>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            browsers: Vec::new(),
            selected_browser_window_id: None,
            selected_frame: None,
            section: Section::Overview,
            graph_metric: GraphMetric::Wall,
            visible: true,
            window_selector_open: false,
            display_updates_paused: false,
            next_refresh_at: 0.0,
            status: None,
        }
    }
}

impl State {
    pub(crate) fn for_window(initial_window_id: u64) -> Self {
        let mut state = Self {
            selected_browser_window_id: Some(initial_window_id),
            ..Self::default()
        };
        state.refresh_from_registry();
        state
    }

    fn refresh_from_registry(&mut self) -> bool {
        let previous_selected = self.selected_browser_window_id;
        let known_revision = self
            .selected_browser()
            .map(|browser| browser.snapshot.snapshot_revision);
        let changed = self.refresh_from_sources(app::performance_sources(
            self.selected_browser_window_id,
            known_revision,
        ));
        if previous_selected != self.selected_browser_window_id {
            let known_revision = self
                .selected_browser()
                .map(|browser| browser.snapshot.snapshot_revision);
            return self.refresh_from_sources(app::performance_sources(
                self.selected_browser_window_id,
                known_revision,
            )) || changed;
        }
        changed
    }

    fn refresh_from_sources(&mut self, sources: Vec<PerformanceSource>) -> bool {
        let mut retained = None;
        let mut next = Vec::with_capacity(sources.len());
        for (index, source) in sources.into_iter().enumerate() {
            if source.snapshot.is_none()
                && Some(source.browser_window_id) == self.selected_browser_window_id
                && let Some(previous) = self
                    .browsers
                    .iter_mut()
                    .find(|browser| browser.id == source.browser_window_id)
            {
                retained = Some((index, std::mem::take(&mut previous.snapshot)));
            }
            next.push(BrowserSnapshot::from((
                format!("Window {}", index + 1),
                source,
            )));
        }
        let mut changed = self.browsers != next;
        if let Some((index, snapshot)) = retained {
            next[index].snapshot = snapshot;
        }
        self.browsers = next;

        if self.selected_browser().is_none() {
            let selected = self.browsers.first().map(|browser| browser.id);
            if self.selected_browser_window_id.is_some() {
                self.status = Some("The selected browser window closed.".to_owned());
            }
            changed |= self.selected_browser_window_id != selected;
            self.selected_browser_window_id = selected;
            self.selected_frame = None;
        }
        changed
    }

    fn selected_browser(&self) -> Option<&BrowserSnapshot> {
        let id = self.selected_browser_window_id?;
        self.browsers.iter().find(|browser| browser.id == id)
    }

    fn frames(&self) -> &[elaris_ui::performance::FrameRecord] {
        self.selected_browser()
            .and_then(|browser| browser.snapshot.windows.first())
            .map_or(&[], |window| window.frames.as_slice())
    }

    fn select_browser(&mut self, label: &str) {
        let selected = self
            .browsers
            .iter()
            .find(|browser| browser.label == label)
            .map(|browser| browser.id);
        if self.select_browser_id(selected) {
            self.refresh_from_registry();
        }
    }

    fn select_browser_id(&mut self, selected: Option<u64>) -> bool {
        if selected != self.selected_browser_window_id {
            self.selected_browser_window_id = selected;
            self.selected_frame = None;
            self.status = None;
            return true;
        }
        false
    }

    fn select_frame(&mut self, id: FrameId) {
        self.selected_frame = Some(id);
    }
}

pub(crate) fn poll(state: &mut State, now: f64, tx: &mut Tx) -> bool {
    if !state.can_refresh() {
        return false;
    }
    if !refresh_due(state, now) {
        tx.wake_after(Duration::from_secs_f64(
            (state.next_refresh_at - now).max(0.0),
        ));
        return false;
    }
    let changed = state.refresh_from_registry();
    tx.wake_after(REFRESH_INTERVAL);
    changed
}

fn refresh_due(state: &mut State, now: f64) -> bool {
    if now < state.next_refresh_at {
        return false;
    }
    state.next_refresh_at = now + REFRESH_INTERVAL.as_secs_f64();
    true
}

impl State {
    fn can_refresh(&self) -> bool {
        self.visible && !self.display_updates_paused
    }
}

pub(crate) fn visibility_changed(state: &mut State, visible: bool, tx: &mut Tx) {
    state.visible = visible;
    if visible && !state.display_updates_paused {
        state.next_refresh_at = 0.0;
        tx.wake_after(Duration::ZERO);
    }
}

pub(crate) fn view(state: &State, cx: &mut elaris_ui::Cx<State>) -> elaris_ui::El {
    view::view(state, cx)
}

pub(crate) fn export(state: &mut State, tx: &mut Tx) {
    let selected_browser_window_id = state.selected_browser_window_id;
    let options = elaris_ui::FileDialogOptions {
        title: "Export Performance Capture".to_owned(),
        file_name: Some("elaris-performance.json".to_owned()),
        ..Default::default()
    }
    .filter("JSON Capture", &["json"]);
    tx.save_file(
        options,
        move |state: &mut State, result: FileDialogResult, _| match result {
            Ok(Some(path)) => {
                let exported = selected_browser_window_id.and_then(|id| {
                    app::with_performance_recorder(id, |recorder| recorder.write_capture(&path))
                });
                state.status = Some(match exported {
                    Some(Ok(())) => "Capture exported.".to_owned(),
                    Some(Err(error)) => format!("Export failed: {error}"),
                    None => "The selected browser window closed before export.".to_owned(),
                });
            }
            Ok(None) => {}
            Err(error) => state.status = Some(format!("Could not open the save dialog: {error}")),
        },
    );
}

fn set_capture(
    state: &mut State,
    operation: impl FnOnce(&elaris_ui::performance::PerformanceRecorder),
) -> bool {
    let Some(id) = state.selected_browser_window_id else {
        return false;
    };
    if app::with_performance_recorder(id, operation).is_some() {
        state.refresh_from_registry();
        true
    } else {
        state.status = Some("The selected browser window has closed.".to_owned());
        false
    }
}

fn start_capture(state: &mut State) {
    set_capture(state, |recorder| {
        recorder.enable();
        recorder.resume();
    });
}

fn stop_capture(state: &mut State) {
    set_capture(state, elaris_ui::performance::PerformanceRecorder::disable);
}

fn pause_capture(state: &mut State) {
    set_capture(state, elaris_ui::performance::PerformanceRecorder::pause);
}

fn resume_capture(state: &mut State) {
    set_capture(state, elaris_ui::performance::PerformanceRecorder::resume);
}

fn clear_capture(state: &mut State) {
    if set_capture(state, elaris_ui::performance::PerformanceRecorder::clear) {
        state.selected_frame = None;
        state.status = Some("Captured history cleared.".to_owned());
    }
}

pub(crate) fn toggle_gpu_diagnostics(state: &mut State) {
    let Some((window_id, enabled)) = state
        .selected_browser()
        .map(|browser| (browser.id, browser.snapshot.gpu_diagnostics_enabled))
    else {
        return;
    };
    if app::with_performance_recorder(window_id, |recorder| {
        recorder.set_gpu_diagnostics_enabled(!enabled)
    })
    .is_some()
    {
        state.refresh_from_registry();
        state.status = Some(if enabled {
            "GPU diagnostics disabled; CPU recording can continue.".to_owned()
        } else {
            "GPU diagnostics enabled for future frames.".to_owned()
        });
    } else {
        state.status =
            Some("The selected browser window closed before GPU diagnostics changed.".to_owned());
    }
}

fn toggle_display_updates(state: &mut State, tx: &mut Tx) {
    state.display_updates_paused = !state.display_updates_paused;
    if state.display_updates_paused {
        return;
    }
    state.next_refresh_at = 0.0;
    state.refresh_from_registry();
    tx.wake_after(Duration::ZERO);
}

#[cfg(test)]
mod tests {
    use super::*;
    use elaris_ui::performance::Metric;

    fn source(id: u64) -> PerformanceSource {
        PerformanceSource {
            browser_window_id: id,
            enabled: true,
            paused: false,
            recording: true,
            snapshot: Some(PerformanceSnapshot::default()),
        }
    }

    #[test]
    fn refresh_is_throttled_to_two_hz_and_resumes_after_pause() {
        let mut state = State::default();
        assert!(refresh_due(&mut state, 0.0));
        assert!(!refresh_due(&mut state, 0.499));
        assert!(refresh_due(&mut state, 0.5));

        state.display_updates_paused = true;
        assert!(!state.can_refresh());
        state.display_updates_paused = false;
        assert!(state.can_refresh());
        state.visible = false;
        assert!(!state.can_refresh());
    }

    #[test]
    fn window_selection_survives_refresh_and_moves_when_window_closes() {
        let mut state = State::default();
        state.refresh_from_sources(vec![source(11), source(22)]);
        let selected = state
            .browsers
            .iter()
            .find(|browser| browser.label == "Window 2")
            .map(|browser| browser.id);
        assert!(state.select_browser_id(selected));
        assert_eq!(state.selected_browser_window_id, Some(22));

        state.refresh_from_sources(vec![source(11)]);
        assert_eq!(state.selected_browser_window_id, Some(11));
        assert_eq!(
            state.status.as_deref(),
            Some("The selected browser window closed.")
        );
        assert!(state.refresh_from_sources(vec![]));
        assert!(!state.refresh_from_sources(vec![]));
    }

    #[test]
    fn unchanged_snapshot_is_reused_by_window_id_until_replaced() {
        let mut state = State::default();
        let mut initial = source(22);
        let snapshot = initial.snapshot.as_mut().unwrap();
        snapshot.snapshot_revision = 7;
        snapshot.windows.reserve(1);
        let storage = snapshot.windows.as_ptr();
        assert!(state.refresh_from_sources(vec![initial]));

        let unchanged = || PerformanceSource {
            snapshot: None,
            ..source(22)
        };
        assert!(!state.refresh_from_sources(vec![unchanged()]));
        assert!(state.refresh_from_sources(vec![source(11), unchanged()]));
        let selected = state.selected_browser().unwrap();
        assert_eq!(selected.label, "Window 2");
        assert_eq!(selected.snapshot.snapshot_revision, 7);
        assert_eq!(selected.snapshot.windows.as_ptr(), storage);

        let mut updated = source(22);
        updated.snapshot.as_mut().unwrap().snapshot_revision = 8;
        assert!(state.refresh_from_sources(vec![source(11), updated]));
        assert_eq!(
            state.selected_browser().unwrap().snapshot.snapshot_revision,
            8
        );
    }

    #[test]
    fn empty_snapshot_reports_no_frames_and_keeps_gpu_unavailable() {
        let mut state = State::default();
        state.refresh_from_sources(vec![source(1)]);
        assert!(state.frames().is_empty());
        for metric in [GraphMetric::GpuExecution, GraphMetric::GpuRenderPass] {
            assert_eq!(model::frame_graph(&state, metric).scale_ms, None);
        }
        assert_eq!(model::statistics(&state, Metric::TotalCpu), None);
    }

    #[test]
    fn inspector_sections_and_display_controls_follow_user_input() {
        use elaris_ui::{Env, Runtime};

        fn press(ui: &mut Runtime<State>, label: &str) {
            let [x, y, w, h] = ui
                .elements()
                .into_iter()
                .find(|el| !el.exiting && el.text.as_deref() == Some(label))
                .unwrap_or_else(|| panic!("missing button: {label}"))
                .rect;
            let (x, y) = (x + w / 2.0, y + h / 2.0);
            ui.pointer_move(x, y);
            ui.pointer_down(x, y);
            ui.pointer_up(x, y);
            ui.frame(0.016);
        }

        let mut state = State::default();
        state.refresh_from_sources(vec![source(1)]);
        let mut ui = Runtime::new(state, view, (1040., 720.), Env::default());
        ui.set_system_reduced_motion(true);
        ui.frame(0.016);

        press(&mut ui, "Pause display");
        assert!(!ui.state.can_refresh());
        for (tab, content) in [
            ("Animations", "Animation sources · retained frames"),
            ("Invalidation", "Request causes · retained frames"),
            ("Resources", "Recorder frame-history storage"),
            ("Overview", "Presentation classifications"),
            ("Frames", "No frames in this capture"),
        ] {
            press(&mut ui, tab);
            assert!(
                ui.elements()
                    .iter()
                    .any(|el| !el.exiting && el.text.as_deref() == Some(content)),
                "missing {content} in {tab}"
            );
        }
        press(&mut ui, "GPU pass");
        assert_eq!(ui.state.graph_metric, GraphMetric::GpuRenderPass);
        press(&mut ui, "Resume display");
        assert!(ui.state.can_refresh());
    }
}
