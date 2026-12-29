// SPDX-License-Identifier: GPL-3.0-only

//! The toast after removing bookmarks, whose Undo puts them back in the list they came from, even
//! once the window shows another profile.

use std::rc::Rc;
use std::sync::Weak;

use super::*;
use crate::toast::Toast;
use elaris_core::bookmarks::Removed;

#[cfg(test)]
mod tests;

pub(super) struct Undo {
    removed: Removed,
    owner: ProfileId,
    list: Weak<BookmarkList>,
    reload: u64,
}

fn message(removed: &Removed) -> String {
    let mut items = removed.items();
    let count = items.len();
    if count != 1 {
        let kind = if items.all(|item| !item.is_folder()) {
            "bookmarks"
        } else {
            "items"
        };
        return format!("{count} {kind} removed");
    }
    fn links(item: &Bookmark) -> usize {
        usize::from(!item.is_folder()) + item.children().iter().map(links).sum::<usize>()
    }
    match items.next() {
        Some(folder) if folder.is_folder() => match links(folder) {
            0 => "Folder removed".to_owned(),
            1 => "Folder and 1 bookmark removed".to_owned(),
            inside => format!("Folder and {inside} bookmarks removed"),
        },
        _ => "Bookmark removed".to_owned(),
    }
}

impl AppState {
    /// Confirms that `removed` left the bookmarks of `owner`, offering to put them back.
    pub(super) fn show_bookmarks_removed(
        &mut self,
        removed: Removed,
        owner: ProfileId,
        list: &SharedBookmarks,
        tx: &mut Tx,
    ) {
        let message = message(&removed);
        let undo = Undo {
            removed,
            owner,
            list: Arc::downgrade(list),
            reload: list.reload_revision.load(Ordering::Relaxed),
        };
        self.offer_bookmark_undo(message, "Undo", Rc::new(undo), tx);
    }

    fn offer_bookmark_undo(
        &mut self,
        message: String,
        label: &'static str,
        undo: Rc<Undo>,
        tx: &mut Tx,
    ) {
        let toast = Toast::new(message).action(label, move |state: &mut Self, tx| {
            match state.undo_bookmark_removal(&undo) {
                Ok(0) => state.toasts.show(tx, "Already bookmarked again"),
                Ok(_) => tx.animated(),
                // Nothing was put back, so the only copy stays within reach.
                Err(error) => state.offer_bookmark_undo(error, "Try Again", undo, tx),
            }
        });
        self.toasts.show(tx, toast);
    }

    fn undo_bookmark_removal(&mut self, undo: &Undo) -> Result<usize, String> {
        let unavailable = || PROFILE_UNAVAILABLE.to_owned();
        if !self.browser.private {
            self.represent_profile(undo.owner.raw())
                .ok_or_else(unavailable)?;
        }
        let owner = self
            .other_services(undo.owner)
            .map_err(|()| unavailable())?;
        let list = match &owner {
            Some(owner) => owner.shared().bookmarks(true),
            None => self.bookmarks.shared_list(),
        };
        let reloaded = !std::ptr::eq(undo.list.as_ptr(), Arc::as_ptr(&list))
            || list.reload_revision.load(Ordering::Relaxed) != undo.reload;
        let restore = |bookmarks: &mut Bookmarks| Ok(bookmarks.restore(&undo.removed, reloaded));
        match owner {
            Some(owner) => {
                let restored = list.change(Some(owner.storage()), restore)?;
                list.changed();
                Ok(restored)
            }
            None => self.change_bookmarks(restore),
        }
    }
}
