//! The page keys, Space and the arrows with focus on or in an element that names the viewport
//! they scroll (`El::keys_scroll`): a pane whose list lies beside its search field, not around it.
use super::*;
use std::cell::Cell;

use crate::{Cx, El, Env, Key, KeyEvent, Mods, ScrollSpec, TextEdit, TextStyle, col, el, row, text_input};

/// What the pane names, and how tall its header and its list are.
struct Window {
    names: Option<&'static str>,
    header: f32,
    rows: usize,
    query: TextEdit,
    builds: Cell<usize>,
}

fn list(key: &'static str, rows: usize) -> El {
    col().key(key).w_full().grow(1.0).min_h(100.0).scroll(ScrollSpec { stick_bottom: false })
        .children((0..rows).map(|i| el().key(format!("{key}{i}")).w_full().h(40.0).min_h(40.0)))
}

/// A sidebar with a long list, first in the tree, beside a pane that takes focus around a header
/// with a search field and the list under it. The pane's page scrolls once it is too short for both.
fn window(s: &Window, _: &mut Cx<Window>) -> El {
    s.builds.set(s.builds.get() + 1);
    let field = text_input(&s.query, TextStyle::new(14.0, 400.0)).single_line().key("field").w_full().h(24.0)
        .on_edit(|s: &mut Window| &mut s.query);
    let page = col().key("page").w_full().h_full().min_h(0.0).scroll(ScrollSpec { stick_bottom: false })
        .child(col().key("header").w_full().h(s.header).min_h(s.header).child(field))
        .child(list("list", s.rows));
    let pane = col().key("pane").grow(1.0).h_full().min_h(0.0).focusable(true).child(page);
    let pane = match s.names { Some(key) => pane.keys_scroll(key), None => pane };
    row().key("root").w_full().h_full()
        .child(col().key("side").w(100.0).h_full().min_h(0.0).child(list("tabs", 50)))
        .child(pane)
}

/// Over the sidebar's list, where every test rests the pointer.
const SIDE: (f32, f32) = (50.0, 100.0);

fn open(names: Option<&'static str>, rows: usize, height: f32, focus: &'static str) -> Runtime<Window> {
    let state = Window { names, header: 100.0, rows, query: TextEdit::default(), builds: Cell::new(0) };
    let mut rt = Runtime::new(state, window, (400.0, height), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.pointer_move(SIDE.0, SIDE.1);
    rt.update(move |_, tx| tx.focus(focus, false));
    rt.frame(0.0);
    assert_eq!(rt.elements().into_iter().find(|e| e.focused).and_then(|e| e.key).as_deref(), Some(focus));
    rt
}

fn offset<S>(rt: &Runtime<S>, name: &str) -> f64 {
    let node = rt.tree.nodes.iter().find(|n| n.named(name)).unwrap_or_else(|| panic!("no {name}"));
    rt.scroll.scrolls[&node.id].offset
}

fn max<S>(rt: &Runtime<S>, name: &str) -> f64 {
    let node = rt.tree.nodes.iter().find(|n| n.named(name)).unwrap_or_else(|| panic!("no {name}"));
    rt.scroll.scrolls[&node.id].max
}

/// Presses `key` and says whether anything took it.
fn press<S: 'static>(rt: &mut Runtime<S>, key: Key) -> bool { press_with(rt, key, false) }

fn press_with<S: 'static>(rt: &mut Runtime<S>, key: Key, shift: bool) -> bool {
    rt.key(KeyEvent { key, mods: Mods { shift, ..Mods::default() } });
    rt.frame(0.02);
    rt.core_mut().take_key_consumed()
}

fn space() -> Key { Key::Text(" ".into()) }

