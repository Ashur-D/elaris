// SPDX-License-Identifier: GPL-3.0-only

//! A transient view of one live tab. It never replaces the tab's URL, history or engine view.

mod extract;

use super::{Browser, Tab, TabId, ViewCommand, web_address};
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Default)]
pub(crate) enum Reader {
    #[default]
    Off,
    Pending(u64),
    Open(Box<Article>),
    /// The page held no article. Another load, or enough new text, allows another try.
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

    pub(super) fn forget_reader(&mut self) {
        self.reader = Reader::Off;
        self.page_text = None;
    }

    /// Too little text can't be an article. After a failure, only an article's worth of new text
    /// makes another try worthwhile. Returns whether the command changed.
    pub(super) fn receive_page_text(&mut self, length: usize) -> bool {
        let short = length < extract::MIN_PROSE;
        let before = self.page_text;
        match self.reader {
            Reader::Off => {
                self.page_text = Some(length);
                if short {
                    self.reader = Reader::Unavailable;
                }
                short
            }
            Reader::Unavailable => {
                let grown = !short
                    && before.is_some_and(|before| {
                        before < extract::MIN_PROSE || length >= before + extract::MIN_PROSE
                    });
                if grown {
                    self.reader = Reader::Off;
                }
                self.page_text = Some(match before {
                    Some(before) if !grown => before.min(length),
                    _ => length,
                });
                grown
            }
            Reader::Pending(_) | Reader::Open(_) => false,
        }
    }
}

impl Browser {
    pub(crate) fn can_read(&self, id: TabId) -> bool {
        self.engine_ready()
            && self.input_page() == Some(id)
            && self.input.pointer_lock.is_none()
            && self.tab(id).is_some_and(|tab| {
                !tab.is_internal()
                    && !tab.asleep
                    && !tab.loading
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
        static NEXT_REQUEST: AtomicU64 = AtomicU64::new(1);
        if self.can_read(id)
            && let Some(tab) = self.tab_mut(id)
            && matches!(tab.reader, Reader::Off)
        {
            let request = NEXT_REQUEST.fetch_add(1, Ordering::Relaxed);
            tab.reader = Reader::Pending(request);
            self.send(id, ViewCommand::RequestReader(request));
        }
    }

    pub(crate) fn exit_reader(&mut self, id: TabId) -> bool {
        let Some(tab) = self.tab_mut(id) else {
            return false;
        };
        match tab.reader {
            Reader::Off | Reader::Unavailable => return false,
            Reader::Pending(_) => {
                tab.reader = Reader::Off;
                self.send(id, ViewCommand::CancelReader);
            }
            Reader::Open(_) => {
                tab.reader = Reader::Off;
                self.sync_engine();
            }
        }
        true
    }

    /// Asks how much text the page shows when a menu with the Reader View command opens. A page
    /// that could hold an article is asked only once.
    pub(crate) fn check_reader(&mut self, id: TabId) {
        if self.can_read(id)
            && self.tab(id).is_some_and(|tab| match tab.reader {
                Reader::Off => tab.page_text.is_none(),
                Reader::Unavailable => true,
                Reader::Pending(_) | Reader::Open(_) => false,
            })
        {
            self.send(id, ViewCommand::MeasureText);
        }
    }

    pub(super) fn receive_reader(
        &mut self,
        id: TabId,
        request: u64,
        json: &str,
        polled: &mut super::Polled,
    ) {
        let eligible = self.can_read(id);
        let Some(tab) = self.tab_mut(id) else {
            return;
        };
        if !matches!(tab.reader, Reader::Pending(expected) if expected == request) {
            return;
        }
        tab.reader = Reader::Off;
        polled.changed = true;
        if !eligible {
            return;
        }
        let Some(blocks) = extract::extract(json) else {
            tab.reader = Reader::Unavailable;
            tab.page_text = None;
            polled.reader_unavailable = Some(id);
            return;
        };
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
