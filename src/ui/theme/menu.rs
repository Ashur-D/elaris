// SPDX-License-Identifier: GPL-3.0-only

use elaris_ui::Color;

use crate::ui::theme::{self, Theme};

#[derive(Clone, Copy)]
pub(crate) struct MenuStyle<'a> {
    pub theme: &'a Theme,
    pub context: bool,
    pub radius: f32,
    pub inset: f32,
    pub row_height: f32,
    pub row_padding: f32,
    pub separator_gap: f32,
    pub submenu_gap: f32,
    pub panel: Color,
    pub text: Color,
    pub hover: Color,
    pub press: Color,
    pub focus: Color,
}

impl MenuStyle<'_> {
    pub fn with_radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    pub fn row_radius(self) -> f32 {
        (self.radius - self.inset).max(0.0)
    }

    pub fn panel_radius(self, has_header: bool) -> f32 {
        if self.context && has_header {
            self.radius + self.inset
        } else {
            self.radius
        }
    }
}

impl Theme {
    pub(crate) fn menu_style(&self, context: bool) -> MenuStyle<'_> {
        let context = context && !cfg!(elaris_ui = "macos");
        let hover = self.menu_hover();
        let press = self.menu_press();
        if !context {
            return MenuStyle {
                theme: self,
                context,
                radius: theme::MENU_RADIUS,
                inset: theme::MENU_INSET,
                row_height: theme::MENU_ROW_HEIGHT,
                row_padding: theme::MENU_ROW_PADDING,
                separator_gap: theme::MENU_SEPARATOR_GAP,
                submenu_gap: 0.0,
                panel: self.overlay_panel,
                text: self.text,
                hover,
                press,
                focus: hover,
            };
        }
        self.context_menu_style()
    }

    pub(crate) fn context_menu_style(&self) -> MenuStyle<'_> {
        let inset = 6.0;
        let hover = self.menu_hover();
        let press = self.menu_press();
        let panel = if self.dark {
            self.overlay_panel.mix(Color::WHITE, 0.032)
        } else {
            self.overlay_panel
        };
        let text = if self.dark && !super::INCREASED_CONTRAST.get() {
            let frosted = super::paint(self.menu_glass(panel), Color::WHITE);
            let focused = super::paint(hover, frosted);
            super::ink_on(
                self.text.mix(panel, 0.14),
                &[
                    panel,
                    frosted,
                    super::paint(hover, focused),
                    super::paint(press, focused),
                ],
                4.5,
            )
        } else {
            self.text
        };
        MenuStyle {
            theme: self,
            context: true,
            radius: 15.0,
            inset,
            row_height: 26.0,
            row_padding: 9.0,
            separator_gap: 4.0,
            submenu_gap: inset + 3.0,
            panel,
            text,
            hover,
            press,
            focus: hover,
        }
    }
}