#[test]
fn a_focused_pane_scrolls_the_list_it_names_and_no_other() {
    let mut rt = open(Some("list"), 50, 400.0, "pane");
    let end = max(&rt, "list");
    assert_eq!((max(&rt, "page"), end), (0.0, 2000.0 - 300.0), "the header and the list fit the pane");
    let builds = rt.state.builds.get();
    let steps = [
        (Key::PageDown, false, 270.0), (space(), false, 540.0), (space(), true, 270.0), (Key::Down, false, 310.0),
        (Key::Up, false, 270.0), (Key::PageUp, false, 0.0), (Key::End, false, end), (Key::PageDown, false, end),
        (Key::Down, false, end), (Key::Home, false, 0.0), (Key::Up, false, 0.0),
    ];
    for (key, shift, to) in steps {
        assert!(press_with(&mut rt, key.clone(), shift), "{key:?} is the list's, at its edge too");
        assert_eq!(offset(&rt, "list"), to, "after {key:?}");
        assert_eq!(offset(&rt, "tabs"), 0.0, "{key:?} left the list under the pointer alone");
    }
    assert_eq!(rt.state.builds.get(), builds, "scrolling builds no view");

    // With nothing named, the page keys are the pointer's, and Space and the arrows do nothing.
    let mut plain = open(None, 50, 400.0, "pane");
    press(&mut plain, space());
    press(&mut plain, Key::Down);
    assert_eq!((offset(&plain, "tabs"), offset(&plain, "list")), (0.0, 0.0));
    press(&mut plain, Key::PageDown);
    assert_eq!((offset(&plain, "tabs"), offset(&plain, "list")), (360.0, 0.0));
}

#[test]
fn a_field_beside_the_list_types_and_leaves_the_page_keys_to_it() {
    let mut rt = open(Some("list"), 50, 400.0, "field");
    for key in [Key::Text("a".into()), space(), Key::Text("b".into()), Key::Home, Key::Down, Key::End] {
        press(&mut rt, key.clone());
        assert_eq!(offset(&rt, "list"), 0.0, "{key:?} is the field's");
    }
    assert_eq!(rt.state.query.text, "a b");
    press(&mut rt, Key::PageDown);
    press(&mut rt, Key::PageDown);
    assert_eq!(offset(&rt, "list"), 540.0);
    press(&mut rt, Key::PageUp);
    assert_eq!((offset(&rt, "list"), offset(&rt, "tabs")), (270.0, 0.0));
    assert_eq!(rt.state.query.text, "a b");
}

