// SPDX-License-Identifier: GPL-3.0-only

use crate::app::AppState;
use crate::ui::components::anchored_panel::{AnchoredPanel, move_selection};
use crate::ui::theme::{self, Theme};
use elaris_core::downloads::{DownloadId, DownloadRef};
use elaris_ui::tok::type_;
use elaris_ui::{Cx, El, Key, MotionSource, ScrollSpec, Transition, Tx, col, icon, row, text};

use super::actions::Action;
use super::list;

/// Shows or hides the Downloads panel.
pub(crate) fn toggle(state: &mut AppState, tx: &mut Tx) {
    state.downloads_open = !state.downloads_open;
    if state.downloads_open {
        state.omnibox.close();
        state.shortcut_cheatsheet_open = false;
        let rows = state.downloads_page.rows(&state.browser, "");
        state.downloads_shelf.selected = rows.transfers.first().map(|row| (row.id, 0));
        tx.focus("downloads-panel", false);
    }
    tx.animated();
}

fn close(state: &mut AppState, tx: &mut Tx) {
    state.downloads_open = false;
    tx.focus(crate::ui::viewport::focus_key(&state.browser), false);
}

pub(crate) fn reconcile(state: &mut AppState, tx: &mut Tx) {
    let rows = state.downloads_page.rows(&state.browser, "");
    let entries = &rows.transfers;
    let previous = state.downloads_shelf.selected;
    let next = previous.map_or(0, |(id, hint)| {
        position(entries, id, hint).unwrap_or_else(|| hint.min(entries.len().saturating_sub(1)))
    });
    let selection = entries.get(next).map(|row| (row.id, next));
    state.downloads_shelf.selected = selection;
    if !tx.focus_within("downloads-panel") {
        return;
    }
    if let Some(key) = tx.focused()
        && tx.focus_within("downloads-list")
        && previous.is_some_and(|(id, _)| tx.focus_within(&list::panel_key(id)))
        && !entries.get(next).is_some_and(|row| {
            state
                .browser
                .with_download(*row, |item| Action::has_panel_button(item, key))
                .unwrap_or(false)
        })
    {
        tx.focus("downloads-panel", tx.focus_visible());
    }
    if previous != selection
        && tx.focus_visible()
        && let Some((id, _)) = selection
    {
        tx.scroll_into_view_in("downloads-list", list::panel_key(id));
    }
}

/// The Downloads panel over the window, or `None` while it is closed.
pub(crate) fn view(
    state: &AppState,
    cx: &mut Cx<AppState>,
    theme: &Theme,
    frontmost: bool,
) -> Option<El> {
    if !state.downloads_open {
        return None;
    }
    let rows = state.downloads_page.rows(&state.browser, "");
    let reduced = cx.is_reduced_motion();
    let anchor = AnchoredPanel::new(state, cx, "downloads-panel", frontmost);
    let list_limit = anchor
        .list_limit(theme::DOWNLOADS_HEADER_HEIGHT)
        .min(theme::DOWNLOADS_MAX_HEIGHT);
    let mut panel = anchor
        .surface(theme)
        .modal_tx(true, |state: &mut AppState, tx| close(state, tx))
        .focusable(true)
        .autofocus()
        .on_key(on_key)
        .role("dialog")
        .label("Downloads")
        .diagnostic_animation_source(MotionSource::Downloads)
        .child(header(state, rows.active, theme))
        .child(if rows.transfers.is_empty() {
            empty(state, theme)
        } else {
            col()
                .key("downloads-list")
                .w_full()
                .max_h(list_limit)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .overscroll_behavior_y(elaris_ui::OverscrollBehavior::Contain)
                .child(list::panel(state, rows, theme, reduced))
        });
    if let Some((id, _)) = state.downloads_shelf.selected {
        panel = panel.active_descendant(list::panel_key(id));
    }
    let scrim = anchor.wrap(cx, theme, "downloads-scrim", panel);
    Some(scrim.diagnostic_animation_source(MotionSource::Downloads))
}

