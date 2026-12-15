// SPDX-License-Identifier: GPL-3.0-only

//! Folders among the strip's regular tabs, drawn as Chrome draws tab groups. A folder is a chip
//! in its colour with its icon and name, with a line in that colour under its tabs while it is open; a closed folder is
//! the chip alone. A subfolder is its own chip inside its parent's run, and the line under its
//! tabs takes its colour.
//!
//! Every chip and tab sits in its own holder, all side by side in one row, so a dragged tab keeps
//! its place in the tree as it moves into or out of a folder.

use std::collections::{HashMap, HashSet};

use elaris_ui::tok::type_;
use elaris_ui::{El, TextStyle, Tx, el, row, text};

use super::widths::{label_width, unit_width};
use crate::app::AppState;
use crate::browser::folders::{Folder, LineKind};
use crate::tab::{FolderId, TabId, TabSection};
use crate::ui::components::controls::keyboard_reachable;
use crate::ui::components::hover_highlight;
use crate::ui::sidebar::drag::{PreviewItem, PreviewRow, RowKind};
use crate::ui::sidebar::folder_panel;
use crate::ui::sidebar::tabs::{folder_drag_handler, folder_glyph, folder_key, name_field};
use crate::ui::split_tabs::{Unit, members, units};
use crate::ui::theme::{self, Theme};

const CHIP_HEIGHT: f32 = 20.0;
const CHIP_RADIUS: f32 = 6.0;
/// Chrome pads the name by 6 on each side; Helium widens the chip by 8 in all.
const CHIP_PADDING: f32 = 10.0;
/// The room on each side of a chip, inside its holder.
const CHIP_MARGIN: f32 = 2.0;
const CHIP_ICON: f32 = 12.0;
const CHIP_ICON_GAP: f32 = 4.0;
const CHIP_TYPE: TextStyle = TextStyle::new(12.5, 600.0);
/// The chip's width while its name is edited.
const RENAME_WIDTH: f32 = 140.0;
const LINE_HEIGHT: f32 = 2.0;
/// How far a run's line starts inside its chip, and stops short of its last tab, so it never
/// sticks out past the active tab.
const LINE_START: f32 = 4.0;
const LINE_END: f32 = 2.0;

/// One thing the strip shows among its regular tabs.
#[derive(Clone, Copy)]
pub(super) enum Entry {
    Chip(FolderId),
    /// The unit at this index of [`Strip::units`].
    Unit(usize),
}

pub(super) struct StripLine {
    pub(super) entry: Entry,
    /// The holder's key, which a tab or folder keeps while it turns into its drag slot.
    pub(super) key: String,
    /// The open folders it sits in, outermost first. An open folder's chip sits in its own.
    folders: Vec<FolderId>,
}

/// The regular tabs as the strip lays them out: chips and units in order.
pub(super) struct Strip {
    pub(super) units: Vec<Unit>,
    pub(super) lines: Vec<StripLine>,
}

/// The regular tabs hidden in closed folders, which take no room in the strip.
pub(super) fn hidden_tabs(state: &AppState) -> HashSet<TabId> {
    state
        .folder_outline(TabSection::Regular)
        .into_iter()
        .filter_map(|line| match line.kind {
            LineKind::Tab(id) if line.hidden => Some(id),
            _ => None,
        })
        .collect()
}

/// The strip's regular tabs and folders, with the drag's slots in place.
pub(super) fn strip(state: &AppState) -> Strip {
    let rows = state.tab_drag.preview_rows(
        TabSection::Regular,
        &state.folder_outline(TabSection::Regular),
    );
    build(state, &rows)
}

