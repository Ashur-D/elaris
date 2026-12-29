// SPDX-License-Identifier: GPL-3.0-only

use std::borrow::Cow;

use elaris_core::address;
use reqwest::Url;

pub(crate) enum Navigation {
    Site(String),
    Search { input: String, target: String },
    Checking(u64),
    Resolved(u64, String),
}

impl Navigation {
    pub(crate) fn site(url: &str) -> Option<Self> {
        let url = Url::parse(url).ok()?;
        (matches!(url.scheme(), "http" | "https")
            && url.username().is_empty()
            && url.password().is_none()
            && url.path() == "/"
            && url.query().is_none()
            && url.fragment().is_none())
        .then(|| Self::Site(url.into()))
    }

    pub(crate) fn search(input: &str, target: &str) -> Option<Self> {
        device_name(input).then(|| Self::Search {
            input: input.to_owned(),
            target: target.to_owned(),
        })
    }

    pub(crate) fn lookup_started(&self) -> bool {
        matches!(self, Self::Checking(_) | Self::Resolved(..))
    }
}

fn device_name(input: &str) -> bool {
    if input.is_empty()
        || input.len() > 252
        || !input.chars().all(|c| c.is_alphanumeric() || c == '-')
    {
        return false;
    }
    Url::parse(&format!("http://{input}/")).is_ok_and(|url| {
        url.domain().is_some_and(|name| {
            name.len() <= 63
                && !name.contains('.')
                && !name.starts_with('-')
                && !name.ends_with('-')
        })
    })
}

pub(crate) fn destination_for_input(input: &str) -> Result<address::Destination, &'static str> {
    let destination = address::destination_for_input(input)?;
    if let address::Destination::Search(query) = &destination
        && !query.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        let authority = query.split(['/', '?', '#']).next().unwrap_or_default();
        let explicit = match authority.split_once(':') {
            Some((host, port)) => {
                port.bytes().all(|b| b.is_ascii_digit())
                    && port.parse::<u16>().is_ok()
                    && !matches!(
                        host.to_ascii_lowercase().as_str(),
                        "tel" | "sms" | "geo" | "mailto" | "javascript"
                    )
                    && device_name(host)
            }
            None => {
                query[authority.len()..].starts_with('/')
                    && (query.ends_with('/') || query.contains(['?', '#']))
                    && device_name(authority)
            }
        };
        if explicit {
            return Ok(address::Destination::Url(format!("http://{query}")));
        }
    }
    Ok(destination)
}

pub(crate) fn editing_address(url: &str) -> Cow<'_, str> {
    display(url, false)
}

pub(crate) fn compact_address(url: &str) -> Cow<'_, str> {
    display(url, true)
}

fn needs_display(authority: &str) -> bool {
    !authority.is_ascii()
        || (authority.contains("--")
            && authority
                .as_bytes()
                .windows(4)
                .any(|s| s.eq_ignore_ascii_case(b"xn--")))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CompletionOrigin {
    authority: std::ops::Range<usize>,
    shown: Option<Box<str>>,
}

impl CompletionOrigin {
    pub(super) fn parse(url: &str) -> Option<Self> {
        let rest = url
            .strip_prefix("https://")
            .or_else(|| url.strip_prefix("http://"))?;
        let start = url.len() - rest.len();
        let mut end = url.len();
        for (index, c) in rest.char_indices() {
            match c {
                '/' | '?' | '#' => {
                    end = start + index;
                    break;
                }
                '@' | '\\' | '%' => return None,
                _ if c.is_control() || c.is_whitespace() => return None,
                _ => {}
            }
        }
        let shown = if needs_display(&url[start..end]) {
            let display = editing_address(&url[..end]);
            Some(
                display
                    .split_once("://")
                    .map_or("", |(_, host)| host.trim_end_matches('/'))
                    .into(),
            )
        } else {
            None
        };
        Some(Self {
            authority: start..end,
            shown,
        })
    }

    pub(super) fn plain(&self) -> bool {
        self.shown.is_none()
    }

    pub(super) fn host<'a>(&'a self, url: &'a str, raw: bool) -> &'a str {
        if !raw && let Some(shown) = &self.shown {
            return shown;
        }
        &url[self.authority.clone()]
    }

    pub(super) fn page<'a>(&self, url: &'a str) -> (&'a str, bool) {
        let (origin, path) = url.split_at(self.authority.end);
        (origin, matches!(path, "" | "/"))
    }
}