fn header(state: &AppState, active: usize, theme: &Theme) -> El {
    let summary = match (active, state.browser.private) {
        (0, true) => Some("Not saved in private windows".to_owned()),
        (0, false) => None,
        (1, _) => Some("1 in progress".to_owned()),
        (count, _) => Some(format!("{count} in progress")),
    };
    row()
        .key("downloads-header")
        .w_full()
        .h(theme::DOWNLOADS_HEADER_HEIGHT)
        .px(theme::ROW_PADDING)
        .gap(theme::ROW_GAP + 4.0)
        .center_y()
        .child(icon(&crate::ui::icons::DOWNLOAD, theme::OMNIBOX_SEARCH_ICON).color(theme.icon))
        .child(
            text("Downloads")
                .font(theme::OMNIBOX_INPUT_TEXT)
                .color(theme.text)
                .single_line()
                .grow(1.0),
        )
        .children(summary.map(|summary| {
            text(summary)
                .key("downloads-summary")
                .font(type_::LABEL)
                .color(theme.text_muted)
                .single_line()
                .transition(Transition::opacity())
        }))
}

fn empty(state: &AppState, theme: &Theme) -> El {
    let message = if state.browser.private {
        "Files you download in this private window appear here until it closes."
    } else {
        "Files you download appear here."
    };
    crate::ui::components::widgets::message(
        &crate::ui::icons::DOWNLOAD,
        "No downloads yet",
        message,
        theme,
    )
    .key("downloads-empty")
}

/// ↑ and ↓ move the selection as in the omnibox; Return runs the selected row's main action and
/// Delete cancels it or takes it off the list.
fn on_key(state: &mut AppState, event: &elaris_ui::KeyEvent, tx: &mut Tx) -> bool {
    if matches!(event.key, Key::Enter | Key::Backspace | Key::Delete) {
        if tx.focused() != Some("downloads-panel") || event.mods != elaris_ui::Mods::default() {
            return false;
        }
        if tx.key_repeat() {
            return true;
        }
    }
    let rows = state.downloads_page.rows(&state.browser, "");
    let transfers = &rows.transfers;
    let selected = state
        .downloads_shelf
        .selected
        .and_then(|(id, hint)| position(transfers, id, hint));
    if let Some(next) = move_selection(event, selected, transfers.len()) {
        tx.focus("downloads-panel", true);
        select(state, transfers, next, tx);
        return true;
    }
    if !matches!(event.key, Key::Enter | Key::Backspace | Key::Delete) {
        return false;
    }
    let Some(index) = selected else {
        return false;
    };
    let row = transfers[index];
    let Some(Some(action)) = state.browser.with_download(row, |download| {
        if event.key == Key::Enter {
            Action::primary(download)
        } else {
            Some(Action::dismiss(download))
        }
    }) else {
        return false;
    };
    action.run(state, row.id, tx);
    if action == Action::Open {
        close(state, tx);
    } else if event.key != Key::Enter {
        tx.animated();
    }
    true
}

fn position(rows: &[DownloadRef], id: DownloadId, hint: usize) -> Option<usize> {
    if rows.get(hint).is_some_and(|row| row.id == id) {
        Some(hint)
    } else {
        rows.iter().position(|row| row.id == id)
    }
}

pub(super) fn remove(
    state: &mut AppState,
    id: DownloadId,
    tx: &mut Tx,
) -> Result<(), crate::browser::Error> {
    let index = if state.downloads_open {
        let rows = state.downloads_page.rows(&state.browser, "");
        let hint = state.downloads_shelf.selected.map_or(0, |(_, index)| index);
        position(&rows.transfers, id, hint)
    } else {
        None
    };
    state.browser.remove_download(id)?;
    if let Some(index) = index {
        let rows = state.downloads_page.rows(&state.browser, "");
        tx.focus("downloads-panel", tx.by_keys());
        select(
            state,
            &rows.transfers,
            index.min(rows.transfers.len().saturating_sub(1)),
            tx,
        );
    }
    state.toasts.show(tx, "Download removed from list");
    Ok(())
}

fn select(state: &mut AppState, rows: &[DownloadRef], index: usize, tx: &mut Tx) {
    state.downloads_shelf.selected = rows.get(index).map(|row| (row.id, index));
    if let Some((id, _)) = state.downloads_shelf.selected {
        tx.scroll_into_view_in("downloads-list", list::panel_key(id));
    }
    tx.animated();
}
