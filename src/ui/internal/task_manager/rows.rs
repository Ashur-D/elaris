// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use elaris_core::processes::{Overview, Process, TabUsage};
use elaris_ui::{El, GrowthSpec, KeyEvent, Transition, Tx};

use super::item::RowView;
use super::{Columns, PageContext, TASK_MANAGER_SCROLL, controls, section, theme, widgets};
use crate::app::AppState;
use crate::ui::icons;

const WINDOWED_ROWS: usize = 64;
const TAB: &str = "task-manager-tab:";
pub(super) const HIBERNATE: &str = "task-manager-hibernate:";

#[derive(Clone, Copy, Hash)]
pub(super) enum Item {
    Tab { slot: usize, hibernate: bool },
    Browser(usize),
    Site { slot: usize, expanded: bool },
    Child { site: usize, slot: usize },
    Spare(usize),
}

#[derive(Hash)]
struct Entry {
    key: String,
    item: Item,
}

impl Entry {
    fn process(process: &Process, item: Item) -> Self {
        Self {
            key: format!("task-manager-process:{}", process.id),
            item,
        }
    }

    fn focus_key(&self) -> String {
        if matches!(
            self.item,
            Item::Tab {
                hibernate: true,
                ..
            }
        ) {
            self.key.replacen(TAB, HIBERNATE, 1)
        } else {
            self.key.clone()
        }
    }
}

pub(super) struct Rows {
    entries: Vec<Entry>,
    tabs_end: usize,
    browser_end: usize,
    sites_end: usize,
    pub(super) query: String,
    pub(super) usage: HashMap<u64, TabUsage>,
    pub(super) favicons: HashMap<u64, usize>,
}

impl Rows {
    pub(super) fn new(state: &AppState, overview: &Overview) -> Self {
        let page = &state.task_manager;
        let query = page.input.text.trim().to_lowercase();
        let mut entries = Vec::new();
        let mut favicons = HashMap::new();
        for (slot, tab) in state.browser.tabs().iter().enumerate() {
            if tab.favicon.is_some() {
                favicons.insert(tab.id().raw(), slot);
            }
            if !tab.is_internal()
                && (query.is_empty()
                    || tab.label().to_lowercase().contains(&query)
                    || tab.url.to_lowercase().contains(&query))
            {
                entries.push(Entry {
                    key: format!("{TAB}{}", tab.id().raw()),
                    item: Item::Tab {
                        slot,
                        hibernate: !tab.asleep && !state.browser.private,
                    },
                });
            }
        }
        let tabs_end = entries.len();
        let usage = if tabs_end == 0 {
            HashMap::new()
        } else {
            overview.tab_usage()
        };
        for (slot, process) in overview.browser.iter().enumerate() {
            if process.matches_lowercase(&query) {
                entries.push(Entry::process(process, Item::Browser(slot)));
            }
        }
        let browser_end = entries.len();
        for (slot, site) in overview.sites.iter().enumerate() {
            let mut matches = site.matching(&query).peekable();
            if matches.peek().is_none() {
                continue;
            }
            let expanded = page.expanded(&site.key);
            entries.push(Entry {
                key: format!("task-manager-site:{}", site.key),
                item: Item::Site { slot, expanded },
            });
            if expanded {
                entries.extend(matches.map(|(child, process)| {
                    Entry::process(
                        process,
                        Item::Child {
                            site: slot,
                            slot: child,
                        },
                    )
                }));
            }
        }
        let sites_end = entries.len();
        for (slot, process) in overview.spare.iter().enumerate() {
            if process.matches_lowercase(&query) {
                entries.push(Entry::process(process, Item::Spare(slot)));
            }
        }
        Self {
            entries,
            tabs_end,
            browser_end,
            sites_end,
            query,
            usage,
            favicons,
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub(super) fn append(self, mut content: El, cx: &PageContext, columns: Columns) -> El {
        let rows = Rc::new(self);
        for (key, glyph, title, range) in [
            (
                "task-manager-tabs",
                &icons::OPEN_TAB,
                "Tabs",
                0..rows.tabs_end,
            ),
            (
                "task-manager-browser",
                &icons::SYSTEM,
                "Browser",
                rows.tabs_end..rows.browser_end,
            ),
            (
                "task-manager-sites",
                &icons::GLOBE,
                "Sites",
                rows.browser_end..rows.sites_end,
            ),
            (
                "task-manager-spare",
                &icons::LAYERS,
                "On standby",
                rows.sites_end..rows.entries.len(),
            ),
        ] {
            if !range.is_empty() {
                let group = rows.group(cx, columns, range);
                content = content.child(section(key, glyph, title, columns, cx.theme, group));
            }
        }
        content.on_key_any(move |event, tx| rows.navigate(event, tx))
    }

    fn group(self: &Rc<Self>, cx: &PageContext, columns: Columns, range: Range<usize>) -> El {
        let theme = cx.theme;
        let mut group = widgets::group(theme)
            .child_exit(Transition::none())
            .instant_changes();
        let count = range.len();
        if count < WINDOWED_ROWS {
            let view = RowView {
                state: cx.state,
                rows: self,
                theme,
                kit: &cx.kit,
                columns,
            };
            for (index, entry) in self.entries[range].iter().enumerate() {
                if index != 0 {
                    group = group.child(widgets::separator(theme));
                }
                group = group.child(view.build(entry.item).key(&entry.key));
            }
            return group;
        }
        let keys = Rc::clone(self);
        let rows = Rc::clone(self);
        let start = range.start;
        let height = if columns.compact {
            60.0
        } else {
            theme::TASK_MANAGER_ROW_HEIGHT
        };
        let theme = theme.clone();
        let kit = cx.kit.clone();
        group
            .growth(GrowthSpec::default())
            .gap(1.0)
            .virtual_rows(
                count,
                height,
                move |_: &AppState, index| keys.entries[start + index].key.clone().into(),
                move |state: &AppState, index| {
                    let view = RowView {
                        state,
                        rows: &rows,
                        theme: &theme,
                        kit: &kit,
                        columns,
                    };
                    let row = view.build(rows.entries[start + index].item);
                    if index == 0 {
                        row
                    } else {
                        row.child(
                            widgets::separator(&theme)
                                .pin(Some(0.0), Some(-1.0), Some(0.0), None)
                                .inert(),
                        )
                    }
                },
            )
            .virtual_rows_version((&self.entries[range], columns))
            .virtual_overscan(theme::LIST_OVERSCAN, theme::LIST_REMOUNT_EDGE)
            .virtual_row_set_pos(move |index| Some((index + 1, Some(count))))
    }

    fn navigate(&self, event: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(step) = controls::list_step(event) else {
            return false;
        };
        let Some(key) = tx.focused() else {
            return false;
        };
        let row = key.replacen(HIBERNATE, TAB, 1);
        let Some(at) = self.entries.iter().position(|entry| entry.key == row) else {
            return false;
        };
        let Some(next) = step.target(Some(at), self.entries.len(), false) else {
            return false;
        };
        let entry = &self.entries[next];
        tx.scroll_into_view_in(TASK_MANAGER_SCROLL, &entry.key);
        tx.focus_when_shown(entry.focus_key(), true);
        true
    }
}
