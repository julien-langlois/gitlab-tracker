//! Pagination of list endpoints.

use super::*;

/// Items per page requested from list endpoints (GitLab's maximum).
pub(super) const PAGE_SIZE: usize = 100;
/// Safety cap on the pages read by [`get_all_pages`] (5 000 items).
pub(super) const MAX_PAGES: u32 = 50;

/// Page to request after reading `page` with `len` items, or `None` when done:
/// a short page is the last one, and [`MAX_PAGES`] bounds a runaway listing.
pub(super) fn next_page(page: u32, len: usize) -> Option<u32> {
    (len >= PAGE_SIZE && page < MAX_PAGES).then_some(page + 1)
}

/// Why a page of a list endpoint could not be read.
#[derive(Debug, thiserror::Error)]
pub enum PageError {
    /// The request could not be sent, timed out, or its body was cut off.
    #[error("request failed: {}", with_sources(.0))]
    Network(reqwest::Error),
    /// GitLab answered with a non-2xx status.
    #[error("HTTP {0}")]
    Http(reqwest::StatusCode),
    /// The body is not the expected JSON; `item` names the list entry at fault
    /// (`#3, iid 42`) when the body is a list whose other entries read.
    #[error("unexpected JSON{}: {source}", item.as_deref().map(|i| format!(" in {i}")).unwrap_or_default())]
    Decode {
        item: Option<String>,
        source: serde_json::Error,
    },
}

/// `error` followed by its causes (`reqwest` keeps "timed out", "connection
/// reset"… in them), without the URL.
fn with_sources(error: &reqwest::Error) -> String {
    let mut text = error.to_string();
    let mut source = std::error::Error::source(error);
    while let Some(cause) = source {
        text.push_str(": ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    text
}

/// GETs page `page` of a GitLab list endpoint. `url` already carries its query
/// string (`…?state=active`); `per_page` and `page` are appended.
pub async fn get_page<T: serde::de::DeserializeOwned>(
    ctx: &FetchContext,
    url: &str,
    page: u32,
) -> Result<Vec<T>, PageError> {
    let res = http_client()
        .get(format!("{url}&per_page={PAGE_SIZE}&page={page}"))
        .header("PRIVATE-TOKEN", ctx.token.as_str())
        .send_paced()
        .await
        .map_err(|e| PageError::Network(e.without_url()))?;
    if !res.status().is_success() {
        return Err(PageError::Http(res.status()));
    }
    let body = res
        .bytes()
        .await
        .map_err(|e| PageError::Network(e.without_url()))?;
    serde_json::from_slice(&body).map_err(|source| decode_error::<T>(&body, source))
}

/// The decode error of a list `body`, pinned to its first entry that does not
/// read as a `T` (the whole-body error only gives a line and column).
fn decode_error<T: serde::de::DeserializeOwned>(
    body: &[u8],
    whole: serde_json::Error,
) -> PageError {
    let entries = serde_json::from_slice::<Vec<serde_json::Value>>(body).unwrap_or_default();
    entries
        .into_iter()
        .enumerate()
        .find_map(|(index, entry)| {
            let iid = entry.get("iid").map(ToString::to_string);
            let source = serde_json::from_value::<T>(entry).err()?;
            let item = match iid {
                Some(iid) => format!("#{index}, iid {iid}"),
                None => format!("#{index}"),
            };
            Some(PageError::Decode {
                item: Some(item),
                source,
            })
        })
        .unwrap_or(PageError::Decode {
            item: None,
            source: whole,
        })
}

/// GETs every page of a GitLab list endpoint. `url` already carries its query
/// string (`…?state=active`); `per_page` and `page` are appended.
///
/// Returns `None` when any page fails: a partial list must not be mistaken for a
/// complete one (the discovery poll relies on it).
pub async fn get_all_pages<T: serde::de::DeserializeOwned>(
    ctx: &FetchContext,
    url: &str,
) -> Option<Vec<T>> {
    let mut items = Vec::new();
    let mut page = 1;
    loop {
        let batch: Vec<T> = get_page(ctx, url, page).await.ok()?;
        let len = batch.len();
        items.extend(batch);
        match next_page(page, len) {
            Some(next) => page = next,
            None => {
                if len >= PAGE_SIZE {
                    tracing::warn!(url, "List truncated at the pagination safety cap");
                }
                return Some(items);
            }
        }
    }
}
