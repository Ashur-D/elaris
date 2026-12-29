// SPDX-License-Identifier: GPL-3.0-only

use std::ops::Range;

use reqwest::Url;
use serde::Deserialize;

use super::{Block, Kind, Link};
use crate::browser::web_address;

#[derive(Deserialize)]
struct Snapshot {
    base: String,
    nodes: Vec<Node>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Node {
    tag: String,
    text: String,
    href: Option<String>,
    start: Option<i32>,
    reversed: bool,
    value: Option<i32>,
    children: Vec<Node>,
}

/// The least prose that makes an article, in characters.
const MIN_PROSE: usize = 120;

/// How many links of a page can be followed, and the room their addresses may take.
const MAX_LINKS: usize = 4096;
const MAX_LINK_BYTES: usize = 1024 * 1024;

/// Pick the strongest article, falling back to the main region and then the page's prose.
/// Link directories, menus and collections of headings alone don't qualify.
pub(super) fn extract(json: &str) -> Option<Vec<Block>> {
    if json.len() > 4 * 1024 * 1024 {
        return None;
    }
    let snapshot: Snapshot = serde_json::from_str(json).ok()?;
    let mut article = Extractor {
        base: web_address(&snapshot.base),
        ..Default::default()
    };
    article.walk(&snapshot.nodes, None, Kind::Paragraph)?;
    article.flush();
    article.consider(0, 0);
    let (_, _, range) = article.best?;
    let mut blocks = Vec::with_capacity(range.len());
    for (mut block, marker) in article.blocks.drain(range) {
        block.links.retain(|link| !link.url.is_empty());
        // Add list markers after scoring so generated numbers never count as prose.
        if marker && let Kind::Item(number) = block.kind {
            let prefix = number.map_or_else(|| "• ".to_owned(), |n| format!("{n}. "));
            block.text.insert_str(0, &prefix);
            for link in &mut block.links {
                link.range.start += prefix.len();
                link.range.end += prefix.len();
            }
        }
        blocks.push(block);
    }
    Some(blocks)
}

#[derive(Default)]
struct Extractor {
    base: Option<Url>,
    blocks: Vec<(Block, bool)>,
    current: Block,
    space: bool,
    lists: Vec<Option<OrderedList>>,
    marker_pending: bool,
    best: Option<(u8, usize, Range<usize>)>,
    links: usize,
    link_bytes: usize,
}

struct OrderedList {
    next: i64,
    step: i64,
}

impl OrderedList {
    fn new(list: &Node) -> Self {
        let next = match list.start {
            Some(start) => i64::from(start),
            None if list.reversed => {
                // Ladybird's reversed list counter stops counting at the first explicit reset.
                let mut start = 0;
                for item in list.children.iter().filter(|child| child.tag == "li") {
                    if let Some(value) = item.value {
                        start += i64::from(value);
                        break;
                    }
                    start += 1;
                }
                start
            }
            None => 1,
        };
        Self {
            next,
            step: if list.reversed { -1 } else { 1 },
        }
    }

    fn item(&mut self, value: Option<i32>) -> i64 {
        let number = value.map_or(self.next, i64::from);
        self.next = number + self.step;
        number
    }
}

impl Extractor {
    fn consider(&mut self, priority: u8, start: usize) {
        let mut prose = 0;
        let mut linked = 0;
        for (block, _) in &self.blocks[start..] {
            if !matches!(block.kind, Kind::Paragraph | Kind::Quote | Kind::Item(_)) {
                continue;
            }
            let mut unlinked = 0;
            let mut end = 0;
            for link in &block.links {
                unlinked += prose_len(&block.text[end..link.range.start]);
                linked += prose_len(&block.text[link.range.clone()]);
                end = link.range.end;
            }
            unlinked += prose_len(&block.text[end..]);
            if unlinked >= 40 {
                prose += unlinked;
            }
        }
        if prose >= MIN_PROSE
            && prose > linked
            && self
                .best
                .as_ref()
                .is_none_or(|(p, n, _)| (priority, prose) > (*p, *n))
        {
            self.best = Some((priority, prose, start..self.blocks.len()));
        }
    }

    fn flush(&mut self) {
        if !self.current.text.is_empty() {
            let marker = matches!(self.current.kind, Kind::Item(_))
                && std::mem::take(&mut self.marker_pending);
            self.blocks
                .push((std::mem::take(&mut self.current), marker));
        }
        self.space = false;
    }

