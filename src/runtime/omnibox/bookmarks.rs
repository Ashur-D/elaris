// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use super::addresses::CompletionOrigin;
use super::{
    Action, Glyph, HistoryEntry, MIN_TOP_HIT_LENGTH, Section, Suggestion, Tab, display_host,
    editing_address, same_page, site_detail,
};
use elaris_core::address;

const MAX_BOOKMARK_SUGGESTIONS: usize = 3;
/// How many bookmarks the bookmarks scope lists at once.
pub(super) const MAX_BOOKMARK_SCOPE_RESULTS: usize = 50;

/// Links in a folder share its path and the text used to search it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct BookmarkPath {
    label: String,
    folded: String,
}

impl BookmarkPath {
    pub(crate) fn new(label: String) -> Rc<Self> {
        Rc::new(Self {
            folded: label.to_lowercase(),
            label,
        })
    }
}

/// Fold once per bookmark revision, keeping the original spelling for display and navigation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BookmarkHint {
    pub(super) title: Box<str>,
    pub(super) url: Box<str>,
    pub(super) origin: Option<CompletionOrigin>,
    folders: Rc<BookmarkPath>,
    folded_title: Box<str>,
    // Most addresses are already lowercase.
    folded_url: Option<Box<str>>,
    folded_display_url: Option<Box<str>>,
}

impl BookmarkHint {
    pub(crate) fn new(title: &str, url: &str, folders: Rc<BookmarkPath>) -> Self {
        let origin = CompletionOrigin::parse(url);
        let folded_display_url = if origin.as_ref().is_some_and(CompletionOrigin::plain) {
            None
        } else {
            let shown = editing_address(url);
            (shown != url).then(|| shown.to_lowercase().into_boxed_str())
        };
        Self {
            title: title.into(),
            url: url.into(),
            origin,
            folders,
            folded_title: title.to_lowercase().into_boxed_str(),
            folded_url: url
                .bytes()
                .any(|byte| !byte.is_ascii() || byte.is_ascii_uppercase())
                .then(|| url.to_lowercase().into_boxed_str()),
            folded_display_url,
        }
    }

    fn label(&self) -> String {
        if self.title.is_empty() {
            self.url.to_string()
        } else {
            self.title.to_string()
        }
    }
}

/// How well a bookmark matches, best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum BookmarkMatch {
    /// Its site starts with the whole query: the top hit.
    Site,
    /// Its title starts with the query.
    Title,
    /// Every word starts a word of its title, site, address or folders.
    Words,
    /// The query appears somewhere in its address.
    Address,
}

struct BookmarkQuery<'a> {
    text: &'a str,
    parts: Vec<&'a str>,
    use_raw_url: bool,
    can_match_site: bool,
}

impl<'a> BookmarkQuery<'a> {
    fn new(folded: &'a str) -> Self {
        Self {
            text: folded,
            parts: folded.split_whitespace().collect(),
            use_raw_url: folded.contains("xn--"),
            can_match_site: !folded.contains(' '),
        }
    }

    fn score(&self, bookmark: &BookmarkHint) -> Option<BookmarkMatch> {
        let url = match (&bookmark.folded_display_url, self.use_raw_url) {
            (Some(shown), false) => shown.as_ref(),
            _ => bookmark.folded_url.as_deref().unwrap_or(&bookmark.url),
        };
        let address_match = url.contains(self.text);
        if address_match && self.can_match_site {
            let host = address::host_for_address(url);
            let site = host.strip_prefix("www.").unwrap_or(host);
            if site.starts_with(self.text) || host.starts_with(self.text) {
                return Some(BookmarkMatch::Site);
            }
        }
        let title = bookmark.folded_title.as_ref();
        if title.starts_with(self.text) {
            return Some(BookmarkMatch::Title);
        }
        let fields = [title, bookmark.folders.folded.as_str(), url];
        if self.parts.iter().all(|&part| {
            fields.iter().any(|field| {
                field.contains(part)
                    && field
                        .split(|ch: char| !ch.is_alphanumeric())
                        .any(|word| word.starts_with(part))
            })
        }) {
            return Some(BookmarkMatch::Words);
        }
        address_match.then_some(BookmarkMatch::Address)
    }
}

fn visit_counts(history: &[HistoryEntry]) -> HashMap<&str, u64> {
    let mut visits = HashMap::with_capacity(history.len());
    for entry in history {
        visits
            .entry(entry.url.as_str())
            .or_insert(entry.visit_count);
    }
    visits
}

