use super::*;

#[derive(Default)]
struct Exits {
    heard: Vec<&'static str>,
    modal: bool,
}

fn view(s: &Exits, _: &mut Cx<Exits>) -> El {
    col().size(300.0, 200.0)
        .on_hover_change(|s: &mut Exits, inside, _| s.heard.push(if inside { "enter" } else { "leave" }))
        .on_pointer_exit(|s: &mut Exits, _| s.heard.push("exit"))
        .children(s.modal.then(|| el().key("modal").modal(false, |_: &mut Exits| {}).size(80.0, 60.0)))
}

fn hovered() -> Runtime<Exits> {
    let mut rt = Runtime::new(Exits::default(), view, (300.0, 200.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.window_focus(true);
    rt.pointer_move(40.0, 20.0);
    rt.frame(0.0);
    rt.state.heard.clear();
    rt
}

#[test]
fn on_pointer_exit_hears_the_pointer_leave_the_window_after_the_hover_it_ends() {
    let mut rt = hovered();
    rt.pointer_leave();
    rt.window_focus(false);
    rt.frame(0.0);
    assert_eq!(rt.state.heard, ["leave", "exit"]);
}

#[test]
fn on_pointer_exit_waits_for_the_pointer_when_only_its_hover_ends() {
    for focus in [true, false] {
        let mut rt = hovered();
        if focus {
            rt.window_focus(false);
        } else {
            rt.cancel_pointer();
        }
        rt.frame(0.0);
        assert_eq!(rt.state.heard, ["leave"], "focus: {focus}");
        rt.pointer_leave();
        rt.frame(0.0);
        assert_eq!(rt.state.heard, ["leave", "exit"], "focus: {focus}");
    }
}

#[test]
fn on_pointer_exit_hears_nothing_behind_a_modal() {
    let mut rt = hovered();
    rt.update(|s, _| s.modal = true);
    rt.frame(0.0);
    rt.pointer_leave();
    rt.frame(0.0);
    assert!(!rt.state.heard.contains(&"exit"));
}