    fn push(&mut self, text: &str, kind: Kind, link: Option<&str>) -> Option<()> {
        let block = &mut self.current;
        let mut start = block.text.len();
        for ch in text.chars() {
            if ch.is_whitespace() && kind != Kind::Pre {
                self.space = !block.text.is_empty();
                continue;
            }
            if ch.is_control() && !matches!(ch, '\n' | '\t') {
                continue;
            }
            if self.space {
                if start == block.text.len() {
                    start += 1;
                }
                block.text.push(' ');
                self.space = false;
            }
            block.text.push(ch);
        }
        if start < block.text.len() {
            block.kind = kind;
            if let Some(url) = link {
                self.links += usize::from(!url.is_empty());
                self.link_bytes += url.len();
                // Past the budget only the text stays. The range still counts as linked in
                // `consider`, so a long directory can't pass for prose.
                let kept = self.links <= MAX_LINKS && self.link_bytes <= MAX_LINK_BYTES;
                block.links.push(Link {
                    range: start..block.text.len(),
                    url: if kept { url.to_owned() } else { String::new() },
                });
            }
        }
        self.within_limits()
    }

    fn within_limits(&self) -> Option<()> {
        (self.current.text.len() <= 64 * 1024 && self.blocks.len() < 2000).then_some(())
    }

    fn walk(&mut self, nodes: &[Node], link: Option<&str>, kind: Kind) -> Option<()> {
        for node in nodes {
            let tag = node.tag.as_str();
            match tag {
                "" => self.push(&node.text, kind, link)?,
                "br" => {
                    self.space = false;
                    if !self.current.text.is_empty() {
                        self.current.text.push('\n');
                        self.within_limits()?;
                    }
                }
                "img" => {
                    let alt = node.text.trim();
                    if !matches!(
                        alt.to_ascii_lowercase().as_str(),
                        "" | "image" | "photo" | "icon" | "logo"
                    ) {
                        self.flush();
                        self.push(alt, Kind::Caption, link)?;
                        self.flush();
                    }
                }
                "a" => {
                    // A rejected destination still marks linked text for article scoring.
                    let url = node
                        .href
                        .as_deref()
                        .map(|href| self.link(href).unwrap_or_default());
                    self.walk(&node.children, url.as_deref().or(link), kind)?;
                }
                // Not prose, not rendered by the page itself, or able to take input.
                "head" | "title" | "meta" | "link" | "base" | "script" | "style" | "noscript"
                | "template" | "iframe" | "frame" | "frameset" | "noframes" | "object"
                | "embed" | "applet" | "param" | "audio" | "video" | "source" | "track"
                | "canvas" | "svg" | "math" | "area" | "form" | "input" | "textarea" | "select"
                | "option" | "optgroup" | "datalist" | "button" | "progress" | "meter"
                | "dialog" | "nav" | "aside" | "footer" | "rt" | "rp" => {}
                "td" | "th" => {
                    self.space = !self.current.text.is_empty();
                    self.walk(&node.children, link, kind)?;
                }
                "article" | "main" | "body" | "html" | "section" | "div" | "header" | "p"
                | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "blockquote" | "ul" | "ol" | "menu"
                | "li" | "pre" | "figure" | "picture" | "figcaption" | "dl" | "dt" | "dd"
                | "table" | "thead" | "tbody" | "tfoot" | "tr" | "caption" | "details"
                | "summary" | "address" | "hgroup" | "center" | "fieldset" | "legend" | "hr" => {
                    self.flush();
                    let start = self.blocks.len();
                    let outer_marker = self.marker_pending;
                    let child_kind = match tag {
                        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                            Kind::Heading(tag.as_bytes()[1] - b'0')
                        }
                        "blockquote" => Kind::Quote,
                        "pre" => Kind::Pre,
                        "figcaption" | "caption" => Kind::Caption,
                        "ul" | "ol" | "menu" => {
                            self.lists
                                .push((tag == "ol").then(|| OrderedList::new(node)));
                            Kind::Paragraph
                        }
                        "li" => {
                            self.marker_pending = true;
                            Kind::Item(
                                self.lists
                                    .last_mut()
                                    .and_then(Option::as_mut)
                                    .map(|list| list.item(node.value)),
                            )
                        }
                        _ => kind,
                    };
                    self.walk(&node.children, link, child_kind)?;
                    self.flush();
                    match tag {
                        "li" => self.marker_pending = outer_marker,
                        "article" => self.consider(2, start),
                        "main" => self.consider(1, start),
                        "ul" | "ol" | "menu" => {
                            self.lists.pop();
                        }
                        _ => {}
                    }
                }
                // Any other element is inline, so its text joins the line around it.
                _ => self.walk(&node.children, link, kind)?,
            }
        }
        Some(())
    }

