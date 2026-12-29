// SPDX-License-Identifier: GPL-3.0-only

//! Scrolling the tab list to the active tab's row when that row changes, or when the list gets too
//! short for it. A list scrolled away by hand otherwise stays where it is.

use std::cell::Cell;
use std::rc::Rc;

use elaris_session::spaces::SpaceId;
use elaris_ui::Tx;

use super::tabs::{covering_folder, reveal_folder, reveal_tab};
use crate::app::AppState;
use crate::tab::{FolderId, TabId, TabSection};
use crate::ui::horizontal_tabs;
use crate::ui::split_tabs;

/// Which row stands for the active tab, and in which list.
#[derive(Clone, Copy, PartialEq)]
struct Place {
    tab: TabId,
    space: SpaceId,
    section: TabSection,
    folder: Option<FolderId>,
    /// The first pane of its split, whose row the panes share.
    leader: Option<TabId>,
}

#[derive(Default)]
pub(super) struct Reveal {
    /// Where the active tab's row was while a list was last there.
    active: Option<Place>,
    /// How tall that list was, how far it was scrolled, and whether the row showed whole in it.
    height: f32,
    offset: f32,
    shown: bool,
    /// When a row was last asked for.
    asked: Option<f64>,
    /// The space of the list that was laid out last, whose scroll offset is the one kept.
    pub(super) listed: Option<SpaceId>,
}

impl Reveal {
    /// Whether a row was asked for at `clock`, in this frame.
    pub(super) fn asked_at(&self, clock: f64) -> bool {
        self.asked == Some(clock)
    }
}

/// Whether the sidebar has a tab list to scroll.
fn has_list(state: &AppState) -> bool {
    let sidebar = &state.sidebar;
    state.setup.as_ref().is_none_or(|setup| setup.finishing)
        && !state.is_mini()
        && state.browser.fullscreen_tab().is_none()
        && (state.horizontal_tabs()
            || !sidebar.collapsed
            || sidebar.collapsing
            || sidebar.peeking
            || sidebar.peek_closing)
}

/// Scrolls to the active tab's row when another tab or list takes the screen, when the row moves
/// to another section, folder or split, or when the list gets too short for it. Returns whether it
/// asked.
pub(crate) fn reveal_active(state: &mut AppState, tx: &mut Tx) -> bool {
    if !has_list(state) {
        return false;
    }
    let offset = state.tab_drag.scroll_live().get()[0];
    if state.tab_drag.drag_over() {
        // A drag scrolls the list itself, and the list stays where that leaves it.
        let reveal = &mut state.sidebar.reveal;
        reveal.shown &= offset == reveal.offset;
        return false;
    }
    let Some(tab) = state.browser.active_tab() else {
        // The list of an empty space is another one, so the next tab's row is asked for afresh.
        state.sidebar.reveal.active = None;
        return false;
    };
    let (id, section) = (tab.id(), tab.section());
    let at = Place {
        tab: id,
        space: state.browser.active_space(),
        section,
        folder: tab.folder(),
        leader: split_tabs::members(state, section, id).map(|panes| panes[0]),
    };
    let covering = covering_folder(state, tab);
    let height = state.tab_drag.list_height();
    let last = &state.sidebar.reveal;
    if state.horizontal_tabs() && last.active == Some(at) && tx.viewport_changed() {
        let key = covering.map_or_else(
            || horizontal_tabs::reveal_key(state, tab),
            super::tabs::folder_key,
        );
        keep_visible_on_resize(at, key, tx);
        return false;
    }
    // A row scrolled away in the frame that made the list shorter wouldn't show at the old height
    // either.
    let cut_off = last.shown
        && height < last.height
        && state.tab_drag.row_whole_in(last.height, id, covering) != Some(false);
    // A favourite has no row in the list.
    let asks = (state.horizontal_tabs() || section != TabSection::Favourite)
        && (last.active != Some(at) || cut_off);
    // A long list forgets the row it no longer has room for. Until it scrolls, that row still
    // counts as shown, as it was before the list got shorter.
    let whole = state.tab_drag.row_whole(id, covering);
    let shown = asks || whole.unwrap_or(last.shown && offset == last.offset);
    if asks {
        match covering {
            Some(folder) if state.horizontal_tabs() => tx.scroll_into_view_in(
                crate::ui::horizontal_tabs::SCROLL,
                super::tabs::folder_key(folder),
            ),
            Some(folder) => reveal_folder(folder, tx),
            None => reveal_tab(state, tab, tx),
        }
    }
    let reveal = &mut state.sidebar.reveal;
    reveal.active = Some(at);
    reveal.height = height;
    reveal.offset = offset;
    reveal.shown = shown;
    if asks {
        reveal.asked = Some(tx.clock());
    }
    asks
}

fn keep_visible_on_resize(at: Place, key: String, tx: &mut Tx) {
    let viewport = Rc::new(Cell::new(None));
    let read = viewport.clone();
    tx.read_layout_if(horizontal_tabs::SCROLL, move |_: &mut AppState, rect, _| {
        read.set(rect);
        false
    });
    tx.read_layout_if(key.clone(), move |state: &mut AppState, rect, tx| {
        let Some([left, _, width, _]) = viewport.get() else {
            return false;
        };
        let reveal = &mut state.sidebar.reveal;
        if !state.tab_drag.drag_over() && reveal.active == Some(at) {
            reveal.height = width;
            reveal.offset = state.tab_drag.scroll_live().get()[0];
            reveal.shown =
                rect.is_some_and(|[x, _, w, _]| x >= left - 0.5 && x + w <= left + width + 0.5);
            if reveal.shown {
                reveal.asked = Some(tx.clock());
                tx.scroll_into_view_in(horizontal_tabs::SCROLL, key);
            }
        }
        false
    });
}
