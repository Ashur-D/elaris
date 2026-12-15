// SPDX-License-Identifier: GPL-3.0-only

use crate::ui::components::menu::{Menu, MenuItem, context_menu as menu_at, layout_presets};
use elaris_ui::{El, PointerPress, Tx, el};

use crate::app::{self, AppState};
use crate::browser::folders::{FolderSort, Node};
use crate::tab::{FolderId, Tab, TabId, TabSection};
use crate::ui::icons;
use crate::ui::theme::{self, Theme};

/// Opens the tab menu from a tab keyed `own_key`. The Menu key and Shift+F10 open it from the
/// focused tab, so the menu takes focus; a click leaves focus be.
pub(in crate::ui) fn open_tab_menu(
    state: &mut AppState,
    tab: TabId,
    press: PointerPress,
    own_key: &str,
    tx: &mut Tx,
) {
    state.open_context_menu(Some(tab), press);
    if tx.focused() == Some(own_key) {
        tx.focus("sidebar-context-menu-menu", true);
    }
}

pub(crate) fn context_menu(
    state: &AppState,
    theme: &Theme,
    layer: &mut Vec<El>,
    window_height: f32,
) {
    let Some((tab, point)) = state.context_menu() else {
        return;
    };
    let mut menu = menu_at("sidebar-context-menu", el(), Some(point), window_height)
        .native()
        .on_close(|state: &mut AppState| state.dismiss_context_menu());
    if let Some(folder) = state.context_folder() {
        folder_menu(state, menu, folder).build(state, theme, layer);
        return;
    }
    if let Some(tab) = tab {
        let section = state
            .browser
            .tab(tab)
            .map_or(TabSection::Regular, Tab::section);
        menu = menu.focus_return(super::tab_key(state, tab, section));
        let section_action = match section {
            TabSection::Favourite => ("Remove from Favourites", TabSection::Regular),
            TabSection::Pinned | TabSection::Regular => {
                ("Add to Favourites", TabSection::Favourite)
            }
        };
        let pin_action = match section {
            TabSection::Pinned => ("Unpin Tab", TabSection::Regular),
            TabSection::Favourite | TabSection::Regular => ("Pin Tab", TabSection::Pinned),
        };
        // Replace is offered for any other address, a different fragment included.
        let left_pinned_page = state.browser.tab(tab).map(|tab| {
            tab.pinned_page()
                .is_some_and(|pinned| pinned.url != tab.url)
        });
        menu = menu
            .item(MenuItem::new("Reload").icon(&icons::RELOAD).on_select(
                move |state: &mut AppState| {
                    state.dismiss_context_menu();
                    state.reload(tab);
                },
            ))
            .item(MenuItem::new("Duplicate").icon(&icons::COPY).on_select(
                move |state: &mut AppState| {
                    state.dismiss_context_menu();
                    state.duplicate(tab);
                },
            ))
            .item(
                MenuItem::new("Rename Tab")
                    .icon(&icons::PENCIL)
                    .on_select_tx(move |state: &mut AppState, tx: &mut Tx| {
                        state.dismiss_context_menu();
                        state.start_tab_rename(tab, tx);
                    }),
            );
        if let Some(muted) = state
            .browser
            .tab(tab)
            .filter(|candidate| !candidate.is_internal())
            .map(|candidate| candidate.muted)
        {
            menu = menu.item(
                MenuItem::new(if muted { "Unmute Tab" } else { "Mute Tab" })
                    .icon(if muted {
                        &icons::AUTOPLAY
                    } else {
                        &icons::MUTED
                    })
                    .on_select(move |state: &mut AppState| {
                        state.dismiss_context_menu();
                        state.browser.toggle_muted(tab);
                    }),
            );
        }
        menu = menu.separator();
        if let Some(sleepable) = state
            .browser
            .tab(tab)
            .filter(|candidate| !candidate.is_internal() && !candidate.asleep)
        {
            let bookmarked = state
                .bookmarks()
                .find_url(&sleepable.url)
                .map(|bookmark| bookmark.id);
            menu = menu
                .item(
                    MenuItem::new(if bookmarked.is_some() {
                        "Remove Bookmark"
                    } else {
                        "Bookmark Tab"
                    })
                    .icon(if bookmarked.is_some() {
                        &icons::STAR_FILLED
                    } else {
                        &icons::STAR
                    })
                    .on_select_tx(move |state: &mut AppState, tx| {
                        state.dismiss_context_menu();
                        match bookmarked {
                            Some(id) => state.remove_bookmark_with_toast(id, tx),
                            None => state.bookmark_tab_with_toast(tab, false, tx),
                        }
                    }),
                )
                .item(
                    MenuItem::new("Hibernate")
                        .icon(&icons::BED)
                        .disabled(state.browser.private)
                        .on_select(move |state: &mut AppState| {
                            state.dismiss_context_menu();
                            state.sleep_now(tab);
                        }),
                )
                .separator();
        }
        // Private windows keep no favourites or pinned tabs.
        if !state.browser.private {
            menu = menu.item(
                MenuItem::new(section_action.0)
                    .icon(&icons::HEART)
                    .on_select_tx(move |state: &mut AppState, tx: &mut Tx| {
                        state.dismiss_context_menu();
                        state.move_tab_to_section_animated(tab, section_action.1, tx);
                    }),
            );
            menu = menu.item(MenuItem::new(pin_action.0).icon(&icons::LINK).on_select_tx(
                move |state: &mut AppState, tx: &mut Tx| {
                    state.dismiss_context_menu();
                    state.move_tab_to_section_animated(tab, pin_action.1, tx);
                },
            ));
        }
        // Only the vertical sidebar draws folders.
        if section != TabSection::Favourite && !state.horizontal_tabs() {
            menu = folder_items(state, menu, tab, section);
        }
        if let Some(left) = left_pinned_page.filter(|_| section != TabSection::Regular) {
            menu = menu
                .item(
                    MenuItem::new("Reset Pinned Tab")
                        .icon(&icons::BACK)
                        .on_select(move |state: &mut AppState| {
                            state.dismiss_context_menu();
                            state.reset_pinned(tab);
                        }),
                )
                .item(
                    MenuItem::new("Replace Pinned URL with Current")
                        .icon(&icons::LINK)
                        .disabled(!left)
                        .on_select(move |state: &mut AppState| {
                            state.dismiss_context_menu();
                            if let Some(tab) = state.browser.tab_mut(tab) {
                                tab.pin_current_page();
                                state.browser.mark_session_changed();
                            }
                        }),
                );
        }
        if state
            .splittable_selection()
            .is_some_and(|tabs| tabs.contains(&tab))
        {
            menu = menu.item(
                MenuItem::new("Split Tabs")
                    .icon(&icons::SPLIT_VIEW)
                    .on_select_tx(|state: &mut AppState, tx| {
                        state.dismiss_context_menu();
                        state.split_selected_tabs();
                        tx.focus(crate::ui::viewport::focus_key(&state.browser), false);
                        tx.animated();
                        tx.motion(theme::TAB_REORDER_MOTION);
                    }),
            );
        }
        for (side, label) in ["Split Left", "Split Right"].into_iter().enumerate() {
            menu = menu.item(MenuItem::new(label).icon(&icons::SPLIT_VIEW).on_select_tx(
                move |state: &mut AppState, tx| {
                    state.dismiss_context_menu();
                    state.dismiss_find();
                    if state.split_to_side(tab, side == 0) {
                        tx.focus(crate::ui::viewport::PICKER, false);
                    } else {
                        tx.focus(crate::ui::viewport::focus_key(&state.browser), false);
                    }
                    tx.animated();
                    tx.motion(theme::TAB_REORDER_MOTION);
                },
            ));
        }
        if state.browser.splits().any(|split| split.contains(tab)) {
            menu = menu
                .item(
                    MenuItem::new("Swap Panes")
                        .icon(&icons::SPLIT_VIEW)
                        .on_select_tx(move |state: &mut AppState, tx| {
                            state.dismiss_context_menu();
                            state.browser.swap_split_of(tab);
                            tx.focus(crate::ui::viewport::focus_key(&state.browser), false);
                            tx.animated();
                        }),
                )
                .item(
                    MenuItem::new("Remove Pane")
                        .icon(&icons::CLOSE)
                        .on_select_tx(move |state: &mut AppState, tx| {
                            state.dismiss_context_menu();
                            state.remove_split_pane(tab, tx);
                            tx.focus(crate::ui::viewport::focus_key(&state.browser), false);
                            tx.animated();
                        }),
                )
                .item(
                    MenuItem::new("Exit Split View")
                        .icon(&icons::SPLIT_VIEW)
                        .on_select_tx(move |state: &mut AppState, tx| {
                            state.dismiss_context_menu();
                            state.exit_split_of(tab, tx);
                            tx.focus(crate::ui::viewport::focus_key(&state.browser), false);
                            tx.animated();
                        }),
                );
        }
        menu = menu
            .separator()
            .item(MenuItem::new("Close Tab").icon(&icons::CLOSE).on_select(
                move |state: &mut AppState| {
                    state.dismiss_context_menu();
                    state.close(tab);
                },
            ))
            .item(
                MenuItem::new("Close Other Tabs")
                    .icon(&icons::CLOSE_OTHERS)
                    .on_select(move |state: &mut AppState| {
                        state.dismiss_context_menu();
                        state.close_others(tab);
                    }),
            );
    } else {
        menu = menu.item(MenuItem::new("New Tab").icon(&icons::PLUS).on_select_tx(
            |state: &mut AppState, tx: &mut Tx| {
                state.dismiss_context_menu();
                app::new_tab(state, tx);
            },
        ));
        // Only the vertical sidebar draws folders.
        if !state.horizontal_tabs() {
            menu = new_folder_items(state, menu);
        }
    }
    menu = sidebar_side_item(state, menu.separator())
        .item(
            MenuItem::new("Open File…")
                .icon(&icons::FOLDER)
                .on_select_tx(|state: &mut AppState, tx: &mut Tx| {
                    state.dismiss_context_menu();
                    crate::shortcuts::open_file(tx);
                }),
        )
        .separator();
    menu = layout_presets(state, menu, |state| state.dismiss_context_menu())
        .separator()
        .item(
            MenuItem::new("Customize…")
                .icon(&icons::PALETTE)
                .on_select_tx(move |state: &mut AppState, tx: &mut Tx| {
                    state.dismiss_context_menu();
                    state.open_customize([point.x, point.y]);
                    tx.animated();
                }),
        )
        .item(MenuItem::new("Customize Toolbar…").on_select_tx(
            |state: &mut AppState, tx: &mut Tx| {
                state.dismiss_context_menu();
                state.open_toolbar_customize(tx);
            },
        ))
        .separator()
        .item(
            MenuItem::new("Task Manager").on_select_tx(|state: &mut AppState, tx: &mut Tx| {
                state.dismiss_context_menu();
                app::open_task_manager(state, tx);
            }),
        )
        .item(MenuItem::new("Performance Inspector").on_select_tx(
            |state: &mut AppState, tx: &mut Tx| {
                state.dismiss_context_menu();
                app::open_performance_inspector(state, tx);
            },
        ));
    if app::feedback::available(state) {
        menu = menu.item(
            MenuItem::new("Send feedback")
                .icon(&icons::FEEDBACK)
                .on_select(|state: &mut AppState| {
                    state.dismiss_context_menu();
                    app::feedback::open(state);
                }),
        );
    }
    menu = menu.item(
        MenuItem::new("Settings")
            .icon(&icons::SETTINGS)
            .on_select_tx(|state: &mut AppState, tx: &mut Tx| {
                state.dismiss_context_menu();
                app::open_settings(state, tx);
            }),
    );
    menu.build(state, theme, layer);
}

