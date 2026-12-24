//! `El::number_items`: a list tells screen readers the places of its items, and the items it has
//! kept stay as they were built.

use std::cell::Cell;
use std::rc::Rc;

use accesskit::{Node, NodeId, TreeUpdate};
use rustc_hash::FxHashMap;

use crate::{AccessibilityLink, Cx, El, Env, Runtime, col, el, memo, row, text};

/// What a screen reader has been told so far.
#[derive(Default)]
struct Reader(FxHashMap<NodeId, Node>);

impl Reader {
    fn hear(&mut self, update: TreeUpdate) {
        self.0.extend(update.nodes);
    }

    fn node(&self, key: &str) -> &Node {
        let mut nodes = self.0.values();
        nodes.find(|node| node.author_id() == Some(key)).unwrap_or_else(|| panic!("no node keyed {key}"))
    }

    /// The 1-based places of `keys`.
    fn places(&self, keys: &[&str]) -> Vec<Option<usize>> {
        keys.iter().map(|key| self.node(key).position_in_set().map(|at| at + 1)).collect()
    }
}

struct List {
    rows: Vec<&'static str>,
    built: Rc<Cell<usize>>,
}

/// A list of tabs, each kept inside a holder of its own.
fn list(state: &List, _: &mut Cx<List>) -> El {
    let rows = state.rows.iter().map(|&name| {
        memo(format!("holder-{name}"), 0u32, || {
            state.built.set(state.built.get() + 1);
            // The holder has a key of its own, so the tab is no direct child of the list.
            col().key(format!("line-{name}")).child(el().key(name).role("tab").label(name).h(20.0))
        })
    });
    col().size(200.0, 300.0).child(col().key("list").role("tablist").label("Tabs").number_items().children(rows))
}

#[test]
fn a_list_numbers_its_items_again_without_building_the_ones_it_kept() {
    let built = Rc::new(Cell::new(0));
    let state = List { rows: vec!["a", "b", "c"], built: built.clone() };
    let mut rt = Runtime::new(state, list, (200.0, 300.0), Env::new(true, 1.0));
    let mut link = AccessibilityLink::new();
    link.activate();
    let mut reader = Reader::default();
    rt.frame(0.0);
    reader.hear(link.service(&mut rt, "App").unwrap());
    assert_eq!(reader.places(&["a", "b", "c"]), [Some(1), Some(2), Some(3)]);
    assert_eq!(reader.node("list").size_of_set(), Some(3));
    assert_eq!(built.replace(0), 3);

    rt.update(|state, _| state.rows.insert(1, "new"));
    rt.frame(0.016);
    reader.hear(link.service(&mut rt, "App").unwrap());
    assert_eq!(reader.places(&["a", "new", "b", "c"]), [Some(1), Some(2), Some(3), Some(4)]);
    assert_eq!(reader.node("list").size_of_set(), Some(4));
    assert_eq!(built.replace(0), 1, "only the new row is built");

    rt.update(|state, _| { state.rows.remove(0); });
    rt.frame(0.016);
    reader.hear(link.service(&mut rt, "App").unwrap());
    assert_eq!(reader.places(&["new", "b", "c"]), [Some(1), Some(2), Some(3)]);
    assert_eq!(reader.node("list").size_of_set(), Some(3));
    assert_eq!(built.get(), 0, "no row is built when one goes");
}

#[test]
fn a_place_that_changes_while_the_item_stays_put_is_told() {
    fn view(told: &bool, _: &mut Cx<bool>) -> El {
        let tab = |key: &'static str| el().key(key).role("tab").label(key).h(20.0);
        let first = if *told { tab("first") } else { tab("first").a11y_hidden() };
        col().size(200.0, 300.0)
            .child(col().key("list").role("tablist").label("Tabs").number_items().child(first).child(tab("last")))
    }
    let mut rt = Runtime::new(false, view, (200.0, 300.0), Env::new(true, 1.0));
    let mut link = AccessibilityLink::new();
    link.activate();
    let mut reader = Reader::default();
    rt.frame(0.0);
    reader.hear(link.service(&mut rt, "App").unwrap());
    assert_eq!(reader.places(&["last"]), [Some(1)]);
    rt.update(|told, _| *told = true);
    rt.frame(0.016);
    reader.hear(link.service(&mut rt, "App").unwrap());
    assert_eq!(reader.places(&["first", "last"]), [Some(1), Some(2)]);
}