pub(super) fn append_matches<'a>(
    suggestions: &mut Vec<Suggestion>,
    folded: &str,
    bookmarks: &'a [BookmarkHint],
    open_urls: &HashSet<&str>,
    history: &[HistoryEntry],
) -> Vec<&'a str> {
    if folded.is_empty() || bookmarks.is_empty() {
        return Vec::new();
    }
    let history_visits = visit_counts(history);
    // Bookmarks come only for something typed, ahead of plain visits. A bookmark whose site
    // starts with what was typed is the top hit, so Enter opens it.
    let bookmark_query = BookmarkQuery::new(folded);
    let mut matching_bookmarks = Vec::with_capacity(MAX_BOOKMARK_SUGGESTIONS);
    for bookmark in bookmarks
        .iter()
        .filter(|bookmark| !open_urls.contains(bookmark.url.as_ref()))
    {
        let Some(score) = bookmark_query.score(bookmark) else {
            continue;
        };
        let visits = history_visits
            .get(bookmark.url.as_ref())
            .copied()
            .unwrap_or_default();
        let at = matching_bookmarks.partition_point(|&(other, count, _)| {
            other < score || (other == score && count >= visits)
        });
        if at < MAX_BOOKMARK_SUGGESTIONS {
            if matching_bookmarks.len() == MAX_BOOKMARK_SUGGESTIONS {
                matching_bookmarks.pop();
            }
            matching_bookmarks.insert(at, (score, visits, bookmark));
            // With no visit counts, later sites can only tie these in tree order.
            if history_visits.is_empty()
                && matching_bookmarks.len() == MAX_BOOKMARK_SUGGESTIONS
                && matching_bookmarks
                    .last()
                    .is_some_and(|entry| entry.0 == BookmarkMatch::Site)
            {
                break;
            }
        }
    }
    let suggestion = |bookmark: &BookmarkHint, section| Suggestion {
        section,
        title: bookmark.label(),
        detail: site_detail(&bookmark.title, &bookmark.url),
        glyph: Glyph::Bookmark,
        action: Action::VisitRecent(bookmark.url.to_string()),
    };
    let mut rest = matching_bookmarks.iter();
    if let Some((score, _, bookmark)) = matching_bookmarks.first()
        && *score == BookmarkMatch::Site
        && folded.chars().count() >= MIN_TOP_HIT_LENGTH
    {
        rest.next();
        let top = suggestion(bookmark, Section::Navigate);
        // A typed address that leads to the same page needs no second row.
        suggestions.retain(|existing| {
            !matches!(&existing.action, Action::Navigate(url) if same_page(url, &bookmark.url))
        });
        suggestions.insert(0, top);
    }
    suggestions.extend(rest.map(|(_, _, bookmark)| suggestion(bookmark, Section::Bookmarks)));
    matching_bookmarks
        .into_iter()
        .map(|(_, _, bookmark)| bookmark.url.as_ref())
        .collect()
}

/// Bookmarks alone, for the bookmarks scope: every one when nothing is typed, most visited
/// first, otherwise the best matches. An open bookmark switches to its tab.
pub(crate) fn bookmark_suggestions(
    query: &str,
    tabs: &[&Tab],
    bookmarks: &[BookmarkHint],
    history: &[HistoryEntry],
) -> Vec<Suggestion> {
    let folded = query.trim().to_lowercase();
    let bookmark_query = BookmarkQuery::new(&folded);
    let history_visits = visit_counts(history);
    let mut open_tabs: HashMap<&str, &Tab> = HashMap::with_capacity(tabs.len());
    for tab in tabs {
        open_tabs.entry(tab.url.as_str()).or_insert(*tab);
    }
    let mut matching: Vec<_> = bookmarks
        .iter()
        .enumerate()
        .filter_map(|(index, bookmark)| {
            let score = if folded.is_empty() {
                BookmarkMatch::Site
            } else {
                bookmark_query.score(bookmark)?
            };
            let visits = history_visits
                .get(bookmark.url.as_ref())
                .copied()
                .unwrap_or_default();
            // The index preserves tree order for ties, including at the cutoff.
            Some((
                score,
                std::cmp::Reverse(visits),
                &bookmark.folded_title,
                index,
            ))
        })
        .collect();
    if matching.len() > MAX_BOOKMARK_SCOPE_RESULTS {
        matching.select_nth_unstable(MAX_BOOKMARK_SCOPE_RESULTS);
        matching.truncate(MAX_BOOKMARK_SCOPE_RESULTS);
    }
    matching.sort_unstable();
    matching
        .into_iter()
        .map(|(_, _, _, index)| {
            let bookmark = &bookmarks[index];
            let shown = editing_address(&bookmark.url);
            let host = display_host(&shown);
            let detail = match bookmark.folders.label.as_str() {
                "" => host.to_owned(),
                folders => format!("{folders} · {host}"),
            };
            let action = open_tabs.get(bookmark.url.as_ref()).map_or_else(
                || Action::VisitRecent(bookmark.url.to_string()),
                |tab| Action::SwitchTab(tab.id()),
            );
            Suggestion {
                section: Section::Bookmarks,
                title: bookmark.label(),
                detail,
                glyph: Glyph::Bookmark,
                action,
            }
        })
        .collect()
}
