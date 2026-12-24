use super::*;

/// A control that shrinks while pressed, and a highlight behind it that mirrors its press scale.
fn view(_: &(), _: &mut Cx<()>) -> El {
    col()
        .size(200.0, 200.0)
        .child(el().key("b").absolute(20.0, 20.0).size(100.0, 100.0).fill(Color::WHITE).press_scale(0.9).on_press_tx(|_: &mut (), _: &mut Tx| {}))
        .child(el().key("hl").absolute(20.0, 20.0).size(100.0, 100.0).fill(Color::WHITE).press_scale_of("b").inert())
}

fn scale_of(rt: &Runtime<()>, key: &str) -> f32 {
    rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).unwrap().scale
}

#[test]
fn a_highlight_follows_the_press_scale_of_the_control_it_names() {
    let mut rt = Runtime::new((), view, (200.0, 200.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.pointer_move(70.0, 70.0);
    rt.frame(1.0 / 120.0);
    rt.pointer_down(70.0, 70.0);
    for _ in 0..30 { rt.frame(1.0 / 120.0); }
    assert_eq!(scale_of(&rt, "b"), 0.9, "the control shrinks while held");
    assert_eq!(scale_of(&rt, "hl"), 0.9, "the highlight shrinks with it");
    rt.pointer_up(70.0, 70.0);
    for _ in 0..60 { rt.frame(1.0 / 120.0); }
    assert!((scale_of(&rt, "b") - 1.0).abs() < 1e-3);
    assert!((scale_of(&rt, "hl") - 1.0).abs() < 1e-3, "the highlight springs back with it");
}

/// Two controls keyed "dup", a highlight naming them, and one naming a key nothing has.
fn duplicate_view(held: &bool, _: &mut Cx<bool>) -> El {
    let control = |x: f32, scale: f32| {
        el().key("dup").absolute(x, 20.0).size(40.0, 40.0).fill(Color::WHITE).press_scale(scale).on_press_tx(|_: &mut bool, _: &mut Tx| {})
    };
    let mirror = |key: &'static str, of: &'static str| el().key(key).absolute(20.0, 120.0).size(40.0, 40.0).fill(Color::WHITE).press_scale_of(of).inert();
    col().size(200.0, 200.0)
        .child(el().key("a").size(80.0, 80.0).child(control(20.0, 0.9)))
        .child(el().key("b").absolute(100.0, 0.0).size(80.0, 80.0).child(control(20.0, 0.8)))
        .child(mirror("hl", "dup"))
        .child(mirror("path", "a/dup"))
        .child(mirror("lost", if *held { "gone" } else { "missing" }))
}

#[test]
fn the_indexed_press_scale_source_is_the_one_a_scan_finds() {
    use crate::runtime::paint::build::press_scale_source;
    let mut rt = Runtime::new(false, duplicate_view, (200.0, 200.0), Env::new(true, 1.0));
    rt.frame(0.0);
    let sources = |rt: &Runtime<bool>, commit: u64| -> Vec<Option<NodeId>> {
        rt.tree.nodes.iter().map(|n| press_scale_source(&rt.tree, commit, n)).collect()
    };
    for held in [false, true] {
        rt.update(|s, _| *s = held);
        for _ in 0..3 { rt.frame(1.0 / 120.0); }
        let commit = rt.commit.commit_gen();
        rt.tree.prepare_key_index(commit, usize::MAX);
        assert!(rt.tree.key_index_for(&rt.tree.nodes, commit).is_some());
        let indexed = sources(&rt, commit);
        // An index of another commit doesn't answer for these nodes, so this scans.
        assert_eq!(indexed, sources(&rt, commit.wrapping_add(1)));
        let first = rt.tree.nodes.iter().find(|n| n.key.as_deref() == Some("dup")).map(|n| n.id);
        assert!(first.is_some());
        assert_eq!(indexed.iter().flatten().copied().collect::<Vec<_>>(), [first.unwrap()], "only the exact key finds a source, the first in tree order");
    }
}

#[test]
fn painting_the_same_nodes_again_indexes_press_scale_sources() {
    let mut rt = Runtime::new((), view, (200.0, 200.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.pointer_move(70.0, 70.0);
    rt.pointer_down(70.0, 70.0);
    for _ in 0..4 { rt.frame(1.0 / 120.0); }
    assert!(!rt.tree.has_above);
    assert!(rt.tree.key_index_for(&rt.tree.nodes, rt.commit.commit_gen()).is_some());
}