fn build(state: &AppState, rows: &[PreviewRow]) -> Strip {
    let items: Vec<PreviewItem> = rows
        .iter()
        .filter_map(|row| match row.kind {
            RowKind::Item(item) => Some(item),
            RowKind::Header(_) => None,
        })
        .collect();
    let units = units(state, TabSection::Regular, &items);
    // A unit shows where its first shown item is; a split's other panes add nothing.
    let mut unit_at: HashMap<PreviewItem, usize> = HashMap::new();
    for (index, unit) in units.iter().enumerate() {
        let first = match unit {
            Unit::Item(item) => Some(*item),
            Unit::Split(split) => {
                rows.iter()
                    .filter(|row| !row.hidden)
                    .find_map(|row| match row.kind {
                        RowKind::Item(item @ PreviewItem::Tab(id)) if split.panes.contains(&id) => {
                            Some(item)
                        }
                        _ => None,
                    })
            }
        };
        if let Some(first) = first {
            unit_at.insert(first, index);
        }
    }
    let dragged_folder = state.tab_drag.dragged_folder();
    let line_tab = |id: TabId| members(state, TabSection::Regular, id).map_or(id, |panes| panes[0]);
    // The folders the current row sits in, with their depths and whether each is open.
    let mut stack: Vec<(FolderId, usize, bool)> = Vec::new();
    let mut lines = Vec::new();
    for row in rows.iter().filter(|row| !row.hidden) {
        while stack
            .last()
            .is_some_and(|&(_, depth, _)| depth >= row.depth)
        {
            stack.pop();
        }
        let (entry, key) = match row.kind {
            RowKind::Header(folder) => {
                let open = state
                    .browser
                    .folder(folder)
                    .is_some_and(|folder| !folder.collapsed);
                stack.push((folder, row.depth, open));
                (Entry::Chip(folder), strip_folder_key(folder))
            }
            RowKind::Item(item) => {
                let Some(&unit) = unit_at.get(&item) else {
                    continue;
                };
                let key = match (item, dragged_folder) {
                    (PreviewItem::DropSlot(_, false), _) => "strip-drop-line".to_owned(),
                    (PreviewItem::SourceSlot(_) | PreviewItem::DropSlot(..), Some(folder)) => {
                        strip_folder_key(folder)
                    }
                    (
                        PreviewItem::Tab(id)
                        | PreviewItem::SourceSlot(id)
                        | PreviewItem::DropSlot(id, true),
                        _,
                    ) => format!("strip-line-{}", line_tab(id).raw()),
                };
                (Entry::Unit(unit), key)
            }
        };
        let folders = stack
            .iter()
            .filter(|&&(_, _, open)| open)
            .map(|&(folder, _, _)| folder)
            .collect();
        lines.push(StripLine {
            entry,
            key,
            folders,
        });
    }
    Strip { units, lines }
}

fn strip_folder_key(folder: FolderId) -> String {
    format!("strip-folder-{}", folder.raw())
}

/// The width a folder's chip takes with its margins: as wide as it last drew, else about its
/// name's width.
fn chip_room(state: &AppState, folder: FolderId) -> f32 {
    let chip = if state.renaming_folder == Some(folder) {
        RENAME_WIDTH
    } else {
        elaris_ui::memo::layout_size(&folder_key(folder))
            .map(|[width, _]| width)
            .unwrap_or_else(|| {
                let name = state
                    .browser
                    .folder(folder)
                    .map_or("", |folder| folder.name.as_str());
                CHIP_ICON + CHIP_ICON_GAP + label_width(name) + 2.0 * CHIP_PADDING
            })
    };
    chip + 2.0 * CHIP_MARGIN
}

/// The width of one entry of `strip`, a dragged folder's slot as wide as its chip.
fn entry_width(state: &AppState, strip: &Strip, entry: Entry, widths: &HashMap<TabId, f32>) -> f32 {
    match entry {
        Entry::Chip(folder) => chip_room(state, folder),
        Entry::Unit(unit) => match (&strip.units[unit], state.tab_drag.dragged_folder()) {
            (
                Unit::Item(PreviewItem::SourceSlot(_) | PreviewItem::DropSlot(_, true)),
                Some(folder),
            ) => chip_room(state, folder),
            (unit, _) => unit_width(state, TabSection::Regular, unit, widths),
        },
    }
}

/// The width the regular tabs take, with a gap between each entry.
pub(super) fn strip_width(state: &AppState, strip: &Strip, widths: &HashMap<TabId, f32>) -> f32 {
    let entries = strip
        .lines
        .iter()
        .map(|line| entry_width(state, strip, line.entry, widths))
        .sum::<f32>();
    entries + strip.lines.len().saturating_sub(1) as f32 * theme::TAB_GAP
}

/// The room every shown chip takes, each with the gap after it.
pub(super) fn chips_width(state: &AppState) -> f32 {
    state
        .folder_outline(TabSection::Regular)
        .iter()
        .filter_map(|line| match line.kind {
            LineKind::Header(folder) if !line.hidden => {
                Some(chip_room(state, folder) + theme::TAB_GAP)
            }
            _ => None,
        })
        .sum()
}