/// Moves the sidebar between the window's edges without a trip to Settings.
fn sidebar_side_item(state: &AppState, menu: Menu) -> Menu {
    if state.horizontal_tabs() {
        return menu;
    }
    let side = state.settings.sidebar_side.opposite();
    menu.item(
        MenuItem::new(format!("Move Sidebar {}", side.label())).on_select_tx(
            move |state: &mut AppState, tx: &mut Tx| {
                state.dismiss_context_menu();
                state.set_sidebar_side(side);
                tx.animated();
                tx.motion(theme::SIDEBAR_TOGGLE);
            },
        ),
    )
}

/// A folder's place in the menus: its name after all its ancestors', so nested folders with the
/// same name stay apart. Nesting stops at five levels, so the path stays short.
fn folder_path(state: &AppState, folder: FolderId) -> String {
    let names: Vec<&str> = state
        .browser
        .folder_ancestors(folder)
        .into_iter()
        .rev()
        .chain([folder])
        .filter_map(|id| state.browser.folder(id))
        .map(|found| found.name.as_str())
        .collect();
    names.join(" / ")
}

/// Puts the tab, with its split, in a new folder, into another folder of its section, or out of
/// its folder.
fn folder_items(state: &AppState, menu: Menu, tab: TabId, section: TabSection) -> Menu {
    let current = state.browser.tab(tab).and_then(Tab::folder);
    let mut menu = menu.item(
        MenuItem::new("New Folder with Tab")
            .icon(&icons::FOLDER)
            .disabled(current.is_some_and(|folder| !state.browser.can_add_subfolder(folder)))
            .on_select_tx(move |state: &mut AppState, tx: &mut Tx| {
                state.dismiss_context_menu();
                state.new_folder_with_tab(tab, tx);
                tx.animated();
                tx.motion(theme::TAB_REORDER_MOTION);
            }),
    );
    let others: Vec<MenuItem> = state
        .browser
        .section_folders(section)
        .into_iter()
        .filter(|(folder, _)| Some(*folder) != current)
        .map(|(id, _)| {
            MenuItem::new(folder_path(state, id))
                .icon(&icons::FOLDER)
                .on_select_tx(move |state: &mut AppState, tx: &mut Tx| {
                    state.dismiss_context_menu();
                    state.move_tab_into_folder(tab, id);
                    tx.animated();
                    tx.motion(theme::TAB_REORDER_MOTION);
                })
        })
        .collect();
    if !others.is_empty() {
        menu = menu.submenu("Move to Folder", others);
    }
    if current.is_some() {
        menu = menu.item(
            MenuItem::new("Remove from Folder")
                .icon(&icons::FOLDER)
                .on_select_tx(move |state: &mut AppState, tx: &mut Tx| {
                    state.dismiss_context_menu();
                    state.move_tab_out_of_folder(tab);
                    tx.animated();
                    tx.motion(theme::TAB_REORDER_MOTION);
                }),
        );
    }
    menu
}

