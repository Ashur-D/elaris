// SPDX-License-Identifier: GPL-3.0-only

use std::borrow::Cow;
use std::ops::Range;

use elaris_ui::{Key, KeyEvent, Mods, Tx};
use elaris_ui_kit::RovingOutcome;

use super::lines::Lines;
use super::{icon, row};
use crate::app::AppState;
use crate::browser::Browser;
use crate::tab::{TabId, TabSection};
use crate::ui::sidebar::drag::{PreviewItem, RowKind};

struct Stop<'a> {
    key: (&'static str, u64),
    label: Cow<'a, str>,
    line: usize,
    activate: Option<TabId>,
}

fn stops<'a>(lines: &Lines, browser: &'a Browser) -> Vec<Stop<'a>> {
    let mut stops = Vec::with_capacity(lines.rows.len());
    for (line, item) in lines.rows.iter().enumerate() {
        let id = match item.kind {
            RowKind::Header(id) => {
                if let Some(folder) = browser.folder(id) {
                    stops.push(Stop {
                        key: ("folder", id.raw()),
                        label: Cow::Borrowed(&folder.name),
                        line,
                        activate: None,
                    });
                }
                continue;
            }
            RowKind::Item(PreviewItem::Tab(id)) => id,
            _ => continue,
        };
        let tabs = item
            .split
            .as_ref()
            .map_or(std::slice::from_ref(&id), |split| split.panes.as_slice());
        for &id in tabs {
            let Some(tab) = lines.tab(browser, id) else {
                continue;
            };
            stops.push(Stop {
                key: ("tab", id.raw()),
                label: Cow::Borrowed(tab.label()),
                line,
                activate: Some(id),
            });
            if let Some(speaker) = icon::Speaker::of(tab) {
                stops.push(Stop {
                    key: ("audio", id.raw()),
                    label: Cow::Borrowed(speaker.label()),
                    line,
                    activate: None,
                });
            }
            if tab.section() == TabSection::Pinned && tab.left_pinned_page() {
                let page = tab.pinned_page().map_or("", |page| page.title.as_str());
                stops.push(Stop {
                    key: ("pinned-back", id.raw()),
                    label: Cow::Owned(row::pinned_back_label(page)),
                    line,
                    activate: None,
                });
            }
        }
    }
    stops
}

/// The stop above or below `stops[at]` in a grid whose rows show `rows` of the list's lines, in the
/// same column or the last one of a shorter row.
fn vertical_stop(stops: &[Stop], rows: &[Range<usize>], at: usize, down: bool) -> Option<usize> {
    let line = stops[at].line;
    let row = rows.iter().position(|row| row.contains(&line))?;
    let next = rows.get(if down { row + 1 } else { row.checked_sub(1)? })?;
    let target = (next.start + line - rows[row].start).min(next.end - 1);
    stops.iter().position(|stop| stop.line == target)
}

/// `grid` lists the lines each row shows while the section is a grid.
pub(super) fn move_focus(
    lines: &Lines,
    grid: Option<&[Range<usize>]>,
    section: TabSection,
    state: &mut AppState,
    event: &KeyEvent,
    tx: &mut Tx,
) -> bool {
    if state.tab_drag.is_dragging()
        || !matches!(
            event.key,
            Key::Home | Key::End | Key::Up | Key::Down | Key::Left | Key::Right | Key::Text(_)
        )
    {
        return false;
    }
    let Some((prefix, id)) = tx.focused().and_then(|key| key.rsplit_once('-')) else {
        return false;
    };
    let Ok(id) = id.parse() else { return false };
    let stops = stops(lines, &state.browser);
    let Some(at) = stops.iter().position(|stop| stop.key == (prefix, id)) else {
        return false;
    };
    let nav = &mut state.sidebar.tab_navigation;
    if nav.current() != Some(at) {
        nav.set_active(Some(at));
    }
    let vertical = matches!(event.key, Key::Up | Key::Down) && event.mods == Mods::default();
    let index = if let Some(rows) = grid.filter(|_| vertical) {
        let Some(index) = vertical_stop(&stops, rows, at, event.key == Key::Down) else {
            return false;
        };
        nav.set_active(Some(index));
        index
    } else if let RovingOutcome::Moved(index) = nav.handle_key(
        event,
        tx.key_direction(),
        tx.clock(),
        stops.len(),
        |i| &stops[i].label,
        |_| false,
    ) {
        index
    } else {
        return false;
    };
    let Stop {
        key: (prefix, id),
        line,
        activate,
        ..
    } = stops[index];
    if let Some(tab) = activate {
        row::activate_pressed(state, tab, tx);
    }
    let row = match lines.rows[line].kind {
        RowKind::Item(PreviewItem::Tab(id))
            if grid.is_some() && lines.rows[line].split.is_none() =>
        {
            super::tab_key(state, id, section)
        }
        _ => lines.rows[line].key(state, section),
    };
    tx.scroll_into_view_in("tabs-scroll", row);
    tx.focus_when_shown(format!("{prefix}-{id}"), true);
    true
}
