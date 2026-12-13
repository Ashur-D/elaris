// SPDX-License-Identifier: GPL-3.0-only

//! Folder rows in the pinned and regular lists: the header that names, opens, and drags a
//! folder, and the slot it leaves while dragged.

use elaris_ui::tok::type_;
use elaris_ui::{El, Key, Spring, el, icon, text_input};

use super::drag_handler::folder_drag_handler;
use crate::app::AppState;
use crate::app::folders::rename_key;
use crate::browser::folders::Folder;
use crate::tab::FolderId;
use crate::ui::components::controls::{row_button_titled, row_title};
use crate::ui::icons;
use crate::ui::sidebar::folder_panel;
use crate::ui::theme::{self, Theme};

pub(in crate::ui) fn folder_key(folder: FolderId) -> String {
    format!("folder-{}", folder.raw())
}

/// A folder's header: its icon, its name or name field, and a chevron saying whether it is
/// open. Pressing it or Enter opens or closes the folder; dragging it moves the whole folder.
/// An empty folder has nothing to open, so it shows no chevron and pressing it does nothing.
pub(super) fn folder_header(
    state: &AppState,
    folder: &Folder,
    index: usize,
    count: usize,
    theme: &Theme,
) -> El {
    let id = folder.id;
    let renaming = state.renaming_folder == Some(id);
    let leading = icon(&icons::FOLDER, theme::ICON)
        .color(theme.text_muted)
        .a11y_hidden();
    let title = if renaming {
        name_field(state, id, theme)
    } else {
        row_title(&folder.name, theme.text_muted)
    };
    let leaf = folder.children.is_empty();
    let chevron = if folder.collapsed {
        &icons::CHEVRON_RIGHT
    } else {
        &icons::CHEVRON_DOWN
    };
    let mut header = row_button_titled(&folder_key(id), leading, &folder.name, title, theme)
        .description_static("Folder")
        .position_in_set(index + 1, count);
    if !leaf {
        header = header
            .child(
                el().size(theme::CLOSE_BUTTON, theme::CLOSE_BUTTON)
                    .center()
                    .child(
                        icon(chevron, theme::FOLDER_CHEVRON)
                            .color(theme.text_muted)
                            .a11y_hidden(),
                    ),
            )
            .expanded(!folder.collapsed);
    }
    let header = header
        .on_secondary_press(move |state: &mut AppState, press, _| {
            state.open_folder_menu(id, press);
        })
        .on_layout_tx(move |state: &mut AppState, rect, tx| {
            if state.tab_drag.record_folder_rect(id, rect) {
                folder_panel::header_moved(state, id, tx);
            }
            tx.live_only();
        });
    let mut header = folder_panel::attach(header, id);
    if !renaming {
        header = folder_drag_handler(
            header.on_press_tx(move |state: &mut AppState, tx| {
                if leaf {
                    return;
                }
                state.toggle_folder(id);
                tx.animated();
                tx.motion(theme::TAB_REORDER_MOTION);
            }),
            id,
        );
    }
    header
}

/// The folder name field. Return or leaving it saves the name; Escape keeps the old one.
fn name_field(state: &AppState, folder: FolderId, theme: &Theme) -> El {
    text_input(&state.folder_name_input, type_::BODY)
        .key(rename_key(folder))
        .single_line()
        .grow(1.0)
        .min_w(0.0)
        .color(theme.text)
        .caret(theme.text, theme.selection)
        .no_focus_ring()
        .label("Folder name")
        .on_edit(|state: &mut AppState| &mut state.folder_name_input)
        .on_input_key(|state: &mut AppState, event, _| match event.key {
            Key::Enter => {
                state.commit_folder_rename();
                true
            }
            Key::Escape => {
                state.cancel_folder_rename();
                true
            }
            _ => false,
        })
        .on_focus_change(move |state: &mut AppState, focused, _| {
            // Another folder's rename may have taken the field state as focus moved there.
            if !focused && state.renaming_folder == Some(folder) {
                state.commit_folder_rename();
            }
        })
}

/// Where a dragged folder will land, keeping the header's key so the drag goes on.
pub(super) fn folder_slot(
    folder: FolderId,
    target: bool,
    index: usize,
    count: usize,
    motion: Spring,
    theme: &Theme,
) -> El {
    let section_slot = el()
        .key(folder_key(folder))
        .w_full()
        .h(theme::ROW_HEIGHT)
        .radius(theme::ROW_RADIUS)
        .continuous_corners()
        .motion(motion)
        .position_in_set(index + 1, count);
    let slot = if target {
        section_slot.fill(theme.tab_drop_indicator).opacity(0.28)
    } else {
        section_slot
    };
    folder_drag_handler(slot, folder)
}

#[cfg(test)]
mod tests {
    use elaris_ui::{Env, Runtime};

    use super::folder_key;
    use crate::app::AppState;
    use crate::tab::TabSection;

    #[test]
    fn an_empty_folder_has_no_chevron_and_pressing_it_does_not_open_it() {
        let mut state = AppState::new(Some("one.example"));
        let tab = state.browser.active_tab().unwrap().id();
        let full = state.browser.create_folder(&[tab], "Work").unwrap();
        let empty = state
            .browser
            .create_empty_folder(TabSection::Regular, None, "Empty")
            .unwrap();
        let mut runtime = Runtime::new(
            state,
            crate::ui::view,
            (1280.0, 800.0),
            Env::new(false, 1.0),
        );
        runtime.frame(0.0);
        let icons_in = |runtime: &Runtime<AppState>, folder| {
            let elements = runtime.elements();
            let header = elements
                .iter()
                .position(|element| element.key.as_deref() == Some(folder_key(folder).as_str()))
                .expect("the folder header shows");
            let mut count = 0;
            for element in &elements {
                let mut parent = element.parent;
                while let Some(index) = parent {
                    if index == header {
                        count += usize::from(element.role == "icon");
                        break;
                    }
                    parent = elements[index].parent;
                }
            }
            count
        };
        assert_eq!(icons_in(&runtime, full), icons_in(&runtime, empty) + 1);

        let collapsed = runtime.state.browser.folder(empty).unwrap().collapsed;
        let (x, y) = runtime.find(&folder_key(empty)).unwrap();
        runtime.pointer_down(x, y);
        runtime.pointer_up(x, y);
        runtime.frame(0.016);
        assert_eq!(
            runtime.state.browser.folder(empty).unwrap().collapsed,
            collapsed
        );
    }
}