    fn link(&self, href: &str) -> Option<String> {
        if href.trim().is_empty() || href.len() > 4096 || href.chars().any(char::is_control) {
            return None;
        }
        let url = Url::options()
            .base_url(self.base.as_ref())
            .parse(href)
            .ok()?;
        web_address(url.as_str()).map(|url| url.to_string())
    }
}

/// The characters a reader would see, with each run of whitespace counting as one.
fn prose_len(text: &str) -> usize {
    let words = text.split_whitespace();
    words
        .map(|word| word.chars().count() + 1)
        .sum::<usize>()
        .saturating_sub(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const PROSE: &str = "A river bends across the floodplain. A line of trees marks the old channel, \
                         where the water ran before it found a shorter route to the sea.";

    #[test]
    fn reader_preserves_ordered_list_starts_reversals_and_item_values() {
        let snapshot = json!({"base":"https://example.org/", "nodes":[
            {"text":PROSE},
            {"tag":"ol","start":5,"children":[
                {"tag":"li","children":[{"text":"First"}]},
                {"tag":"li","value":9,"children":[{"text":"Jump"}]},
                {"tag":"li","children":[{"text":"Next"}]}
            ]},
            {"tag":"ol","reversed":true,"children":[
                {"text":" "},
                {"tag":"li","children":[{"text":"Two"}]},
                {"tag":"li","children":[{"text":"One"}]}
            ]},
            {"tag":"ol","reversed":true,"children":[
                {"tag":"li","children":[{"text":"A"}]},
                {"tag":"li","value":9,"children":[{"text":"B"}]},
                {"tag":"li","children":[{"text":"C"}]}
            ]},
            {"tag":"ol","start":5,"children":[
                {"tag":"li","value":9},
                {"tag":"li","children":[{"text":"After empty"}]}
            ]},
            {"tag":"ol","start":0,"reversed":true,"children":[
                {"tag":"li","children":[{"text":"Zero"}]},
                {"tag":"li","value":-4,"children":[{"text":"Reset"}]},
                {"tag":"li","children":[{"text":"Last"}]}
            ]}
        ]});
        let blocks = extract(&snapshot.to_string()).unwrap();
        let labels: Vec<_> = blocks.iter().skip(1).map(|b| b.text.as_str()).collect();
        assert_eq!(
            labels,
            [
                "5. First",
                "9. Jump",
                "10. Next",
                "2. Two",
                "1. One",
                "10. A",
                "9. B",
                "8. C",
                "10. After empty",
                "0. Zero",
                "-4. Reset",
                "-5. Last"
            ]
        );
    }

    #[test]
    fn reader_does_not_score_list_markers_or_gaps_between_links_as_prose() {
        let parts: Vec<_> = (0..120)
            .flat_map(|_| [json!({"text":"é"}), json!({"tag":"br"})])
            .collect();
        let snapshot = json!({"base":"https://example.org/", "nodes":[
            {"tag":"ol","children":[{"tag":"li","children":[
                {"tag":"a","href":"javascript:void(0)","children":parts}
            ]}]}
        ]});
        assert!(extract(&snapshot.to_string()).is_none());
        let items = vec![json!({"tag":"li","children":[{"text":"x".repeat(39)}]}); 3];
        let short = json!({"base":"https://example.org/", "nodes":[{"tag":"ol","children":items}]});
        assert!(extract(&short.to_string()).is_none());
    }

    #[test]
    fn reader_rejected_destinations_do_not_turn_link_labels_into_prose() {
        let page = |anchor: &serde_json::Value| {
            json!({"base":"https://example.org/", "nodes":[anchor]}).to_string()
        };
        let mut anchor =
            json!({"tag":"a","children":[{"tag":"strong","children":[{"text":PROSE}]}]});
        assert!(extract(&page(&anchor)).is_some());
        for href in [
            "/index",
            "javascript:void(0)",
            "",
            "https://user:pass@example.org/",
            &"x".repeat(4097),
        ] {
            anchor["href"] = json!(href);
            assert!(
                extract(&page(&anchor)).is_none(),
                "linked text counted as prose"
            );
        }
    }

    #[test]
    fn reader_marks_each_list_item_once_across_paragraphs_and_nested_lists() {
        let snapshot = json!({"base":"https://example.org/", "nodes":[
            {"text":PROSE},
            {"tag":"ol","children":[
                {"tag":"li","children":[
                    {"tag":"p","children":[{"text":"First"}]},
                    {"tag":"ul","children":[{"tag":"li","children":[
                        {"tag":"p","children":[{"text":"Nested"}]},
                        {"tag":"p","children":[{"text":"More"}]}
                    ]}]},
                    {"tag":"p","children":[{"text":"See "},{"tag":"a","href":"/map","children":[{"text":"café map"}]}]}
                ]},
                {"tag":"li","children":[{"text":"Second"}]}
            ]}
        ]});
        let blocks = extract(&snapshot.to_string()).unwrap();
        let text: Vec<_> = blocks.iter().map(|block| block.text.as_str()).collect();
        assert_eq!(
            text,
            [
                PROSE,
                "1. First",
                "• Nested",
                "More",
                "See café map",
                "2. Second"
            ]
        );
        let continuation = &blocks[4];
        assert_eq!(
            &continuation.text[continuation.links[0].range.clone()],
            "café map"
        );
    }

    #[test]
    fn prefers_the_article_and_keeps_structure_and_utf8_link_ranges() {
        let snapshot = json!({
            "base": "https://example.org/edition/current/",
            "nodes": [{"tag":"main","children":[
                {"tag":"p","children":[{"text":"Outside the article"}]},
                {"tag":"article","children":[
                    {"tag":"h1","children":[{"text":"Waterways"}]},
                    {"tag":"p","children":[{"text":PROSE}]},
                    {"tag":"h3","children":[{"text":"Surveys"}]},
                    {"tag":"ol","children":[
                        {"tag":"li","children":[
                            {"text":"See  "},
                            {"tag":"a","href":"../map","children":[{"text":"café map"}]}
                        ]},
                        {"tag":"li","children":[{"text":"Next"}]}
                    ]},
                    {"tag":"img","text":"Old river channel","src":"https://tracker.example/"},
                    {"tag":"img","text":" "},
                    {"tag":"blockquote","children":[
                        {"tag":"p","children":[{"text":"One bend downstream."}]}
                    ]}
                ]}
            ]}]
        });
        let blocks = extract(&snapshot.to_string()).unwrap();
        assert_eq!(blocks.len(), 7);
        assert!(matches!(blocks[0].kind, Kind::Heading(1)));
        assert_eq!(blocks[1].text, PROSE);
        assert!(matches!(blocks[2].kind, Kind::Heading(3)));
        assert_eq!(blocks[3].text, "1. See café map");
        let link = &blocks[3].links[0];
        assert_eq!(&blocks[3].text[link.range.clone()], "café map");
        assert_eq!(link.url, "https://example.org/edition/map");
        assert_eq!(blocks[4].text, "2. Next");
        assert!(matches!(blocks[5].kind, Kind::Caption));
        assert_eq!(blocks[5].text, "Old river channel");
        assert!(matches!(blocks[6].kind, Kind::Quote));
    }

    #[test]
    fn only_safe_web_links_survive_and_markup_stays_literal() {
        let links = [
            "javascript:alert(1)",
            "data:text/html,secret",
            "file:///tmp/a",
            "elaris://settings",
            "https://user:pass@example.org/",
            "java\nscript:bad",
            "//example.com/ok",
        ];
        let nodes: Vec<_> = links
            .iter()
            .map(|href| json!({"tag":"a","href":href,"children":[{"text":"label "}]}))
            .collect();
        let json = json!({"base":"https://example.org/", "nodes":[
            {"tag":"script","children":[{"text":"not visible"}]},
            {"tag":"iframe","children":[{"text":"foreign document"}]},
            {"tag":"form","children":[{"text":"credential"}]},
            {"tag":"p","children":[{"text":PROSE},{"text":" <script>literal</script>"}]},
            {"tag":"p","children":nodes}
        ]});
        let blocks = extract(&json.to_string()).unwrap();
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0].text, format!("{PROSE} <script>literal</script>"));
        assert_eq!(blocks[1].text.matches("label").count(), links.len());
        assert_eq!(blocks[1].links.len(), 1);
        assert_eq!(blocks[1].links[0].url, "https://example.com/ok");
    }

    #[test]
    fn rejects_malformed_oversized_or_non_article_content() {
        for input in ["", "{", "null", r#"{"base":"","nodes":true}"#] {
            assert!(extract(input).is_none());
        }
        for node in [
            json!({"tag":"p","children":[{"text":"Sign in"}]}),
            json!({"tag":"h1","children":[{"text":PROSE}]}),
            json!({"tag":"a","href":"/index","children":[{"text":PROSE}]}),
            json!({"tag":"p","children":[{"text":"x".repeat(65537)}]}),
        ] {
            let snapshot = json!({"base":"https://example.org/", "nodes":[node]});
            assert!(extract(&snapshot.to_string()).is_none());
        }
    }

    #[test]
    fn links_past_the_budget_stay_as_text_and_still_count_as_links() {
        let link =
            |label: &str, href: &str| json!({"tag":"a","href":href,"children":[{"text":label}]});
        let page = |nodes: Vec<serde_json::Value>| {
            json!({"base":"https://example.org/", "nodes":[{"tag":"article","children":nodes}]})
                .to_string()
        };
        let cited = |count: usize, href: &str| {
            let mut nodes = vec![json!({"tag":"p","children":[{"text":PROSE.repeat(count / 40)}]})];
            nodes.extend((0..count).map(|_| json!({"tag":"p","children":[link("[1]", href)]})));
            extract(&page(nodes)).unwrap()
        };
        let links = |blocks: &[Block]| blocks.iter().map(|block| block.links.len()).sum::<usize>();
        // The live Lake article on Wikipedia has about 1,400.
        assert_eq!(links(&cited(1400, "#note")), 1400);

        let long = format!("/{}", "a".repeat(4000));
        let blocks = cited(400, &long);
        assert_eq!(links(&blocks), MAX_LINK_BYTES / (long.len() + 19));
        assert_eq!(blocks.last().unwrap().text, "[1]");

        let row = |_| json!({"tag":"p","children":(0..50).map(|_| link("A place in the index ", "/x")).collect::<Vec<_>>()});
        let mut directory: Vec<_> = (0..150).map(row).collect();
        directory.push(json!({"tag":"p","children":[{"text":PROSE}]}));
        assert!(extract(&page(directory)).is_none());
    }

    #[test]
    fn keeps_the_text_of_inline_tables_and_open_details() {
        let text = |tag: &str, text: &str| json!({"tag":tag,"children":[{"text":text}]});
        let snapshot = json!({"base":"https://example.org/", "nodes":[{"tag":"article","children":[
            {"tag":"p","children":[{"text":PROSE},{"text":" Press "},text("kbd", "Ctrl"),
                {"text":" and "},text("unknown", "then"),{"text":" wait."}]},
            {"tag":"table","children":[
                text("caption", "Depths"),
                {"tag":"tbody","children":[
                    {"tag":"tr","children":[text("th", "Bend"),text("td", "4 m")]},
                    {"tag":"tr","children":[text("th", "Mouth"),text("td", "9 m")]}
                ]}
            ]},
            {"tag":"details","children":[text("summary", "Method"),text("p", "By sounding line.")]},
            text("select", "choice"),text("button", "Subscribe"),text("dialog", "Accept")
        ]}]});
        let blocks = extract(&snapshot.to_string()).unwrap();
        let lines: Vec<_> = blocks.iter().map(|block| block.text.as_str()).collect();
        assert_eq!(
            lines,
            [
                &format!("{PROSE} Press Ctrl and then wait."),
                "Depths",
                "Bend 4 m",
                "Mouth 9 m",
                "Method",
                "By sounding line.",
            ]
        );
    }

    #[test]
    fn line_breaks_are_not_prose_and_count_toward_the_limits() {
        let page = |before: &str, breaks: usize| {
            let mut children = vec![json!({"text":before})];
            children.extend((0..breaks).map(|_| json!({"tag":"br"})));
            json!({"base":"https://example.org/", "nodes":[{"tag":"p","children":children}]})
                .to_string()
        };
        assert!(extract(&page("", 120)).is_none());
        assert!(extract(&page("Sign in", 120)).is_none());
        assert!(extract(&page(PROSE, 120)).is_some());
        assert!(extract(&page(PROSE, 64 * 1024)).is_none());
    }
}
