// SPDX-License-Identifier: GPL-3.0-only

use serde_json::Value;

use super::{OpenTab, TabKind};
use crate::Error;

pub(super) fn parse(bytes: &[u8]) -> Result<Vec<OpenTab>, Error> {
    let root: Value = serde_json::from_slice(bytes).map_err(Error::invalid)?;
    let tabs = root["tabs"]
        .as_array()
        .ok_or_else(|| Error::invalid("missing Ardia tabs"))?;
    let by_id: std::collections::HashMap<_, _> = tabs
        .iter()
        .filter_map(|tab| Some((tab["id"].as_str()?, tab)))
        .collect();
    let mut result = Vec::new();
    for window in root["windows"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|w| w["kind"] == "main")
    {
        for id in window["tabIds"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            let Some(tab) = by_id.get(id) else { continue };
            if tab["windowId"] != window["id"] {
                continue;
            }
            let kind = if tab["pin"].is_string() {
                TabKind::Pinned
            } else {
                TabKind::Regular
            };
            let title = tab["customTitle"]
                .as_str()
                .or_else(|| tab["title"].as_str())
                .unwrap_or_default();
            if let Some(tab) =
                OpenTab::new(tab["url"].as_str().unwrap_or_default(), title, kind, "")
            {
                result.push(tab);
            }
        }
    }
    Ok(result)
}
