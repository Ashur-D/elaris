//! The pinned AccessKit adapters export descriptions as AXHelp and AT-SPI Accessible.Description,
//! but do not forward keyboard_shortcut. Decorate only the native copy, not the shared tree.

use accesskit::TreeUpdate;

pub(super) fn native_update(mut update: TreeUpdate) -> TreeUpdate {
    for (_, node) in &mut update.nodes {
        let Some(keys) = node.keyboard_shortcut().map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        let description = node.description().unwrap_or_default();
        let label = node.label().unwrap_or_default();
        let already_announced = |hint: &str| {
            [label, description].iter().any(|text| {
                text.strip_suffix(hint).is_some_and(|prefix| prefix.is_empty() || prefix.ends_with(' '))
            })
        };
        let spoken = spoken_keys(keys);
        if already_announced(keys) || already_announced(&spoken) {
            continue;
        }
        let separator = if description.is_empty() { "" } else { " " };
        node.set_description(format!("{description}{separator}Shortcut: {spoken}"));
    }
    update
}

fn spoken_keys(keys: &str) -> String {
    let mut out = String::new();
    for chord in keys.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        let mut rest = chord;
        while let Some(c) = rest.chars().next() {
            let name = match c {
                '⌘' => "Command",
                '⇧' => "Shift",
                '⌥' => "Option",
                '⌃' => "Control",
                _ => break,
            };
            out.push_str(name);
            out.push('+');
            rest = &rest[c.len_utf8()..];
        }
        for (i, key) in rest.split('+').enumerate() {
            if i > 0 {
                out.push('+');
            }
            out.push_str(match key.to_ascii_lowercase().as_str() {
                "cmd" | "command" => "Command",
                "ctrl" | "control" => "Control",
                "opt" | "option" => "Option",
                "shift" => "Shift",
                "alt" if cfg!(target_os = "macos") => "Option",
                "meta" | "super" if cfg!(target_os = "macos") => "Command",
                _ => key,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::a11y::tests_support::ak_node;
    use crate::{Cx, Env, Runtime, col, row};

    #[test]
    fn shortcut_help_preserves_labels_descriptions_and_raw_keys() {
        let mut rt = Runtime::new(
            (),
            |_: &(), _: &mut Cx<()>| {
                col()
                    .child(row().role("button").key("save").label("Save").description("Save as").shortcut_hint(" ⇧⌘S "))
                    .child(row().role("button").key("blank").label("Blank").shortcut_hint(" \t "))
                    .child(row().role("button").key("open").label("Open").shortcut_hint("Ctrl+O"))
                    .child(row().role("button").key("menu").label("Open, Ctrl+O").shortcut_hint("Ctrl+O"))
            },
            (300.0, 200.0),
            Env::default(),
        );
        rt.frame(0.0);
        let tree = rt.accessibility_tree();
        assert_eq!(ak_node(&tree, "save").1.description(), Some("Save as"));
        let tree = native_update(tree);
        let save = ak_node(&tree, "save").1;
        assert_eq!(save.label(), Some("Save"));
        assert_eq!(save.keyboard_shortcut(), Some("⇧⌘S"));
        assert_eq!(save.description(), Some("Save as Shortcut: Shift+Command+S"));
        assert_eq!(ak_node(&tree, "blank").1.keyboard_shortcut(), None);
        assert_eq!(ak_node(&tree, "blank").1.description(), None);
        assert_eq!(ak_node(&tree, "open").1.description(), Some("Shortcut: Control+O"));
        assert_eq!(ak_node(&tree, "menu").1.description(), None);
    }

    #[test]
    fn modifiers_preserve_chords_and_plus_keys() {
        assert_eq!(spoken_keys("⌥⌃⌘K  ⌘+"), "Option+Control+Command+K Command++");
        assert_eq!(spoken_keys("Ctrl++"), "Control++");
        assert_eq!(spoken_keys("cmd+Shift+P"), "Command+Shift+P");
    }
}