fn display(url: &str, compact: bool) -> Cow<'_, str> {
    let fallback = if compact {
        address::compact_address(url)
    } else {
        url
    };
    let Some((scheme, rest)) = url.split_once("://") else {
        return Cow::Borrowed(fallback);
    };
    if !scheme.eq_ignore_ascii_case("https") && !scheme.eq_ignore_ascii_case("http") {
        return Cow::Borrowed(fallback);
    }
    let authority = rest.split(['/', '?', '#', '\\']).next().unwrap_or_default();
    if !needs_display(authority) {
        return Cow::Borrowed(fallback);
    }
    #[cfg(feature = "ladybird-bridge")]
    if let Some(display) = elaris::ladybird::display_address(url, compact) {
        return Cow::Owned(display);
    }
    if !authority.is_ascii() {
        let Ok(parsed) = Url::parse(url) else {
            return Cow::Owned(fallback.escape_default().to_string());
        };
        return Cow::Owned(if compact {
            address::compact_address(parsed.as_str()).to_owned()
        } else {
            parsed.into()
        });
    }
    Cow::Borrowed(fallback)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::omnibox::{Action, site_completion, suggestions};
    use elaris_core::history::Entry;

    fn visit(url: &str) -> Entry {
        Entry {
            url: url.into(),
            title: String::new(),
            visit_count: 1,
            last_visited: 1,
        }
    }

    #[test]
    fn one_site_visit_completes_but_one_deep_page_or_credentials_do_not() {
        let history = [visit("https://ladybird.org/")];
        let site = site_completion("lady", &[], &[], &history).unwrap();
        assert_eq!(site.rest, "bird.org/");
        assert_eq!(site.url, "https://ladybird.org/");
        assert!(site_completion("l", &[], &[], &history).is_none());
        for url in [
            "https://ladybird.org/docs",
            "https://ladybird.org/?session=secret",
            "https://ladybird:password@example.org/",
        ] {
            assert!(
                site_completion("lady", &[], &[], &[visit(url)]).is_none(),
                "{url}"
            );
        }
    }

    #[test]
    fn a_trailing_slash_or_explicit_port_addresses_a_device_without_a_search() {
        use address::Destination;
        for name in ["qa--server/", "nas:8080/files", "zabbix/graphs?x=1"] {
            assert_eq!(
                destination_for_input(name),
                Ok(Destination::Url(format!("http://{name}")))
            );
        }
        for input in [
            "nas",
            "a/b",
            "c/c++",
            "127/",
            "0x7f/",
            "user@nas/",
            "nas:65536",
        ] {
            assert_eq!(
                destination_for_input(input),
                Ok(Destination::Search(input.into()))
            );
        }
    }

    #[test]
    fn a_visited_device_outranks_a_popular_prefix_but_keeps_the_search() {
        let mut history = [visit("https://nasdaq.com/"), visit("http://nas:8080/files")];
        history[0].visit_count = 100;
        let completion = site_completion("nas", &[], &[], &history).unwrap();
        assert_eq!(completion.rest, ":8080/");
        let rows = suggestions(
            "nas",
            &[],
            &[],
            &history,
            Some(&completion),
            false,
            "Google",
        );
        assert_eq!(rows[0].action, Action::Navigate("http://nas:8080/".into()));
        assert_eq!(rows[1].action, Action::Search("nas".into()));
    }

    #[test]
    fn only_plain_sites_are_learned_across_redirects() {
        assert!(
            matches!(Navigation::site("https://example.org"), Some(Navigation::Site(site)) if site == "https://example.org/")
        );
        for url in [
            "https://user:password@example.org/",
            "https://example.org/docs",
            "https://example.org/?session=secret",
            "https://example.org/#account",
            "file:///tmp/test",
        ] {
            assert!(Navigation::site(url).is_none(), "{url}");
        }
    }

    #[test]
    fn display_preserves_ascii_addresses_and_does_not_decode_spoofs() {
        assert_eq!(
            editing_address("https://example.org"),
            "https://example.org"
        );
        assert_eq!(
            compact_address("https://www.xn--80ak6aa92e.com/path"),
            "xn--80ak6aa92e.com"
        );
        assert_eq!(
            compact_address("https://аррӏе.com/path"),
            "xn--80ak6aa92e.com"
        );
    }

    #[cfg(feature = "ladybird-bridge")]
    #[test]
    fn each_label_is_checked_in_the_context_of_the_whole_host() {
        assert_eq!(
            compact_address("https://user@www.xn--80ak6aa92e.xn--bcher-kva.de:8080/path"),
            "xn--80ak6aa92e.bücher.de:8080"
        );
        assert_eq!(
            editing_address("https://www.xn--bcher-kva.de/path?q=test#page"),
            "https://www.bücher.de/path?q=test#page"
        );
        let history = [visit("https://www.xn--bcher-kva.de/")];
        let completion = site_completion("bü", &[], &[], &history).unwrap();
        assert_eq!(completion.rest, "cher.de/");
        assert_eq!(completion.url, history[0].url);
    }
}
