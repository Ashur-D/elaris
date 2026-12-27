# SwiftUI in Rune

`Cx::native_view` gives a native view a keyed slot in a Rune tree. Use it in a window, an
overlay, an [AppKit popover](native-surfaces.md#native-popovers) or inside embedded glass.
Rune lays out the slot and its fallback. AppKit hosts the actual SwiftUI tree, including
its state, accessibility elements and native interactions. No image of the control crosses
the Rust/Swift boundary.

The macOS browser enables `elaris-ui/native-swiftui`. Standalone users opt in with the
`native-swiftui` feature. The bridge requires `swiftc` and the macOS SDK only for macOS
targets. Elaris targets macOS 14.4 or later. SwiftUI glass buttons require a Swift 6.2+
compiler and macOS 26+; earlier systems use bordered buttons.

## Try it in Elaris

Open `elaris://gallery` in the address bar. On macOS, pick a palette, edit the scene
name and switch between **SwiftUI** and **Rune**. The same Rust model drives both sets of
controls and the Rune landscape. **Reset** keeps the selected renderer. Linux shows the
Rune controls. Edits live only in the current window and don't change browser settings.

The [page](../src/ui/internal/gallery/mod.rs), [control bindings](../src/ui/internal/gallery/controls.rs)
and [custom Swift palette](../src/platform/macos/Gallery.swift) are an application example,
not framework dependencies. To remove the page, revert the gallery commit. For manual removal:

1. Remove the `Gallery` route and its test from [internal.rs](../crates/elaris-session/src/internal.rs),
   and its module, re-export, dispatch and icon from [the page registry](../src/ui/internal/mod.rs).
2. Remove the `gallery` field and initialization in `src/app/{state,construction}.rs`,
   the page entries in `src/app/tests/{accessibility,settings_shots}.rs` and `src/ui/internal/gallery/`.
3. Remove the palette and its registration from `src/platform/macos/Gallery.swift`.
   Keep `elarisRegisterViews`, the Swift source directory in [Cargo's workspace config](../.cargo/config.toml)
   and the macOS UI dependency: the [Developer Tools tabs](../src/platform/macos/DevTools.swift)
   use the same registry. Keep the separate `--gallery` showcase.

## Built-in views

```rust
use elaris_ui::{Cx, El, NativeValue, SwiftView, text};

fn mute(muted: &bool, cx: &mut Cx<bool>) -> El {
    let fallback = text(if *muted { "Unmute" } else { "Mute" })
        .role("button")
        .focusable(true)
        .on_press(|s: &mut bool| *s = !*s);
    cx.native_view("mute", SwiftView::toggle("Mute", *muted).fallback(fallback))
        .size(120.0, 30.0)
        .on_native_value_change(|s: &mut bool, value| {
            if let NativeValue::Boolean(on) = value { *s = on; }
        })
}
```

| `SwiftView` constructor | Rune handler |
| --- | --- |
| `button`, `symbol` (also `SwiftButton::new` and `SwiftButton::symbol`) | `on_press` |
| `toggle` | `on_native_value_change` with `Boolean` |
| `slider`, `scrubber`, `stepper` | `on_native_value_change` with `Number` |
| `segmented`, `menu` | `on_native_value_change` with zero-based `Selection` |
| `text_field` | `on_native_message` with the edited UTF-8 string |
| `progress`, `gauge` | Read-only fraction from 0 to 1 |
| `custom` | `on_native_message` with an application-defined UTF-8 message |

The `_tx` handler variants also receive the Rune transaction. Update Rust state in the
handler and pass the resulting value back to the view. Consecutive scalar updates for the
same host coalesce. Messages and presses preserve order. Changing a value from Rust does
not emit an action. Disabled, hidden, removed and replaced hosts cannot deliver stale input.

Use `SwiftView::slider` for live edits such as transparency. `SwiftView::scrubber` uses
the same SwiftUI slider but keeps a drag local until release, so playback updates don't
move the thumb under the pointer. Keyboard edits still commit immediately. On macOS 14
and later, `.keyboard_step(5.0)` sets the arrow-key and accessibility increment without
adding tick marks or restricting the pointer to five-unit steps.

## Register an application view

Add a Swift file to the application, not to `elaris-ui`. Compile it with the bridge using
`ELARIS_SWIFTUI_SOURCES`. Use absolute, colon-separated paths to files or directories
(direct `.swift` children only). Cargo's `[env]` with `relative = true` resolves a
workspace-relative path. The source set must define **one** `elarisRegisterViews` function.
Only use trusted build inputs; web content cannot register native code.

```swift
import SwiftUI

@MainActor
func elarisRegisterViews(_ views: inout ElarisViewRegistry) {
    views.register("Bookmark") { model in
        Button(model.props) { model.send("toggle") }
            .buttonStyle(.borderedProminent)
    }
}
```

Return any SwiftUI `View` hierarchy from the builder. `model.props` is the current
application payload, not a one-time initializer. Both props and messages can carry JSON.
The root observes property changes; the same `NSHostingView` and local `@State` survive
updates. Register with `fit: true` for a fixed-size component that must scale down to fit
a smaller slot. Flexible views use the proposed slot directly and skip intrinsic sizing.

```rust
fn bookmark(saved: &bool, cx: &mut Cx<bool>) -> El {
    let title = if *saved { "Remove bookmark" } else { "Bookmark" };
    let fallback = text(title).role("button").focusable(true)
        .on_press(|s: &mut bool| *s = !*s);
    cx.native_view("bookmark", SwiftView::custom("Bookmark", title, fallback))
        .size(180.0, 32.0)
        .on_native_message(|s: &mut bool, message| {
            if message == "toggle" { *s = !*s; }
        })
}
```

- Give each slot a stable, unique key. Don't put the value in the key. Changing the key,
  node, control kind or registered name replaces the host. Keep durable state in Rust.
- Give the slot enough room for the content. Supply an interactive, accessible fallback:
  Rune uses it for unavailable views, non-macOS targets and effects or occlusion that a
  native layer cannot reproduce. When the host is active the fallback cannot intercept it.
- Use `OverlayInput::All` for an interactive popover. With `OverlayInput::Regions`,
  mark the slot or its enclosing interactive area with `.hit()`. Set a key policy that
  accepts keyboard focus if the overlay needs text input.
- Read `model.props` in the builder or use `@ObservedObject var model: ElarisModel` in a
  child view. If an action needs the exact current payload, read `model.props` inside the
  action. SwiftUI can reuse a string-valued child when two Unicode spellings compare equal.
- Keep related SwiftUI elements together in one component. The boundary is a view inside
  a Rune layout, not a SwiftUI `App`, `Scene` or a second application event loop.

See [the Rust example](../crates/elaris-ui/examples/native_swiftui.rs) and
[its stateful Swift view](../crates/elaris-ui/examples/swiftui/Counter.swift). From the
workspace root on an isolated macOS desktop:

```sh
ELARIS_SWIFTUI_SOURCES="$PWD/crates/elaris-ui/examples/swiftui" \
  cargo run --locked -p elaris-ui --features native-swiftui --example native_swiftui
```

## Verification

```sh
cargo test --locked -p elaris-ui --features native-swiftui --lib -- native_view_tests swift_view_tests paint::build::native::
RUNE_GUI_TESTS=1 cargo test --locked -p elaris-ui --features native-swiftui --test macos_harness -- macos_cached_controls
RUNE_GUI_TESTS=1 cargo test --locked -p elaris-ui --test macos_harness -- macos_popover
ELARIS_SWIFTUI_SOURCES="$PWD/crates/elaris-ui/examples/swiftui" \
  ELARIS_TEST_SWIFTUI_EXAMPLE=1 RUNE_GUI_TESTS=1 \
  cargo test --locked -p elaris-ui --features native-swiftui --test macos_harness -- macos_swiftui
```

Run only the named AppKit suites in a macOS GUI session. They conceal the test windows
and use process-local events.

- `macos_cached_controls` checks a launcher's first frame, zoom, disable and unmount
  without showing it. Omit the SwiftUI feature to check AppKit buttons.
- `macos_popover` checks GPU readbacks, rapid and same-turn reopens, live and
  content-driven resizing, dismissal, missing owners and switching from a regular panel.
- `macos_swiftui` verifies native pixels, actions, UTF-8 text, retained state, discarded
  edits, clipping and zoomed glass. After the initial real reveal it simulates an
  uncovered window in its test process so occlusion throttling doesn't suspend the fixture.

Neither a GPU-only screenshot nor these tests verify WindowServer glass composition or
VoiceOver announcements.
