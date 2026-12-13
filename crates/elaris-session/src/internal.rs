// SPDX-License-Identifier: GPL-3.0-only

//! Explicit routes for Elaris-owned native pages.

// Declare each route once so its canonical address, title, address-bar visibility, and parser stay
// in sync. `$shows_address` is whether the address bar displays the route's `elaris://` address;
// a page that hides it leaves the bar empty, as a blank tab would.
macro_rules! internal_pages {
    ($($page:ident => ($slug:literal, $title:literal, $shows_address:literal)),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum InternalPage {
            $($page),+
        }

        impl InternalPage {
            pub fn address(self) -> &'static str {
                match self {
                    $(Self::$page => concat!("elaris://", $slug)),+
                }
            }

            pub fn title(self) -> &'static str {
                match self {
                    $(Self::$page => $title),+
                }
            }

            pub fn shows_address(self) -> bool {
                match self {
                    $(Self::$page => $shows_address),+
                }
            }

            fn from_slug(slug: &str) -> Option<Self> {
                match slug {
                    $($slug => Some(Self::$page),)+
                    _ => None,
                }
            }
        }
    };
}

internal_pages! {
    NewTab => ("newtab", "New Tab", false),
    Settings => ("settings", "Settings", true),
    History => ("history", "History", true),
    Bookmarks => ("bookmarks", "Bookmarks", true),
    Downloads => ("downloads", "Downloads", true),
    TaskManager => ("processes", "Task Manager", true),
    About => ("about", "About Elaris", true),
    Privacy => ("privacy", "Privacy Notice", true),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InternalRoute {
    Page(InternalPage),
    NotFound(String),
}

impl InternalRoute {
    /// Parses every `elaris:` URL as native, but only recognizes registered routes.
    pub fn parse(address: &str) -> Option<Self> {
        let address = address.trim();
        let (scheme, rest) = address.split_once(':')?;
        if !scheme.eq_ignore_ascii_case("elaris") {
            return None;
        }

        let page = rest.strip_prefix("//").and_then(InternalPage::from_slug);
        Some(page.map_or_else(|| Self::NotFound(address.to_owned()), Self::Page))
    }

    pub fn title(&self) -> &str {
        match self {
            Self::Page(page) => page.title(),
            Self::NotFound(_) => "Page Not Found",
        }
    }

    /// Whether this is the New Tab page.
    pub fn is_new_tab(&self) -> bool {
        matches!(self, Self::Page(InternalPage::NewTab))
    }

    /// Whether the address bar shows this route's address. An unknown address is shown, since it
    /// is what the user typed.
    pub fn shows_address(&self) -> bool {
        match self {
            Self::Page(page) => page.shows_address(),
            Self::NotFound(_) => true,
        }
    }

    pub fn is_internal_address(address: &str) -> bool {
        Self::parse(address).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::{InternalPage, InternalRoute};

    #[test]
    fn recognizes_only_explicit_internal_routes() {
        for (url, page) in [
            ("elaris://settings", InternalPage::Settings),
            ("elaris://history", InternalPage::History),
            ("elaris://downloads", InternalPage::Downloads),
            ("elaris://processes", InternalPage::TaskManager),
            ("elaris://about", InternalPage::About),
            ("elaris://privacy", InternalPage::Privacy),
            ("ELARIS://settings", InternalPage::Settings),
        ] {
            assert_eq!(InternalRoute::parse(url), Some(InternalRoute::Page(page)));
            assert_eq!(
                InternalRoute::parse(page.address()),
                Some(InternalRoute::Page(page))
            );
        }
        assert_eq!(InternalRoute::parse("https://elaris/settings"), None);
    }

    #[test]
    fn only_the_new_tab_page_hides_its_address() {
        assert!(!InternalPage::NewTab.shows_address());
        assert!(InternalPage::Settings.shows_address());
        assert!(InternalRoute::NotFound("elaris://nope".into()).shows_address());
    }

    #[test]
    fn malformed_and_unknown_internal_routes_are_not_found() {
        for url in [
            "elaris://unknown",
            "elaris://settings/extra",
            "elaris://settings?debug=true",
            "elaris://",
            "elaris:settings",
        ] {
            assert_eq!(
                InternalRoute::parse(url),
                Some(InternalRoute::NotFound(url.to_owned()))
            );
        }
    }
}
