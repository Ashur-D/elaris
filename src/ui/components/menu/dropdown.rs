// SPDX-License-Identifier: GPL-3.0-only

use elaris_ui::tok::type_;
use elaris_ui::{El, icon, row, text};

use super::{Menu, MenuItem};
use crate::app::AppState;
use crate::ui::theme::{self, Theme};

/// A dropdown: a field showing the current choice, which opens a menu of every choice with the
/// current one ticked.
pub(crate) struct Dropdown<T> {
    key: &'static str,
    label: String,
    width: f32,
    current: Option<T>,
    options: Vec<(T, String)>,
    on_open: Option<fn(&mut AppState, &mut elaris_ui::Tx)>,
    choose: Option<fn(&mut AppState, T)>,
    search: Option<El>,
}

impl<T: Clone + PartialEq + 'static> Dropdown<T> {
    pub(crate) fn new(key: &'static str, label: impl Into<String>) -> Self {
        Self {
            key,
            label: label.into(),
            width: theme::PAGE_CONTROL_WIDTH,
            current: None,
            options: Vec::new(),
            on_open: None,
            choose: None,
            search: None,
        }
    }

    pub(crate) fn options<L: Into<String>>(
        mut self,
        options: impl IntoIterator<Item = (T, L)>,
    ) -> Self {
        self.options = options
            .into_iter()
            .map(|(value, label)| (value, label.into()))
            .collect();
        self
    }

    /// How wide the closed control is, where a page's usual width does not fit.
    pub(crate) fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    pub(crate) fn current(mut self, current: T) -> Self {
        self.current = Some(current);
        self
    }

    pub(crate) fn on_open(mut self, on_open: fn(&mut AppState, &mut elaris_ui::Tx)) -> Self {
        self.on_open = Some(on_open);
        self
    }

    pub(crate) fn search(mut self, field: El) -> Self {
        self.search = Some(field);
        self
    }

    pub(crate) fn on_choose(mut self, choose: fn(&mut AppState, T)) -> Self {
        self.choose = Some(choose);
        self
    }

    pub(crate) fn build(self, state: &AppState, theme: &Theme, layer: &mut Vec<El>) -> El {
        let key = self.key;
        let open = state.open_dropdown == Some(key);
        let shown = self
            .options
            .iter()
            .find(|(value, _)| Some(value) == self.current.as_ref())
            .map_or("", |(_, label)| label.as_str());
        let field = row()
            .key(format!("{}-field", self.key))
            .w(self.width)
            .h(theme::FIELD_HEIGHT)
            .px(theme::FIELD_PADDING)
            .gap(theme::MENU_ICON_GAP)
            .center_y()
            .radius(theme::FIELD_RADIUS)
            .continuous_corners()
            .border(1.0, theme.control_border)
            .hover(theme.hover)
            .press(theme.press)
            .focusable(true)
            .focus_ring(theme::FOCUS_WIDTH, 1.0, theme.focus)
            .role("combobox")
            .expanded(open)
            .a11y_value(shown)
            .label(self.label.clone())
            .child(
                text(shown)
                    .font(type_::BODY)
                    .color(theme.text)
                    .grow(1.0)
                    .min_w(0.0)
                    .single_line()
                    .truncate()
                    .a11y_hidden(),
            )
            .child(
                icon(&crate::ui::icons::CHEVRON_DOWN, theme::ICON)
                    .color(theme.icon)
                    .a11y_hidden(),
            );
        let field = field.on_press_tx(move |state: &mut AppState, tx| {
            if state.open_dropdown == Some(key) {
                state.open_dropdown = None;
            } else {
                state.open_dropdown = Some(key);
                if let Some(on_open) = self.on_open {
                    on_open(state, tx);
                }
            }
        });
        let mut menu = Menu::new(key)
            .trigger(field)
            .open(open)
            .on_close(move |state| {
                state.open_dropdown.take_if(|current| *current == key);
            })
            .min_width(self.width);
        if let Some(field) = self.search {
            menu = menu.search(field);
        }
        for (value, label) in self.options {
            let mut item = MenuItem::new(label).checked(Some(&value) == self.current.as_ref());
            if let Some(choose) = self.choose {
                item = item.on_select(move |state: &mut AppState| {
                    state.open_dropdown = None;
                    choose(state, value.clone());
                });
            }
            menu = menu.item(item);
        }
        menu.build(state, theme, layer)
    }
}
