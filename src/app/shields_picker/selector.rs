// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;

/// How many elements carry each combination of a step's classes, as a bit mask over them.
type Counts = Vec<(u32, u32)>;

/// One element between the picked element and the document.
#[derive(serde::Deserialize)]
struct Step {
    tag: String,
    /// Position among the siblings with the same tag.
    nth: u32,
    /// Present only if no other element of the page has it.
    id: Option<String>,
    #[serde(default)]
    classes: Vec<String>,
    /// Elements of the page with the same tag.
    #[serde(default)]
    peers: Counts,
    /// Siblings with the same tag, this element included.
    #[serde(default)]
    siblings: Counts,
}

#[derive(serde::Deserialize)]
struct Picked {
    path: Vec<Step>,
    /// `body` and `html` if they keep the page from scrolling, and whether they do so by being fixed.
    #[serde(default)]
    locked: BTreeMap<String, bool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Choice {
    pub rule: String,
    pub similar: Option<Similar>,
}

/// Every element that looks like a picked one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Similar {
    pub rule: String,
    /// The classes they share, as a bit mask over those of the picked element.
    pub classes: u32,
    pub count: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Proposal {
    /// The picked element, then each larger element around it.
    pub choices: Vec<Choice>,
    /// Rules that let a page scroll again after its overlay is hidden.
    pub unlock: Vec<String>,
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

fn advertises(segment: &str) -> bool {
    matches!(segment, "ad" | "ads" | "advert")
        || ["sponsor", "promo", "banner"]
            .iter()
            .any(|word| segment.starts_with(word))
}

/// Whether a name says what an element is. Layout, state and application root names, or a
/// position alone, can hide unrelated pages.
fn specific(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    if name.split(['-', '_']).any(advertises) {
        return true;
    }
    let utility = name.split_once('-').is_some_and(|(prefix, _)| {
        matches!(
            prefix,
            "text"
                | "bg"
                | "border"
                | "rounded"
                | "flex"
                | "grid"
                | "row"
                | "col"
                | "gap"
                | "space"
                | "font"
                | "leading"
                | "tracking"
                | "shadow"
                | "overflow"
                | "object"
                | "inset"
                | "items"
                | "justify"
                | "self"
                | "order"
                | "min"
                | "max"
                | "w"
                | "h"
                | "z"
                | "m"
                | "mx"
                | "my"
                | "mt"
                | "mr"
                | "mb"
                | "ml"
                | "p"
                | "px"
                | "py"
                | "pt"
                | "pr"
                | "pb"
                | "pl"
                | "is"
                | "has"
        )
    });
    !utility
        && !matches!(
            name.as_str(),
            "root"
                | "app"
                | "__next"
                | "main"
                | "content"
                | "container"
                | "wrapper"
                | "flex"
                | "grid"
                | "row"
                | "col"
                | "column"
                | "clearfix"
                | "block"
                | "inline"
                | "relative"
                | "absolute"
                | "fixed"
                | "sticky"
                | "active"
                | "open"
                | "show"
                | "visible"
                | "hidden"
                | "selected"
        )
}

/// Whether a name looks written by a person. Build tools change the ones they generate.
fn stable(name: &str) -> bool {
    let generated = [
        "css-",
        "sc-",
        "jsx-",
        "emotion-",
        "svelte-",
        "_ngcontent",
        "_nghost",
    ];
    if generated.iter().any(|prefix| name.starts_with(prefix))
        || name
            .split(|c: char| !c.is_ascii_digit())
            .any(|digits| digits.len() >= 4)
    {
        return false;
    }
    let pairs = || name.as_bytes().windows(2);
    let humps = pairs()
        .filter(|pair| pair[0].is_ascii_lowercase() && pair[1].is_ascii_uppercase())
        .count();
    if humps >= 2 && humps * 3 >= name.len() {
        return false;
    }
    name.split(['-', '_']).all(|segment| {
        let size = segment
            .split('x')
            .all(|side| !side.is_empty() && side.bytes().all(|c| c.is_ascii_digit()));
        segment.len() < 5
            || size
            || !segment
                .as_bytes()
                .windows(2)
                .any(|pair| pair[0].is_ascii_digit() && pair[1].is_ascii_alphabetic())
    })
}

fn count(counts: &Counts, mask: u32) -> u32 {
    counts
        .iter()
        .filter(|(classes, _)| classes & mask == mask)
        .fold(0, |total, (_, n)| total.saturating_add(*n))
}

/// The fewest of `names` that together match a single element.
fn unique(counts: &Counts, names: u32) -> Option<u32> {
    let mut mask = 0;
    loop {
        let best = (0..u32::BITS)
            .map(|bit| mask | 1 << bit)
            .filter(|next| *next != mask && next & names == *next)
            .min_by_key(|next| count(counts, *next))?;
        match count(counts, best) {
            1 => return Some(best),
            matches if mask != 0 && matches == count(counts, mask) => return None,
            _ => mask = best,
        }
    }
}

impl Step {
    fn selector(&self, classes: u32) -> String {
        // Only HTML elements report uppercase tags. SVG tags are matched as written.
        let mut selector = if self.tag.bytes().any(|c| c.is_ascii_lowercase()) {
            self.tag.clone()
        } else {
            self.tag.to_ascii_lowercase()
        };
        for (bit, class) in self.classes.iter().enumerate() {
            if classes & 1 << bit != 0 {
                selector.push('.');
                selector.push_str(class);
            }
        }
        selector
    }

    fn names(&self, generated: bool) -> u32 {
        self.classes
            .iter()
            .enumerate()
            .filter(|(_, name)| identifier(name) && specific(name) && (generated || stable(name)))
            .fold(0, |mask, (bit, _)| mask | 1 << bit)
    }

    fn similar(&self, names: u32) -> Option<(u32, u32)> {
        let single = (0..u32::BITS)
            .map(|bit| 1 << bit)
            .filter(|name| names & name != 0);
        let matches = |mask| (mask, count(&self.peers, mask));
        Some(matches(names))
            .filter(|(mask, n)| *mask != 0 && *n > 1)
            .or_else(|| {
                single
                    .map(matches)
                    .filter(|(_, n)| *n > 1)
                    .min_by_key(|(_, n)| *n)
            })
    }
}

fn describe(host: &str, elements: &[Step], generated: bool) -> Vec<Choice> {
    let mut selector = "body".to_owned();
    let mut named = false;
    let mut choices = Vec::new();
    for step in elements.iter().rev() {
        let names = step.names(generated);
        let id = step
            .id
            .as_deref()
            .filter(|id| identifier(id) && (generated || stable(id)));
        if let Some(id) = id.filter(|id| specific(id)) {
            selector = format!("#{id}");
            named = true;
        } else if let Some(classes) = unique(&step.peers, names) {
            selector = step.selector(classes);
            named = true;
        } else if let Some(id) = id.filter(|_| !named) {
            selector = format!("#{id}");
        } else {
            let common = (0..u32::BITS)
                .map(|bit| 1 << bit)
                .filter(|name| names & name != 0)
                .min_by_key(|name| count(&step.peers, *name))
                .unwrap_or(0);
            let needed = if named { 0 } else { common };
            let local = if count(&step.siblings, 0) == 1 {
                step.selector(needed)
            } else if let Some(classes) = unique(&step.siblings, names) {
                step.selector(classes)
            } else {
                format!("{}:nth-of-type({})", step.selector(common), step.nth)
            };
            selector = format!("{selector} > {local}");
            named |= names != 0;
        }
        if named {
            choices.push(Choice {
                rule: format!("{host}##{selector}"),
                similar: step.similar(names).map(|(classes, count)| Similar {
                    rule: format!("{host}##{}", step.selector(classes)),
                    classes,
                    count,
                }),
            });
        }
    }
    choices.reverse();
    choices
}

pub(super) fn propose(host: &str, picked: &str) -> Option<Proposal> {
    if !valid_host(host) || picked.len() > 256 * 1024 {
        return None;
    }
    let Picked { path, locked } = serde_json::from_str(picked).ok()?;
    let [elements @ .., body, html] = path.as_slice() else {
        return None;
    };
    if !html.tag.eq_ignore_ascii_case("html")
        || !body.tag.eq_ignore_ascii_case("body")
        || path.len() > 64
        || elements
            .iter()
            .any(|step| step.nth == 0 || !identifier(&step.tag) || step.classes.len() > 8)
    {
        return None;
    }
    let mut choices = describe(host, elements, false);
    if choices.is_empty() {
        choices = describe(host, elements, true);
    }
    let unlock = ["body", "html"]
        .iter()
        .filter_map(|root| {
            let fixed = *locked.get(*root)?;
            Some(unlock_rule(host, root, fixed))
        })
        .collect();
    (!choices.is_empty()).then_some(Proposal { choices, unlock })
}

/// Lets `root` scroll again, also if it is kept from it by being fixed.
fn unlock_rule(host: &str, root: &str, fixed: bool) -> String {
    let position = if fixed {
        "; position: static !important"
    } else {
        ""
    };
    format!("{host}##{root}:style(overflow: visible !important{position})")
}

/// Whether `line` is a rule from [`Proposal::unlock`] for `host`.
pub(super) fn unlocks(host: &str, line: &str) -> bool {
    ["body", "html"].iter().any(|root| {
        [false, true]
            .iter()
            .any(|fixed| unlock_rule(host, root, *fixed) == line)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    /// Wraps the steps of `elements` in a page, with every count left out set to a lone element.
    fn page(mut elements: Value) -> String {
        let steps = elements.as_array_mut().unwrap();
        for step in steps.iter_mut() {
            let classes = step["classes"].as_array().map_or(0, Vec::len);
            let step = step.as_object_mut().unwrap();
            step.entry("nth").or_insert(json!(1));
            for counts in ["peers", "siblings"] {
                step.entry(counts)
                    .or_insert(json!([[(1 << classes) - 1, 1]]));
            }
        }
        steps.push(json!({"tag":"BODY","nth":1}));
        steps.push(json!({"tag":"HTML","nth":1}));
        json!({ "path": elements }).to_string()
    }

    fn rules(elements: Value) -> Vec<String> {
        propose("news.example", &page(elements))
            .map(|proposal| {
                proposal
                    .choices
                    .into_iter()
                    .map(|choice| choice.rule)
                    .collect()
            })
            .unwrap_or_default()
    }

    #[test]
    fn a_lone_name_needs_no_position_or_ancestors() {
        let around = json!({"tag":"DIV","id":"story","nth":3,"siblings":[[0,5]]});
        assert_eq!(
            rules(json!([{"tag":"DIV","id":"ad-slot_1","nth":4}, around]))[0],
            "news.example###ad-slot_1"
        );
        // The second class alone matches one of three asides.
        assert_eq!(
            rules(json!([
                {"tag":"ASIDE","classes":["promo","wide"],"peers":[[1,2],[3,1]],"nth":2}, around
            ])),
            ["news.example##aside.wide", "news.example###story"]
        );
        // No class is enough on its own, but two are.
        assert_eq!(
            rules(json!([
                {"tag":"DIV","classes":["promo","wide"],"peers":[[1,2],[2,4],[3,1]]}
            ])),
            ["news.example##div.promo.wide"]
        );
    }

    #[test]
    fn shared_names_are_told_apart_by_siblings_before_position() {
        let story = json!({"tag":"DIV","id":"story"});
        let step = |siblings: Value| {
            rules(json!([
                {"tag":"DIV","classes":["promo"],"peers":[[1,6]],"nth":3,"siblings":siblings}, story
            ]))
            .remove(0)
        };
        assert_eq!(step(json!([[1, 1]])), "news.example###story > div");
        assert_eq!(
            step(json!([[0, 4], [1, 1]])),
            "news.example###story > div.promo"
        );
        assert_eq!(
            step(json!([[1, 4]])),
            "news.example###story > div.promo:nth-of-type(3)"
        );
    }

    #[test]
    fn generated_names_are_a_last_resort() {
        for name in [
            "css-1x2y3z",
            "sc-bdVaJa",
            "jsx-123",
            "svelte-abc",
            "Card_root__x7Kp2",
            "x1yztbdb",
            "sYrgkM",
            "post-48213",
        ] {
            assert!(!stable(name), "{name}");
        }
        for name in [
            "banner1",
            "adSlotBox",
            "ad-300x250",
            "site-header",
            "story_h2",
            "promo",
        ] {
            assert!(stable(name), "{name}");
        }
        let generated = json!({"tag":"DIV","classes":["css-1x2y3z"]});
        assert_eq!(
            rules(json!([generated, {"tag":"DIV","id":"story"}]))[0],
            "news.example###story > div"
        );
        assert_eq!(rules(json!([generated])), ["news.example##div.css-1x2y3z"]);
    }

    #[test]
    fn positions_layout_and_application_roots_are_not_site_rules() {
        let root = json!({"tag":"DIV","id":"root"});
        for name in ["flex", "mt-4", "text-center", "active", "container"] {
            assert!(
                rules(json!([{"tag":"DIV","classes":[name]}, root])).is_empty(),
                "{name}"
            );
        }
        assert!(specific("text-ad"));
        assert!(rules(json!([{"tag":"DIV"}, root])).is_empty());
        assert_eq!(
            rules(json!([
                {"tag":"DIV","classes":["sponsor"],"peers":[[1,9]],"nth":2,"siblings":[[1,3]]}, root
            ])),
            ["news.example###root > div.sponsor:nth-of-type(2)"]
        );
    }

    #[test]
    fn similar_elements_share_the_names_of_the_picked_one() {
        let similar = |classes: Value, peers: Value| {
            let picked = page(json!([
                {"tag":"DIV","id":"slot","classes":classes,"peers":peers}
            ]));
            propose("news.example", &picked)
                .unwrap()
                .choices
                .remove(0)
                .similar
                .map(|similar| (similar.rule, similar.classes, similar.count))
        };
        assert_eq!(
            similar(json!(["ad", "wide"]), json!([[1, 4], [3, 2]])),
            Some(("news.example##div.ad.wide".into(), 0b11, 2))
        );
        assert_eq!(
            similar(json!(["ad", "wide"]), json!([[1, 4], [3, 1]])),
            Some(("news.example##div.ad".into(), 0b01, 5))
        );
        assert_eq!(similar(json!(["ad"]), json!([[1, 1]])), None);
        assert_eq!(similar(json!(["flex"]), json!([[1, 80]])), None);
    }

    #[test]
    fn a_locked_page_offers_rules_that_the_engine_accepts() {
        let mut picked: Value =
            serde_json::from_str(&page(json!([{"tag":"DIV","id":"wall"}]))).unwrap();
        picked["locked"] = json!({"html":false,"body":true,"x,body":true});
        let unlock = propose("news.example", &picked.to_string()).unwrap().unlock;
        assert_eq!(
            unlock,
            [
                "news.example##body:style(overflow: visible !important; position: static !important)",
                "news.example##html:style(overflow: visible !important)",
            ]
        );
        let prepared = elaris_core::shields::prepare_rules(&unlock.join("\n")).unwrap();
        for rule in &unlock {
            assert!(prepared.rules.lines().any(|line| line == rule), "{rule}");
        }
    }

    #[test]
    fn unsafe_names_never_reach_a_rule() {
        for name in [
            "1ad",
            "x,body",
            "x\n##body",
            "+js(alert)",
            "x#@$#*",
            "X\u{0}Y",
        ] {
            assert_eq!(
                rules(json!([
                    {"tag":"IMG","id":name,"classes":[name]}, {"tag":"AD-BOX","classes":["sponsor"]}
                ])),
                [
                    "news.example##ad-box.sponsor > img",
                    "news.example##ad-box.sponsor"
                ]
            );
        }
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
        assert!(rules(json!([])).is_empty());
        assert!(rules(json!([{"tag":"x,body","id":"ad"}])).is_empty());
        assert!(rules(json!([{"tag":"DIV","id":"ad","nth":0}])).is_empty());
        for picked in ["", "[]", "{}", r#"{"path":[]}"#] {
            assert!(propose("news.example", picked).is_none());
        }
    }
}
