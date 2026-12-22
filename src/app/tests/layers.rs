// SPDX-License-Identifier: GPL-3.0-only

//! What a window costs the GPU beyond its one pass. A layer is a texture of its own and at least
//! one more pass, on every frame that shows it.

use elaris_core::settings::AddressBarPosition;
use elaris_ui::render::Kind;
use elaris_ui::{Env, Runtime};

use super::*;

fn window(state: AppState) -> Runtime<AppState> {
    let mut window = Runtime::new(state, crate::ui::view, (1200.0, 760.0), Env::new(true, 2.0));
    window.poll = Some(crate::app::poll);
    window.frame(0.0);
    window.frame(1.0);
    window
}

fn layers(window: &Runtime<AppState>) -> usize {
    window
        .instances
        .iter()
        .filter(|draw| draw.kind() == Some(Kind::Layer))
        .count()
}

/// The most layers any of the next `frames` shows.
fn most_layers(window: &mut Runtime<AppState>, frames: usize) -> usize {
    let shown = (0..frames).map(|_| {
        window.frame(1.0 / 60.0);
        layers(window)
    });
    shown.max().unwrap_or(0)
}

#[test]
fn a_loading_page_takes_a_layer_only_while_its_bar_fades() {
    for position in AddressBarPosition::ALL {
        let mut state = AppState::new(Some("https://example.org/"));
        state.set_address_bar(position);
        let tab = state.browser.active_tab().unwrap().id();
        let mut window = window(state);
        let (quiet, draws) = (layers(&window), window.instances.len());
        let reach = |window: &mut Runtime<AppState>, progress: f32| {
            window.update(|state, _| {
                state.browser.tab_mut(tab).unwrap().load_progress.value = progress;
            });
        };
        // It fades in and out as one picture, since its lights lie over each other.
        reach(&mut window, 0.1);
        let arriving = most_layers(&mut window, 60);
        assert!(arriving <= quiet + 1, "{position:?}: {arriving}");
        for progress in [0.1, 0.35, 0.6, 0.8] {
            reach(&mut window, progress);
            // Longer than one sweep of the pulse.
            let loading = most_layers(&mut window, 90);
            assert_eq!(loading, quiet, "{position:?} at {progress}");
            assert!(
                window.instances.len() >= draws + 8,
                "{position:?} at {progress}: the bar and its lights are drawn"
            );
        }
        reach(&mut window, 1.0);
        let leaving = most_layers(&mut window, 120);
        assert!(leaving <= quiet + 1, "{position:?}: {leaving}");
        assert_eq!(
            (layers(&window), window.instances.len()),
            (quiet, draws),
            "{position:?}: once it is gone"
        );
    }
}
