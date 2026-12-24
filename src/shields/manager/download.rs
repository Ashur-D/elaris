// SPDX-License-Identifier: GPL-3.0-only

use std::time::Duration;

use elaris_core::settings::MAX_CONTENT_BLOCKER_LIST_BYTES;
use elaris_core::shields::{PreparedList, prepare_list};
use reqwest::{Client, StatusCode, Url};

const INVALID_URL: &str = "Enter an HTTP or HTTPS filter URL without credentials.";
const UNAVAILABLE: &str = "Could not download the filter list.";
const INVALID_CONTENT: &str = "The response is not a UTF-8 filter list.";

fn allowed(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none()
        && url.as_str().len() <= 8192
}

pub(super) fn subscription_url(input: &str) -> Result<String, String> {
    if input.len() > 8192 || input.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(INVALID_URL.into());
    }
    let mut url = Url::parse(input).map_err(|_| INVALID_URL)?;
    if !allowed(&url) {
        return Err(INVALID_URL.into());
    }
    url.set_fragment(None);
    Ok(url.into())
}

pub(super) struct Downloader {
    runtime: tokio::runtime::Runtime,
    client: Client,
}

impl Downloader {
    pub(super) fn new() -> Result<Self, String> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| UNAVAILABLE)?;
        let client = Client::builder()
            .timeout(Duration::from_secs(20))
            .connect_timeout(Duration::from_secs(6))
            .referer(false)
            .redirect(reqwest::redirect::Policy::custom(|attempt| {
                let downgrade = attempt
                    .previous()
                    .last()
                    .is_some_and(|url| url.scheme() == "https")
                    && attempt.url().scheme() == "http";
                if attempt.previous().len() > 5 || downgrade || !allowed(attempt.url()) {
                    attempt.stop()
                } else {
                    attempt.follow()
                }
            }))
            .build()
            .map_err(|_| UNAVAILABLE)?;
        Ok(Self { runtime, client })
    }

    pub(super) fn fetch(
        &self,
        url: &str,
        mut cancelled: impl FnMut() -> bool,
    ) -> Result<Option<PreparedList>, String> {
        self.runtime.block_on(async {
            let mut request = std::pin::pin!(self.read(url));
            loop {
                if let Ok(response) =
                    tokio::time::timeout(Duration::from_millis(100), request.as_mut()).await
                {
                    let body = response?;
                    if cancelled() {
                        return Ok(None);
                    }
                    if url.starts_with("https://ublockorigin.github.io/uAssetsCDN/")
                        || url.starts_with("https://raw.githubusercontent.com/brave/adblock-lists/")
                    {
                        return conditional_list(&body).map(Some);
                    }
                    return prepare(&body).map(Some);
                }
                if cancelled() {
                    return Ok(None);
                }
            }
        })
    }

    async fn read(&self, url: &str) -> Result<String, &'static str> {
        let mut response = self.client.get(url).send().await.map_err(|_| UNAVAILABLE)?;
        if response.status() != StatusCode::OK {
            return Err(UNAVAILABLE);
        }
        if let Some(content_type) = response.headers().get(reqwest::header::CONTENT_TYPE)
            && let Ok(mime) = content_type.to_str()
            && let Some(ty) = mime.split(';').next()
            && matches!(
                ty.trim().to_ascii_lowercase().as_str(),
                "text/html" | "application/xhtml+xml" | "application/json"
            )
        {
            return Err(INVALID_CONTENT);
        }
        const TOO_LARGE: &str = "Filter lists must not exceed 64 MiB.";
        if response
            .content_length()
            .is_some_and(|len| len > MAX_CONTENT_BLOCKER_LIST_BYTES)
        {
            return Err(TOO_LARGE);
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| UNAVAILABLE)? {
            if bytes.len() + chunk.len() > MAX_CONTENT_BLOCKER_LIST_BYTES as usize {
                return Err(TOO_LARGE);
            }
            bytes.extend_from_slice(&chunk);
        }
        String::from_utf8(bytes).map_err(|_| INVALID_CONTENT)
    }
}

pub(super) fn prepare(body: &str) -> Result<PreparedList, String> {
    let body = body.trim_start_matches('\u{feff}');
    if body.contains('\0') || body.trim_start().starts_with(['<', '{']) {
        return Err(INVALID_CONTENT.into());
    }
    let data = prepare_list(body)?;
    if data.rules.trim().is_empty() {
        return Err("The list contains no supported rules.".into());
    }
    Ok(data)
}

/// Resolve uBlock's conditional syntax before Shields validates individual rules.
fn conditional_list(body: &str) -> Result<PreparedList, String> {
    let mut branches = Vec::<(bool, bool)>::new();
    let mut output = String::new();
    for line in body.trim_start_matches('\u{feff}').lines() {
        let active = branches.last().is_none_or(|b| b.0);
        match line.trim() {
            directive if directive.starts_with("!#if ") => {
                let matches = directive[5..].split("||").any(|alternative| {
                    alternative.split("&&").all(|term| {
                        let term = term.trim();
                        match term.strip_prefix('!') {
                            Some(name) => name.trim() != "ext_ublock",
                            None => term == "ext_ublock",
                        }
                    })
                });
                branches.push((active && matches, active && !matches));
            }
            "!#else" => {
                let branch = branches.last_mut().ok_or(INVALID_CONTENT)?;
                *branch = (branch.1, false);
            }
            "!#endif" => {
                branches.pop().ok_or(INVALID_CONTENT)?;
            }
            _ if active => {
                output.push_str(line);
                output.push('\n');
            }
            _ => {}
        }
    }
    if !branches.is_empty() {
        return Err(INVALID_CONTENT.into());
    }
    prepare(&output)
}

#[test]
fn nested_conditions_keep_only_applicable_rules() {
    let data = conditional_list("!#if ext_ublock && !env_chromium\n!#if cap_html_filtering\n||bad.example^\n!#else\n||good.example^\n!#endif\n!#else\n||other.example^\n!#endif").unwrap();
    assert_eq!(data.rules, "||good.example^\n");
    assert!(conditional_list("!#if ext_ublock\n||bad.example^").is_err());
}