/// A pane, which may name its list, beside a button over a list of tabs and a second button in a
/// bar that names the pane, as the root does unless `rootless`.
struct Panes { names: Option<&'static str>, rootless: bool }

fn panes(s: &Panes, _: &mut Cx<Panes>) -> El {
    let button = |key: &'static str| el().key(key).size(80.0, 20.0).focusable(true);
    let pane = col().key("pane").grow(1.0).h_full().min_h(0.0).focusable(true).child(list("list", 50));
    let pane = match s.names { Some(key) => pane.keys_scroll(key), None => pane };
    let side = col().key("side").w(100.0).h_full().min_h(0.0).child(button("button"))
        .child(el().key("bar").keys_scroll("pane").child(button("find"))).child(list("tabs", 50));
    let root = row().key("root").w_full().h_full().child(side).child(pane);
    if s.rootless { root } else { root.keys_scroll("pane") }
}

/// Presses Page Down with `focus`, the pointer on the buttons or on the tabs, and says how far the
/// pane's list and the tabs went.
fn paged(names: Option<&'static str>, rootless: bool, focus: Option<&'static str>, on_tabs: bool) -> (f64, f64) {
    let mut rt = Runtime::new(Panes { names, rootless }, panes, (400.0, 400.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.pointer_move(20.0, if on_tabs { 200.0 } else { 10.0 });
    if let Some(key) = focus { rt.update(move |_, tx| tx.focus(key, false)); }
    rt.frame(0.0);
    let to = (press(&mut rt, Key::PageDown), offset(&rt, "list"), offset(&rt, "tabs"));
    assert_eq!(to.0, to.1 + to.2 > 0.0, "takes the key if it scrolls: {to:?}");
    (to.1, to.2)
}

#[test]
fn what_the_root_names_scrolls_when_neither_focus_nor_pointer_is_at_a_list() {
    for focus in [Some("button"), None] {
        let (list, tabs) = (paged(Some("list"), false, focus, false), paged(Some("list"), false, focus, true));
        assert_eq!(list, (360.0, 0.0), "focus {focus:?}: the pane's list");
        assert_eq!((tabs.0, tabs.1 > 0.0), (0.0, true), "focus {focus:?}: the pointer picks before it");
        // A pane with nothing to scroll leaves the first list in the tree alone.
        assert_eq!(paged(None, false, focus, false), (0.0, 0.0), "focus {focus:?}");
        assert!(paged(None, true, focus, false).1 > 0.0, "focus {focus:?}: with nothing named it is the first");
    }
}

#[test]
fn an_element_may_name_the_pane_that_names_the_list() {
    for on_tabs in [false, true] {
        assert_eq!(paged(Some("list"), true, Some("find"), on_tabs), (360.0, 0.0), "before the pointer's, on the tabs {on_tabs}");
    }
    assert_eq!(paged(None, true, Some("find"), false), (0.0, 0.0), "a pane that names none has nothing to scroll");
}

/// A window that names its page's list around a dialog with a field over a list of its own.
fn dialog(s: &TextEdit, _: &mut Cx<TextEdit>) -> El {
    let field = text_input(s, TextStyle::new(14.0, 400.0)).single_line().key("field").w_full().h(24.0).on_edit(|s: &mut TextEdit| s);
    let sheet = col().key("sheet").absolute(100.0, 50.0).size(200.0, 200.0).modal(true, |_: &mut TextEdit| {}).child(field).child(list("results", 50));
    el().key("root").w_full().h_full().keys_scroll("list")
        .child(col().key("pane").w_full().h_full().min_h(0.0).child(list("list", 50)))
        .child(sheet)
}

#[test]
fn a_dialog_is_not_ruled_by_what_the_window_behind_it_names() {
    let mut rt = Runtime::new(TextEdit::default(), dialog, (400.0, 300.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.update(|_, tx| tx.focus("field", false));
    rt.frame(0.0);
    press(&mut rt, Key::PageDown);
    assert!(offset(&rt, "results") > 0.0, "the dialog's own list pages");
    assert_eq!(offset(&rt, "list"), 0.0, "and nothing behind the dialog does");
}

/// A page that scrolls around a short list that keeps its gestures, beside a long list.
fn contained(_: &(), _: &mut Cx<()>) -> El {
    let short = list("short", 2).overscroll_behavior(crate::OverscrollBehavior::Contain);
    let page = col().key("page").grow(1.0).h_full().min_h(0.0).scroll(ScrollSpec { stick_bottom: false })
        .child(col().key("box").w_full().h(120.0).min_h(120.0).child(short))
        .child(el().key("rest").w_full().h(2000.0).min_h(2000.0));
    row().key("root").w_full().h_full()
        .child(col().key("side").w(100.0).h_full().min_h(0.0).child(list("tabs", 50)))
        .child(page)
}

#[test]
fn the_page_keys_pass_a_short_list_under_the_pointer_that_keeps_its_gestures() {
    let mut rt = Runtime::new((), contained, (400.0, 400.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.pointer_move(250.0, 40.0);
    rt.frame(0.0);
    rt.wheel(250.0, 40.0, -50.0);
    rt.frame(0.02);
    assert_eq!((offset(&rt, "page"), offset(&rt, "tabs")), (0.0, 0.0), "a wheel over it scrolls nothing");
    press(&mut rt, Key::PageDown);
    assert_eq!((offset(&rt, "page"), offset(&rt, "tabs")), (360.0, 0.0));
}
