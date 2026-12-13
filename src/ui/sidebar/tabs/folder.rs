// SPDX-License-Identifier: GPL-3.0-only

//! Folder rows in the pinned and regular lists: the header that names, opens, and drags a
//! folder, and the slot it leaves while dragged.

use elaris_ui::tok::type_;
use elaris_ui::{AnimPlayback, Color, El, Key, Spring, el, icon, text_input};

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

/// A folder's header: its icon, open when any child shows, and its name or name field.
/// Pressing it or Enter opens or closes the folder, empty or not; dragging it moves the whole
/// folder. A drag about to drop into the folder opens its icon.
pub(super) fn folder_header(
    state: &AppState,
    folder: &Folder,
    showing_children: bool,
    index: usize,
    count: usize,
    theme: &Theme,
) -> El {
    let id = folder.id;
    let renaming = state.renaming_folder == Some(id);
    let open = showing_children
        || (folder.children.is_empty() && !folder.collapsed)
        || state.tab_drag.drop_folder() == Some(id);
    let playback = AnimPlayback::play()
        .once()
        .reversed(!open)
        .snap_on_mount(true)
        .snap_on_reduced_motion(true);
    let leading = icon(&icons::FOLDER_MOTION, theme::ICON)
        .key(format!("{}-icon", folder_key(id)))
        .color(theme.text_muted)
        .icon_anim_fps(60.0)
        .icon_playback(playback)
        .a11y_hidden();
    #[cfg(test)]
    let leading = leading.test_id(if open { "open" } else { "shut" });
    let title = if renaming {
        name_field(state, id, theme)
    } else {
        row_title(&folder.name, theme.text_muted)
    };
    let mut header = row_button_titled(&folder_key(id), leading, &folder.name, title, theme)
        .press(Color::TRANSPARENT)
        .press_scale(1.0)
        .description_static("Folder")
        .position_in_set(index + 1, count);
    if state.tab_drag.drop_header() == Some(id) {
        header = header
            .fill(theme.tab_drop_indicator.alpha(0.28))
            .border(1.0, theme.tab_drop_indicator.alpha(0.6));
    }
    let header = header
        .expanded(!folder.collapsed)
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
                state.toggle_folder(id);
                tx.animated();
                tx.keep_on_screen(folder_key(id));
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
    use crate::ui::folder_icon_open as open;

    #[test]
    fn the_folder_icon_shows_open_or_shut_for_full_and_empty_folders() {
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
        let (duration, repeats) = runtime
            .text
            .icon_anim_clip_info(&super::icons::FOLDER_MOTION)
            .unwrap();
        assert!(!repeats);
        assert!((duration - 0.2).abs() < 0.001);
        assert!(open(&runtime, full));
        assert!(open(&runtime, empty));
        let (x, y) = runtime.find(&folder_key(full)).unwrap();
        runtime.pointer_down(x, y);
        runtime.frame(0.08);
        let header = runtime
            .elements()
            .into_iter()
            .find(|el| el.key.as_ref() == Some(&folder_key(full)))
            .unwrap();
        assert_eq!(header.scale, 1.0);
        runtime.pointer_up(x, y);
        runtime.frame(1.0);
        assert!(!open(&runtime, full));

        let (x, y) = runtime.find(&folder_key(empty)).unwrap();
        runtime.pointer_down(x, y);
        runtime.pointer_up(x, y);
        runtime.frame(1.0);
        assert!(runtime.state.browser.folder(empty).unwrap().collapsed);
        assert!(!open(&runtime, empty));
    }

    #[test]
    fn hovering_a_folder_tints_its_header_and_tabs_only() {
        let mut state = AppState::new(Some("one.example"));
        let inside = state.browser.active_tab().unwrap().id();
        let outside = state.browser.open_tab("two.example").unwrap();
        let folder = state.browser.create_folder(&[inside], "Work").unwrap();
        let mut runtime = Runtime::new(
            state,
            crate::ui::view,
            (1280.0, 800.0),
            Env::new(false, 1.0),
        );
        runtime.frame(0.0);
        let center = |runtime: &Runtime<AppState>, key: &str| {
            let [x, y, w, h] = runtime
                .elements()
                .into_iter()
                .find(|el| el.key.as_deref() == Some(key))
                .unwrap()
                .rect;
            (x + w / 2.0, y + h / 2.0)
        };
        let tinted = |runtime: &Runtime<AppState>, key: &str| {
            let (x, y) = center(runtime, key);
            runtime.elements().into_iter().any(|el| {
                let [ex, ey, w, h] = el.rect;
                el.test_id.as_deref() == Some("row-block")
                    && el.fill.a > 0.0
                    && (ex..ex + w).contains(&x)
                    && (ey..ey + h).contains(&y)
            })
        };
        let header = folder_key(folder);
        let rows = [
            header.clone(),
            format!("tab-{}", inside.raw()),
            format!("tab-{}", outside.raw()),
        ];
        let (x, y) = center(&runtime, &header);
        runtime.pointer_move(x, y);
        runtime.frame(1.0);
        assert_eq!(
            rows.each_ref().map(|key| tinted(&runtime, key)),
            [true, true, false]
        );

        runtime.pointer_move(1000.0, 700.0);
        runtime.frame(1.0);
        assert_eq!(rows.each_ref().map(|key| tinted(&runtime, key)), [false; 3]);
    }
}
