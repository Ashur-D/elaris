use elaris_ui::{App, AppSpec, Cx, El, WindowOptions, el, text};
use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::{NSApplication, NSControl};
use objc2_foundation::NSSize;
use std::sync::mpsc;
use std::time::Duration;

use crate::macos_support::{on_main, wait};

#[derive(Clone, Copy)]
enum Contents {
    Covered,
    CoveredUpdate,
    Native,
    Zoomed,
    Rune,
}

fn view(state: &Contents, cx: &mut Cx<Contents>) -> El {
    let zoomed = matches!(state, Contents::Zoomed | Contents::CoveredUpdate);
    cx.zoom(if zoomed { 1.5 } else { 1.0 });
    let fallback = text("Save");
    let button = if matches!(state, Contents::Rune) {
        fallback.key("save")
    } else {
        #[cfg(feature = "native-swiftui")]
        let button = elaris_ui::SwiftView::button("Save");
        #[cfg(not(feature = "native-swiftui"))]
        let button = elaris_ui::NativeButton::new("Save");
        cx.native_view("save", button.enabled(!zoomed).tooltip("cached").fallback(fallback))
    };
    el().w_full().h_full().center().instant_changes().child(button.size(112.0, 32.0))
        .children(matches!(state, Contents::Covered | Contents::CoveredUpdate).then(|| {
            el().absolute(0.0, 0.0).w_full().h_full().fill(elaris_ui::Color::BLACK.alpha(0.3))
        }))
}

fn cached_button() -> Option<Retained<NSControl>> {
    let app = NSApplication::sharedApplication(MainThreadMarker::new().expect("main thread"));
    app.windows().iter().find_map(|window| {
        let control = window
            .contentView()?
            .subviews()
            .iter()
            .find(|view| view.toolTip().is_some_and(|name| name.to_string() == "cached"))?;
        let host = control.window().expect("attached window");
        assert!(!host.isVisible() || host.alphaValue() == 0.0);
        control.downcast().ok()
    })
}

pub fn main() {
    let (ready, first_frame) = mpsc::channel();
    let spec = AppSpec::new("Cached controls", (300.0, 150.0), || Contents::Covered, view);
    let app = App::new(spec)
        .accessory()
        .args(Vec::new())
        .configured_options(WindowOptions::launcher_panel().macos(|m| m.level(-2_147_483_624).shadow(false)))
        .on_ready(move |_| {
            ready.send(cached_button().map(|button| Retained::as_ptr(&button) as usize)).ok();
        });
    let handle = app.handle();
    std::thread::spawn(move || {
        let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let first = first_frame.recv_timeout(Duration::from_secs(15)).expect("cached frame");
            let id = first.expect("native control missing from the cached first frame");
            assert!(!handle.is_visible());
            handle.update(|s, _| *s = Contents::CoveredUpdate);
            wait("covered native update", || {
                on_main(&handle, move || {
                    let Some(button) = cached_button() else { return false };
                    assert_eq!(Retained::as_ptr(&button) as usize, id);
                    button.isHidden() && !button.isEnabled() && button.frame().size == NSSize::new(168.0, 48.0)
                })
            });
            handle.update(|s, _| *s = Contents::Native);
            wait("uncovered native control", || {
                on_main(&handle, move || {
                    let Some(button) = cached_button() else { return false };
                    assert_eq!(Retained::as_ptr(&button) as usize, id);
                    !button.isHidden() && button.isEnabled() && button.frame().size == NSSize::new(112.0, 32.0)
                })
            });
            handle.update(|s, _| *s = Contents::Zoomed);
            wait("hidden native update", || {
                on_main(&handle, move || {
                    let Some(button) = cached_button() else { return false };
                    assert_eq!(Retained::as_ptr(&button) as usize, id);
                    !button.isEnabled() && button.frame().size == NSSize::new(168.0, 48.0)
                })
            });
            handle.update(|s, _| *s = Contents::Rune);
            wait("hidden native removal", || on_main(&handle, || cached_button().is_none()));
            assert!(!handle.is_visible());
        }));
        if run.is_err() {
            std::process::exit(1);
        }
        println!("macos_cached_controls: hidden first frame, zoom, disable and unmount passed");
        handle.quit();
    });
    app.run();
}