/// Holds `element`, the entry at `index` of `strip`, with its part of the folder line under it:
/// in the colour of the innermost open folder it sits in, carried over the gap to the next entry
/// while that one stays in the same run.
pub(super) fn holder(
    state: &AppState,
    strip: &Strip,
    index: usize,
    element: El,
    theme: &Theme,
) -> El {
    let line = &strip.lines[index];
    let mut holder = row()
        .key(line.key.as_str())
        .h(theme::HORIZONTAL_TAB_HEIGHT)
        .center_y()
        .child(element);
    if let Some(&folder) = line.folders.last() {
        let color = state.browser.folder(folder).and_then(|folder| folder.color);
        let previous = index
            .checked_sub(1)
            .map(|at| &strip.lines[at])
            .is_some_and(|previous| previous.folders.first() == line.folders.first());
        let next = strip
            .lines
            .get(index + 1)
            .is_some_and(|next| next.folders.first() == line.folders.first());
        let start = if previous {
            0.0
        } else {
            CHIP_MARGIN + LINE_START
        };
        let end = if next { -theme::TAB_GAP } else { LINE_END };
        let below = (theme::HORIZONTAL_STRIP_HEIGHT - theme::HORIZONTAL_TAB_HEIGHT) / 2.0;
        holder = holder.child(
            el().key(format!("{}-folder-line", line.key))
                .pin(Some(start), None, Some(end), Some(-below))
                .h(LINE_HEIGHT)
                .fill(theme.folder_chip(color).0)
                .inert()
                .a11y_hidden(),
        );
    }
    holder
}

/// A folder's chip: its icon and name on its colour. Pressing it or Enter opens or closes the folder, the
/// secondary press or the Menu key opens the folder menu, and dragging it moves the whole folder.
pub(super) fn chip(state: &AppState, folder: &Folder, theme: &Theme) -> El {
    let id = folder.id;
    let renaming = state.renaming_folder == Some(id);
    let (fill, ink) = theme.folder_chip(folder.color);
    let name = if renaming {
        name_field(state, id, theme)
            .font(type_::LABEL)
            .color(ink)
            .caret(ink, theme.selection)
    } else {
        text(&folder.name).font(CHIP_TYPE).color(ink).single_line()
    };
    let mut chip = keyboard_reachable(row())
        .key(folder_key(id))
        .h(CHIP_HEIGHT)
        .mx(CHIP_MARGIN)
        .px(CHIP_PADDING)
        .center_y()
        .radius(CHIP_RADIUS)
        .continuous_corners()
        .fill(fill)
        .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
        .label(&folder.name)
        .description_static("Folder")
        .expanded(!folder.collapsed)
        .gap(CHIP_ICON_GAP)
        .child(
            folder_glyph(folder, CHIP_ICON, None)
                .color(ink)
                .a11y_hidden(),
        )
        .child(name);
    if renaming {
        chip = chip.w(RENAME_WIDTH);
    } else {
        chip = chip.press_scale(theme::PRESS_SCALE);
    }
    if state.tab_drag.drop_header() == Some(id) {
        chip = chip.border(1.5, theme.tab_drop_indicator);
    }
    let chip = hover_highlight::attach(chip)
        .on_secondary_press(move |state: &mut AppState, press, tx| {
            state.open_folder_menu(id, press);
            // The Menu key and Shift+F10 open it from the focused chip; a click leaves focus be.
            if tx.focused() == Some(folder_key(id).as_str()) {
                tx.focus("sidebar-context-menu-menu", true);
            }
        })
        .on_layout_tx(move |state: &mut AppState, rect, tx| {
            if state.tab_drag.record_folder_rect(id, rect) {
                folder_panel::header_moved(state, id, tx);
            }
            tx.live_only();
        });
    let chip = folder_panel::attach(chip, id);
    if renaming {
        return chip;
    }
    folder_drag_handler(
        chip.on_press_tx(move |state: &mut AppState, tx: &mut Tx| {
            state.toggle_folder(id);
            tx.animated();
            tx.keep_on_screen(folder_key(id));
        }),
        id,
    )
}

/// Where a dragged folder will land, keeping the chip's key so the drag goes on.
pub(super) fn folder_slot(state: &AppState, folder: FolderId, target: bool, theme: &Theme) -> El {
    let width = (chip_room(state, folder) - 2.0 * CHIP_MARGIN).max(0.0);
    let slot = el()
        .key(folder_key(folder))
        .size(width, CHIP_HEIGHT)
        .mx(CHIP_MARGIN)
        .radius(CHIP_RADIUS)
        .continuous_corners();
    let slot = if target {
        slot.fill(theme.tab_drop_indicator).opacity(0.28)
    } else {
        slot
    };
    folder_drag_handler(slot, folder)
}