/// Adds an empty folder to a section's root from the sidebar's empty space.
fn new_folder_items(state: &AppState, menu: Menu) -> Menu {
    let mut sections = vec![("New Folder", TabSection::Regular)];
    // Private windows keep no pinned tabs.
    if !state.browser.private {
        sections.push(("New Pinned Folder", TabSection::Pinned));
    }
    sections.into_iter().fold(menu, |menu, (label, section)| {
        menu.item(MenuItem::new(label).icon(&icons::FOLDER).on_select_tx(
            move |state: &mut AppState, tx: &mut Tx| {
                state.dismiss_context_menu();
                state.new_empty_folder(section, None, tx);
                tx.animated();
                tx.motion(theme::TAB_REORDER_MOTION);
            },
        ))
    })
}

/// Runs a folder action from the folder menu, with the sidebar's reorder motion.
fn folder_action(
    label: &'static str,
    action: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> MenuItem {
    MenuItem::new(label).icon(&icons::FOLDER).on_select_tx(
        move |state: &mut AppState, tx: &mut Tx| {
            state.dismiss_context_menu();
            action(state, tx);
            tx.animated();
            tx.motion(theme::TAB_REORDER_MOTION);
        },
    )
}

/// The menu of a folder's header: add to it, rename, duplicate, open or close, search, sort,
/// move, copy its links, unload, or end it. Ungroup keeps its tabs; Delete is only offered while
/// no tab is inside.
fn folder_menu(state: &AppState, menu: Menu, folder: FolderId) -> Menu {
    let Some(found) = state.browser.folder(folder) else {
        return menu;
    };
    let collapsed = found.collapsed;
    let section = found.section;
    let parent = state.browser.parent_of(Node::Folder(folder));
    let empty = state.browser.folder_tabs(folder).next().is_none();
    let mut menu = menu;
    if section == TabSection::Regular {
        menu = menu.item(
            MenuItem::new("New Tab in Folder")
                .icon(&icons::PLUS)
                .on_select_tx(move |state: &mut AppState, tx: &mut Tx| {
                    state.dismiss_context_menu();
                    state.new_tab_in_folder(folder, tx);
                }),
        );
    }
    menu = menu
        .item(
            folder_action("New Subfolder", move |state, tx| {
                state.new_empty_folder(section, Some(folder), tx);
            })
            .disabled(!state.browser.can_add_subfolder(folder)),
        )
        .separator()
        .item(
            MenuItem::new("Rename Folder")
                .icon(&icons::FOLDER)
                .on_select_tx(move |state: &mut AppState, tx: &mut Tx| {
                    state.dismiss_context_menu();
                    state.start_folder_rename(folder, tx);
                }),
        )
        .item(
            MenuItem::new("Duplicate Folder")
                .icon(&icons::COPY)
                .on_select_tx(move |state: &mut AppState, tx: &mut Tx| {
                    state.dismiss_context_menu();
                    state.duplicate_folder(folder, tx);
                    tx.animated();
                    tx.motion(theme::TAB_REORDER_MOTION);
                }),
        )
        .item(
            MenuItem::new(if collapsed {
                "Expand Folder"
            } else {
                "Collapse Folder"
            })
            .icon(if collapsed {
                &icons::CHEVRON_DOWN
            } else {
                &icons::CHEVRON_RIGHT
            })
            .on_select_tx(move |state: &mut AppState, tx: &mut Tx| {
                state.dismiss_context_menu();
                state.toggle_folder(folder);
                tx.animated();
                tx.motion(theme::TAB_REORDER_MOTION);
            }),
        );
    if !empty {
        menu = menu
            .item(
                MenuItem::new("Search Folder")
                    .icon(&icons::SEARCH)
                    .on_select_tx(move |state: &mut AppState, tx: &mut Tx| {
                        state.dismiss_context_menu();
                        crate::ui::search_folder(state, folder, tx);
                    }),
            )
            .submenu(
                "Sort Tabs",
                vec![
                    folder_action("By Site", move |state, _| {
                        state.sort_folder(folder, FolderSort::Site);
                    }),
                    folder_action("By Title", move |state, _| {
                        state.sort_folder(folder, FolderSort::Title);
                    }),
                ],
            );
    }
    let mut places: Vec<MenuItem> = Vec::new();
    if parent.is_some() {
        places.push(folder_action("Top Level", move |state, _| {
            state.move_folder_into(folder, None);
        }));
    }
    places.extend(
        state
            .browser
            .section_folders(section)
            .into_iter()
            .filter(|(target, _)| {
                Some(*target) != parent && state.browser.can_move_folder_into(folder, Some(*target))
            })
            .map(|(target, _)| {
                MenuItem::new(folder_path(state, target))
                    .icon(&icons::FOLDER)
                    .on_select_tx(move |state: &mut AppState, tx: &mut Tx| {
                        state.dismiss_context_menu();
                        state.move_folder_into(folder, Some(target));
                        tx.animated();
                        tx.motion(theme::TAB_REORDER_MOTION);
                    })
            }),
    );
    if !places.is_empty() {
        menu = menu.submenu("Move Folder to", places);
    }
    if state.has_folder_links(folder) {
        menu = menu.separator();
        for (label, markdown) in [
            ("Copy All Links", false),
            ("Copy All Links as Markdown", true),
        ] {
            menu = menu.item(MenuItem::new(label).icon(&icons::LINK).on_select_tx(
                move |state: &mut AppState, tx: &mut Tx| {
                    state.dismiss_context_menu();
                    state.copy_folder_links(folder, markdown, tx);
                },
            ));
        }
    }
    if !empty {
        menu = menu.separator().item(
            MenuItem::new("Unload All Tabs")
                .icon(&icons::BED)
                .disabled(state.browser.private || state.folder_unload_targets(folder).is_empty())
                .on_select_tx(move |state: &mut AppState, tx: &mut Tx| {
                    state.dismiss_context_menu();
                    state.unload_folder(folder);
                    tx.animated();
                }),
        );
    }
    menu = menu
        .separator()
        .item(folder_action("Ungroup Folder", move |state, _| {
            state.ungroup_folder(folder);
        }));
    if !empty {
        menu = menu.item(
            MenuItem::new("Close Folder and Tabs")
                .icon(&icons::CLOSE)
                .on_select_tx(move |state: &mut AppState, tx: &mut Tx| {
                    state.dismiss_context_menu();
                    state.ask_close_folder(folder);
                    tx.animated();
                }),
        );
    }
    if empty {
        menu = menu.item(
            MenuItem::new("Delete Folder")
                .icon(&icons::CLOSE)
                .on_select_tx(move |state: &mut AppState, tx: &mut Tx| {
                    state.dismiss_context_menu();
                    state.delete_empty_folder(folder);
                    tx.animated();
                    tx.motion(theme::TAB_REORDER_MOTION);
                }),
        );
    }
    menu
}

#[cfg(test)]
mod tests {
    use elaris_core::settings::TabLayout;
    use elaris_ui::{Env, PointerPress, Runtime};

    use crate::app::AppState;

    fn menu_labels(layout: TabLayout) -> Vec<String> {
        let mut state = AppState::new(Some("one.example"));
        let tab = state.browser.active_tab().unwrap().id();
        state.browser.open_tab("two.example").unwrap();
        state.set_tab_layout(layout);
        state.open_context_menu(Some(tab), PointerPress { x: 120.0, y: 160.0 });
        rendered_labels(state)
    }

    fn rendered_labels(state: AppState) -> Vec<String> {
        let mut runtime = Runtime::new(
            state,
            crate::ui::view,
            (1280.0, 800.0),
            Env::new(false, 1.0),
        );
        runtime.frame(0.0);
        runtime
            .elements()
            .into_iter()
            .filter(|element| {
                element.role == "menuitem"
                    && element
                        .key
                        .as_deref()
                        .is_some_and(|key| key.starts_with("sidebar-context-menu"))
            })
            .filter_map(|element| element.label)
            .collect()
    }

    #[test]
    fn folder_actions_show_only_in_the_vertical_sidebar() {
        let vertical = menu_labels(TabLayout::Vertical);
        assert!(vertical.iter().any(|label| label == "New Folder with Tab"));
        let horizontal = menu_labels(TabLayout::Horizontal);
        assert!(horizontal.iter().any(|label| label == "Close Tab"));
        assert!(!horizontal.iter().any(|label| label.contains("Folder")));
    }

    #[test]
    fn a_folder_offers_duplicate_and_copying_links_only_when_it_has_some() {
        let folder_labels = |empty: bool| {
            let mut state = AppState::new(Some("one.example"));
            let tab = state.browser.active_tab().unwrap().id();
            let folder = if empty {
                state
                    .browser
                    .create_empty_folder(crate::tab::TabSection::Regular, None, "Empty")
            } else {
                state.browser.create_folder(&[tab], "Work")
            };
            state.open_folder_menu(folder.unwrap(), PointerPress { x: 120.0, y: 160.0 });
            rendered_labels(state)
        };
        let full = folder_labels(false);
        for label in [
            "Duplicate Folder",
            "Copy All Links",
            "Copy All Links as Markdown",
        ] {
            assert!(full.iter().any(|item| item == label), "{label} in {full:?}");
        }
        let empty = folder_labels(true);
        assert!(empty.iter().any(|item| item == "Duplicate Folder"));
        assert!(!empty.iter().any(|item| item.starts_with("Copy All Links")));
    }
}
