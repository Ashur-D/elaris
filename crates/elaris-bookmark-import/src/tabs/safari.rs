// SPDX-License-Identifier: GPL-3.0-only

use super::{OpenTab, TabKind};
use crate::Error;

pub(super) fn parse(bytes: &[u8]) -> Result<Vec<OpenTab>, Error> {
    use plist::Value;
    let root = Value::from_reader(std::io::Cursor::new(bytes)).map_err(Error::invalid)?;
    let windows = root
        .as_dictionary()
        .and_then(|d| d.get("SessionWindows"))
        .and_then(Value::as_array)
        .ok_or_else(|| Error::invalid("missing Safari windows"))?;
    let mut result = Vec::new();
    for (index, window) in windows.iter().filter_map(Value::as_dictionary).enumerate() {
        if window.get("IsPrivateWindow").and_then(Value::as_boolean) == Some(true) {
            continue;
        }
        for (position, tab) in window
            .get("TabStates")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_dictionary)
            .enumerate()
        {
            let text = |key: &str| tab.get(key).and_then(Value::as_string).unwrap_or_default();
            let kind = if tab.get("IsPinned").and_then(Value::as_boolean) == Some(true) {
                TabKind::Pinned
            } else {
                TabKind::Regular
            };
            if let Some(mut tab) = OpenTab::new(text("TabURL"), text("TabTitle"), kind, "") {
                tab.window = index.to_string();
                tab.selected = window
                    .get("SelectedTabIndex")
                    .and_then(Value::as_unsigned_integer)
                    == Some(position as u64);
                result.push(tab);
            }
        }
    }
    Ok(result)
}
