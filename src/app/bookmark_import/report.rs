// SPDX-License-Identifier: GPL-3.0-only

use super::Status;

#[derive(Default)]
pub(super) struct Report {
    pub profiles: usize,
    pub spaces: usize,
    pub bookmarks: usize,
    pub tabs: usize,
    pub history: usize,
    pub skipped: usize,
    pub warnings: Vec<String>,
    pub denied: bool,
    pub dia_export: bool,
}

impl Report {
    pub fn status(self, name: &str, from_file: bool) -> Status {
        let added = self.tabs + self.bookmarks + self.history;
        let failed = added + self.skipped + self.spaces == 0;
        let mut message = if added == 0 {
            format!("Nothing new from {name}")
        } else if self.tabs == 0 {
            imported_message(self.bookmarks, self.history, name)
        } else {
            let tabs = count(self.tabs, "tab", "tabs");
            let rest = match (self.bookmarks, self.history) {
                (0, 0) => String::new(),
                (0, _) | (_, 0) => {
                    format!(" and {}", imported_counts(self.bookmarks, self.history))
                }
                _ => format!(", {}", imported_counts(self.bookmarks, self.history)),
            };
            format!("Imported {tabs}{rest} from {name}")
        };
        if self.skipped != 0 {
            message.push_str(&format!(" · {} already in Elaris", self.skipped));
        }
        if self.profiles != 0 {
            message.push_str(&format!(
                " · {}",
                count(self.profiles, "profile", "profiles")
            ));
        }
        if self.spaces != 0 {
            message.push_str(&format!(" · {}", count(self.spaces, "space", "spaces")));
        }
        if !self.warnings.is_empty() {
            message.push_str(&format!(". {}", self.warnings.join(" ")));
        }
        Status {
            message,
            failed,
            from_file,
            partial: !failed && !self.warnings.is_empty(),
            needs_disk_access: self.denied,
            dia_export: self.dia_export,
        }
    }
}

/// "Imported 12 bookmarks and 3,400 history items from Chrome".
pub(super) fn imported_message(bookmarks: usize, history: usize, from: &str) -> String {
    format!(
        "Imported {} from {from}",
        imported_counts(bookmarks, history)
    )
}

fn count(n: usize, one: &str, many: &str) -> String {
    let digits = n.to_string();
    let mut grouped = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(c);
    }
    format!("{grouped} {}", if n == 1 { one } else { many })
}

fn imported_counts(bookmarks: usize, history: usize) -> String {
    match (bookmarks, history) {
        (_, 0) => count(bookmarks, "bookmark", "bookmarks"),
        (0, _) => count(history, "history item", "history items"),
        _ => format!(
            "{} and {}",
            count(bookmarks, "bookmark", "bookmarks"),
            count(history, "history item", "history items")
        ),
    }
}
