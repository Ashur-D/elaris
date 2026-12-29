// SPDX-License-Identifier: GPL-3.0-only

use elaris_core::processes::{self, Process, Site};
use elaris_memory_saver::MemorySaver;
use elaris_ui::tok::space;
use elaris_ui::{Color, El, Key, KeyEvent, Mods, el, icon, row};
use elaris_ui_kit::{Button, ButtonVariant, Kit};

use super::rows::{HIBERNATE, Item, Rows};
use super::{Columns, icons, metrics_row, name_and_note, theme};
use crate::app::AppState;
use crate::tab::Tab;
use crate::ui::theme::Theme;

pub(super) struct RowView<'a> {
    pub(super) state: &'a AppState,
    pub(super) rows: &'a Rows,
    pub(super) columns: Columns,
    pub(super) theme: &'a Theme,
    pub(super) kit: &'a Kit,
}

impl RowView<'_> {
    pub(super) fn build(&self, item: Item) -> El {
        let Some(overview) = self.state.task_manager.overview.as_ref() else {
            return el();
        };
        match item {
            Item::Tab { slot, hibernate } => self
                .state
                .browser
                .tabs()
                .get(slot)
                .map_or_else(el, |tab| self.tab(tab, hibernate)),
            Item::Browser(slot) => overview
                .browser
                .get(slot)
                .map_or_else(el, |p| self.process(p, false, 0.0)),
            Item::Site { slot, expanded } => overview
                .sites
                .get(slot)
                .map_or_else(el, |site| self.site(site, expanded)),
            Item::Child { site, slot } => overview
                .sites
                .get(site)
                .and_then(|site| site.processes.get(slot))
                .map_or_else(el, |p| self.process(p, true, theme::TASK_MANAGER_INDENT)),
            Item::Spare(slot) => overview
                .spare
                .get(slot)
                .map_or_else(el, |p| self.process(p, true, 0.0)),
        }
    }

    fn tab(&self, tab: &Tab, hibernate: bool) -> El {
        let (state, columns, kit, theme) = (self.state, self.columns, self.kit, self.theme);
        let id = tab.id();
        let status = if tab.asleep {
            "Hibernated".to_owned()
        } else {
            let reasons = state.awake_reasons(tab);
            if !reasons.is_empty() {
                let reasons: Vec<_> = reasons.iter().map(|reason| reason.label()).collect();
                format!("Kept awake: {}", reasons.join(", "))
            } else if state.memory_saver_of(tab.profile()) == MemorySaver::Off {
                String::new()
            } else {
                "Can hibernate".to_owned()
            }
        };
        let leading = if tab.asleep {
            glyph(&icons::BED, theme)
        } else {
            tab_icon(tab).unwrap_or_else(|| glyph(&icons::PAGE, theme))
        };
        let sleep = hibernate.then(|| {
            let key = format!("{HIBERNATE}{}", id.raw());
            let sleep = move |state: &mut AppState| state.sleep_now(id);
            let button = if columns.narrow {
                super::controls::icon_button(
                    &key,
                    "Hibernate",
                    &icons::BED,
                    theme::ICON_BUTTON,
                    theme,
                )
                .on_press(sleep)
            } else {
                Button::new("Hibernate")
                    .variant(ButtonVariant::Ghost)
                    .on_press(sleep)
                    .build(kit)
                    .key(key)
            };
            button.help("Free memory now. The tab reloads when you return to it.")
        });
        let name = row()
            .grow(1.0)
            .min_w(0.0)
            .gap(space::S2)
            .center_y()
            .child(leading)
            .child(name_and_note(tab.label(), &status, false, columns, theme))
            .children(sleep);
        let used = (!tab.asleep)
            .then(|| self.rows.usage.get(&id.raw()))
            .flatten()
            .map(|usage| (usage.cpu, usage.memory));
        metrics_row(name, used, None, columns, theme)
            .fill(Color::TRANSPARENT)
            .opacity(if tab.asleep {
                theme::ASLEEP_OPACITY
            } else {
                1.0
            })
            .focusable(!hibernate)
            .label(if status.is_empty() {
                tab.label().to_owned()
            } else {
                format!("{}, {status}", tab.label())
            })
    }

    fn site(&self, site: &Site, expanded: bool) -> El {
        let (columns, theme) = (self.columns, self.theme);
        let key = site.key.clone();
        let toggle = key.clone();
        let chevron = if expanded {
            &icons::CHEVRON_DOWN
        } else {
            &icons::CHEVRON_RIGHT
        };
        let favicon = site
            .matching(&self.rows.query)
            .flat_map(|(_, process)| &process.tabs)
            .find_map(|tab| self.favicon(tab.view));
        let name = row()
            .grow(1.0)
            .min_w(0.0)
            .gap(space::S2)
            .center_y()
            .child(icon(chevron, theme::ICON).color(theme.icon).a11y_hidden())
            .child(favicon.unwrap_or_else(|| glyph(&icons::PAGE, theme)))
            .child(name_and_note(
                &site.name,
                &site.matching_note(&self.rows.query),
                true,
                columns,
                theme,
            ));
        metrics_row(name, Some((site.cpu, site.memory)), None, columns, theme)
            .fill(Color::TRANSPARENT)
            .label(format!(
                "{}, {}, CPU {}, memory {}",
                site.name,
                if expanded { "expanded" } else { "collapsed" },
                processes::format_cpu(site.cpu),
                processes::format_memory(site.memory),
            ))
            .role("button")
            .focusable(true)
            .expanded(expanded)
            .on_key(move |state: &mut AppState, event, tx| {
                if !activation(event) {
                    return false;
                }
                if !tx.key_repeat() {
                    state.toggle_site(&key);
                }
                true
            })
            .on_press(move |state: &mut AppState| state.toggle_site(&toggle))
    }

    fn process(&self, process: &Process, grouped: bool, indent: f32) -> El {
        let (state, columns, theme) = (self.state, self.columns, self.theme);
        let id = process.id;
        let selected = state.task_manager.selected == Some(id);
        let tabs = process
            .tabs
            .iter()
            .map(|tab| {
                if tab.title.is_empty() {
                    "Untitled"
                } else {
                    &tab.title
                }
            })
            .collect::<Vec<_>>()
            .join(", ");
        let note = [
            Some(tabs).filter(|tabs| !tabs.is_empty()),
            process.note(),
            process.spare.then(|| "Ready for the next site".to_owned()),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
        let leading = process
            .tabs
            .iter()
            .find_map(|tab| self.favicon(tab.view))
            .unwrap_or_else(|| glyph(process_icon(process), theme));
        let name = process.name(grouped);
        let selection = if selected { ", selected" } else { "" };
        let separator = if note.is_empty() { "" } else { ", " };
        let label = format!(
            "{name}{selection}, CPU {}, memory {}, PID {}{separator}{note}",
            processes::format_cpu(process.cpu),
            processes::format_memory(process.memory),
            process.pid
        );
        let content = row()
            .grow(1.0)
            .min_w(0.0)
            .gap(space::S2)
            .center_y()
            .pl(indent)
            .child(leading)
            .child(name_and_note(
                &name,
                &note,
                process.is_browser(),
                columns,
                theme,
            ));
        let entry = metrics_row(
            content,
            Some((process.cpu, process.memory)),
            Some(process.pid),
            columns,
            theme,
        );
        super::controls::row_selection(entry, theme, selected)
            .label(label)
            .help(if process.can_end() {
                "Select, then End Process to stop it"
            } else {
                "The browser's own process"
            })
            .role("button")
            .focusable(true)
            .on_key(move |state: &mut AppState, event, tx| {
                if activation(event) {
                    if !tx.key_repeat() {
                        state.select_process(id);
                    }
                    return true;
                }
                if matches!(event.key, Key::Backspace | Key::Delete)
                    && event.mods == Mods::default()
                    && state.task_manager.selected == Some(id)
                {
                    if !tx.key_repeat() {
                        state.end_selected_process();
                    }
                    return true;
                }
                false
            })
            .on_press(move |state: &mut AppState| state.select_process(id))
    }

    fn favicon(&self, view: u64) -> Option<El> {
        let tab = self
            .state
            .browser
            .tabs()
            .get(*self.rows.favicons.get(&view)?)?;
        (tab.id().raw() == view).then(|| tab_icon(tab)).flatten()
    }
}

fn activation(event: &KeyEvent) -> bool {
    event.mods == Mods::default()
        && (event.key == Key::Enter || matches!(&event.key, Key::Text(text) if text == " "))
}

fn process_icon(process: &Process) -> &'static elaris_ui::Icon {
    match process.kind.as_str() {
        "Browser" | "UI" | "Hub" => &icons::SYSTEM,
        "WebContent" => &icons::PAGE,
        _ => &icons::ACTIVITY,
    }
}

fn glyph(glyph: &'static elaris_ui::Icon, theme: &Theme) -> El {
    icon(glyph, theme::ICON).color(theme.icon).a11y_hidden()
}

fn tab_icon(tab: &Tab) -> Option<El> {
    let pixels = tab.favicon.as_ref()?;
    Some(
        el().size(theme::ICON, theme::ICON)
            .pixels(pixels)
            .a11y_hidden(),
    )
}
