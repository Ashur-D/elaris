// SPDX-License-Identifier: GPL-3.0-only

use adblock::filters::cosmetic::{CosmeticFilter, CosmeticFilterAction, CosmeticFilterMask};

pub(super) fn check(line: &str, filter: &CosmeticFilter) -> Result<(), &'static str> {
    if filter.mask.contains(CosmeticFilterMask::SCRIPT_INJECT) {
        return Err("Scriptlet injection is not supported");
    }
    if let Some((locations, _)) = line.split_once('#')
        && !locations.is_empty()
        && !locations
            .split(',')
            .all(|host| super::valid_domain(host.strip_suffix(".*").unwrap_or(host)))
    {
        return Err("Expected cosmetic hostnames or entities");
    }
    match &filter.action {
        None => {}
        Some(CosmeticFilterAction::Style(style)) if simple_style(style) => {}
        Some(CosmeticFilterAction::Style(_)) => return Err("Unsupported CSS declaration"),
        _ => return Err("DOM modification actions are not supported"),
    }
    if !filter.plain_css_selector().is_some_and(supported_selector) {
        return Err("Expected a CSS selector, not a scriptlet or procedural filter");
    }
    Ok(())
}

fn simple_style(style: &str) -> bool {
    let style = style.trim().trim_end_matches(';');
    style.split(';').all(|declaration| {
        let Some((key, value)) = declaration.split_once(':') else {
            return false;
        };
        !key.trim().is_empty()
            && key
                .trim()
                .bytes()
                .all(|b| b.is_ascii_alphabetic() || b == b'-')
            && !value.trim().is_empty()
            && value
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || " #!.,%+-".contains(c))
    })
}

// Neither build enables adblock-rust's optional CSS validation. It otherwise
// reports even procedural filters as plain CSS, which Ladybird concatenates
// into a stylesheet. Leave actual selector matching to its CSS parser.
fn supported_selector(selector: &str) -> bool {
    let selector = selector.trim();
    if selector.is_empty()
        || selector.starts_with(['+', '>', '~', ',', '^'])
        || selector.ends_with(['+', '>', '~', ',', '.', '#', ':'])
        || selector.contains("/*")
        || selector.contains(['{', '}'])
    {
        return false;
    }
    let mut quote = None;
    let mut attribute = false;
    let mut depth = 0usize;
    let mut chars = selector.char_indices();
    while let Some((index, c)) = chars.next() {
        if c == '\\' {
            if chars.next().is_none() {
                return false;
            }
        } else if let Some(end) = quote {
            if c == end {
                quote = None;
            }
        } else if attribute {
            match c {
                '\'' | '"' => quote = Some(c),
                ']' => attribute = false,
                '[' => return false,
                _ => {}
            }
        } else {
            match c {
                '[' => attribute = true,
                '(' => {
                    let Some((_, name)) = selector[..index].rsplit_once(':') else {
                        return false;
                    };
                    if !matches!(
                        name,
                        "has"
                            | "not"
                            | "is"
                            | "where"
                            | "nth-child"
                            | "nth-last-child"
                            | "nth-of-type"
                            | "nth-last-of-type"
                            | "lang"
                            | "dir"
                    ) {
                        return false;
                    }
                    depth += 1;
                }
                ')' if depth > 0 => depth -= 1,
                ')' | ']' | ';' | '@' | '\'' | '"' | '/' | '<' | '$' => return false,
                _ => {}
            }
        }
    }
    !attribute && depth == 0
}