#[test]
fn every_child_that_shows_counts_and_an_items_own_place_wins() {
    fn view(_: &(), _: &mut Cx<()>) -> El {
        let tab = |key: &'static str| el().key(key).role("tab").label(key).size(40.0, 20.0).on_press(|_: &mut ()| {});
        col().size(300.0, 300.0).child(
            col().key("list").role("tablist").label("Tabs").number_items()
                .child(tab("first"))
                .child(tab("hidden").a11y_hidden())
                .child(text("Folder").key("folder"))
                .child(row().child(tab("left").position_in_set(1, 2)).child(tab("right").position_in_set(2, 2)))
                // A list inside a row numbers nothing it does not ask for.
                .child(col().child(col().key("inner").role("list").label("Inner").child(text("in").key("in").role("listitem"))))
                .child(el().role("group").label("Ada").child(tab("apart")))
                .child(col().key("holder").child(tab("last"))),
        )
    }
    let mut rt = Runtime::new((), view, (300.0, 300.0), Env::new(true, 1.0));
    let mut link = AccessibilityLink::new();
    link.activate();
    let mut reader = Reader::default();
    rt.frame(0.0);
    reader.hear(link.service(&mut rt, "App").unwrap());
    let keys = ["first", "folder", "left", "right", "in", "apart", "last"];
    assert_eq!(reader.places(&keys), [Some(1), None, Some(1), Some(2), None, None, Some(6)]);
    assert_eq!(reader.node("list").size_of_set(), Some(6));
    // An item that gives its own place gives the size of its own set with it.
    let sizes = ["first", "left", "right", "last"].map(|key| reader.node(key).size_of_set());
    assert_eq!(sizes, [None, Some(2), Some(2), None]);
    assert_eq!(reader.node("inner").size_of_set(), None);

    // The web page a screen reader reads instead says the same.
    let items = rt.web_a11y_items();
    let place = |name: &str| items.iter().find(|item| item.text == name).unwrap_or_else(|| panic!("no {name}")).set;
    assert_eq!([place("first"), place("right"), place("last")], [Some((1, Some(6))), Some((2, Some(2))), Some((6, Some(6)))]);
}

#[test]
fn a_list_that_builds_only_some_rows_keeps_its_own_numbers() {
    fn view(_: &(), _: &mut Cx<()>) -> El {
        col().key("scroller").size(300.0, 100.0).scroll(crate::ScrollSpec { stick_bottom: false }).child(
            col().key("list").role("listbox").label("Files").number_items().growth(crate::GrowthSpec::default())
                .virtual_rows(200, 20.0, |_: &(), i| format!("r{i}").into(), |_: &(), i| {
                    el().role("option").label(format!("File {i}")).h(20.0)
                }),
        )
    }
    let mut rt = Runtime::new((), view, (300.0, 100.0), Env::new(true, 1.0));
    let mut link = AccessibilityLink::new();
    link.activate();
    let mut reader = Reader::default();
    rt.frame(0.0);
    rt.update(|_, tx| tx.scroll_key_to("r150", 0.0));
    for _ in 0..4 { rt.frame(0.016); }
    reader.hear(link.service(&mut rt, "App").unwrap());
    assert_eq!(reader.places(&["r150"]), [Some(151)]);
    assert_eq!(reader.node("list").size_of_set(), Some(200));
}

#[test]
fn a_list_that_builds_only_some_rows_numbers_the_items_they_wrap() {
    fn view(count: &usize, _: &mut Cx<usize>) -> El {
        // The last row first, so that a list which loses a row numbers all the others again.
        let count = *count;
        let name = move |i: usize| count - 1 - i;
        col().key("scroller").size(300.0, 100.0).scroll(crate::ScrollSpec { stick_bottom: false }).child(
            col().key("list").role("tablist").label("Tabs").number_items().growth(crate::GrowthSpec::default())
                .virtual_rows(count, 20.0, move |_: &usize, i| format!("line-{}", name(i)).into(), move |_: &usize, i| {
                    let name = name(i);
                    memo(format!("line-{name}"), 0u32, move || {
                        let tab = el().key(format!("tab-{name}")).role("tab").label(format!("Tab {name}")).h(20.0);
                        let tab = tab.on_press(|_: &mut usize| {});
                        // One row's item tells a place of its own.
                        col().key(format!("line-{name}")).child(if name == 48 { tab.position_in_set(1, 2) } else { tab })
                    })
                }),
        )
    }
    let mut rt = Runtime::new(200, view, (300.0, 100.0), Env::new(true, 1.0));
    let mut link = AccessibilityLink::new();
    link.activate();
    let mut reader = Reader::default();
    rt.frame(0.0);
    rt.update(|_, tx| tx.scroll_key_to("line-49", 0.0));
    for _ in 0..4 { rt.frame(0.016); }
    reader.hear(link.service(&mut rt, "App").unwrap());
    assert_eq!(reader.places(&["tab-49", "tab-48", "tab-47"]), [Some(151), Some(1), Some(153)]);
    assert_eq!(reader.node("list").size_of_set(), Some(200));
    // The keyed box around that item is a group, which gives the size of the item's own set.
    assert_eq!(["line-48", "tab-48", "tab-49"].map(|key| reader.node(key).size_of_set()), [Some(2), None, None]);

    // The web page a screen reader reads instead says the same.
    let items = rt.web_a11y_items();
    let place = |name: &str| items.iter().find(|item| item.text == name).unwrap_or_else(|| panic!("no {name}")).set;
    assert_eq!([place("Tab 49"), place("Tab 48")], [Some((151, Some(200))), Some((1, Some(2)))]);

    rt.update(|count, _| *count = 199);
    for _ in 0..4 { rt.frame(0.016); }
    reader.hear(link.service(&mut rt, "App").unwrap());
    assert_eq!(reader.places(&["tab-49", "tab-47"]), [Some(150), Some(152)]);
    assert_eq!(reader.node("list").size_of_set(), Some(199));
}
