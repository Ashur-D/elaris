// SPDX-License-Identifier: GPL-3.0-only

use std::fmt::Write;

#[derive(serde::Deserialize)]
struct Step {
    tag: String,
    index: u32,
    id: Option<String>,
    classes: Option<String>,
}

pub(super) fn valid_host(host: &str) -> bool {
    host.len() <= 253
        && host.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
}

fn identifier(name: &str) -> bool {
    name.len() <= 80
        && name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}

// Position alone, even under a common application root, can hide unrelated pages.
fn specific(name: &str) -> bool {
    !matches!(
        name.to_ascii_lowercase().as_str(),
        "root" | "app" | "__next" | "main" | "content" | "container" | "wrapper"
    )
}

#[cfg(test)]
fn rule(host: &str, path: &str) -> Option<String> {
    choices(host, path)?.into_iter().next()
}

pub(super) fn choices(host: &str, path: &str) -> Option<Vec<String>> {
    if !valid_host(host) || path.len() > 8192 {
        return None;
    }
    let steps: Vec<Step> = serde_json::from_str(path).ok()?;
    let [descendants @ .., body, html] = steps.as_slice() else {
        return None;
    };
    descendants.first()?;
    if !html.tag.eq_ignore_ascii_case("html")
        || !body.tag.eq_ignore_ascii_case("body")
        || steps.len() > 64
    {
        return None;
    }
    let mut rule = format!("{host}##body");
    let mut choices = Vec::new();
    let mut anchored = false;
    for step in descendants.iter().rev() {
        if step.index == 0 || !identifier(&step.tag) {
            return None;
        }
        let id = step
            .id
            .as_deref()
            .filter(|id| identifier(id) && (!anchored || specific(id)));
        if let Some(id) = id {
            rule = format!("{host}###{id}");
            anchored = specific(id);
        } else {
            write!(rule, " > {}", step.tag.to_ascii_lowercase()).ok()?;
        }
        if id.is_none() || !anchored {
            for class in step
                .classes
                .as_deref()
                .unwrap_or_default()
                .split_ascii_whitespace()
                .filter(|name| identifier(name))
                .take(3)
            {
                write!(rule, ".{class}").ok()?;
                anchored |= specific(class);
            }
        }
        if id.is_none() {
            write!(rule, ":nth-child({})", step.index).ok()?;
        }
        if anchored {
            choices.push(rule.clone());
        }
    }
    choices.reverse();
    (!choices.is_empty()).then_some(choices)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_simple_id_is_stable_across_layout_changes() {
        let path = r#"[{"tag":"DIV","id":"ad-slot_1","index":4},{"tag":"BODY","index":2},{"tag":"HTML","index":1}]"#;
        assert_eq!(
            rule("news.example", path).as_deref(),
            Some("news.example###ad-slot_1")
        );
    }

    #[test]
    fn unsafe_ids_need_an_independent_anchor() {
        for id in [
            "1ad",
            "x,body",
            "x\n##body",
            "+js(alert)",
            "x#@$#*",
            "X\u{0}Y",
        ] {
            let path = serde_json::json!([
                {"tag":"IMG","id":id,"index":2},
                {"tag":"ad-box","classes":"sponsor x,body","index":4},
                {"tag":"BODY","index":2},
                {"tag":"HTML","index":1},
            ]);
            assert_eq!(
                rule("127.0.0.1", &path.to_string()).as_deref(),
                Some("127.0.0.1##body > ad-box.sponsor:nth-child(4) > img:nth-child(2)")
            );
        }
    }

    #[test]
    fn positions_and_generic_application_roots_are_not_site_rules() {
        let path = serde_json::json!([
            {"tag":"DIV","index":1},
            {"tag":"DIV","id":"root","index":1},
            {"tag":"BODY","index":2},
            {"tag":"HTML","index":1},
        ]);
        assert!(choices("news.example", &path.to_string()).is_none());
        let mut anchored = path;
        anchored[0]["classes"] = "sponsor".into();
        assert_eq!(
            choices("news.example", &anchored.to_string()).unwrap(),
            ["news.example###root > div.sponsor:nth-child(1)"]
        );
    }

    #[test]
    fn cannot_emit_a_global_rule_or_hide_the_whole_page() {
        for host in [
            "",
            "*",
            "~example.com",
            "a,b",
            "a\nb",
            "a##b",
            ".example",
            "a..b",
        ] {
            assert!(!valid_host(host));
        }
        for path in [
            "",
            "[]",
            r#"[{"tag":"BODY","id":"all","index":2},{"tag":"HTML","index":1}]"#,
            r#"[{"tag":"x,body","index":2},{"tag":"BODY","index":2},{"tag":"HTML","index":1}]"#,
            r#"[{"tag":"A","index":1},{"tag":"HEAD","index":1},{"tag":"HTML","index":1}]"#,
        ] {
            assert!(rule("example.com", path).is_none());
        }
    }
}
