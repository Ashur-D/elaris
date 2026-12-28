// SPDX-License-Identifier: GPL-3.0-only

//! A transient view of one live tab. It never replaces the tab's URL, history or engine view.

mod extract;

use super::{Browser, Tab, TabId, ViewCommand, web_address};
use elaris::ladybird::ReaderSnapshot;
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Default)]
pub(crate) enum Reader {
    #[default]
    Off,
    /// A menu is waiting for eligibility, without opening the article.
    Checking(u64),
    Ready,
    Pending(u64),
    Open(Box<Article>),
    /// The page held no article. The next menu asks again.
    Unavailable,
}

pub(crate) struct Article {
    pub request: u64,
    pub blocks: Vec<Block>,
    pub size: u8,
    pub dark: Option<bool>,
}

impl Article {
    pub const MIN: u8 = 15;
    pub const MAX: u8 = 31;
    const DEFAULT: u8 = 19;

    pub fn resize(&mut self, delta: i16) {
        self.size = if delta == 0 {
            Self::DEFAULT
        } else {
            self.size
                .saturating_add_signed(delta.signum() as i8 * 2)
                .clamp(Self::MIN, Self::MAX)
        };
    }
}

#[derive(Default)]
pub(crate) struct Block {
    pub kind: Kind,
    pub text: String,
    pub links: Vec<Link>,
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) enum Kind {
    #[default]
    Paragraph,
    Heading(u8),
    Quote,
    Pre,
    Caption,
    Item(Option<usize>),
}

pub(crate) struct Link {
    pub range: Range<usize>,
    pub url: String,
}

impl Tab {
    pub(crate) fn reading(&self) -> bool {
        matches!(self.reader, Reader::Open(_))
    }

    pub(crate) fn checking_reader(&self) -> bool {
        matches!(self.reader, Reader::Checking(_))
    }

    pub(super) fn forget_reader(&mut self) {
        self.reader = Reader::Off;
    }
}

fn next_request() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

impl Browser {
    pub(crate) fn can_read(&self, id: TabId) -> bool {
        self.tab(id)
            .is_some_and(|tab| matches!(tab.reader, Reader::Ready))
            && self.can_check_reader(id)
    }

    pub(crate) fn can_check_reader(&self, id: TabId) -> bool {
        self.engine_ready()
            && self.input_page() == Some(id)
            && self.input.pointer_lock.is_none()
            && self.tab(id).is_some_and(|tab| {
                !tab.is_internal()
                    && !tab.asleep
                    && !tab.loading
                    && !tab.surface.graphics_error()
                    && !tab.wants_fullscreen()
                    && !tab.web_fullscreen
                    && tab.devtools.is_none()
                    && tab.crash.is_none()
                    && !tab.shields_blocked
                    && tab.error.is_none()
                    && tab.page_dialog.is_none()
                    && tab.pending_view_reset.is_none()
                    && !tab.engine.sleep_requested
                    && tab.engine.closing_for_sleep.is_none()
                    && tab.engine.pending_load.is_none()
                    && tab.url == tab.document_url
                    && web_address(&tab.committed_url)
                        .is_some_and(|url| !url.path().to_ascii_lowercase().ends_with(".pdf"))
            })
    }

    pub(crate) fn request_reader(&mut self, id: TabId) {
        if self.can_read(id)
            && let Some(tab) = self.tab_mut(id)
        {
            let request = next_request();
            tab.reader = Reader::Pending(request);
            self.send(id, ViewCommand::RequestReader(request));
        }
    }

    pub(crate) fn exit_reader(&mut self, id: TabId) -> bool {
        let Some(tab) = self.tab_mut(id) else {
            return false;
        };
        match tab.reader {
            Reader::Off | Reader::Ready | Reader::Checking(_) | Reader::Unavailable => {
                return false;
            }
            Reader::Pending(_) => {
                tab.reader = Reader::Ready;
                self.send(id, ViewCommand::CancelReader);
            }
            Reader::Open(_) => {
                tab.reader = Reader::Ready;
                self.sync_engine();
            }
        }
        true
    }

    /// A page can gain or lose an article without navigating. Recheck on menu open.
    pub(crate) fn check_reader(&mut self, id: TabId) {
        if self.can_check_reader(id)
            && let Some(tab) = self.tab_mut(id)
            && matches!(
                tab.reader,
                Reader::Off | Reader::Ready | Reader::Unavailable
            )
        {
            let request = next_request();
            tab.reader = Reader::Checking(request);
            self.send(id, ViewCommand::RequestReader(request));
        }
    }

    pub(super) fn receive_reader(
        &mut self,
        id: TabId,
        request: u64,
        snapshot: Option<ReaderSnapshot>,
        polled: &mut super::Polled,
    ) {
        let eligible = self.can_check_reader(id);
        let Some(tab) = self.tab_mut(id) else {
            return;
        };
        let opening = match tab.reader {
            Reader::Pending(expected) if expected == request => true,
            Reader::Checking(expected) if expected == request => false,
            _ => return,
        };
        tab.reader = Reader::Off;
        polled.changed = true;
        if !eligible {
            return;
        }
        let Some(ReaderSnapshot(json)) = snapshot else {
            if opening {
                tab.reader = Reader::Ready;
                polled.reader_unavailable = Some((id, "The page didn't respond. Try again."));
            }
            return;
        };
        let Some(blocks) = extract::extract(&json) else {
            tab.reader = Reader::Unavailable;
            if opening {
                polled.reader_unavailable =
                    Some((id, "No readable article found. Try another page."));
            }
            return;
        };
        if !opening {
            tab.reader = Reader::Ready;
            return;
        }
        tab.clear_page_hover();
        tab.reader = Reader::Open(Box::new(Article {
            request,
            blocks,
            size: Article::DEFAULT,
            dark: None,
        }));
        self.reset_input();
        self.sync_engine();
    }
}
